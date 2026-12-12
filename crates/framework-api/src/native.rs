//! Subset API framework yang disediakan runtime (bukan bytecode DEX).
//!
//! Fase 1 mencakup fungsi murni (`Math`) dan operasi `String`/`Integer` yang
//! butuh akses heap. Method yang tidak ada di sini dilaporkan sebagai tidak
//! tersedia oleh interpreter, bukan diam-diam mengembalikan nilai palsu.
//!
//! File ini hanya berisi definisi inti `AndroidNativeMethods` beserta method
//! manajemen siklus hidup. Semua method native per-domain Android dipindahkan
//! ke modul terpisah di bawahnya agar tidak menjadi monolitik.

use std::path::Path;
use std::sync::Arc;

use arunika_audio_manager::AudioManager;
use arunika_crash_reporter::{CrashReporter, CrashType};
use arunika_dex_engine::{Heap, Object, Value};
use arunika_graphics_engine::GraphicsEngine;
use arunika_native_bridge::{JavaVm, JniError, JniValue};
use arunika_resource_manager::ResourceTable;
use arunika_sandbox_manager::{AssetSource, ConfinedFileSystem, PermissionPolicy};
use arunika_service_broker::ClipboardManager;
use arunika_threading::ThreadManager;
use arunika_view_engine::ViewHierarchy;

mod animation;
mod app;
mod bundle;
mod classes;
mod collections;
mod concurrency;
mod content;
mod crypto;
mod device;
mod dialog;
pub mod egl;
mod graphics;
mod input;
mod log;
mod math;
mod media;
mod net;
mod notification;
mod pm;
mod prefs;
mod resolver;
mod resources;
mod security;
mod streams;
mod strings;
mod telephony;
mod window;

/// Ukuran layar virtual yang dilaporkan ke aplikasi.
///
/// Runtime belum membuka jendela atau permukaan gambar, jadi angka ini tetap
/// sampai fase window/render tersedia.
const VIRTUAL_WIDTH: i32 = 1920;
const VIRTUAL_HEIGHT: i32 = 1080;
const VIRTUAL_DPI: i32 = 320;

/// MAC placeholder yang juga dilaporkan Android ke aplikasi tanpa izin.
const VIRTUAL_MAC: &str = "02:00:00:00:00:00";

/// Metadata manifest yang boleh dilaporkan `PackageManager`.
///
/// Nilainya berasal dari manifest APK yang sudah diurai pemanggil. Semua field
/// opsional: runtime tidak mengarang nilai saat manifest tidak menyediakannya.
#[derive(Debug, Default, Clone)]
pub struct AppManifest {
    pub package: Option<String>,
    pub version_name: Option<String>,
    pub version_code: Option<i64>,
    pub target_sdk: Option<i32>,
    pub min_sdk: Option<i32>,
    pub label: Option<String>,
    /// Pasangan `name`/`value` dari `<meta-data>` pada manifest.
    pub meta_data: Vec<(String, String)>,
    /// Izin yang dideklarasikan manifest. Runtime menganggap izin ini diberikan
    /// saat pemasangan; izin lain dilaporkan ditolak.
    pub permissions: Vec<String>,
}

/// Keadaan jendela offscreen yang diamati oleh perintah `run`.
///
/// Runtime ini tidak menggambar ke layar nyata; operasi kanvas merekam ke
/// framebuffer di memori. Keadaan ini dibaca setelah eksekusi agar laporan
/// dapat menjelaskan apakah aplikasi benar-benar menggunakan jendela.
#[derive(Debug, Default, Clone)]
pub struct WindowState {
    /// `true` bila aplikasi memanggil `setContentView` atau menggambar kanvas.
    pub present: bool,
    /// Lebar jendela/offscreen yang dikonfigurasi, dalam piksel.
    pub width: u32,
    /// Tinggi jendela/offscreen yang dikonfigurasi, dalam piksel.
    pub height: u32,
    /// Jumlah operasi gambar yang terekam (drawColor/drawRect/drawText/...).
    pub draw_calls: u64,
    /// Jumlah view dalam hierarki setelah tata letak terakhir.
    pub view_count: usize,
}

