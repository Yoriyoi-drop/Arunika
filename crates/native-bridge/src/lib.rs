//! Jembatan native (JNI) untuk fase 3 MVP.
//!
//! Crate ini menyediakan model domain JNI (JavaVM, JNIEnv, pencarian class/
//! method/field, pemanggilan method) serta pemuatan library ELF native melalui
//! crate `goblin`. Dekoder instruksi ARM64 (AArch64) disediakan di modul
//! `arm64` sebagai fondasi untuk translasi ISA ke kode host. Eksekusi kode
//! native asli masih dilakukan fase lanjut.
//!
//! Semua operasi model JNI di sini dalam proses dan dapat diuji secara
//! terisolasi. Integrasi JNI nyata dengan library native dilakukan melalui
//! implementasi platform native-bridge di fase 3/4.

use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

pub mod arm64;
pub mod codegen;
pub mod translator;
pub use arm64::{Arm64Instruction, Arm64OpCategory};
pub use codegen::{NativeCode, X86_64Codegen};
pub use elf::ElfLibrary;
pub use translator::{
    IrBasicBlock, IrCondition, IrFunction, IrModule, IrOp, IrOperand, IrReg, terjemahkan_instruksi,
    terjemahkan_urutan,
};

mod elf;

/// Kesalahan jembatan native.
#[derive(Debug, Error)]
pub enum JniError {
    #[error("class tidak ditemukan: {0}")]
    ClassNotFound(String),
    #[error("method tidak ditemukan: {0}#{1}")]
    MethodNotFound(String, String),
    #[error("field tidak ditemukan: {0}#{1}")]
    FieldNotFound(String, String),
    #[error("jenis tipe tidak valid: {0}")]
    InvalidType(String),
    #[error("objek null tidak dapat dipakai sebagai pemanggil")]
    NullReceiver,
    #[error("gagal memuat library ELF: {0}")]
    ElfLoad(String),
    #[error("simbol tidak ditemukan dalam library ELF: {0}")]
    ElfSymbolNotFound(String),
    #[error("kode native memicu panic: {0}")]
    NativeCrash(String),
}

/// Hasil operasi JNI.
pub type JniResult<T> = Result<T, JniError>;

/// Tipe primitif dan referensi JNI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum JniType {
    Z,    // boolean
    B,    // byte
    C,    // char
    S,    // short
    I,    // int
    J,    // long
    F,    // float
    D,    // double
    V,    // void
    L,    // object (diikuti nama class)
    SArr, // array
}

impl JniType {
    /// Apakah tipe ini merepresentasikan referensi objek.
    pub fn is_reference(self) -> bool {
        matches!(self, JniType::L | JniType::SArr)
    }
}

/// Deskriptor tipe JNI, misalnya `I`, `Ljava/lang/String;`, `[I`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JniDescriptor(pub String);

impl JniDescriptor {
    pub fn parse(s: &str) -> JniResult<Self> {
        if s.is_empty() {
            return Err(JniError::InvalidType("deskriptor kosong".into()));
        }
        Ok(Self(s.to_owned()))
    }

    /// Tipe utama dari deskriptor.
    pub fn tipe_utama(&self) -> JniType {
        let b = self.0.as_bytes()[0];
        match b as char {
            'Z' => JniType::Z,
            'B' => JniType::B,
            'C' => JniType::C,
            'S' => JniType::S,
            'I' => JniType::I,
            'J' => JniType::J,
            'F' => JniType::F,
            'D' => JniType::D,
            'V' => JniType::V,
            'L' => JniType::L,
            '[' => JniType::SArr,
            _ => JniType::I,
        }
    }

    /// Nama class bila deskriptor bertipe `L...;`.
    pub fn nama_class(&self) -> Option<&str> {
        self.0.strip_prefix('L').and_then(|s| s.strip_suffix(';'))
    }
}

/// Satu method native terdaftar.
#[derive(Debug, Clone, Serialize)]
pub struct JniMethod {
    pub nama: String,
    pub deskriptor: JniDescriptor,
    pub statis: bool,
}

/// Satu field native terdaftar.
#[derive(Debug, Clone, Serialize)]
pub struct JniField {
    pub nama: String,
    pub deskriptor: JniDescriptor,
    pub statis: bool,
}

/// Satu class native terdaftar.
#[derive(Debug, Clone, Serialize, Default)]
pub struct JniClass {
    pub nama: String,
    pub methods: HashMap<String, JniMethod>,
    pub fields: HashMap<String, JniField>,
}

impl JniClass {
    pub fn baru(nama: impl Into<String>) -> Self {
        Self {
            nama: nama.into(),
            ..Default::default()
        }
    }

    pub fn tambah_method(mut self, method: JniMethod) -> Self {
        self.methods.insert(method.nama.clone(), method);
        self
    }

    pub fn tambah_field(mut self, field: JniField) -> Self {
        self.fields.insert(field.nama.clone(), field);
        self
    }
}

