//! Jembatan EGL (Embedded-System Graphics Library) untuk rendering native.
//!
//! Trait ini adalah abstraksi domain yang netral terhadap platform: ia
//! memodelkan EGL display, surface, dan context tanpa mengenal detail
//! host (Wayland/X11/minifb, GLES, atau Vulkan). Implementasi nyata
//! berada di `host-linux` dan `host-macos`. `framework-api` tidak bergantung
//! langsung pada detail host platform.
//!
//! `swap_buffers` memvalidasi surface EGL dan mencatat pertukaran buffer.
//! Frame yang sebenarnya dipresentasikan ke window host diambil dari
//! `GraphicsEngine` (baca lewat `graphics_bitmaps()`) oleh loop presentasi
//! host yang sudah ada (Fase 1), sehingga konten native yang ditulis ke
//! bitmap surface akan tampil di window, bukan placeholder biru.

use arunika_graphics_engine::Bitmap;

/// Kontrak jembatan EGL yang dapat diimplementasikan platform.
pub trait EglBridge: Send + Sync {
    /// Nama backend EGL (mis. "wgpu-gles", "metal", "angle").
    fn nama(&self) -> &str;

    /// Apakah bridge EGL siap menerima perintah rendering.
    fn siap(&self) -> bool;

    /// Buat surface EGL untuk window dengan ukuran tertentu. Mengembalikan
    /// id surface yang dapat dipakai di `swap_buffers`.
    fn create_window_surface(&self, lebar: u32, tinggi: u32) -> Result<u64, String>;

    /// Bind context EGL ke surface untuk rendering.
    fn egl_make_current(&self, surface: u64) -> Result<(), String>;

    /// Set warna clear untuk `glClear`.
    fn gl_clear_color(&self, r: f32, g: f32, b: f32, a: f32) -> Result<(), String>;

    /// Bersihkan buffer target rendering dengan warna clear saat ini.
    fn gl_clear(&self) -> Result<(), String>;

    /// Set viewport rendering.
    fn gl_viewport(&self, x: i32, y: i32, lebar: i32, tinggi: i32) -> Result<(), String>;

    /// Gambar array vertex (glDrawArrays). Digunakan untuk menangkap
    /// pemanggilan rendering native dari aplikasi (seperti game Unity via
    /// Java-level GLES20) sehingga konten yang digambar dapat ditampilkan
    /// ke window host, bukan layar hitam.
    fn gl_draw_arrays(&self, mode: i32, first: i32, count: i32) -> Result<(), String>;

    /// Gambar elemen berindeks (glDrawElements). Mirip glDrawArrays tapi
    /// dengan buffer indeks.
    fn gl_draw_elements(
        &self,
        mode: i32,
        count: i32,
        indices_type: i32,
        offset: i32,
    ) -> Result<(), String>;

    /// Tukarkan buffer (swap buffers): validasi `surface` dan tandai bahwa
    /// konten native terbaru siap disajikan ke window host.
    ///
    /// `surface` adalah handle surface EGL yang dibuat melalui
    /// `create_window_surface` (direpresentasikan sebagai id u64).
    fn swap_buffers(&self, surface: u64) -> Result<(), String>;

    /// Hancurkan surface EGL.
    fn destroy_surface(&self, surface: u64) -> Result<(), String>;

    /// Mengembalikan ID Bitmap GraphicsEngine yang terkait dengan surface EGL,
    /// atau None bila surface tidak ditemukan. Digunakan oleh resolver untuk
    /// menandai bitmap presentable (konten asli dari aplikasi native/GLES)
    /// agar window menampilkan konten APK, bukan placeholder hitam.
    fn surface_bitmap_id(&self, surface: u64) -> Option<u64>;
}

/// Keadaan jembatan EGL yang diamati oleh runtime.
#[derive(Debug, Clone, Default)]
pub struct EglState {
    /// Apakah EGL telah diinisialisasi.
    pub diinisialisasi: bool,
    /// Surface EGL yang aktif (id -> ukuran).
    pub surface: std::collections::HashMap<u64, (u32, u32)>,
    /// ID surface yang saat ini di-bind sebagai target rendering.
    pub surface_terbind: Option<u64>,
    /// Jumlah kali `swap_buffers` dipanggil.
    pub swap_count: u64,
    /// Bitmap terakhir yang berhasil disajikan ke window host, bila ada.
    pub last_presented_bitmap: Option<Bitmap>,
    /// Warna clear terakhir yang diatur melalui `glClearColor` (RGBA).
    pub warna_clear: [f32; 4],
    /// Viewport terakhir yang diatur melalui `glViewport` (x, y, lebar, tinggi).
    pub viewport: [i32; 4],
}