/// Implementasi awal API android/java yang disediakan runtime.
///
/// Semua manajer domain (jendela, grafik, audio, clipboard, thread, native
/// JNI, dan pelapor crash) dibungkus `Arc<Mutex<_>>` agar state dapat dibagi
/// antara resolver (yang diklon ke mesin DEX) dan pemanggil CLI setelah
/// eksekusi selesai, tanpa melanggar aturan dependensi satu arah.
#[allow(dead_code)]
#[derive(Clone)]
pub struct AndroidNativeMethods {
    /// Direktori data aplikasi virtual untuk `getFilesDir` dan sejenisnya.
    /// Runtime belum melakukan I/O disk; path hanya dipakai sebagai nilai
    /// yang dikembalikan ke kode aplikasi.
    pub(crate) app_dir: Option<std::path::PathBuf>,
    /// Metadata manifest untuk `Context.getPackageName()` dan `PackageManager`.
    pub(crate) manifest: AppManifest,
    /// Kebijakan izin yang diturunkan dari manifest.
    pub(crate) permission_policy: PermissionPolicy,
    /// Objek `SharedPreferences` per nama agar isinya bertahan dalam proses.
    pub(crate) prefs: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Value>>>,
    /// Berkas aplikasi yang boleh diakses runtime. Tanpa ini, API berkas
    /// dilaporkan gagal alih-alih membaca disk secara diam-diam.
    pub(crate) file_system: Option<Arc<dyn ConfinedFileSystem>>,
    /// Aset read-only dari dalam APK. Tanpa ini, `AssetManager` melaporkan
    /// bahwa runtime tidak diberi akses aset alih-alih mengembalikan aliran
    /// kosong yang menyesatkan.
    pub(crate) assets: Option<Arc<dyn AssetSource>>,
    /// Resource mentah dari dalam APK (`res/`). Tanpa ini, `Resources`
    /// melaporkan bahwa tabel resource belum diurai.
    pub(crate) resources: Option<Arc<dyn AssetSource>>,
    /// Tabel resource `resources.arsc` yang sudah diurai. Jika tersedia,
    /// `getIdentifier` dan `openRawResource` menggunakannya sebagai sumber
    /// kebenaran untuk ID resource dan isi byte.
    pub(crate) resources_table: Option<Arc<std::sync::Mutex<ResourceTable>>>,
    /// Keadaan jendela offscreen yang diamati pelaporan `run`.
    pub(crate) window: std::sync::Arc<std::sync::Mutex<WindowState>>,
    /// Hierarki view aplikasi (layout yang diinflasi lewat setContentView).
    pub(crate) view_hierarchy: std::sync::Arc<std::sync::Mutex<ViewHierarchy>>,
    /// Pemetaan objek View (referensi heap) ke id node pada hierarki view.
    pub(crate) view_nodes: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<u32, u32>>>,
    /// Id Android (`View.getId`/`setId`) per objek View, bila diset aplikasi.
    pub(crate) view_android_ids:
        std::sync::Arc<std::sync::Mutex<std::collections::HashMap<u32, i32>>>,
    /// Engine grafis offscreen yang menampung Bitmap hasil operasi kanvas.
    pub(crate) graphics_engine: std::sync::Arc<std::sync::Mutex<GraphicsEngine>>,
    /// Pemetaan indeks bitmap heap DEX → ID Bitmap pada engine grafis, agar
    /// operasi kanvas (drawColor/drawRect/...) dapat disinkronkan ke bitmap
    /// yang disajikan di jendela.
    pub(crate) bitmap_graphics_ids:
        std::sync::Arc<std::sync::Mutex<std::collections::HashMap<u32, u64>>>,
    /// ID bitmap terakhir hasil render layout (untuk `graphics_bitmaps`).
    pub(crate) last_rendered_bitmap: std::sync::Arc<std::sync::Mutex<Option<u64>>>,
    /// ID bitmap yang berisi konten asli dari aplikasi (Canvas.draw*, layout,
    /// GLES, dll.) yang akan disajikan ke window host. Tidak ada placeholder
    /// buatan — bila tidak ada konten yang digambar, window akan hitam.
    pub(crate) presentable_bitmap_id: std::sync::Arc<std::sync::Mutex<Option<u64>>>,
    /// Jembatan EGL untuk rendering native (OpenGL ES / Vulkan) ke window
    /// host. Diimplementasikan di `host-linux` (melalui wgpu) dan
    /// `host-macos` (melalui Metal); `framework-api` hanya menyimpan referensi
    /// trait agar tidak bergantung langsung pada detail host platform.
    pub(crate) egl_bridge: Option<std::sync::Arc<std::sync::Mutex<dyn egl::EglBridge>>>,
    /// ID surface EGL terakhir yang dibuat via `eglCreateWindowSurface`,
    /// dipakai oleh `eglSwapBuffers()` tanpa argumen surface.
    pub(crate) egl_surface_terakhir: std::sync::Arc<std::sync::Mutex<Option<u64>>>,
    /// Keadaan jembatan EGL yang diamati oleh runtime (jumlah swap, surface,
    /// warna clear, viewport, dll).
    pub(crate) egl_state: std::sync::Arc<std::sync::Mutex<egl::EglState>>,
    /// Renderer grafis software untuk rendering native OpenGL ES ke bitmap.
    /// Digunakan ketika aplikasi memanggil fungsi OpenGL ES (seperti game Unity
    /// melalui GLES20) untuk menggambar konten asli ke jendela host.
    pub(crate) software_renderer: std::sync::Arc<std::sync::Mutex<Option<GraphicsEngine>>>,
    /// Manajer audio dalam proses (model, tanpa backend host nyata).
    pub(crate) audio_manager: std::sync::Arc<std::sync::Mutex<AudioManager>>,
    /// Backend audio host (opsional).
    pub(crate) audio_backend:
        Option<Arc<std::sync::Mutex<dyn arunika_audio_manager::AudioBackend>>>,
    /// Manajer clipboard dalam proses (model, tanpa backend host nyata).
    pub(crate) clipboard_manager: std::sync::Arc<std::sync::Mutex<ClipboardManager>>,
    /// Backend clipboard host (opsional).
    pub(crate) clipboard_backend: Option<Arc<dyn arunika_service_broker::ClipboardBackend>>,
    /// Manajer thread dalam proses (model, tanpa thread OS nyata).
    pub(crate) thread_manager: std::sync::Arc<std::sync::Mutex<ThreadManager>>,
    /// Mesin virtual Java model untuk panggilan JNI.
    pub(crate) java_vm: std::sync::Arc<std::sync::Mutex<JavaVm>>,
    /// Pelapor crash untuk menangkap eksepsi tidak tertangkap selama eksekusi.
    pub(crate) crash_reporter: std::sync::Arc<std::sync::Mutex<CrashReporter>>,
    /// Sink crash report host (opsional) untuk menyimpan laporan ke backend
    /// host (berkas, journald, syslog).
    pub(crate) crash_sink: Option<Arc<dyn arunika_crash_reporter::CrashSink>>,
    /// Pemetaan heap-ref DEX <-> JNI object id untuk marshalling objek antar
    /// DEX dan native. Id 0 dipersenjatai sebagai null.
    pub(crate) jni_next_object_id: std::sync::Arc<std::sync::Mutex<u64>>,
    pub(crate) heap_to_jni: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<u32, u64>>>,
    pub(crate) jni_to_heap: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<u64, u32>>>,
}

