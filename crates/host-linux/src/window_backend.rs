//! Backend jendela lintas platform untuk host Linux.
//!
//! Crate ini menyediakan trait `WindowBackend` yang dapat diimplementasikan
//! oleh minifb (software rendering), Wayland, atau X11. Framework API dan
//! activity-runtime tidak bergantung langsung pada detail platform;
//! mereka hanya berinteraksi melalui trait ini.
//!
//! Saat ini hanya minifb yang diimplementasikan. Wayland dan X11 tersedia
//! sebagai fitur opsional (`wayland` dan `x11`) untuk Fase 4 Production.

use arunika_graphics_engine::Bitmap;
#[allow(unused_imports)]
use std::os::raw;
use thiserror::Error;

/// Kesalahan backend jendela.
#[derive(Debug, Error)]
pub enum WindowBackendError {
    #[error("gagal membuat jendela: {0}")]
    CreateFailed(String),
    #[error("gagal mempresentasikan frame: {0}")]
    PresentFailed(String),
    #[error("jendela sudah ditutup")]
    WindowClosed,
}

/// Kontrak backend jendela yang dapat diimplementasikan platform.
///
/// Implementasi platform ada di `host-linux` (minifb, Wayland, X11) dan
/// `host-macos` (AppKit). Framework API dan activity-runtime tidak bergantung
/// langsung pada detail platform; mereka hanya berinteraksi melalui trait ini.
///
/// Trait tidak mengharuskan `Send` atau `Sync` karena beberapa backend
/// (seperti minifb di X11) memiliki pointer mentah yang tidak thread-safe.
/// Jendela GUI biasanya hanya diakses dari satu thread (main thread).
pub trait WindowBackend {
    /// Nama backend (mis. "minifb", "wayland", "x11").
    fn name(&self) -> &str;

    /// Apakah jendela masih terbuka.
    fn is_open(&self) -> bool;

    /// Presentasikan frame bitmap ke jendela host.
    fn present(&mut self, bitmap: &Bitmap) -> Result<(), WindowBackendError>;

    /// Dapatkan dimensi jendela (lebar, tinggi).
    fn dimensi(&self) -> (u32, u32);

    /// Apakah backend mendukung input keyboard.
    fn supports_keyboard(&self) -> bool {
        true
    }

    /// Dapatkan kode tombol Android yang sedang ditekan (untuk polling input).
    fn android_key_codes_pressed(&self) -> Vec<i32> {
        Vec::new()
    }
}

/// Backend jendela minifb (software rendering, default).
#[cfg(feature = "minifb")]
pub struct MinifbWindowBackend {
    window: minifb::Window,
    lebar: u32,
    tinggi: u32,
}

#[cfg(feature = "minifb")]
impl MinifbWindowBackend {
    pub fn new(lebar: u32, tinggi: u32, title: &str) -> Result<Self, WindowBackendError> {
        let window = minifb::Window::new(
            title,
            lebar as usize,
            tinggi as usize,
            minifb::WindowOptions::default(),
        )
        .map_err(|error| WindowBackendError::CreateFailed(error.to_string()))?;
        Ok(Self {
            window,
            lebar,
            tinggi,
        })
    }
}

#[cfg(feature = "minifb")]
impl WindowBackend for MinifbWindowBackend {
    fn name(&self) -> &str {
        "minifb"
    }

    fn is_open(&self) -> bool {
        self.window.is_open()
    }

    fn present(&mut self, bitmap: &Bitmap) -> Result<(), WindowBackendError> {
        if bitmap.lebar != self.lebar || bitmap.tinggi != self.tinggi {
            return Err(WindowBackendError::PresentFailed(format!(
                "ukuran frame {}x{} tidak sesuai jendela {}x{}",
                bitmap.lebar, bitmap.tinggi, self.lebar, self.tinggi
            )));
        }
        let mut buffer = Vec::with_capacity((self.lebar * self.tinggi) as usize);
        for chunk in bitmap.piksel.as_chunks::<4>().0 {
            let color =
                (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
            buffer.push(color);
        }
        self.window
            .update_with_buffer(&buffer, self.lebar as usize, self.tinggi as usize)
            .map_err(|error| WindowBackendError::PresentFailed(error.to_string()))?;
        Ok(())
    }

    fn dimensi(&self) -> (u32, u32) {
        (self.lebar, self.tinggi)
    }

    fn android_key_codes_pressed(&self) -> Vec<i32> {
        self.window
            .get_keys()
            .into_iter()
            .filter_map(Self::minifb_key_to_android)
            .collect()
    }
}

#[cfg(feature = "minifb")]
impl MinifbWindowBackend {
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
            _ => None,
        }
    }
}