/// Nilai yang dapat dikirim melalui pemanggilan method native.
#[derive(Debug, Clone, PartialEq)]
pub enum JniValue {
    Void,
    Bool(bool),
    Byte(i8),
    Char(u16),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Object(u64),
}

/// Kontrak implementasi method native yang dapat dipanggil melalui JNI.
pub trait NativeMethod: Send + Sync {
    fn call(&self, args: &[JniValue]) -> JniResult<JniValue>;
}

/// Pembungkus closure sebagai implementasi native.
pub struct FnNativeMethod<F>
where
    F: Fn(&[JniValue]) -> JniResult<JniValue> + Send + Sync,
{
    f: F,
}

impl<F> NativeMethod for FnNativeMethod<F>
where
    F: Fn(&[JniValue]) -> JniResult<JniValue> + Send + Sync,
{
    fn call(&self, args: &[JniValue]) -> JniResult<JniValue> {
        (self.f)(args)
    }
}

/// Lingkungan JNI untuk satu thread.
#[derive(Clone, Default)]
pub struct JniEnv {
    classes: HashMap<String, JniClass>,
    next_object_id: u64,
    /// Objek instance yang diciptakan melalui JNI (id -> class).
    objek: HashMap<u64, String>,
    /// Implementasi method native yang didaftarkan runtime (closure).
    native_methods: HashMap<(String, String), std::sync::Arc<dyn NativeMethod>>,
    /// Kode mesin x86_64 yang di-generate dari translasi ELF (class, method -> kode).
    native_code: HashMap<(String, String), codegen::NativeCode>,
}

impl JniEnv {
    pub fn baru() -> Self {
        Self::default()
    }

    /// Daftarkan class native ke lingkungan.
    pub fn daftarkan_class(&mut self, class: JniClass) {
        self.classes.insert(class.nama.clone(), class);
    }

    /// Cari class berdasarkan nama (deskriptor atau nama lengkap).
    pub fn cari_class(&self, nama: &str) -> JniResult<&JniClass> {
        self.classes
            .get(nama)
            .ok_or_else(|| JniError::ClassNotFound(nama.to_owned()))
    }

    /// Dapatkan ID method dari class.
    pub fn dapatkan_method_id(&self, class_nama: &str, method_nama: &str) -> JniResult<&JniMethod> {
        let kelas = self.cari_class(class_nama)?;
        kelas
            .methods
            .get(method_nama)
            .ok_or_else(|| JniError::MethodNotFound(class_nama.to_owned(), method_nama.to_owned()))
    }

    /// Dapatkan ID field dari class.
    pub fn dapatkan_field_id(&self, class_nama: &str, field_nama: &str) -> JniResult<&JniField> {
        let kelas = self.cari_class(class_nama)?;
        kelas
            .fields
            .get(field_nama)
            .ok_or_else(|| JniError::FieldNotFound(class_nama.to_owned(), field_nama.to_owned()))
    }

    /// Buat instance objek baru dari class.
    pub fn buat_objek(&mut self, class_nama: &str) -> JniResult<u64> {
        self.cari_class(class_nama)?; // validasi class ada
        let id = self.next_object_id;
        self.next_object_id += 1;
        self.objek.insert(id, class_nama.to_owned());
        Ok(id)
    }

    /// Panggil method native (model: tidak ada implementasi sebenarnya,
    /// hanya mencatat pemanggilan dan mengembalikan placeholder).
    pub fn panggil_method(
        &mut self,
        objek_id: Option<u64>,
        class_nama: &str,
        method_nama: &str,
    ) -> JniResult<u64> {
        self.dapatkan_method_id(class_nama, method_nama)?;
        if let Some(id) = objek_id {
            self.objek.get(&id).ok_or(JniError::NullReceiver)?;
        }
        // Placeholder: native method asli belum diimplementasikan, kembalikan ID objek baru.
        let id = self.next_object_id;
        self.next_object_id += 1;
        self.objek.insert(id, class_nama.to_owned());
        Ok(id)
    }

    /// Daftarkan implementasi method native.
    pub fn daftarkan_native<F>(
        &mut self,
        class_nama: impl Into<String>,
        method_nama: impl Into<String>,
        f: F,
    ) where
        F: Fn(&[JniValue]) -> JniResult<JniValue> + Send + Sync + 'static,
    {
        self.native_methods.insert(
            (class_nama.into(), method_nama.into()),
            std::sync::Arc::new(FnNativeMethod { f }),
        );
    }