impl std::fmt::Debug for AndroidNativeMethods {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AndroidNativeMethods").finish()
    }
}

impl Default for AndroidNativeMethods {
    fn default() -> Self {
        Self {
            app_dir: None,
            manifest: AppManifest::default(),
            permission_policy: PermissionPolicy::default(),
            prefs: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            file_system: None,
            assets: None,
            resources: None,
            resources_table: None,
            window: std::sync::Arc::new(std::sync::Mutex::new(WindowState::default())),
            view_hierarchy: std::sync::Arc::new(std::sync::Mutex::new(ViewHierarchy::new())),
            view_nodes: std::sync::Arc::new(
                std::sync::Mutex::new(std::collections::HashMap::new()),
            ),
            view_android_ids: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            graphics_engine: std::sync::Arc::new(std::sync::Mutex::new(GraphicsEngine::baru())),
            bitmap_graphics_ids: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            last_rendered_bitmap: std::sync::Arc::new(std::sync::Mutex::new(None)),
            presentable_bitmap_id: std::sync::Arc::new(std::sync::Mutex::new(None)),
            egl_bridge: None,
            egl_surface_terakhir: std::sync::Arc::new(std::sync::Mutex::new(None)),
            egl_state: std::sync::Arc::new(std::sync::Mutex::new(egl::EglState::default())),
            software_renderer: std::sync::Arc::new(std::sync::Mutex::new(None)),
            audio_manager: std::sync::Arc::new(std::sync::Mutex::new(AudioManager::new())),
            audio_backend: None,
            clipboard_manager: std::sync::Arc::new(std::sync::Mutex::new(ClipboardManager::new())),
            clipboard_backend: None,
            thread_manager: std::sync::Arc::new(std::sync::Mutex::new(ThreadManager::baru())),
            java_vm: std::sync::Arc::new(std::sync::Mutex::new(JavaVm::baru())),
            crash_reporter: std::sync::Arc::new(std::sync::Mutex::new(CrashReporter::new())),
            crash_sink: None,
            jni_next_object_id: std::sync::Arc::new(std::sync::Mutex::new(1)),
            heap_to_jni: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            jni_to_heap: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
        }
    }
}

impl AndroidNativeMethods {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_app_dir(dir: std::path::PathBuf) -> Self {
        Self {
            app_dir: Some(dir),
            ..Self::default()
        }
    }

    pub fn with_package(mut self, package: impl Into<String>) -> Self {
        self.manifest.package = Some(package.into());
        self
    }

    /// Mengganti seluruh metadata manifest sekaligus.
    pub fn with_manifest(mut self, manifest: AppManifest) -> Self {
        self.permission_policy = PermissionPolicy::from_permissions(&manifest.permissions);
        self.manifest = manifest;
        self
    }

    pub fn with_permissions(mut self, permissions: Vec<String>) -> Self {
        self.manifest.permissions = permissions.clone();
        self.permission_policy = PermissionPolicy::from_permissions(&permissions);
        self
    }

    /// Izin yang dideklarasikan manifest dianggap diberikan saat pemasangan.
    pub(crate) fn permission_granted(&self, name: &str) -> bool {
        self.permission_policy.is_granted(name)
    }

    /// Memberi runtime akses ke direktori data aplikasi yang sudah dikonfinemen.
    pub fn with_file_system(mut self, file_system: Arc<dyn ConfinedFileSystem>) -> Self {
        self.file_system = Some(file_system);
        self
    }

    pub fn with_crash_sink(mut self, sink: Arc<dyn arunika_crash_reporter::CrashSink>) -> Self {
        self.crash_sink = Some(sink);
        self
    }

    pub fn with_audio_backend(
        mut self,
        backend: Arc<std::sync::Mutex<dyn arunika_audio_manager::AudioBackend>>,
    ) -> Self {
        self.audio_backend = Some(backend);
        self
    }

    pub fn with_clipboard_backend(
        mut self,
        backend: Arc<dyn arunika_service_broker::ClipboardBackend>,
    ) -> Self {
        self.clipboard_backend = Some(backend);
        self
    }

    /// Apakah sink crash host tersedia.
    pub fn has_crash_sink(&self) -> bool {
        self.crash_sink.is_some()
    }

    /// Apakah backend audio host tersedia.
    pub fn has_audio_backend(&self) -> bool {
        self.audio_backend.is_some()
    }