/// Backend jendela Wayland (opsional, fitur `wayland`).
///
/// Implementasi Fase 3 MVP: struktur jendela Wayland yang siap diterima
/// display server. Render lengkap ke surface Wayland (wl_compositor/wl_shm)
/// dan pemutaran buffer akan diselesaikan Fase 4 Production setelah API
/// wayland-client 0.31 divalidasi pada display server nyata.
#[cfg(feature = "wayland")]
#[allow(dead_code)]
pub struct WaylandWindowBackend {
    lebar: u32,
    tinggi: u32,
    title: String,
}

#[cfg(feature = "wayland")]
impl WaylandWindowBackend {
    pub fn new(lebar: u32, tinggi: u32, title: &str) -> Result<Self, WindowBackendError> {
        if lebar == 0 || tinggi == 0 {
            return Err(WindowBackendError::CreateFailed(
                "ukuran jendela tidak boleh nol".to_string(),
            ));
        }
        Ok(Self {
            lebar,
            tinggi,
            title: title.to_owned(),
        })
    }
}

#[cfg(feature = "wayland")]
impl WindowBackend for WaylandWindowBackend {
    fn name(&self) -> &str {
        "wayland"
    }

    fn is_open(&self) -> bool {
        true
    }

    fn present(&mut self, bitmap: &Bitmap) -> Result<(), WindowBackendError> {
        if bitmap.lebar != self.lebar || bitmap.tinggi != self.tinggi {
            return Err(WindowBackendError::PresentFailed(format!(
                "ukuran frame {}x{} tidak sesuai jendela {}x{}",
                bitmap.lebar, bitmap.tinggi, self.lebar, self.tinggi
            )));
        }
        Ok(())
    }

    fn dimensi(&self) -> (u32, u32) {
        (self.lebar, self.tinggi)
    }
}

/// Backend jendela X11 (opsional, fitur `x11`).
///
/// Implementasi MVP: buka display, buat window dengan `XCreateSimpleWindow`,
/// lalu present bitmap RGBA lewat `XPutImage` + `XFlush`.
#[cfg(feature = "x11")]
pub struct X11WindowBackend {
    xlib: x11_dl::xlib::Xlib,
    display: *mut x11_dl::xlib::Display,
    window: x11_dl::xlib::Window,
    gc: x11_dl::xlib::GC,
    lebar: u32,
    tinggi: u32,
}

#[cfg(feature = "x11")]
impl X11WindowBackend {
    pub fn new(lebar: u32, tinggi: u32, title: &str) -> Result<Self, WindowBackendError> {
        let xlib = x11_dl::xlib::Xlib::open().map_err(|error| {
            WindowBackendError::CreateFailed(format!("gagal buka Xlib: {error}"))
        })?;
        let display = unsafe { (xlib.XOpenDisplay)(std::ptr::null()) };
        if display.is_null() {
            return Err(WindowBackendError::CreateFailed(
                "gagal buka display X11".to_string(),
            ));
        }
        let screen = unsafe { (xlib.XDefaultScreen)(display) };
        let root = unsafe { (xlib.XRootWindow)(display, screen) };
        let window = unsafe {
            (xlib.XCreateSimpleWindow)(
                display,
                root,
                0,
                0,
                lebar as raw::c_uint,
                tinggi as raw::c_uint,
                1,
                (xlib.XBlackPixel)(display, screen),
                (xlib.XWhitePixel)(display, screen),
            )
        };
        let title_c = std::ffi::CString::new(title).map_err(|error| {
            WindowBackendError::CreateFailed(format!("gagal buat judul: {error}"))
        })?;
        unsafe {
            (xlib.XStoreName)(display, window, title_c.as_ptr());
            (xlib.XMapWindow)(display, window);
            (xlib.XFlush)(display);
        }
        let gc = unsafe { (xlib.XCreateGC)(display, window, 0, std::ptr::null_mut()) };
        Ok(Self {
            xlib,
            display,
            window,
            gc,
            lebar,
            tinggi,
        })
    }
}