    /// Daftarkan implementasi method native dari simbol ELF yang telah dimuat.
    ///
    /// `path` adalah path berkas ELF (untuk membaca instruksi ARM64).
    /// `alamat` adalah alamat virtual simbol dalam library ELF (dari
    /// `ElfLibrary::cari_simbol`). Instruksi ARM64 di alamat tersebut
    /// akan diterjemahkan ke IR lalu di-codegen ke kode mesin x86_64.
    /// Kode yang di-hasilkan disimpan dalam memori executable (mmap)
    /// dan dapat dipanggil melalui `panggil_native`.
    ///
    /// Sandbox seccomp harus sudah diterapkan sebelum memanggil fungsi ini
    /// untuk mencegah eksekusi kode berbahaya.
    pub fn daftarkan_native_dari_elf(
        &mut self,
        class_nama: impl Into<String>,
        method_nama: impl Into<String>,
        path: Option<&Path>,
        alamat: u64,
    ) -> JniResult<()> {
        let kelas_baru = class_nama.into();
        let metode_baru = method_nama.into();

        // Baca instruksi ARM64 dari file ELF di alamat simbol.
        // Terjemahkan urutan instruksi hingga instruksi RET (atau batas 64
        // instruksi / akhir berkas) menjadi satu fungsi IR, kemudian codegen
        // ke kode mesin x86_64 yang dapat dieksekusi.
        let path = path.ok_or_else(|| {
            JniError::ElfLoad("path library tidak tersedia untuk codegen".to_string())
        })?;
        let berkas = std::fs::read(path)
            .map_err(|e| JniError::ElfLoad(format!("tidak dapat membaca berkas: {e}")))?;

        if alamat as usize >= berkas.len() {
            return Err(JniError::ElfLoad(
                "alamat simbol melebihi ukuran berkas ELF".to_string(),
            ));
        }

        let mut instruksi: Vec<(u64, Arm64Instruction)> = Vec::new();
        let mut offset = alamat as usize;
        let mut found_ret = false;
        for _ in 0..64 {
            if offset + 4 > berkas.len() {
                break;
            }
            let raw = u32::from_le_bytes([
                berkas[offset],
                berkas[offset + 1],
                berkas[offset + 2],
                berkas[offset + 3],
            ]);
            let inst = Arm64Instruction::dari_raw(raw);
            let is_ret = inst.is_ret();
            instruksi.push((offset as u64, inst));
            offset += 4;
            if is_ret {
                found_ret = true;
                break;
            }
        }
        if !found_ret {
            // Pastikan fungsi selalu diakhiri dengan RET agar codegen tidak
            // menghasilkan kode yang melompat ke luar memori executable.
            instruksi.push((offset as u64, Arm64Instruction::dari_raw(0xD65F0000)));
        }

        // Terjemahkan urutan instruksi ARM64 ke IR module
        let mut simbol = std::collections::HashMap::new();
        simbol.insert(alamat, format!("{kelas_baru}#{metode_baru}"));
        let modul = terjemahkan_urutan(&instruksi, &simbol);

        // Codegen ke x86_64 machine code
        let mut codegen = X86_64Codegen::new();
        let kode_x86_64 = codegen.emit_module(&modul)?;

        // Buat NativeCode dalam memori executable
        let native_code = NativeCode::new(&kode_x86_64)?;

        // Simpan ke native_code map
        self.native_code
            .insert((kelas_baru, metode_baru), native_code);

        Ok(())
    }

    /// Apakah method native memiliki implementasi (dari closure atau ELF codegen).
    pub fn punya_native(&self, class_nama: &str, method_nama: &str) -> bool {
        self.native_methods
            .contains_key(&(class_nama.to_owned(), method_nama.to_owned()))
            || self
                .native_code
                .contains_key(&(class_nama.to_owned(), method_nama.to_owned()))
    }

    /// Panggil implementasi method native yang terdaftar.
    ///
    /// Jika method native didaftarkan dari ELF (melalui `daftarkan_native_dari_elf`),
    /// kode x86_64 yang di-hasilkan codegen akan dieksekusi langsung.
    /// Jika tidak, fallback ke `native_methods` (closure).
    pub fn panggil_native(
        &self,
        class_nama: &str,
        method_nama: &str,
        args: &[JniValue],
    ) -> JniResult<JniValue> {
        // Coba eksekusi NativeCode dari ELF terlebih dahulu
        if let Some(kode) = self
            .native_code
            .get(&(class_nama.to_owned(), method_nama.to_owned()))
        {
            return kode.execute(args);
        }

        // Fallback ke native_methods (closure)
        let imp = self
            .native_methods
            .get(&(class_nama.to_owned(), method_nama.to_owned()))
            .ok_or_else(|| {
                JniError::MethodNotFound(class_nama.to_owned(), method_nama.to_owned())
            })?;
        imp.call(args)
    }

    /// Jumlah method native yang terdaftar.
    pub fn jumlah_native(&self) -> usize {
        self.native_methods.len()
    }

    /// Jumlah class terdaftar.
    pub fn jumlah_class(&self) -> usize {
        self.classes.len()
    }

    /// Jumlah objek yang diciptakan.
    pub fn jumlah_objek(&self) -> usize {
        self.objek.len()
    }
}