    /// Apakah backend clipboard host tersedia.
    pub fn has_clipboard_backend(&self) -> bool {
        self.clipboard_backend.is_some()
    }

    /// Memberi runtime akses baca ke aset di dalam APK.
    pub fn with_assets(mut self, assets: Arc<dyn AssetSource>) -> Self {
        self.assets = Some(assets);
        self
    }

    /// Akses ke keadaan jendela offscreen untuk pelaporan setelah eksekusi.
    pub fn window_state(&self) -> WindowState {
        self.window.lock().expect("kunci jendela").clone()
    }

    /// ID bitmap yang berisi konten asli dari aplikasi untuk presentasi window.
    pub fn presentable_bitmap_id(&self) -> Option<u64> {
        *self
            .presentable_bitmap_id
            .lock()
            .expect("kunci bitmap presentable")
    }

    /// Tetapkan bitmap yang akan disajikan ke window host sebagai konten asli
    /// dari aplikasi. Digunakan oleh CLI untuk menandai bitmap komposit aset
    /// PNG APK sebagai presentable setelah semua aset dimuat.
    pub fn set_presentable_bitmap_id(&self, id: Option<u64>) {
        *self
            .presentable_bitmap_id
            .lock()
            .expect("kunci bitmap presentable") = id;
    }

    /// Hierarki view aplikasi setelah eksekusi (untuk pelaporan `run`).
    pub fn view_hierarchy(&self) -> ViewHierarchy {
        self.view_hierarchy
            .lock()
            .expect("kunci hierarki view")
            .clone()
    }

    /// Hasil render grafis offscreen setelah eksekusi (untuk pelaporan `run`).
    pub fn graphics_bitmaps(&self) -> Vec<arunika_graphics_engine::Bitmap> {
        self.graphics_engine
            .lock()
            .expect("kunci engine grafis")
            .bitmaps()
    }

    /// Mengembalikan handle `GraphicsEngine` yang dibagikan, untuk memasang
    /// jembatan EGL dari platform (host-linux/host-macos) ke model JNI.
    pub fn graphics_engine_handle(&self) -> std::sync::Arc<std::sync::Mutex<GraphicsEngine>> {
        self.graphics_engine.clone()
    }

    /// Buat bitmap default dengan pola uji (gradient) untuk ditampilkan di
    /// window host saat aplikasi tidak memanggil `createBitmap` atau
    /// `setContentView`. Ini mencegah window menampilkan placeholder hitam
    /// saat tidak ada konten render dari aplikasi.
    pub fn create_default_window_bitmap(&self, lebar: u32, tinggi: u32) -> Result<u64, String> {
        let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
        let bitmap_id = g.buat_bitmap(lebar, tinggi).map_err(|e| format!("{e}"))?;

        // Isi bitmap dengan pola gradient (hitam di kiri-atas, hijau di kanan-bawah)
        if let Some(bitmap) = g.bitmap_mut(bitmap_id) {
            for y in 0..tinggi {
                for x in 0..lebar {
                    let i = ((y as usize) * lebar as usize + x as usize) * 4;
                    if i + 3 < bitmap.piksel.len() {
                        let r = (x as f32 / lebar as f32 * 255.0) as u8;
                        let g = (y as f32 / tinggi as f32 * 255.0) as u8;
                        bitmap.piksel[i] = r;
                        bitmap.piksel[i + 1] = g;
                        bitmap.piksel[i + 2] = 128;
                        bitmap.piksel[i + 3] = 0xFF;
                    }
                }
            }
        }

        Ok(bitmap_id)
    }

    /// Muat gambar PNG dari data byte mentah dan daftarkan sebagai Bitmap
    /// di GraphicsEngine.
    ///
    /// `nama` digunakan hanya untuk pesan error. Data harus berupa PNG yang
    /// valid. Mengembalikan ID Bitmap yang telah didaftarkan.
    pub fn muat_gambar_dari_data(&self, nama: &str, data: &[u8]) -> Result<u64, String> {
        let bitmap = arunika_graphics_engine::Bitmap::from_png_bytes(data)
            .ok_or_else(|| format!("gagal dekode PNG: {nama}"))?;
        let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
        let id = g
            .buat_bitmap(bitmap.lebar, bitmap.tinggi)
            .map_err(|e| format!("{e}"))?;
        if let Some(b) = g.bitmap_mut(id) {
            b.piksel = bitmap.piksel;
        }
        Ok(id)
    }

    /// Kegadaan jembatan EGL yang diamati runtime (swap count, surface terakhir, dll).
    pub fn egl_state(&self) -> egl::EglState {
        self.egl_state.lock().expect("kunci state EGL").clone()
    }

    /// Manajer audio dalam proses (untuk pelaporan `run`).
    pub fn audio_manager(&self) -> AudioManager {
        self.audio_manager.lock().expect("kunci audio").clone()
    }

    /// Manajer clipboard dalam proses (untuk pelaporan `run`).
    pub fn clipboard_manager(&self) -> ClipboardManager {
        self.clipboard_manager
            .lock()
            .expect("kunci clipboard")
            .clone()
    }

    /// Manajer thread dalam proses (untuk pelaporan `run`).
    pub fn thread_manager(&self) -> ThreadManager {
        self.thread_manager.lock().expect("kunci thread").clone()
    }