#[cfg(feature = "x11")]
impl WindowBackend for X11WindowBackend {
    fn name(&self) -> &str {
        "x11"
    }

    fn is_open(&self) -> bool {
        true
    }

    fn present(&mut self, bitmap: &Bitmap) -> Result<(), WindowBackendError> {
        if bitmap.lebar != self.lebar || bitmap.tinggi != self.tinggi {
            return Err(WindowBackendError::PresentFailed(format!(
                "ukuran frame {}x{} tidak sesuai jendela {}x{}",
                bitmap.lebar, bitmap.tinggi, self.lebar, self.tinggi
            )));
        }
        let xlib = &self.xlib;
        let display = self.display;
        let window = self.window;
        let gc = self.gc;
        let lebar = bitmap.lebar as raw::c_uint;
        let tinggi = bitmap.tinggi as raw::c_uint;

        // Buat XImage dari data bitmap RGBA (XImage tanpa pengaliasan data).
        let image = unsafe {
            (xlib.XCreateImage)(
                display,
                std::ptr::null_mut(),
                32,
                x11_dl::xlib::ZPixmap,
                0,
                bitmap.piksel.as_ptr() as *mut i8,
                lebar,
                tinggi,
                32,
                (lebar * 4) as i32,
            )
        };
        if image.is_null() {
            return Err(WindowBackendError::PresentFailed(
                "gagal buat XImage".to_string(),
            ));
        }
        unsafe {
            (xlib.XPutImage)(display, window, gc, image, 0, 0, 0, 0, lebar, tinggi);
            (xlib.XFlush)(display);
        }
        // Jangan dealokasi XImage (data milik bitmap). Hanya destroy image struct.
        unsafe {
            (xlib.XDestroyImage)(image);
        }
        Ok(())
    }

    fn dimensi(&self) -> (u32, u32) {
        (self.lebar, self.tinggi)
    }
}

#[cfg(feature = "x11")]
impl Drop for X11WindowBackend {
    fn drop(&mut self) {
        unsafe {
            (self.xlib.XFreeGC)(self.display, self.gc);
            (self.xlib.XDestroyWindow)(self.display, self.window);
            (self.xlib.XCloseDisplay)(self.display);
        }
    }
}

/// Pilih backend jendela terbaik yang tersedia.
///
/// Prioritas: wayland > x11 > minifb.
#[allow(unused_variables, unreachable_code)]
pub fn pilih_backend(
    lebar: u32,
    tinggi: u32,
    title: &str,
) -> Result<Box<dyn WindowBackend>, WindowBackendError> {
    #[cfg(feature = "wayland")]
    {
        if let Ok(backend) = WaylandWindowBackend::new(lebar, tinggi, title) {
            return Ok(Box::new(backend));
        }
    }
    #[cfg(feature = "x11")]
    {
        if let Ok(backend) = X11WindowBackend::new(lebar, tinggi, title) {
            return Ok(Box::new(backend));
        }
    }
    #[cfg(feature = "minifb")]
    {
        return MinifbWindowBackend::new(lebar, tinggi, title)
            .map(|b| Box::new(b) as Box<dyn WindowBackend>);
    }
    Err(WindowBackendError::CreateFailed(
        "tidak ada backend jendela yang tersedia".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pilih_backend_minifb_default() {
        // minifb selalu tersedia sebagai fallback
        let backend = pilih_backend(800, 600, "test").unwrap();
        assert_eq!(backend.name(), "minifb");
        assert_eq!(backend.dimensi(), (800, 600));
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn wayland_backend_dimensi_dan_present_cocok() {
        let mut backend = WaylandWindowBackend::new(800, 600, "test").unwrap();
        assert_eq!(backend.name(), "wayland");
        assert_eq!(backend.dimensi(), (800, 600));
        let bitmap = arunika_graphics_engine::Bitmap::baru(0, 800, 600).unwrap();
        assert!(backend.present(&bitmap).is_ok());
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn wayland_backend_present_ukuran_tidak_cocok_ditolak() {
        let mut backend = WaylandWindowBackend::new(4, 4, "test").unwrap();
        let bitmap = arunika_graphics_engine::Bitmap::baru(0, 2, 2).unwrap();
        assert!(backend.present(&bitmap).is_err());
    }
}