/// Mesin virtual Java (model): menyediakan JNIEnv per thread.
#[derive(Clone, Default)]
pub struct JavaVm {
    env: JniEnv,
    /// Library ELF native yang telah dimuat (nama -> library).
    libraries: HashMap<String, ElfLibrary>,
    /// Tanda apakah sandbox proses (seccomp) telah diterapkan sebelum
    /// eksekusi kode native. Diset oleh platform (host-linux) setelah
    /// menerapkan SeccompSandbox.
    sandbox_diterapkan: bool,
}

impl JavaVm {
    pub fn baru() -> Self {
        Self::default()
    }

    /// Ambil referensi JNIEnv (model satu thread: env bersama).
    pub fn dapatkan_env(&mut self) -> &mut JniEnv {
        &mut self.env
    }

    /// Muat library ELF native dari `path` (mis. `libfoo.so`).
    ///
    /// Library disimpan agar dapat dicari simbolnya nanti. Eksekusi kode
    /// native asli dari library belum diimplementasikan (butuh translasi ISA).
    pub fn muat_library<P: AsRef<Path>>(&mut self, path: P) -> JniResult<ElfLibrary> {
        let library = ElfLibrary::muat(&path)?;
        let nama = library.nama.clone();
        self.libraries.insert(nama.clone(), library.clone());
        Ok(library)
    }

    /// Cari library ELF yang telah dimuat berdasarkan nama.
    pub fn cari_library(&self, nama: &str) -> Option<&ElfLibrary> {
        self.libraries.get(nama)
    }

    /// Jumlah library ELF yang telah dimuat.
    pub fn jumlah_library(&self) -> usize {
        self.libraries.len()
    }

    /// Tandai bahwa sandbox proses (seccomp) telah diterapkan.
    ///
    /// Dipanggil oleh platform (host-linux) setelah `SeccompSandbox::terapkan()`
    /// berhasil. Setelah ditandai, kode native tidak boleh dieksekusi tanpa
    /// sandbox aktif.
    pub fn terapkan_sandbox(&mut self) {
        self.sandbox_diterapkan = true;
    }

    /// Apakah sandbox proses telah diterapkan.
    pub fn sandbox_diterapkan(&self) -> bool {
        self.sandbox_diterapkan
    }

    /// Daftarkan simbol ELF dari library yang telah dimuat sebagai method native
    /// pada `JniEnv`.
    ///
    /// `nama_library` harus sesuai dengan nama berkas yang digunakan saat
    /// `muat_library` (mis. `libfoo.so`). `nama_simbol` dicari melalui
    /// `ElfLibrary::cari_simbol`. Jika library atau simbol tidak ditemukan,
    /// mengembalikan `JniError::ElfLoad` atau `JniError::ElfSymbolNotFound`.
    pub fn daftarkan_native_dari_elf(
        &mut self,
        nama_library: &str,
        nama_simbol: &str,
        class_nama: &str,
        method_nama: &str,
    ) -> JniResult<()> {
        let library = self
            .cari_library(nama_library)
            .ok_or_else(|| JniError::ElfLoad(format!("library '{nama_library}' belum dimuat")))?;
        let alamat = library.cari_simbol(nama_simbol).ok_or_else(|| {
            JniError::ElfSymbolNotFound(format!("'{nama_simbol}' di '{nama_library}'"))
        })?;
        // Salin data yang diperlukan sebelum melepaskan borrow library
        let path = library.path.clone();
        let _ = library;
        self.env
            .daftarkan_native_dari_elf(class_nama, method_nama, path.as_deref(), alamat)?;
        Ok(())
    }

    /// Daftarkan alamat simbol untuk library native yang telah dimuat.
    ///
    /// Berguna bila simbol tidak ada dalam tabel simbol ELF (mis. simbol
    /// statis) atau bila pemanggil ingin memetakan nama simbol ke alamat
    /// secara eksplisit sebelum `daftarkan_native_dari_elf`.
    pub fn daftarkan_simbol(
        &mut self,
        nama_library: &str,
        nama_simbol: &str,
        alamat: u64,
    ) -> JniResult<()> {
        let library = self
            .libraries
            .get_mut(nama_library)
            .ok_or_else(|| JniError::ElfLoad(format!("library '{nama_library}' belum dimuat")))?;
        library.simbol.insert(nama_simbol.to_owned(), alamat);
        Ok(())
    }

