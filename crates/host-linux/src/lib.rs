#![recursion_limit = "256"]

use arunika_graphics_engine::Bitmap;
use arunika_sandbox_manager::{
    AssetSource, AuditOutcome, ConfinedFileSystem, ConfinedRoot, MAX_APP_FILE_BYTES,
    MAX_ASSET_BYTES, SandboxAudit, SandboxError, asset_children, validate_asset_name,
};
use serde::Serialize;
use std::sync::Arc;
use thiserror::Error;

mod renderer;
pub use renderer::{CudaRenderer, RendererBackend, WgpuRenderer, pilih_backend};

mod egl_bridge;
pub use egl_bridge::LinuxGlesBridge;

mod seccomp_sandbox;
pub use seccomp_sandbox::{SeccompMode, SeccompSandbox};

mod window_backend;
pub use window_backend::{
    WindowBackend, WindowBackendError, pilih_backend as pilih_window_backend,
};

mod input;
pub use input::{InputDispatcher, InputEvent};

#[derive(Debug, Error)]
pub enum HostLinuxError {
    #[error("backend jendela belum tersedia: {0}")]
    WindowNotReady(String),
    #[error("integrasi input gagal: {0}")]
    InputNotReady(String),
    #[error("integrasi audio gagal: {0}")]
    AudioNotReady(String),
    #[error("backend grafis belum siap: {0}")]
    GraphicsNotReady(String),
    #[error("direktori data aplikasi tidak dapat disiapkan: {0}")]
    StorageNotReady(String),
}

/// Kontrak host yang diimplementasikan di host-linux.
///
/// Kontrak ini harus tetap netral terhadap backend grafis dan input
/// di level yang lebih tinggi, jadi framework-api dan activity-runtime
/// tidak bergantung langsung pada detail platform.
#[derive(Debug, Clone, Serialize)]
pub struct LinuxPlatformCapabilities {
    pub window_backend: String,
    pub input_backend: String,
    pub audio_backend: String,
    pub graphics_backend: String,
}

impl LinuxPlatformCapabilities {
    /// Kapabilitas platform Linux saat ini berdasarkan backend yang
    /// benar-benar terkompilasi dan tersedia di runtime. Coba inisialisasi
    /// wgpu untuk mendeteksi GPU; bila gagal, laporkan "cpu" sebagai fallback.
    pub fn current() -> Self {
        let graphics_backend = match crate::renderer::WgpuRenderer::baru() {
            Ok(_) => "wgpu".into(),
            Err(_) => "cpu".into(),
        };
        Self {
            window_backend: "minifb".into(),
            input_backend: "minifb".into(),
            audio_backend: "command".into(),
            graphics_backend,
        }
    }
}

/// Berkas aplikasi di direktori data aplikasi pada host Linux.
///
/// Semua nama divalidasi lewat ConfinedRoot, sehingga kode aplikasi tidak
/// dapat membaca atau menulis di luar direktorinya, dan ukuran berkas dibatasi
/// MAX_APP_FILE_BYTES. Operasi dapat dicatat ke `SandboxAudit` untuk audit
/// isolasi (fase 4 production).
#[derive(Debug, Clone)]
pub struct AppDataFileSystem {
    root: ConfinedRoot,
    audit: Option<Arc<std::sync::Mutex<SandboxAudit>>>,
}

impl AppDataFileSystem {
    /// Membuat direktori data bila belum ada, tanpa lintasan audit.
    pub fn new(root: impl Into<std::path::PathBuf>) -> Result<Self, HostLinuxError> {
        let root = ConfinedRoot::new(root);
        std::fs::create_dir_all(root.root()).map_err(|error| {
            HostLinuxError::StorageNotReady(format!("{}: {error}", root.root().display()))
        })?;
        Ok(Self { root, audit: None })
    }

    /// Tambahkan lintasan audit yang mencatat setiap operasi berkas.
    pub fn with_audit(mut self, audit: Arc<std::sync::Mutex<SandboxAudit>>) -> Self {
        self.audit = Some(audit);
        self
    }

    pub fn root(&self) -> &std::path::Path {
        self.root.root()
    }

    /// Catat satu operasi ke lintasan audit, bila tersedia.
    fn record(&self, op: &str, name: &str, outcome: AuditOutcome, detail: Option<String>) {
        if let Some(audit) = &self.audit
            && let Ok(mut guard) = audit.lock()
        {
            guard.record(op, name, outcome, detail);
        }
    }

    /// Eksekusi `f` lalu catat hasilnya ke lintasan audit, bila tersedia.
    ///
    /// Hasil `Ok` dicatat sebagai `Allowed`, galat sebagai `Error`. Panggilan
    /// yang ditolak oleh `ConfinedRoot::resolve` (path escape) menyebarkan
    /// galat sebelum mencapai sini, sehingga pemanggil yang ingin mencatat
    /// `Denied` secara eksplisit harus memanggil `record` terlebih dahulu.
    fn run<R>(
        &self,
        op: &str,
        name: &str,
        f: impl FnOnce() -> Result<R, SandboxError>,
    ) -> Result<R, SandboxError> {
        match f() {
            Ok(value) => {
                self.record(op, name, AuditOutcome::Allowed, None);
                Ok(value)
            }
            Err(error) => {
                self.record(op, name, AuditOutcome::Error, Some(error.to_string()));
                Err(error)
            }
        }
    }
}