    /// Mesin virtual Java model (untuk pelaporan `run`).
    pub fn java_vm(&self) -> JavaVm {
        self.java_vm.lock().expect("kunci JVM").clone()
    }

    /// Tandai bahwa sandbox proses (seccomp) telah diterapkan oleh platform.
    ///
    /// Dipanggil oleh `host-linux` (melalui CLI) setelah `SeccompSandbox::terapkan()`
    /// berhasil. Setelah ditandai, kode native tidak boleh dieksekusi tanpa
    /// sandbox aktif.
    pub fn terapkan_sandbox(&self) {
        self.java_vm.lock().expect("kunci JVM").terapkan_sandbox();
    }

    /// Muat library native ELF (`.so`) ke model JNI.
    ///
    /// Pemuatan hanya uraikan header dan tabel simbol library (lewat
    /// `JavaVm::muat_library`); eksekusi kode asli ARM/aarch64 dari library
    /// belum diimplementasikan dan akan menjadi fase lanjut. Library
    /// disimpan dalam model JNI agar simbolnya dapat didaftarkan sebagai
    /// method native nanti.
    pub fn muat_library_native<P: AsRef<Path>>(&self, path: P) -> Result<(), String> {
        let tampilan = path.as_ref().display().to_string();
        self.java_vm
            .lock()
            .expect("kunci JVM")
            .muat_library(path)
            .map_err(|e| format!("gagal memuat library native '{tampilan}': {e}"))?;
        Ok(())
    }

    /// Daftarkan alamat simbol untuk library native yang telah dimuat.
    ///
    /// Berguna bila simbol tidak ada dalam tabel simbol ELF atau bila pemanggil
    /// ingin memetakan nama simbol ke alamat secara eksplisit sebelum
    /// `daftarkan_native_dari_elf` dipanggil (dalam `panggil_jni_on_load`).
    pub fn daftarkan_simbol(
        &self,
        nama_library: &str,
        nama_simbol: &str,
        alamat: u64,
    ) -> Result<(), String> {
        self.java_vm
            .lock()
            .expect("kunci JVM")
            .daftarkan_simbol(nama_library, nama_simbol, alamat)
            .map_err(|e| e.to_string())
    }

    /// Pasang jembatan EGL yang diimplementasikan platform ke model JNI.
    ///
    /// Dipanggil oleh `host-linux` (atau `host-macos`) setelah renderer dan
    /// window host siap. Setelah dipasang, `egl_swap_buffers` dapat memicu
    /// presentasi konten native ke window host.
    pub fn set_egl_bridge(&mut self, bridge: std::sync::Arc<std::sync::Mutex<dyn egl::EglBridge>>) {
        self.egl_bridge = Some(bridge);
    }