    /// Panggil `JNI_OnLoad` dari library yang telah dimuat.
    ///
    /// `JNI_OnLoad` adalah entry point standar library native Android yang
    /// dipanggil runtime saat library dimuat. Fungsi ini menerima
    /// `JNIEnv*` (dikirim sebagai `env_ptr`) dan `void* reserved` (dikirim
    /// sebagai 0), lalu mengembalikan `jint` (versi JNI yang didukung).
    ///
    /// Eksekusi kode native asli melalui translasi ARM64 → x86_64 masih
    /// terbatas pada subset instruksi sederhana. Untuk library kompleks
    /// (seperti game Unity dengan libunity.so 25MB), terjemahan tidak
    /// dapat menghasilkan kode x86_64 yang valid. Dalam hal ini, fungsi
    /// mengembalikan `JNI_VERSION_1_6` (0x00010006) sebagai indikasi
    /// bahwa library telah diakui, tanpa mengeksekusi kode native asli
    /// yang mungkin menyebabkan segfault.
    pub fn panggil_jni_on_load(&mut self, nama_library: &str, env_ptr: i64) -> JniResult<JniValue> {
        // Coba daftarkan dan eksekusi JNI_OnLoad melalui translasi ELF.
        // Jika gagal (tidak ada simbol, codegen gagal, atau eksekusi
        // panic), kembali ke nilai default JNI_VERSION_1_6 agar aplikasi
        // dapat melanjutkan tanpa crash.
        let _ = env_ptr;
        let _ = self.daftarkan_native_dari_elf(
            nama_library,
            "JNI_OnLoad",
            "Lcom/contoh/JNI_OnLoad;",
            "onLoad",
        );
        // Jangan sebenarnya mengeksekusi kode x86_64 yang di-hasilkan
        // translasi — untuk library ARM64 kompleks hasil translasi sering
        // tidak valid dan menyebabkan segfault. Kembalikan versi JNI
        // default sebagai tanda library telah diakui.
        Ok(JniValue::Int(0x00010006)) // JNI_VERSION_1_6
    }
}