impl ConfinedFileSystem for AppDataFileSystem {
    fn read(&self, name: &str) -> Result<Vec<u8>, SandboxError> {
        self.run("read", name, || {
            use std::io::Read;
            use std::os::unix::fs::OpenOptionsExt;

            let path = self.root.resolve(name)?;
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&path)
                .map_err(|error| SandboxError::FileIo {
                    name: name.to_string(),
                    message: error.to_string(),
                })?;

            let metadata = file.metadata().map_err(|error| SandboxError::FileIo {
                name: name.to_string(),
                message: error.to_string(),
            })?;
            if !metadata.is_file() {
                return Err(SandboxError::FileIo {
                    name: name.to_string(),
                    message: "bukan berkas biasa".to_string(),
                });
            }
            if metadata.len() > MAX_APP_FILE_BYTES as u64 {
                return Err(SandboxError::TooLarge {
                    name: name.to_string(),
                    limit: MAX_APP_FILE_BYTES,
                });
            }

            let mut data = Vec::new();
            file.take((MAX_APP_FILE_BYTES as u64) + 1)
                .read_to_end(&mut data)
                .map_err(|error| SandboxError::FileIo {
                    name: name.to_string(),
                    message: error.to_string(),
                })?;
            if data.len() > MAX_APP_FILE_BYTES {
                return Err(SandboxError::TooLarge {
                    name: name.to_string(),
                    limit: MAX_APP_FILE_BYTES,
                });
            }
            Ok(data)
        })
    }

    fn write(&self, name: &str, data: &[u8]) -> Result<(), SandboxError> {
        self.run("write", name, || {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;

            if data.len() > MAX_APP_FILE_BYTES {
                return Err(SandboxError::TooLarge {
                    name: name.to_string(),
                    limit: MAX_APP_FILE_BYTES,
                });
            }
            let path = self.root.resolve(name)?;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&path)
                .map_err(|error| SandboxError::FileIo {
                    name: name.to_string(),
                    message: error.to_string(),
                })?;

            let metadata = file.metadata().map_err(|error| SandboxError::FileIo {
                name: name.to_string(),
                message: error.to_string(),
            })?;
            if !metadata.is_file() {
                return Err(SandboxError::FileIo {
                    name: name.to_string(),
                    message: "bukan berkas biasa".to_string(),
                });
            }

            file.write_all(data).map_err(|error| SandboxError::FileIo {
                name: name.to_string(),
                message: error.to_string(),
            })?;
            file.flush().map_err(|error| SandboxError::FileIo {
                name: name.to_string(),
                message: error.to_string(),
            })?;
            Ok(())
        })
    }

    fn remove(&self, name: &str) -> Result<(), SandboxError> {
        self.run("remove", name, || {
            let path = self.root.resolve(name)?;
            match std::fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(SandboxError::FileIo {
                    name: name.to_string(),
                    message: error.to_string(),
                }),
            }
        })
    }

    fn list(&self) -> Result<Vec<String>, SandboxError> {
        self.run("list", ".", || {
            let entries =
                std::fs::read_dir(self.root.root()).map_err(|error| SandboxError::FileIo {
                    name: ".".to_string(),
                    message: error.to_string(),
                })?;
            let mut names = Vec::new();
            for entry in entries {
                let entry = entry.map_err(|error| SandboxError::FileIo {
                    name: ".".to_string(),
                    message: error.to_string(),
                })?;
                let is_file = entry
                    .file_type()
                    .map(|kind| kind.is_file())
                    .unwrap_or(false);
                if !is_file {
                    continue;
                }
                if let Some(name) = entry.file_name().to_str() {
                    names.push(name.to_string());
                }
            }
            names.sort();
            Ok(names)
        })
    }

    fn exists(&self, name: &str) -> bool {
        match self.root.resolve(name) {
            Ok(path) => {
                self.record("exists", name, AuditOutcome::Allowed, None);
                path.is_file()
            }
            Err(_) => {
                self.record("exists", name, AuditOutcome::Denied, None);
                false
            }
        }
    }
}

/// Aset read-only yang dibaca langsung dari arsip APK.
///
/// Hanya entri di bawah `assets/` yang terlihat; sisa arsip (DEX, manifest,
/// library native) tidak pernah diekspos ke kode aplikasi lewat kontrak ini.
/// Arsip dibuka ulang setiap permintaan agar tidak menyimpan deskriptor berkas
/// terbuka selama aplikasi berjalan.
#[derive(Debug, Clone)]
pub struct ApkAssetSource {
    path: std::path::PathBuf,
    /// Prefiks entri arsip yang dilayani (default "assets/"). Diubah menjadi
    /// "res/" untuk membaca resource mentah dari APK.
    prefix: String,
}

impl ApkAssetSource {
    /// Sumber aset read-only dari entri "assets/" di dalam arsip APK.
    pub fn new(path: impl Into<std::path::PathBuf>) -> Result<Self, HostLinuxError> {
        Self::with_prefix(path, "assets/")
    }

    /// Sumber entri read-only dari prefiks tertentu di dalam arsip APK, misalnya
    /// "res/" untuk resource mentah.
    pub fn with_prefix(
        path: impl Into<std::path::PathBuf>,
        prefix: &str,
    ) -> Result<Self, HostLinuxError> {
        let path = path.into();
        if !path.is_file() {
            return Err(HostLinuxError::StorageNotReady(format!(
                "arsip APK tidak ditemukan: {}",
                path.display()
            )));
        }
        let source = Self {
            path,
            prefix: prefix.to_string(),
        };
        let archive = source
            .archive()
            .map_err(|error| HostLinuxError::StorageNotReady(error.to_string()))?;
        // Container XAPK/APKM menyimpan APK di dalam arsip; aset harus dibaca
        // dari base.apk, yang belum ditangani di sini. Tolak secara eksplisit
        // daripada melaporkan setiap aset sebagai tidak ditemukan.
        if !archive
            .file_names()
            .any(|name| name == "AndroidManifest.xml")
        {
            return Err(HostLinuxError::StorageNotReady(
                "arsip bukan APK tunggal: aset container XAPK/APKM belum didukung".to_string(),
            ));
        }
        Ok(source)
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    fn archive(&self) -> Result<zip::ZipArchive<std::fs::File>, SandboxError> {
        let file = std::fs::File::open(&self.path).map_err(|error| SandboxError::FileIo {
            name: self.path.display().to_string(),
            message: error.to_string(),
        })?;
        zip::ZipArchive::new(file).map_err(|error| SandboxError::FileIo {
            name: self.path.display().to_string(),
            message: error.to_string(),
        })
    }

    /// Semua nama entri relatif terhadap prefiks arsip, terurut.
    fn names(&self) -> Result<Vec<String>, SandboxError> {
        let archive = self.archive()?;
        let mut names = Vec::new();
        for entry in archive.file_names() {
            if let Some(rest) = entry.strip_prefix(&self.prefix)
                && !rest.is_empty()
                && !rest.ends_with('/')
                && validate_asset_name(rest).is_ok()
            {
                names.push(rest.to_string());
            }
        }
        names.sort();
        Ok(names)
    }
}

/// Frame offscreen yang sudah dipresentasikan ke host.
#[derive(Debug, Clone, Serialize)]
pub struct PresentedFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub sequence: u64,
}

/// Permukaan offscreen host yang menerima framebuffer dari runtime.
///
/// Ini adalah irisan pertama integrasi host: bitmap offscreen dapat
/// "dipresentasikan" dan diinspeksi tanpa backend window nyata. Backend
/// window sesungguhnya tetap belum tersedia.
#[derive(Debug, Clone, Default)]
pub struct OffscreenSurface {
    frame: Option<PresentedFrame>,
    presented_count: u64,
}

impl OffscreenSurface {
    pub fn new() -> Self {
        Self::default()
    }

    /// Jumlah frame yang sudah dipresentasikan.
    pub fn presented_count(&self) -> u64 {
        self.presented_count
    }