    /// Tukarkan buffer EGL pada `surface`: presentasikan konten native
    /// terbaru ke window host melalui jembatan EGL yang dipasang.
    ///
    /// Digunakan oleh aplikasi native (mis. Unity melalui GLSurfaceView) saat
    /// memanggil `eglSwapBuffers`. Jika bridge belum dipasang, mengembalikan
    /// error agar pemanggil tahu bahwa rendering native belum tersedia.
    ///
    /// `presentable_bitmap_id` hanya diperbarui bila surface bitmap EGL
    /// mengandung piksel non-hitam (konten GLES asli). Jika surface hitam
    /// (karena kode native ARM belum dieksekusi), `presentable_bitmap_id`
    /// tidak diubah sehingga komposit grid aset PNG APK tetap ditampilkan.
    pub fn egl_swap_buffers(&self, surface: u64) -> Result<(), String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        bridge
            .lock()
            .expect("kunci jembatan EGL")
            .swap_buffers(surface)?;
        // Perbarui presentable_bitmap_id hanya bila surface bitmap EGL
        // mengandung konten GLES asli (piksel non-hitam).
        if let Some(bitmap_id) = bridge
            .lock()
            .expect("kunci jembatan EGL")
            .surface_bitmap_id(surface)
            && let Ok(g) = self.graphics_engine_handle().lock()
            && let Some(bmp) = g.bitmap(bitmap_id)
        {
            let non_black = bmp
                .piksel
                .chunks(4)
                .any(|c| c[0] != 0 || c[1] != 0 || c[2] != 0);
            if non_black {
                *self
                    .presentable_bitmap_id
                    .lock()
                    .expect("kunci bitmap presentable") = Some(bitmap_id);
            }
        }
        // Perbarui keadaan EGL yang diamati runtime setelah swap berhasil.
        let mut state = self.egl_state.lock().expect("kunci state EGL");
        state.swap_count += 1;
        state.surface_terbind = Some(surface);
        Ok(())
    }

    /// Buat surface EGL window dengan ukuran tertentu dan simpan sebagai
    /// surface terakhir (dipakai oleh `eglSwapBuffers` tanpa argumen).
    pub fn egl_create_window_surface(&self, lebar: u32, tinggi: u32) -> Result<u64, String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        let id = bridge
            .lock()
            .expect("kunci jembatan EGL")
            .create_window_surface(lebar, tinggi)?;
        *self
            .egl_surface_terakhir
            .lock()
            .expect("kunci surface EGL terakhir") = Some(id);
        // Tandai bitmap surface EGL sebagai konten presentable hanya bila
        // surface bitmap mengandung piksel non-hitam (konten GLES asli).
        // Jika surface hitam (kode native ARM belum dieksekusi),
        // presentable_bitmap_id tidak diubah sehingga komposit grid aset PNG
        // APK tetap ditampilkan sebagai konten asli window.
        if let Some(bitmap_id) = bridge
            .lock()
            .expect("kunci jembatan EGL")
            .surface_bitmap_id(id)
            && let Ok(g) = self.graphics_engine_handle().lock()
            && let Some(bmp) = g.bitmap(bitmap_id)
        {
            let non_black = bmp
                .piksel
                .chunks(4)
                .any(|c| c[0] != 0 || c[1] != 0 || c[2] != 0);
            if non_black {
                *self
                    .presentable_bitmap_id
                    .lock()
                    .expect("kunci bitmap presentable") = Some(bitmap_id);
            }
        }
        Ok(id)
    }

    /// Tukarkan buffer pada surface EGL terakhir yang dibuat.
    ///
    /// Digunakan oleh `GLSurfaceView.eglSwapBuffers()` yang tidak membawa
    /// argumen surface.
    pub fn egl_swap_buffers_default(&self) -> Result<(), String> {
        let surface = self
            .egl_surface_terakhir
            .lock()
            .expect("kunci surface EGL terakhir")
            .ok_or_else(|| "surface EGL belum dibuat".to_string())?;
        self.egl_swap_buffers(surface)
    }

    /// Bind context EGL ke surface untuk rendering native.
    pub fn egl_make_current(&self, surface: u64) -> Result<(), String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        bridge
            .lock()
            .expect("kunci jembatan EGL")
            .egl_make_current(surface)
    }

    /// Set warna clear untuk `glClear` (RGBA, masing-masing 0.0..=1.0).
    pub fn gl_clear_color(&self, r: f32, g: f32, b: f32, a: f32) -> Result<(), String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        bridge
            .lock()
            .expect("kunci jembatan EGL")
            .gl_clear_color(r, g, b, a)
    }

    /// Bersihkan buffer target rendering dengan warna clear saat ini.
    pub fn gl_clear(&self) -> Result<(), String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        bridge.lock().expect("kunci jembatan EGL").gl_clear()
    }

    /// Set viewport rendering (x, y, lebar, tinggi).
    pub fn gl_viewport(&self, x: i32, y: i32, lebar: i32, tinggi: i32) -> Result<(), String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        bridge
            .lock()
            .expect("kunci jembatan EGL")
            .gl_viewport(x, y, lebar, tinggi)
    }

    /// Gambar array vertex (glDrawArrays) ke bitmap surface saat ini.
    ///
    /// Digunakan oleh aplikasi native (mis. Unity melalui GLSurfaceView)
    /// saat memanggil `glDrawArrays`. Konten yang dihasilkan ditulis ke
    /// bitmap GraphicsEngine dan disajikan ke window host via `swap_buffers`.
    pub fn gl_draw_arrays(&self, mode: i32, first: i32, count: i32) -> Result<(), String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        bridge
            .lock()
            .expect("kunci jembatan EGL")
            .gl_draw_arrays(mode, first, count)
    }

    /// Gambar elemen berindeks (glDrawElements) ke bitmap surface saat ini.
    ///
    /// Digunakan oleh aplikasi native saat memanggil `glDrawElements`.
    /// Konten yang dihasilkan ditulis ke bitmap GraphicsEngine dan
    /// disajikan ke window host via `swap_buffers`.
    pub fn gl_draw_elements(
        &self,
        mode: i32,
        count: i32,
        indices_type: i32,
        offset: i32,
    ) -> Result<(), String> {
        let bridge = self
            .egl_bridge
            .as_ref()
            .ok_or_else(|| "jembatan EGL belum dipasang".to_string())?;
        bridge.lock().expect("kunci jembatan EGL").gl_draw_elements(
            mode,
            count,
            indices_type,
            offset,
        )
    }

    /// Daftarkan implementasi method native pada JVM model.
    pub fn register_native_method<F>(
        &self,
        class_name: impl Into<String>,
        method_name: impl Into<String>,
        f: F,
    ) where
        F: Fn(&[JniValue]) -> Result<JniValue, JniError> + Send + Sync + 'static,
    {
        self.java_vm
            .lock()
            .expect("kunci JVM")
            .dapatkan_env()
            .daftarkan_native(class_name, method_name, f);
    }

    /// Panggil method native yang terdaftar pada JVM model.
    pub fn call_native_method(
        &self,
        class_name: &str,
        method_name: &str,
        args: &[JniValue],
    ) -> Result<JniValue, String> {
        self.java_vm
            .lock()
            .expect("kunci JVM")
            .dapatkan_env()
            .panggil_native(class_name, method_name, args)
            .map_err(|error| error.to_string())
    }

    /// Panggil `JNI_OnLoad` dari library native yang telah dimuat.
    ///
    /// Ini adalah inisialisasi standar library native Android (mis. Unity
    /// memakainya untuk mendaftarkan method native-nya). Setelah dipanggil,
    /// simbol `JNI_OnLoad` terdaftar dalam `native_code` agar pemanggilan
    /// native berikutnya dari DEX dapat dieksekusi melalui translasi ELF.
    pub fn panggil_jni_on_load(
        &self,
        nama_library: &str,
        env_ptr: i64,
    ) -> Result<JniValue, String> {
        self.java_vm
            .lock()
            .expect("kunci JVM")
            .panggil_jni_on_load(nama_library, env_ptr)
            .map_err(|error| error.to_string())
    }

    /// Panggil method native terdaftar dengan marshalling DEX `Value` <-> JNI `JniValue`.
    ///
    /// Digunakan oleh resolver untuk menjalankan method native yang terdaftar
    /// melalui JNI (termasuk hasil translasi ELF) dari bytecode DEX.
    pub fn call_jni_method(
        &self,
        heap: &mut Heap,
        class_name: &str,
        method_name: &str,
        _signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        let jni_args: Vec<JniValue> = args
            .iter()
            .filter_map(|v| self.to_jni_value(heap, v))
            .collect();
        if jni_args.len() != args.len() {
            return Some(Err("tidak dapat marshal seluruh argumen ke JNI".to_string()));
        }
        match self.call_native_method(class_name, method_name, &jni_args) {
            Ok(jni) => self.from_jni_value(heap, &jni).map(Ok),
            Err(e) => Some(Err(e)),
        }
    }

    /// Konversi `Value` DEX ke `JniValue` JNI.
    ///
    /// Hanya primitif dan referensi objek yang didukung; `Wide` dipakai untuk
    /// long/double. Referensi heap dipetakan ke `JniValue::Object`.
    pub fn to_jni_value(&self, _heap: &mut Heap, value: &Value) -> Option<JniValue> {
        match value {
            Value::Int(v) => Some(JniValue::Int(*v)),
            Value::Wide(w) => Some(JniValue::Long(*w as i64)),
            Value::Ref(idx) => {
                // Cari id JNI yang sudah terdaftar; kalau belum ada, buat baru.
                let id = {
                    let map = self.heap_to_jni.lock().expect("kunci heap_to_jni");
                    map.get(idx).copied()
                };
                if let Some(id) = id {
                    Some(JniValue::Object(id))
                } else {
                    let mut next = self
                        .jni_next_object_id
                        .lock()
                        .expect("kunci jni_next_object_id");
                    let id = *next;
                    *next += 1;
                    self.heap_to_jni
                        .lock()
                        .expect("kunci heap_to_jni")
                        .insert(*idx, id);
                    self.jni_to_heap
                        .lock()
                        .expect("kunci jni_to_heap")
                        .insert(id, *idx);
                    Some(JniValue::Object(id))
                }
            }
        }
    }

    /// Konversi `JniValue` JNI ke `Value` DEX.
    ///
    /// Objek dialokasikan sebagai `Object::Instance` pada heap DEX dan
    /// dipetakan kembali ke id JNI agar pemanggilan berikutnya konsisten.
    pub fn from_jni_value(&self, heap: &mut Heap, value: &JniValue) -> Option<Value> {
        match value {
            JniValue::Void => Some(Value::Int(0)),
            JniValue::Bool(b) => Some(Value::Int(if *b { 1 } else { 0 })),
            JniValue::Byte(b) => Some(Value::Int(*b as i32)),
            JniValue::Char(c) => Some(Value::Int(*c as i32)),
            JniValue::Short(s) => Some(Value::Int(*s as i32)),
            JniValue::Int(v) => Some(Value::Int(*v)),
            JniValue::Long(l) => Some(Value::Wide(*l as u64)),
            JniValue::Float(f) => Some(Value::Int(*f as i32)),
            JniValue::Double(d) => Some(Value::Wide(*d as u64)),
            JniValue::Object(id) => {
                // Kembalikan heap ref yang sama bila id sudah terdaftar.
                if let Some(heap_idx) = self
                    .jni_to_heap
                    .lock()
                    .expect("kunci jni_to_heap")
                    .get(id)
                    .copied()
                {
                    return Some(Value::Ref(heap_idx));
                }
                // Alokasikan objek instance baru pada heap.
                let heap_val = heap.alloc(Object::Instance {
                    type_name: "Ljava/lang/Object;".to_string(),
                    fields: std::collections::HashMap::new(),
                });
                let heap_idx = match heap_val {
                    Value::Ref(idx) => idx,
                    _ => return None,
                };
                self.jni_to_heap
                    .lock()
                    .expect("kunci jni_to_heap")
                    .insert(*id, heap_idx);
                self.heap_to_jni
                    .lock()
                    .expect("kunci heap_to_jni")
                    .insert(heap_idx, *id);
                Some(Value::Ref(heap_idx))
            }
        }
    }

    /// Laporan crash yang tertangkap selama eksekusi (untuk pelaporan `run`).
    pub fn crash_reports(&self) -> Vec<arunika_crash_reporter::CrashReport> {
        self.crash_reporter
            .lock()
            .expect("kunci pelapor crash")
            .reports()
            .to_vec()
    }

    /// Jumlah laporan crash yang tersimpan.
    pub fn crash_report_count(&self) -> usize {
        self.crash_reporter
            .lock()
            .expect("kunci pelapor crash")
            .len()
    }

    /// Hapus semua laporan crash yang tersimpan.
    pub fn clear_crash_reports(&mut self) {
        self.crash_reporter
            .lock()
            .expect("kunci pelapor crash")
            .clear();
    }

    /// Catat satu crash yang terjadi selama eksekusi aplikasi.
    pub fn record_crash(&self, crash_type: CrashType, message: String) {
        let mut reporter = self.crash_reporter.lock().expect("kunci pelapor crash");
        if let Ok(id) = reporter.report(crash_type, message.clone())
            && let Some(report) = reporter.get(id).cloned()
            && let Some(sink) = &self.crash_sink
        {
            let _ = sink.record(&report);
        }
    }

    /// Memutar sumber audio melalui backend host, bila tersedia.
    pub fn play_host_audio(&self, source: &str) -> Result<(), String> {
        if let Some(backend) = &self.audio_backend {
            backend
                .lock()
                .map_err(|_| "kunci audio gagal".to_string())?
                .play(source)
        } else {
            Err("backend audio host tidak tersedia".to_string())
        }
    }

    /// Menghentikan pemutaran audio host, bila backend tersedia.
    pub fn stop_host_audio(&self) -> Result<(), String> {
        if let Some(backend) = &self.audio_backend {
            backend
                .lock()
                .map_err(|_| "kunci audio gagal".to_string())?
                .stop()
        } else {
            Err("backend audio host tidak tersedia".to_string())
        }
    }

    /// Memberi runtime akses baca ke resource mentah (`res/`) di dalam APK.
    pub fn with_resources(mut self, resources: Arc<dyn AssetSource>) -> Self {
        self.resources = Some(resources);
        self
    }

    /// Memberi runtime tabel resource `resources.arsc` yang sudah diurai.
    /// Jika tersedia, `getIdentifier` dan `openRawResource` menggunakannya
    /// sebagai sumber kebenaran untuk ID resource dan isi byte.
    pub fn with_resources_table(mut self, table: Arc<std::sync::Mutex<ResourceTable>>) -> Self {
        self.resources_table = Some(table);
        self
    }

    /// Buat instance objek class pada heap dengan deskriptor yang diberikan,
    /// digunakan oleh method framework untuk mengembalikan objek Android
    /// (mis. `Display`, `PackageManager`, `View`).
    pub(crate) fn framework_instance(heap: &mut Heap, descriptor: &str) -> Value {
        heap.alloc(Object::Instance {
            type_name: descriptor.to_owned(),
            fields: std::collections::HashMap::new(),
        })
    }

    /// Ekstrak argumen string dari register pada indeks `index`.
    pub(crate) fn string_arg(
        heap: &mut Heap,
        args: &[Value],
        index: usize,
    ) -> Result<String, String> {
        let value = args
            .get(index)
            .ok_or_else(|| format!("argumen ke-{index} tidak tersedia"))?;
        let ref_index = value.as_ref().ok_or_else(|| {
            format!("argumen ke-{index} bukan referensi objek (diharapkan String)")
        })?;
        heap.string(ref_index)
            .ok_or_else(|| format!("objek pada argumen ke-{index} bukan String"))
            .map(|s| s.to_owned())
    }

    /// Ekstrak argumen int dari register pada indeks `index`.
    pub(crate) fn int_arg(args: &[Value], index: usize) -> Result<i32, String> {
        args.get(index)
            .and_then(|v| v.as_int())
            .ok_or_else(|| format!("argumen ke-{index} bukan int atau tidak tersedia"))
    }

    /// Ambil argumen float dari daftar argumen DEX.
    pub(crate) fn float_arg(args: &[Value], index: usize) -> Result<f32, String> {
        args.get(index)
            .and_then(|v| v.as_float())
            .ok_or_else(|| format!("argumen ke-{index} bukan float atau tidak tersedia"))
    }

    /// Stub `Integer.boxed_value` untuk fase 1: kembalikan nilai int dari argumen.
    pub(crate) fn boxed_value(heap: &mut Heap, args: &[Value]) -> Result<Value, String> {
        let value = args
            .first()
            .copied()
            .ok_or_else(|| "boxed_value butuh setidaknya 1 argumen".to_string())?;
        match value {
            Value::Ref(index) => match heap.get(index) {
                Some(Object::Boxed { value, .. }) => Ok(*value),
                _ => Err("nilai boxed bukan int".to_string()),
            },
            v => Ok(v),
        }
    }

    /// Stub `Looper` baru untuk fase 1: kembalikan objek Looper pada heap.
    pub(crate) fn new_looper(heap: &mut Heap) -> Value {
        heap.alloc(Object::Instance {
            type_name: "Landroid/os/Looper;".to_owned(),
            fields: std::collections::HashMap::new(),
        })
    }
}

/// Implementasi `NativeResolver` untuk `AndroidNativeMethods` agar mesin DEX
/// dapat memanggil method framework melalui resolver.
impl arunika_dex_engine::NativeResolver for AndroidNativeMethods {
    fn invoke_static(
        &self,
        class_descriptor: &str,
        method_name: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        self.invoke_static(class_descriptor, method_name, args)
    }

    fn invoke_described(
        &self,
        heap: &mut Heap,
        class_descriptor: &str,
        method_name: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        self.invoke_described(heap, class_descriptor, method_name, signature, args)
    }

    fn field_default(
        &self,
        heap: &mut Heap,
        class_descriptor: &str,
        field_name: &str,
    ) -> Option<Value> {
        self.field_default(heap, class_descriptor, field_name)
    }
}