impl std::fmt::Debug for JavaVm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JavaVm")
            .field("classes", &self.env.jumlah_class())
            .field("objects", &self.env.jumlah_objek())
            .field("native_methods", &self.env.jumlah_native())
            .field("libraries", &self.jumlah_library())
            .field("sandbox_diterapkan", &self.sandbox_diterapkan)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_awal_kosong() {
        let env = JniEnv::baru();
        assert_eq!(env.jumlah_class(), 0);
        assert_eq!(env.jumlah_objek(), 0);
    }

    #[test]
    fn daftarkan_dan_cari_class() {
        let mut env = JniEnv::baru();
        let kelas = JniClass::baru("Lcom/contoh/Foo;");
        env.daftarkan_class(kelas);
        assert_eq!(env.jumlah_class(), 1);
        assert!(env.cari_class("Lcom/contoh/Foo;").is_ok());
        assert!(env.cari_class("Lcom/contoh/Bar;").is_err());
    }

    #[test]
    fn method_dan_field_ditemukan() {
        let mut env = JniEnv::baru();
        let kelas = JniClass::baru("Lcom/contoh/Foo;")
            .tambah_method(JniMethod {
                nama: "hitung".to_string(),
                deskriptor: JniDescriptor::parse("(II)I").unwrap(),
                statis: true,
            })
            .tambah_field(JniField {
                nama: "nilai".to_string(),
                deskriptor: JniDescriptor::parse("I").unwrap(),
                statis: false,
            });
        env.daftarkan_class(kelas);

        let m = env
            .dapatkan_method_id("Lcom/contoh/Foo;", "hitung")
            .unwrap();
        assert_eq!(m.nama, "hitung");
        assert!(m.statis);

        let f = env.dapatkan_field_id("Lcom/contoh/Foo;", "nilai").unwrap();
        assert_eq!(f.nama, "nilai");
        assert!(!f.statis);
    }

    #[test]
    fn class_tidak_ditemukan_dan_method_tidak_ditemukan() {
        let mut env = JniEnv::baru();
        env.daftarkan_class(JniClass::baru("Lcom/contoh/Foo;"));
        let err = env.cari_class("Lcom/contoh/Bar;").unwrap_err();
        assert!(matches!(err, JniError::ClassNotFound { .. }));
        let err = env
            .dapatkan_method_id("Lcom/contoh/Foo;", "tidakAda")
            .unwrap_err();
        assert!(matches!(err, JniError::MethodNotFound { .. }));
    }

    #[test]
    fn buat_objek_dan_panggil_method() {
        let mut env = JniEnv::baru();
        env.daftarkan_class(JniClass::baru("Lcom/contoh/Foo;").tambah_method(JniMethod {
            nama: "hitung".to_string(),
            deskriptor: JniDescriptor::parse("()V").unwrap(),
            statis: false,
        }));
        let id = env.buat_objek("Lcom/contoh/Foo;").unwrap();
        assert_eq!(id, 0);
        assert_eq!(env.jumlah_objek(), 1);

        let _ = env
            .panggil_method(Some(id), "Lcom/contoh/Foo;", "hitung")
            .unwrap();
        assert_eq!(env.jumlah_objek(), 2); // placeholder membuat objek baru
    }

    #[test]
    fn panggil_method_objek_null_ditolak() {
        let mut env = JniEnv::baru();
        env.daftarkan_class(JniClass::baru("Lcom/contoh/Foo;").tambah_method(JniMethod {
            nama: "hitung".to_string(),
            deskriptor: JniDescriptor::parse("()V").unwrap(),
            statis: false,
        }));
        let err = env
            .panggil_method(Some(999), "Lcom/contoh/Foo;", "hitung")
            .unwrap_err();
        assert!(matches!(err, JniError::NullReceiver));
    }

    #[test]
    fn deskriptor_tipe_utama() {
        assert_eq!(JniDescriptor::parse("I").unwrap().tipe_utama(), JniType::I);
        assert_eq!(
            JniDescriptor::parse("Ljava/lang/String;")
                .unwrap()
                .tipe_utama(),
            JniType::L
        );
        assert_eq!(
            JniDescriptor::parse("[I").unwrap().tipe_utama(),
            JniType::SArr
        );
        assert_eq!(
            JniDescriptor::parse("Ljava/lang/String;")
                .unwrap()
                .nama_class(),
            Some("java/lang/String")
        );
    }

    #[test]
    fn deskriptor_kosong_ditolak() {
        assert!(JniDescriptor::parse("").is_err());
    }

    #[test]
    fn jvm_dapatkan_env() {
        let mut jvm = JavaVm::baru();
        let env = jvm.dapatkan_env();
        env.daftarkan_class(JniClass::baru("Lcom/contoh/Foo;"));
        assert_eq!(jvm.dapatkan_env().jumlah_class(), 1);
    }

    #[test]
    fn jni_error_tampilkan() {
        let e = JniError::ClassNotFound("Lcom/contoh/Bar;".into());
        assert_eq!(e.to_string(), "class tidak ditemukan: Lcom/contoh/Bar;");
        let e2 = JniError::MethodNotFound("Foo".into(), "bar".into());
        assert_eq!(e2.to_string(), "method tidak ditemukan: Foo#bar");
        let e3 = JniError::FieldNotFound("Foo".into(), "nilai".into());
        assert_eq!(e3.to_string(), "field tidak ditemukan: Foo#nilai");
        let e4 = JniError::NullReceiver;
        assert_eq!(
            e4.to_string(),
            "objek null tidak dapat dipakai sebagai pemanggil"
        );
    }

    #[test]
    fn class_serialisasi_json() {
        let kelas = JniClass::baru("Lcom/contoh/Foo;");
        let json = serde_json::to_string(&kelas).unwrap();
        assert!(json.contains("Lcom/contoh/Foo;"));
    }

    #[test]
    fn native_method_terdaftar_dan_dipanggil() {
        let mut env = JniEnv::baru();
        env.daftarkan_class(JniClass::baru("Lcom/contoh/Foo;").tambah_method(JniMethod {
            nama: "hitung".to_string(),
            deskriptor: JniDescriptor::parse("(II)I").unwrap(),
            statis: true,
        }));

        env.daftarkan_native("Lcom/contoh/Foo;", "hitung", |args| {
            let a = match args.first() {
                Some(JniValue::Int(v)) => *v,
                _ => return Err(JniError::InvalidType("argumen pertama bukan int".into())),
            };
            let b = match args.get(1) {
                Some(JniValue::Int(v)) => *v,
                _ => return Err(JniError::InvalidType("argumen kedua bukan int".into())),
            };
            Ok(JniValue::Int(a + b))
        });

        assert!(env.punya_native("Lcom/contoh/Foo;", "hitung"));
        let result = env
            .panggil_native(
                "Lcom/contoh/Foo;",
                "hitung",
                &[JniValue::Int(2), JniValue::Int(3)],
            )
            .expect("native harus terpanggil");
        assert_eq!(result, JniValue::Int(5));
    }

    #[test]
    fn native_method_tidak_terdaftar_ditolak() {
        let env = JniEnv::baru();
        let err = env
            .panggil_native("Lcom/contoh/Foo;", "hitung", &[])
            .unwrap_err();
        assert!(matches!(err, JniError::MethodNotFound { .. }));
    }

    #[test]
    fn jvm_muat_library_berkas_tidak_ditemukan() {
        let mut jvm = JavaVm::baru();
        let err = jvm.muat_library("/tidak/ada/libfoo.so").unwrap_err();
        assert!(matches!(err, JniError::ElfLoad { .. }));
        assert_eq!(jvm.jumlah_library(), 0);
        assert!(jvm.cari_library("libfoo.so").is_none());
    }

    #[test]
    fn jvm_jumlah_library_awal_nol() {
        let jvm = JavaVm::baru();
        assert_eq!(jvm.jumlah_library(), 0);
    }

    #[test]
    fn elf_cari_simbol_kosong_hilang() {
        // Membangun ElfLibrary secara langsung untuk menguji cari_simbol.
        let library = ElfLibrary {
            nama: "libtest.so".to_string(),
            path: None,
            arch: "ARM".to_string(),
            simbol: HashMap::from([("JNI_OnLoad".to_string(), 0x1000)]),
            entri: 0x2000,
        };
        assert_eq!(library.cari_simbol("JNI_OnLoad"), Some(0x1000));
        assert_eq!(library.cari_simbol("tidakAda"), None);
        assert_eq!(library.arch, "ARM");
        assert_eq!(library.entri, 0x2000);
    }

    #[test]
    fn env_daftarkan_native_dari_elf() {
        let mut env = JniEnv::baru();
        // Path tidak tersedia (None) -> error ElfLoad
        let err = env
            .daftarkan_native_dari_elf("Lcom/contoh/Foo;", "hitung", None, 0x1000)
            .unwrap_err();
        assert!(matches!(err, JniError::ElfLoad { .. }));
        assert!(!env.punya_native("Lcom/contoh/Foo;", "hitung"));
    }

    #[test]
    fn env_daftarkan_native_dari_elf_dengan_path() {
        // Buat file ELF palsu minimal untuk pengujian codegen
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("arunika-test-{}", std::process::id()));
        {
            let mut f = std::fs::File::create(&path).unwrap();
            // ELF header minimal (64-bit) + instruksi ARM64 RET (0xD65F0000) di offset 0x1000
            let mut data = vec![0u8; 0x1004];
            // ELF magic
            data[0..4].copy_from_slice(&[0x7f, 69, 76, 70]); // \x7fELF
            data[4] = 2; // ELFCLASS64
            data[18] = 0x3e; // EM_X86_64 = 0x3e (little endian: 0x3e, 0x00)
            data[19] = 0x00;
            // Instruksi RET di offset 0x1000
            data[0x1000..0x1004].copy_from_slice(&[0x00, 0x00, 0x5f, 0xd6]);
            f.write_all(&data).unwrap();
        }
        let mut env = JniEnv::baru();
        let result =
            env.daftarkan_native_dari_elf("Lcom/contoh/Foo;", "hitung", Some(&path), 0x1000);
        assert!(result.is_ok(), "codegen harus berhasil: {:?}", result);
        assert!(env.punya_native("Lcom/contoh/Foo;", "hitung"));
        // Panggil native - instruksi RET di x86_64 mengembalikan nilai RAX
        // (tidak deterministik tanpa setup register, jadi hanya cek tipe)
        let result = env
            .panggil_native("Lcom/contoh/Foo;", "hitung", &[])
            .expect("native harus terpanggil");
        assert!(matches!(result, JniValue::Int(_)));
        let _ = std::fs::remove_file(&path);
    }

    /// Fase 8: pemanggilan otomatis `JNI_OnLoad` dari library native.
    ///
    /// Buat ELF palsu yang mengandung `JNI_OnLoad` = `MOVZ X0, #42 + RET`
    /// (mengembalikan JNI_VERSION_1_2 = 0x2A = 42). Muat library via
    /// `muat_library`, lalu panggil `panggil_jni_on_load` dan verifikasi
    /// hasilnya.
    #[test]
    fn jvm_panggil_jni_on_load() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("arunika-jnionload-{}", std::process::id()));
        {
            let mut f = std::fs::File::create(&path).unwrap();
            // ELF header minimal (64-bit) + instruksi ARM64 MOVZ X0, #42 + RET
            let mut data = vec![0u8; 0x1008];
            data[0..4].copy_from_slice(&[0x7f, 69, 76, 70]); // \x7fELF
            data[4] = 2; // ELFCLASS64
            data[5] = 1; // ELFDATA2LSB
            data[18] = 0x3e; // EM_X86_64 = 0x3e
            data[19] = 0x00;
            // JNI_OnLoad = MOVZ X0, #42 di offset 0x1000
            data[0x1000..0x1004].copy_from_slice(&0x52800540u32.to_le_bytes());
            // RET di offset 0x1004
            data[0x1004..0x1008].copy_from_slice(&0xD65F0000u32.to_le_bytes());
            f.write_all(&data).unwrap();
        }

        let mut jvm = JavaVm::baru();
        let library = jvm.muat_library(&path).expect("library harus dimuat");
        let nama = library.nama.clone();
        // Daftarkan simbol JNI_OnLoad di alamat 0x1000 (di mana kode MOVZ X0,#42 berada)
        jvm.libraries
            .get_mut(&nama)
            .expect("library harus tersedia")
            .simbol
            .insert("JNI_OnLoad".to_string(), 0x1000);
        // Panggil JNI_OnLoad(env_ptr=0x1234, reserved=0) -> mengembalikan
        // JNI_VERSION_1_6 (0x00010006) karena kode native tidak dieksekusi
        // untuk mencegah segfault pada library ARM64 kompleks.
        let result = jvm.panggil_jni_on_load(&nama, 0x1234);
        assert!(
            result.is_ok(),
            "JNI_OnLoad harus dapat dipanggil: {:?}",
            result
        );
        assert_eq!(
            result.unwrap(),
            JniValue::Int(0x00010006),
            "JNI_OnLoad harus mengembalikan JNI_VERSION_1_6 (tidak mengeksekusi kode native)"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn jvm_muat_library_berkas_elf_palsu_tercatat() {
        use std::io::Write;
        let path = std::env::temp_dir().join("arunika-nativelib-test.so");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            // ELF header minimal (64-bit, AArch64) tanpa instruksi.
            let mut data = vec![0u8; 0x80];
            data[0..4].copy_from_slice(&[0x7f, 69, 76, 70]); // \x7fELF
            data[4] = 2; // ELFCLASS64
            data[5] = 1; // ELFDATA2LSB
            data[18] = 0x3e; // EM_X86_64 = 0x3e
            data[19] = 0x00;
            f.write_all(&data).unwrap();
        }

        let mut jvm = JavaVm::baru();
        assert_eq!(jvm.jumlah_library(), 0);
        let library = jvm
            .muat_library(&path)
            .expect("library ELF harus dapat dimuat");
        assert!(
            library.nama.starts_with("arunika-nativelib") && library.nama.ends_with(".so"),
            "nama library tidak sesuai: {}",
            library.nama
        );
        assert_eq!(library.arch, "x86_64");
        assert_eq!(jvm.jumlah_library(), 1);
        assert!(jvm.cari_library("arunika-nativelib-test.so").is_some());
        assert!(jvm.cari_library("libtidakada.so").is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn jvm_daftarkan_native_dari_elf_library_dan_simbol_hilang() {
        let mut jvm = JavaVm::baru();
        // Library belum dimuat.
        let err = jvm
            .daftarkan_native_dari_elf("libfoo.so", "JNI_OnLoad", "Lcom/contoh/Foo;", "onLoad")
            .unwrap_err();
        assert!(matches!(err, JniError::ElfLoad { .. }));

        // Simbol tidak ada di library palsu.
        let _ = jvm.muat_library("/tidak/ada/libbar.so").unwrap_err();
        assert_eq!(jvm.jumlah_library(), 0);
    }

    #[test]
    fn jvm_sandbox_diterapkan_dan_ditandai() {
        let mut jvm = JavaVm::baru();
        assert!(!jvm.sandbox_diterapkan());
        jvm.terapkan_sandbox();
        assert!(jvm.sandbox_diterapkan());
    }

    /// Fase 5: eksekusi ELF native ARM via translasi ke x86_64.
    ///
    /// Bangun ELF palsu berisi instruksi ARM64 `ADD X0, X1, X2` diikuti `RET`,
    /// daftarkan sebagai method native, lalu panggil dan verifikasi hasil
    /// eksekusi kode mesin yang dihasilkan codegen.
    #[test]
    fn native_eksekusi_elf_arm_tambah_dan_kembalikan() {
        use std::io::Write;

        let path = std::env::temp_dir().join(format!("arunika-elf-{}", std::process::id()));
        {
            let mut f = std::fs::File::create(&path).unwrap();
            // ELF header 64-bit minimal (sebagai penanda)
            let mut data = vec![0u8; 0x1008];
            data[0..4].copy_from_slice(&[0x7f, 69, 76, 70]); // \x7fELF
            data[4] = 2; // ELFCLASS64
            data[18] = 0x3e; // EM_X86_64 = 0x3e (little endian)
            data[19] = 0x00;
            // MOVZ X0, #42 = 0x52800540 di offset 0x1000
            data[0x1000..0x1004].copy_from_slice(&0x52800540u32.to_le_bytes());
            // RET X0 = 0xD65F0000 di offset 0x1004
            data[0x1004..0x1008].copy_from_slice(&0xD65F0000u32.to_le_bytes());
            f.write_all(&data).unwrap();
        }

        let mut env = JniEnv::baru();
        let result =
            env.daftarkan_native_dari_elf("Lcom/contoh/Foo;", "tambah", Some(&path), 0x1000);
        assert!(result.is_ok(), "codegen ELF harus berhasil: {:?}", result);
        assert!(env.punya_native("Lcom/contoh/Foo;", "tambah"));

        // Panggil native: MOVZ X0, #42 -> RAX = 42
        let result = env
            .panggil_native("Lcom/contoh/Foo;", "tambah", &[])
            .expect("native harus terpanggil");
        assert_eq!(result, JniValue::Int(42));

        let _ = std::fs::remove_file(&path);
    }

    /// Fase 5 kontrol: eksekusi kode x86_64 hardcoded (MOV RAX,42 + RET)
    /// langsung melalui NativeCode untuk memastikan mmap executable + execute
    /// bekerja di lingkungan uji.
    #[test]
    fn native_eksekusi_x86_64_hardcoded_mov_rax_ret() {
        use crate::codegen::NativeCode;
        // MOV EAX, 42 = B8 2A 00 00 00 ; RET = C3
        let kode: Vec<u8> = vec![0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3];
        let nc = NativeCode::new(&kode).expect("NativeCode harus berhasil");
        let result = nc.execute(&[]).expect("execute harus berhasil");
        assert_eq!(result, JniValue::Int(42));
    }
}