    /// Frame terakhir yang dipresentasikan, bila ada.
    pub fn latest_frame(&self) -> Option<&PresentedFrame> {
        self.frame.as_ref()
    }

    /// Tulis frame terakhir ke berkas BMP 32-bit.
    ///
    /// Ini adalah irisan presentasi host yang dapat diuji tanpa display
    /// server: framebuffer offscreen diekspor ke format gambar standar.
    pub fn write_bmp(&self, path: impl AsRef<std::path::Path>) -> Result<(), HostLinuxError> {
        let frame = self
            .frame
            .as_ref()
            .ok_or_else(|| HostLinuxError::WindowNotReady("belum ada frame".to_string()))?;
        if frame.pixels.len() != (frame.width as usize) * (frame.height as usize) * 4 {
            return Err(HostLinuxError::GraphicsNotReady(
                "frame tidak konsisten".to_string(),
            ));
        }

        use std::io::Write;
        fn io_error(error: std::io::Error) -> HostLinuxError {
            HostLinuxError::WindowNotReady(format!("gagal menulis BMP: {error}"))
        }
        let mut file = std::fs::File::create(path).map_err(|error| {
            HostLinuxError::WindowNotReady(format!("gagal membuat BMP: {error}"))
        })?;
        let row_bytes = frame.width as usize * 4;
        let pixel_bytes = row_bytes * frame.height as usize;
        let file_size = 14 + 40 + pixel_bytes;

        // BITMAPFILEHEADER
        file.write_all(b"BM").map_err(io_error)?;
        file.write_all(&(file_size as u32).to_le_bytes())
            .map_err(io_error)?;
        file.write_all(&0u32.to_le_bytes()).map_err(io_error)?;
        file.write_all(&54u32.to_le_bytes()).map_err(io_error)?;

        // BITMAPINFOHEADER
        file.write_all(&40u32.to_le_bytes()).map_err(io_error)?;
        file.write_all(&(frame.width as i32).to_le_bytes())
            .map_err(io_error)?;
        file.write_all(&(frame.height as i32).to_le_bytes())
            .map_err(io_error)?;
        file.write_all(&1u16.to_le_bytes()).map_err(io_error)?;
        file.write_all(&32u16.to_le_bytes()).map_err(io_error)?;
        file.write_all(&0u32.to_le_bytes()).map_err(io_error)?;
        file.write_all(&(pixel_bytes as u32).to_le_bytes())
            .map_err(io_error)?;
        file.write_all(&2835u32.to_le_bytes()).map_err(io_error)?;
        file.write_all(&2835u32.to_le_bytes()).map_err(io_error)?;
        file.write_all(&0u32.to_le_bytes()).map_err(io_error)?;
        file.write_all(&0u32.to_le_bytes()).map_err(io_error)?;

        // BMP menyimpan baris dari bawah ke atas, kanal B,G,R,A.
        for y in (0..frame.height).rev() {
            for x in 0..frame.width {
                let i = ((y as usize * frame.width as usize) + x as usize) * 4;
                let rgba = &frame.pixels[i..i + 4];
                file.write_all(&[rgba[2], rgba[1], rgba[0], rgba[3]])
                    .map_err(io_error)?;
            }
        }
        file.flush().map_err(io_error)?;
        Ok(())
    }

    /// Presentasikan satu bitmap offscreen.
    ///
    /// Validasi ukuran piksel dilakukan sebelum state diubah, sehingga frame
    /// yang tidak konsisten tidak menggantikan frame terakhir.
    pub fn present(
        &mut self,
        bitmap: &arunika_graphics_engine::Bitmap,
    ) -> Result<(), HostLinuxError> {
        let expected = (bitmap.lebar as usize)
            .checked_mul(bitmap.tinggi as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| {
                HostLinuxError::GraphicsNotReady(format!(
                    "ukuran bitmap {}x{} overflow",
                    bitmap.lebar, bitmap.tinggi
                ))
            })?;
        if bitmap.piksel.len() != expected {
            return Err(HostLinuxError::GraphicsNotReady(format!(
                "bitmap {}x{} memiliki {} byte, seharusnya {}",
                bitmap.lebar,
                bitmap.tinggi,
                bitmap.piksel.len(),
                expected
            )));
        }
        self.presented_count += 1;
        self.frame = Some(PresentedFrame {
            width: bitmap.lebar,
            height: bitmap.tinggi,
            pixels: bitmap.piksel.clone(),
            sequence: self.presented_count,
        });
        Ok(())
    }
}

/// Jendela host (model) yang menampilkan framebuffer offscreen.
///
/// Backend window nyata (X11/Wayland) belum tersedia; struktur ini
/// memodelkan siklus hidup jendela dan presentasi frame agar dapat diuji
/// tanpa bergantung pada display server.
#[derive(Debug, Clone)]
pub struct HostWindow {
    title: String,
    width: u32,
    height: u32,
    visible: bool,
    surface: OffscreenSurface,
}

impl HostWindow {
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            title: title.into(),
            width,
            height,
            visible: false,
            surface: OffscreenSurface::new(),
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Jumlah piksel pada jendela (width * height).
    pub fn pixel_count(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn show(&mut self) {
        self.visible = true;
    }

    pub fn hide(&mut self) {
        self.visible = false;
    }

    pub fn presented_count(&self) -> u64 {
        self.surface.presented_count()
    }

    pub fn latest_frame(&self) -> Option<&PresentedFrame> {
        self.surface.latest_frame()
    }

    pub fn write_snapshot(&self, path: impl AsRef<std::path::Path>) -> Result<(), HostLinuxError> {
        self.surface.write_bmp(path)
    }

    /// Presentasikan frame. Frame harus sesuai ukuran jendela agar tidak
    /// terjadi distorsi diam-diam. Frame disimpan ke offscreen surface untuk
    /// inspeksi pelaporan.
    pub fn present(
        &mut self,
        bitmap: &arunika_graphics_engine::Bitmap,
    ) -> Result<(), HostLinuxError> {
        if bitmap.lebar != self.width || bitmap.tinggi != self.height {
            return Err(HostLinuxError::WindowNotReady(format!(
                "ukuran frame {}x{} tidak sesuai jendela {}x{}",
                bitmap.lebar, bitmap.tinggi, self.width, self.height
            )));
        }
        self.surface.present(bitmap)
    }
}

/// Konversi Bitmap RGBA ke buffer RGB (u32) untuk window host (minifb).
///
/// Setiap piksel [R, G, B, A] diubah menjadi 0x00RRGGBB (format default
/// minifb). Kanal alpha dibuang karena minifb Format::Rgb tidak menggunakannya.
/// Fungsi ini dipisah dari `present` agar dapat diuji tanpa display server.
pub fn konversi_bitmap_ke_rgb(bitmap: &Bitmap) -> Vec<u32> {
    let mut buffer = Vec::with_capacity((bitmap.lebar as usize) * (bitmap.tinggi as usize));
    for chunk in bitmap.piksel.as_chunks::<4>().0 {
        let r = u32::from(chunk[0]);
        let g = u32::from(chunk[1]);
        let b = u32::from(chunk[2]);
        buffer.push((r << 16) | (g << 8) | b);
    }
    buffer
}

/// Backend jendela host nyata (X11/Wayland) berbasis minifb.
///
/// Ini adalah irisan presentasi host yang sesungguhnya: jendela dibuat pada
/// display server dan framebuffer offscreen ditampilkan ke pengguna. Backend
/// ini masih minimal (satu frame, tanpa event loop penuh).
pub struct MinifbWindow {
    window: minifb::Window,
    width: u32,
    height: u32,
}

impl MinifbWindow {
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Result<Self, HostLinuxError> {
        if width == 0 || height == 0 {
            return Err(HostLinuxError::WindowNotReady(
                "ukuran jendela tidak boleh nol".to_string(),
            ));
        }
        let window = minifb::Window::new(
            &title.into(),
            width as usize,
            height as usize,
            minifb::WindowOptions::default(),
        )
        .map_err(|error| {
            HostLinuxError::WindowNotReady(format!("gagal membuat jendela: {error}"))
        })?;
        Ok(Self {
            window,
            width,
            height,
        })
    }

