//! Pemuatan dan parsing library ELF native.
//!
//! Modul ini menyediakan `ElfLibrary` yang uraikan header ELF dan tabel simbol
//! dari berkas `.so`. Tidak ada translasi instruksi ARM/aarch64 — eksekusi
//! kode native asli masih dilakukan fase lanjut.

use crate::JniError;
use crate::JniResult;
use std::collections::HashMap;
use std::path::Path;

/// Library ELF native yang telah dimuat (hanya parsing header dan simbol).
#[derive(Debug, Clone)]
pub struct ElfLibrary {
    /// Nama berkas library (tanpa path).
    pub nama: String,
    /// Path berkas library (untuk membaca instruksi saat codegen).
    pub path: Option<std::path::PathBuf>,
    /// Arch ELF (mis. "ARM", "AArch64", "x86_64").
    pub arch: String,
    /// Simbol yang diekspor (nama -> alamat virtual).
    pub simbol: HashMap<String, u64>,
    /// Entri poin library.
    pub entri: u64,
}

impl ElfLibrary {
    /// Muat berkas ELF dari `path` dan uraikan header serta tabel simbol.
    ///
    /// Hanya mendukung ELF klasik (32-bit dan 64-bit) tanpa relokasi kompleks.
    /// Alamat simbol adalah alamat virtual dalam ruang alamat library, belum
    /// disejajarkan ke memori host (perluasi load segment belum diimplementasi).
    pub fn muat<P: AsRef<Path>>(path: P) -> JniResult<Self> {
        let berkas = std::fs::read(path.as_ref())
            .map_err(|e| JniError::ElfLoad(format!("tidak dapat membaca berkas: {e}")))?;
        let elf = goblin::elf::Elf::parse(&berkas)
            .map_err(|e| JniError::ElfLoad(format!("gagal uraikan ELF: {e}")))?;

        let arch = match elf.header.e_machine {
            goblin::elf::header::EM_ARM => "ARM".to_string(),
            goblin::elf::header::EM_AARCH64 => "AArch64".to_string(),
            goblin::elf::header::EM_X86_64 => "x86_64".to_string(),
            _ => "tidak diketahui".to_string(),
        };

        let mut simbol = HashMap::new();
        for sym in &elf.dynsyms {
            let nama = elf.dynstrtab.get_at(sym.st_name).unwrap_or("");
            if nama.is_empty() {
                continue;
            }
            simbol.insert(nama.to_string(), sym.st_value);
        }
        for sym in &elf.syms {
            let nama = elf.strtab.get_at(sym.st_name).unwrap_or("");
            if nama.is_empty() {
                continue;
            }
            simbol.insert(nama.to_string(), sym.st_value);
        }

        let nama = path
            .as_ref()
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("tidak diketahui")
            .to_string();

        Ok(Self {
            nama,
            path: Some(path.as_ref().to_path_buf()),
            arch,
            simbol,
            entri: elf.header.e_entry,
        })
    }

    /// Cari alamat virtual simbol berdasarkan nama.
    pub fn cari_simbol(&self, nama: &str) -> Option<u64> {
        self.simbol.get(nama).copied()
    }
}