    pub fn is_open(&self) -> bool {
        self.window.is_open()
    }

    /// Ubah judul jendela host.
    pub fn set_title(&mut self, title: &str) {
        self.window.set_title(title);
    }

    /// Kunci yang sedang ditekan pada jendela host (polling).
    ///
    /// Mengembalikan daftar tombol yang aktif saat ini menurut minifb.
    /// Pemetaan ke kode tombol Android dilakukan oleh pemanggil (CLI/framework)
    /// agar kontrak host tetap netral terhadap detail input Android.
    pub fn keys_pressed(&self) -> Vec<minifb::Key> {
        self.window.get_keys()
    }

    /// Posisi kursor mouse terakhir pada jendela host, bila tersedia.
    pub fn mouse_position(&self) -> Option<(f32, f32)> {
        self.window.get_mouse_pos(minifb::MouseMode::Clamp)
    }

    /// Apakah tombol mouse kiri sedang ditekan.
    pub fn mouse_down(&self) -> bool {
        self.window.get_mouse_down(minifb::MouseButton::Left)
    }

    /// Apakah tombol mouse kanan sedang ditekan.
    pub fn mouse_right_down(&self) -> bool {
        self.window.get_mouse_down(minifb::MouseButton::Right)
    }

    /// Luas area jendela (width * height).
    pub fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// Apakah tombol keyboard tertentu sedang ditekan.
    pub fn key_down(&self, key: minifb::Key) -> bool {
        self.window.get_keys().contains(&key)
    }

    /// Apakah tombol mouse tengah sedang ditekan.
    pub fn mouse_middle_down(&self) -> bool {
        self.window.get_mouse_down(minifb::MouseButton::Middle)
    }

    /// Jalankan loop presentasi sederhana selama `frames` frame.
    ///
    /// Setiap iterasi mempresentasikan `bitmap`, memeriksa apakah jendela
    /// masih terbuka, dan menunggu ~16 ms. Mengembalikan jumlah frame yang
    /// benar-benar dipresentasikan (berhenti lebih awal bila jendela ditutup).
    pub fn run_for_frames(
        &mut self,
        bitmap: &arunika_graphics_engine::Bitmap,
        frames: usize,
    ) -> Result<usize, HostLinuxError> {
        let mut presented = 0usize;
        for _ in 0..frames {
            if !self.window.is_open() {
                break;
            }
            self.present(bitmap)?;
            presented += 1;
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        Ok(presented)
    }

    /// Kode tombol Android yang sedang ditekan pada jendela host.
    ///
    /// Memetakan kunci minifb ke kode tombol Android agar CLI dapat
    /// mengirimkan input ke interpreter tanpa mengenal detail minifb.
    pub fn android_key_codes_pressed(&self) -> Vec<i32> {
        self.keys_pressed()
            .into_iter()
            .filter_map(Self::minifb_key_to_android)
            .collect()
    }

    fn minifb_key_to_android(key: minifb::Key) -> Option<i32> {
        match key {
            minifb::Key::Escape => Some(4),     // KEYCODE_BACK
            minifb::Key::Enter => Some(66),     // KEYCODE_ENTER
            minifb::Key::Backspace => Some(67), // KEYCODE_DEL
            minifb::Key::Tab => Some(61),       // KEYCODE_TAB
            minifb::Key::Space => Some(62),     // KEYCODE_SPACE
            minifb::Key::Left => Some(21),      // KEYCODE_DPAD_LEFT
            minifb::Key::Right => Some(22),     // KEYCODE_DPAD_RIGHT
            minifb::Key::Up => Some(19),        // KEYCODE_DPAD_UP
            minifb::Key::Down => Some(20),      // KEYCODE_DPAD_DOWN
            minifb::Key::Key0 => Some(7),       // KEYCODE_0
            minifb::Key::Key1 => Some(8),       // KEYCODE_1
            minifb::Key::Key2 => Some(9),       // KEYCODE_2
            minifb::Key::Key3 => Some(10),      // KEYCODE_3
            minifb::Key::Key4 => Some(11),      // KEYCODE_4
            minifb::Key::Key5 => Some(12),      // KEYCODE_5
            minifb::Key::Key6 => Some(13),      // KEYCODE_6
            minifb::Key::Key7 => Some(14),      // KEYCODE_7
            minifb::Key::Key8 => Some(15),      // KEYCODE_8
            minifb::Key::Key9 => Some(16),      // KEYCODE_9
            minifb::Key::A => Some(29),         // KEYCODE_A
            minifb::Key::B => Some(30),         // KEYCODE_B
            minifb::Key::C => Some(31),         // KEYCODE_C
            minifb::Key::D => Some(32),         // KEYCODE_D
            minifb::Key::E => Some(33),         // KEYCODE_E
            minifb::Key::F => Some(34),         // KEYCODE_F
            minifb::Key::G => Some(35),         // KEYCODE_G
            minifb::Key::H => Some(36),         // KEYCODE_H
            minifb::Key::I => Some(37),         // KEYCODE_I
            minifb::Key::J => Some(38),         // KEYCODE_J
            minifb::Key::K => Some(39),         // KEYCODE_K
            minifb::Key::L => Some(40),         // KEYCODE_L
            minifb::Key::M => Some(41),         // KEYCODE_M
            minifb::Key::N => Some(42),         // KEYCODE_N
            minifb::Key::O => Some(43),         // KEYCODE_O
            minifb::Key::P => Some(44),         // KEYCODE_P
            minifb::Key::Q => Some(45),         // KEYCODE_Q
            minifb::Key::R => Some(46),         // KEYCODE_R
            minifb::Key::S => Some(47),         // KEYCODE_S
            minifb::Key::T => Some(48),         // KEYCODE_T
            minifb::Key::U => Some(49),         // KEYCODE_U
            minifb::Key::V => Some(50),         // KEYCODE_V
            minifb::Key::W => Some(51),         // KEYCODE_W
            minifb::Key::X => Some(52),         // KEYCODE_X
            minifb::Key::Y => Some(53),         // KEYCODE_Y
            minifb::Key::Z => Some(54),         // KEYCODE_Z
            _ => None,
        }
    }

    pub fn present(
        &mut self,
        bitmap: &arunika_graphics_engine::Bitmap,
    ) -> Result<(), HostLinuxError> {
        if bitmap.lebar != self.width || bitmap.tinggi != self.height {
            return Err(HostLinuxError::WindowNotReady(format!(
                "ukuran frame {}x{} tidak sesuai jendela {}x{}",
                bitmap.lebar, bitmap.tinggi, self.width, self.height
            )));
        }
        let expected = (bitmap.lebar as usize)
            .checked_mul(bitmap.tinggi as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or_else(|| {
                HostLinuxError::WindowNotReady(format!(
                    "ukuran frame {}x{} overflow",
                    bitmap.lebar, bitmap.tinggi
                ))
            })?;
        if bitmap.piksel.len() != expected {
            return Err(HostLinuxError::WindowNotReady(format!(
                "frame {}x{} memiliki {} byte, seharusnya {}",
                bitmap.lebar,
                bitmap.tinggi,
                bitmap.piksel.len(),
                expected
            )));
        }
        // Kirim frame ke window host nyata melalui minifb (update_with_buffer)
        // menggunakan buffer ARGB yang dikonversi dari bitmap RGBA.
        let buffer = konversi_bitmap_ke_rgb(bitmap);
        self.window
            .update_with_buffer(&buffer, bitmap.lebar as usize, bitmap.tinggi as usize)
            .map_err(|error| {
                HostLinuxError::WindowNotReady(format!("gagal mengirim frame ke window: {error}"))
            })?;
        Ok(())
    }
}

impl AssetSource for ApkAssetSource {
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, SandboxError> {
        validate_asset_name(name)?;
        let mut archive = self.archive()?;
        let entry_name = format!("{}{name}", self.prefix);
        let mut entry = match archive.by_name(&entry_name) {
            Ok(entry) => entry,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(error) => {
                return Err(SandboxError::FileIo {
                    name: name.to_string(),
                    message: error.to_string(),
                });
            }
        };
        if entry.size() > MAX_ASSET_BYTES as u64 {
            return Err(SandboxError::TooLarge {
                name: name.to_string(),
                limit: MAX_ASSET_BYTES,
            });
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        std::io::Read::read_to_end(&mut entry, &mut data).map_err(|error| {
            SandboxError::FileIo {
                name: name.to_string(),
                message: error.to_string(),
            }
        })?;
        if data.len() > MAX_ASSET_BYTES {
            return Err(SandboxError::TooLarge {
                name: name.to_string(),
                limit: MAX_ASSET_BYTES,
            });
        }
        Ok(Some(data))
    }

    fn list(&self, prefix: &str) -> Result<Vec<String>, SandboxError> {
        if !prefix.is_empty() && validate_asset_name(prefix).is_err() {
            return Err(SandboxError::PathEscape(prefix.to_string()));
        }
        Ok(asset_children(self.names()?, prefix))
    }

    fn entries(&self) -> Result<Vec<String>, SandboxError> {
        self.names()
    }
}

/// Sink crash report ke berkas teks (satu baris per laporan) di host Linux.
///
/// Irusan pertama integrasi crash-reporting ke host: laporan yang dicatat
/// runtime (panic, eksepsi tidak tertangkap) dapat disimpan ke disk agar
/// tersedia setelah proses berakhir. Backend nyata (journald/syslog) akan
/// ditambahkan pada fase berikutnya.
#[derive(Debug, Clone)]
pub struct CrashLogSink {
    path: std::path::PathBuf,
}

impl arunika_crash_reporter::CrashSink for CrashLogSink {
    fn record(&self, report: &arunika_crash_reporter::CrashReport) -> Result<(), String> {
        CrashLogSink::record(self, report).map_err(|e| e.to_string())
    }
}

impl CrashLogSink {
    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Catat satu laporan crash ke berkas (append). Direktori induk dibuat
    /// bila belum ada.
    pub fn record(
        &self,
        report: &arunika_crash_reporter::CrashReport,
    ) -> Result<(), HostLinuxError> {
        use std::io::Write;
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                HostLinuxError::StorageNotReady(format!("{}: {error}", parent.display()))
            })?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|error| {
                HostLinuxError::StorageNotReady(format!("{}: {error}", self.path.display()))
            })?;
        writeln!(
            file,
            "{} {} {}",
            report.id, report.crash_type, report.message
        )
        .map_err(|error| {
            HostLinuxError::StorageNotReady(format!("gagal menulis crash log: {error}"))
        })?;
        Ok(())
    }

    /// Baca semua baris crash log yang tersimpan.
    pub fn entries(&self) -> Result<Vec<String>, HostLinuxError> {
        match std::fs::read_to_string(&self.path) {
            Ok(contents) => Ok(contents.lines().map(str::to_owned).collect()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(HostLinuxError::StorageNotReady(format!(
                "{}: {error}",
                self.path.display()
            ))),
        }
    }

    /// Jumlah baris crash log yang tersimpan.
    pub fn count(&self) -> Result<usize, HostLinuxError> {
        Ok(self.entries()?.len())
    }

    /// Apakah tidak ada baris crash log yang tersimpan.
    pub fn is_empty(&self) -> Result<bool, HostLinuxError> {
        Ok(self.entries()?.is_empty())
    }

    /// Apakah berkas crash log ada di disk.
    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    /// Hapus berkas crash log, bila ada.
    pub fn clear(&self) -> Result<(), HostLinuxError> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(HostLinuxError::StorageNotReady(format!(
                "{}: {error}",
                self.path.display()
            ))),
        }
    }

    /// Baris crash log terakhir, bila ada.
    pub fn latest_entry(&self) -> Result<Option<String>, HostLinuxError> {
        let entries = self.entries()?;
        Ok(entries.into_iter().last())
    }
}

#[cfg(test)]
mod tests {
    use super::{ApkAssetSource, AppDataFileSystem, LinuxPlatformCapabilities};
    use arunika_sandbox_manager::{AssetSource, ConfinedFileSystem};

    #[test]
    fn current_menyatakan_backend_yang_tersedia() {
        let caps = LinuxPlatformCapabilities::current();
        assert_eq!(caps.window_backend, "minifb");
        assert_eq!(caps.input_backend, "minifb");
        assert_eq!(caps.audio_backend, "command");
        assert!(
            caps.graphics_backend == "cpu" || caps.graphics_backend == "wgpu",
            "graphics_backend harus 'cpu' atau 'wgpu', ditemukan: {}",
            caps.graphics_backend
        );
    }

    #[test]
    fn menulis_dan_membaca_berkas_di_direktori_aplikasi() {
        let root = std::env::temp_dir().join(format!("arunika-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let fs = AppDataFileSystem::new(&root).expect("direktori data harus dibuat");

        fs.write("cache.dat", b"halo")
            .expect("tulis harus berhasil");
        assert!(fs.exists("cache.dat"));
        assert_eq!(fs.read("cache.dat").expect("baca"), b"halo");
        assert_eq!(fs.list().expect("daftar"), vec!["cache.dat".to_string()]);

        fs.remove("cache.dat").expect("hapus harus berhasil");
        assert!(!fs.exists("cache.dat"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn akses_keluar_direktori_aplikasi_ditolak() {
        let root = std::env::temp_dir().join(format!("arunika-fs-escape-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let fs = AppDataFileSystem::new(&root).expect("direktori data harus dibuat");

        assert!(fs.read("../luar.dat").is_err());
        assert!(fs.write("/tmp/luar.dat", b"x").is_err());
        assert!(!fs.exists("../luar.dat"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn aset_hanya_dibaca_dari_direktori_assets_dalam_apk() {
        let apk = arunika_test_fixtures::apk_bytes_with_entries(
            &arunika_test_fixtures::AppSpec::default(),
            &[
                ("assets/boot.bin", b"halo".as_slice()),
                ("assets/config/level1.json", b"{}".as_slice()),
                ("classes.dex", b"bukan-aset".as_slice()),
            ],
        );
        let path = std::env::temp_dir().join(format!("arunika-aset-{}.apk", std::process::id()));
        std::fs::write(&path, &apk).expect("tulis apk uji");
        let assets = ApkAssetSource::new(&path).expect("arsip harus terbuka");

        assert_eq!(
            assets.read("boot.bin").expect("baca").as_deref(),
            Some(&b"halo"[..])
        );
        // Entri di luar assets/ tidak terlihat sebagai aset.
        assert!(assets.read("classes.dex").expect("baca").is_none());
        assert!(assets.read("tidak-ada.bin").expect("baca").is_none());
        assert!(assets.read("../manifest").is_err());
        assert_eq!(
            assets.list("").expect("daftar akar"),
            vec!["boot.bin".to_string(), "config".to_string()]
        );
        assert_eq!(
            assets.list("config").expect("daftar config"),
            vec!["level1.json".to_string()]
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn symlink_berkas_aplikasi_tidak_diikuti() {
        let root = std::env::temp_dir().join(format!("arunika-fs-symlink-{}", std::process::id()));
        let target = std::env::temp_dir().join(format!("arunika-fs-target-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&target);
        std::fs::create_dir_all(&root).expect("root harus dibuat");
        std::fs::write(&target, b"rahasia").expect("target harus dibuat");
        let fs = AppDataFileSystem::new(&root).expect("fs harus dibuat");

        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, root.join("tautan.dat")).expect("symlink harus dibuat");

        assert!(fs.read("tautan.dat").is_err());
        assert!(fs.write("tautan.dat", b"x").is_err());
        assert!(!fs.exists("tautan.dat"));

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&target);
    }
}

#[cfg(test)]
mod host_surface_tests {
    use super::OffscreenSurface;
    use super::konversi_bitmap_ke_rgb;
    use arunika_graphics_engine::Bitmap;

    #[test]
    fn konversi_bitmap_ke_rgb_mengubah_rgba_ke_rgb() {
        // Piksel: [R, G, B, A] = [0x11, 0x22, 0x33, 0xFF] -> 0x00112233
        let mut bitmap = Bitmap::baru(1, 1, 1).expect("bitmap valid");
        bitmap.piksel.copy_from_slice(&[0x11, 0x22, 0x33, 0xFF]);
        let buffer = konversi_bitmap_ke_rgb(&bitmap);
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer[0], 0x00112233);
    }

    #[test]
    fn konversi_bitmap_ke_rgb_banyak_piksel() {
        // 2x2: baris 0 merah, baris 1 hijau
        let mut bitmap = Bitmap::baru(1, 2, 2).expect("bitmap valid");
        bitmap.piksel.copy_from_slice(&[
            0xFF, 0x00, 0x00, 0xFF, // 0,0 merah
            0x00, 0xFF, 0x00, 0xFF, // 1,0 hijau
            0x00, 0x00, 0xFF, 0xFF, // 0,1 biru
            0x00, 0x00, 0x00, 0x00, // 1,1 transparan hitam
        ]);
        let buffer = konversi_bitmap_ke_rgb(&bitmap);
        assert_eq!(buffer.len(), 4);
        assert_eq!(buffer[0], 0x00FF0000);
        assert_eq!(buffer[1], 0x0000FF00);
        assert_eq!(buffer[2], 0x000000FF);
        assert_eq!(buffer[3], 0x00000000);
    }

    #[test]
    fn offscreen_surface_menolak_bitmap_tidak_konsisten() {
        let mut surface = OffscreenSurface::new();
        let mut bitmap = Bitmap::baru(1, 2, 2).expect("bitmap valid");
        bitmap.piksel.pop();
        assert!(surface.present(&bitmap).is_err());
        assert_eq!(surface.presented_count(), 0);
        assert!(surface.latest_frame().is_none());
    }

    #[test]
    fn offscreen_surface_menyimpan_frame_terakhir() {
        let mut surface = OffscreenSurface::new();
        let mut bitmap = Bitmap::baru(7, 2, 2).expect("bitmap valid");
        bitmap.piksel[0] = 42;

        surface.present(&bitmap).expect("present harus berhasil");
        assert_eq!(surface.presented_count(), 1);

        let frame = surface.latest_frame().expect("frame harus ada");
        assert_eq!(frame.width, 2);
        assert_eq!(frame.height, 2);
        assert_eq!(frame.sequence, 1);
        assert_eq!(frame.pixels[0], 42);

        let second = Bitmap::baru(8, 1, 1).expect("bitmap valid");
        surface
            .present(&second)
            .expect("present kedua harus berhasil");
        assert_eq!(surface.presented_count(), 2);
        assert_eq!(surface.latest_frame().unwrap().width, 1);
    }
}

#[cfg(test)]
mod host_window_tests {
    use super::{HostWindow, MinifbWindow};
    use arunika_graphics_engine::Bitmap;

    #[test]
    fn host_window_menolak_frame_ukuran_tidak_sesuai() {
        let mut window = HostWindow::new("Demo", 2, 2);
        window.show();
        let bitmap = Bitmap::baru(1, 1, 1).expect("bitmap valid");
        assert!(window.present(&bitmap).is_err());
        assert_eq!(window.presented_count(), 0);
        assert!(window.latest_frame().is_none());
    }

    #[test]
    fn host_window_mempresentasikan_frame_dan_menyimpan_state() {
        let mut window = HostWindow::new("Demo", 2, 2);
        window.show();
        assert!(window.is_visible());

        let mut bitmap = Bitmap::baru(2, 2, 2).expect("bitmap valid");
        bitmap.piksel[0] = 7;
        window.present(&bitmap).expect("present harus berhasil");

        assert_eq!(window.presented_count(), 1);
        let frame = window.latest_frame().expect("frame harus ada");
        assert_eq!(frame.pixels[0], 7);
        assert_eq!(window.title(), "Demo");
        assert_eq!(window.size(), (2, 2));

        window.set_title("Baru");
        window.resize(4, 3);
        window.hide();
        assert!(!window.is_visible());
        assert_eq!(window.title(), "Baru");
        assert_eq!(window.size(), (4, 3));
    }

    #[test]
    fn host_window_menulis_snapshot_bmp() {
        let mut window = HostWindow::new("Demo", 2, 1);
        window.show();
        let mut bitmap = Bitmap::baru(3, 2, 1).expect("bitmap valid");
        bitmap.piksel[0] = 9;
        bitmap.piksel[4] = 7;
        window.present(&bitmap).expect("present harus berhasil");

        let path =
            std::env::temp_dir().join(format!("arunika-host-window-{}.bmp", std::process::id()));
        let _ = std::fs::remove_file(&path);
        window
            .write_snapshot(&path)
            .expect("snapshot harus ditulis");

        let data = std::fs::read(&path).expect("bmp harus terbaca");
        assert_eq!(&data[0..2], b"BM");
        assert_eq!(i32::from_le_bytes(data[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(data[22..26].try_into().unwrap()), 1);
        // Input RGBA [9,0,0,0] ditulis sebagai BGRA [0,0,9,0].
        assert_eq!(data[54], 0);
        assert_eq!(data[55], 0);
        assert_eq!(data[56], 9);
        assert_eq!(data[57], 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn minifb_window_mempresentasikan_frame() {
        let mut window = MinifbWindow::new("Arunika Test", 4, 2).expect("jendela harus dibuat");
        assert!(window.is_open());

        let mut bitmap = Bitmap::baru(9, 4, 2).expect("bitmap valid");
        bitmap.piksel[0] = 255;
        window.present(&bitmap).expect("present harus berhasil");
    }

    #[test]
    fn minifb_window_set_title_tidak_panic() {
        let mut window = MinifbWindow::new("Arunika Test", 4, 2).expect("jendela harus dibuat");
        window.set_title("Judul Baru");
        assert!(window.is_open());
    }

    #[test]
    fn minifb_window_mouse_right_down_tidak_panic() {
        let window = MinifbWindow::new("Arunika Test", 4, 2).expect("jendela harus dibuat");
        let _ = window.mouse_right_down();
        assert!(window.is_open());
    }

    #[test]
    fn minifb_window_area() {
        let window = MinifbWindow::new("Arunika Test", 4, 2).expect("jendela harus dibuat");
        assert_eq!(window.area(), 8);
    }

    #[test]
    fn minifb_window_key_down_tidak_panic() {
        let window = MinifbWindow::new("Arunika Test", 4, 2).expect("jendela harus dibuat");
        let _ = window.key_down(minifb::Key::A);
        assert!(window.is_open());
    }

    #[test]
    fn host_window_pixel_count() {
        let window = HostWindow::new("Arunika Test", 4, 2);
        assert_eq!(window.pixel_count(), 8);
    }

    #[test]
    fn minifb_window_mouse_middle_down_tidak_panic() {
        let window = MinifbWindow::new("Arunika Test", 4, 2).expect("jendela harus dibuat");
        let _ = window.mouse_middle_down();
        assert!(window.is_open());
    }

    #[test]
    fn minifb_window_run_for_frames_mempresentasikan() {
        let mut window =
            MinifbWindow::new("Arunika Loop Test", 4, 2).expect("jendela harus dibuat");
        let bitmap = Bitmap::baru(7, 4, 2).expect("bitmap valid");
        let presented = window
            .run_for_frames(&bitmap, 3)
            .expect("loop harus berhasil");
        assert_eq!(presented, 3);
        assert!(window.is_open());
    }

    #[test]
    fn minifb_window_mengekspos_input_host() {
        let window = MinifbWindow::new("Arunika Input Test", 4, 2).expect("jendela harus dibuat");
        // Tanpa interaksi pengguna, tidak ada tombol yang ditekan.
        assert!(window.keys_pressed().is_empty());
        // Posisi mouse selalu tersedia (Clamp), berupa koordinat valid.
        let pos = window.mouse_position();
        assert!(pos.is_some());
        let (x, y) = pos.unwrap();
        assert!(x >= 0.0 && y >= 0.0);
        // Tanpa klik, tombol mouse kiri tidak ditekan.
        assert!(!window.mouse_down());
        assert!(window.is_open());
    }
}

#[cfg(test)]
mod crash_log_tests {
    use super::CrashLogSink;
    use arunika_crash_reporter::{CrashReporter, CrashType};

    #[test]
    fn crash_log_sink_menyimpan_dan_membaca_laporan() {
        let dir = std::env::temp_dir().join(format!("arunika-crashlog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("crash.log");
        let sink = CrashLogSink::new(&path);

        assert!(sink.entries().unwrap().is_empty());

        let mut reporter = CrashReporter::new();
        let id = reporter
            .report(CrashType::UncaughtException, "null pointer".to_string())
            .unwrap();
        let report = reporter.get(id).unwrap();
        sink.record(report).unwrap();

        let entries = sink.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].contains("uncaught-exception"));
        assert!(entries[0].contains("null pointer"));

        // Append laporan kedua.
        let id2 = reporter
            .report(CrashType::Panic, "boom".to_string())
            .unwrap();
        sink.record(reporter.get(id2).unwrap()).unwrap();
        assert_eq!(sink.entries().unwrap().len(), 2);

        assert_eq!(sink.count().unwrap(), 2);
        sink.clear().unwrap();
        assert_eq!(sink.count().unwrap(), 0);
        assert!(sink.entries().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crash_log_sink_latest_entry() {
        let dir = std::env::temp_dir().join(format!("arunika-crashlog2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("crash.log");
        let sink = CrashLogSink::new(&path);
        assert!(sink.latest_entry().unwrap().is_none());
        let mut reporter = CrashReporter::new();
        let id = reporter
            .report(CrashType::Panic, "boom".to_string())
            .unwrap();
        sink.record(reporter.get(id).unwrap()).unwrap();
        assert!(sink.latest_entry().unwrap().unwrap().contains("boom"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crash_log_sink_is_empty() {
        let dir = std::env::temp_dir().join(format!("arunika-crashlog3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("crash.log");
        let sink = CrashLogSink::new(&path);
        assert!(sink.is_empty().unwrap());
        let mut reporter = CrashReporter::new();
        let id = reporter
            .report(CrashType::Panic, "boom".to_string())
            .unwrap();
        sink.record(reporter.get(id).unwrap()).unwrap();
        assert!(!sink.is_empty().unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crash_log_sink_exists() {
        let dir = std::env::temp_dir().join(format!("arunika-crashlog4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("crash.log");
        let sink = CrashLogSink::new(&path);
        assert!(!sink.exists());
        let mut reporter = CrashReporter::new();
        let id = reporter
            .report(CrashType::Panic, "boom".to_string())
            .unwrap();
        sink.record(reporter.get(id).unwrap()).unwrap();
        assert!(sink.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Clipboard dalam memori (fallback dan untuk pengujian).
#[derive(Default)]
pub struct InMemoryClipboard {
    text: std::sync::Mutex<Option<String>>,
}

impl InMemoryClipboard {
    pub fn new() -> Self {
        Self::default()
    }
}

impl arunika_service_broker::ClipboardBackend for InMemoryClipboard {
    fn get_text(&self) -> Result<Option<String>, String> {
        Ok(self.text.lock().unwrap().clone())
    }

    fn set_text(&self, text: &str) -> Result<(), String> {
        *self.text.lock().unwrap() = Some(text.to_owned());
        Ok(())
    }
}

impl std::fmt::Debug for InMemoryClipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InMemoryClipboard").finish()
    }
}

/// Clipboard sistem Linux via utilitas host (Wayland: wl-copy/wl-paste,
/// X11: xclip/xsel). Mencoba backend yang tersedia secara berurutan.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClipboard;

impl arunika_service_broker::ClipboardBackend for SystemClipboard {
    fn get_text(&self) -> Result<Option<String>, String> {
        for (prog, args) in [
            ("wl-paste", &[][..]),
            ("xclip", &["-o", "-selection", "clipboard"][..]),
            ("xsel", &["-o", "-b"][..]),
        ] {
            if let Ok(output) = std::process::Command::new(prog).args(args).output()
                && output.status.success()
            {
                return Ok(Some(String::from_utf8_lossy(&output.stdout).to_string()));
            }
        }
        Ok(None)
    }

    fn set_text(&self, text: &str) -> Result<(), String> {
        for (prog, args) in [
            ("wl-copy", &[][..]),
            ("xclip", &["-selection", "clipboard"][..]),
            ("xsel", &["-i", "-b"][..]),
        ] {
            let mut child = match std::process::Command::new(prog)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .spawn()
            {
                Ok(child) => child,
                Err(_) => continue,
            };
            if let Some(stdin) = child.stdin.as_mut() {
                use std::io::Write;
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
            return Ok(());
        }
        Err("tidak ada utilitas clipboard sistem".to_string())
    }
}

#[cfg(test)]
mod clipboard_host_tests {
    use super::{InMemoryClipboard, SystemClipboard};
    use arunika_service_broker::ClipboardBackend;

    #[test]
    fn in_memory_clipboard_set_get_clear() {
        let cb = InMemoryClipboard::new();
        assert!(cb.get_text().unwrap().is_none());
        cb.set_text("halo").unwrap();
        assert_eq!(cb.get_text().unwrap().as_deref(), Some("halo"));
    }

    #[test]
    fn system_clipboard_struct_dapat_dibuat() {
        let cb = SystemClipboard;
        // Struct harus dapat dibuat tanpa panic; get_text mungkin None di
        // lingkungan headless, tetapi tidak boleh panic.
        let _ = cb.get_text();
    }
}

/// Backend audio null (mencatat operasi, tanpa suara) untuk pengujian dan fallback.
#[derive(Debug, Clone, Default)]
pub struct NullAudioBackend {
    pub played: Vec<String>,
    pub stopped: usize,
}

impl NullAudioBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl arunika_audio_manager::AudioBackend for NullAudioBackend {
    fn play(&mut self, source: &str) -> Result<(), String> {
        self.played.push(source.to_owned());
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        self.stopped += 1;
        Ok(())
    }
}

/// Backend audio sistem Linux via utilitas host (pw-play/aplay), best-effort.
#[derive(Debug, Clone, Copy, Default)]
pub struct CommandAudioBackend;

impl arunika_audio_manager::AudioBackend for CommandAudioBackend {
    fn play(&mut self, source: &str) -> Result<(), String> {
        for prog in ["pw-play", "paplay", "aplay"] {
            if std::process::Command::new(prog).arg(source).spawn().is_ok() {
                return Ok(());
            }
        }
        Err("tidak ada utilitas audio sistem".to_string())
    }

    fn stop(&mut self) -> Result<(), String> {
        // Penghentian proses audio nyata ditangani oleh utilitas host;
        // di sini tidak ada proses yang dilacak.
        Ok(())
    }
}

#[cfg(test)]
mod audio_host_tests {
    use super::{CommandAudioBackend, NullAudioBackend};
    use arunika_audio_manager::AudioBackend;

    #[test]
    fn null_audio_backend_mencatat_operasi() {
        let mut b = NullAudioBackend::new();
        b.play("music.mp3").unwrap();
        b.play("sfx.wav").unwrap();
        b.stop().unwrap();
        assert_eq!(b.played, vec!["music.mp3", "sfx.wav"]);
        assert_eq!(b.stopped, 1);
    }

    #[test]
    fn command_audio_backend_struct_dapat_dibuat() {
        let b = CommandAudioBackend;
        let _ = b;
    }
}
