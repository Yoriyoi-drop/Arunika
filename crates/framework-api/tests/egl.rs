//! Tes integrasi jembatan EGL (OpenGL ES) melalui AndroidNativeMethods.
//!
//! Memverifikasi bahwa `set_egl_bridge`, `egl_swap_buffers`, dan `egl_state`
//! berfungsi bersama pada model JNI, bukan hanya pada implementasi host.

use arunika_framework_api::AndroidNativeMethods;
use arunika_framework_api::native::egl::EglBridge;
use std::sync::{Arc, Mutex};

/// Mock jembatan EGL untuk pengujian model JNI.
struct MockEglBridge {
    swap_count: Mutex<u64>,
    surface_terbind: Mutex<Option<u64>>,
    last_surface: Mutex<Option<u64>>,
}

impl MockEglBridge {
    fn baru() -> Self {
        Self {
            swap_count: Mutex::new(0),
            surface_terbind: Mutex::new(None),
            last_surface: Mutex::new(None),
        }
    }
}

impl EglBridge for MockEglBridge {
    fn nama(&self) -> &str {
        "mock-gles"
    }

    fn siap(&self) -> bool {
        true
    }

    fn create_window_surface(&self, _lebar: u32, _tinggi: u32) -> Result<u64, String> {
        Ok(1)
    }

    fn egl_make_current(&self, surface: u64) -> Result<(), String> {
        *self.surface_terbind.lock().expect("kunci surface terbind") = Some(surface);
        *self.last_surface.lock().expect("kunci last surface") = Some(surface);
        Ok(())
    }

    fn gl_clear_color(&self, _r: f32, _g: f32, _b: f32, _a: f32) -> Result<(), String> {
        Ok(())
    }

    fn gl_clear(&self) -> Result<(), String> {
        Ok(())
    }

    fn gl_viewport(&self, _x: i32, _y: i32, _lebar: i32, _tinggi: i32) -> Result<(), String> {
        Ok(())
    }

    fn gl_draw_arrays(&self, _mode: i32, _first: i32, _count: i32) -> Result<(), String> {
        Ok(())
    }

    fn gl_draw_elements(
        &self,
        _mode: i32,
        _count: i32,
        _indices_type: i32,
        _offset: i32,
    ) -> Result<(), String> {
        Ok(())
    }

    fn swap_buffers(&self, surface: u64) -> Result<(), String> {
        *self.swap_count.lock().expect("kunci hitung swap") += 1;
        *self.surface_terbind.lock().expect("kunci surface terbind") = Some(surface);
        Ok(())
    }

    fn destroy_surface(&self, _surface: u64) -> Result<(), String> {
        Ok(())
    }

    fn surface_bitmap_id(&self, _surface: u64) -> Option<u64> {
        None
    }
}

#[test]
fn egl_state_diperbarui_setelah_swap_buffers() {
    let mut resolver = AndroidNativeMethods::new();
    let bridge = Arc::new(Mutex::new(MockEglBridge::baru()));
    resolver.set_egl_bridge(bridge.clone());

    // Sebelum swap: state default.
    let state_sebelum = resolver.egl_state();
    assert_eq!(state_sebelum.swap_count, 0);
    assert_eq!(state_sebelum.surface_terbind, None);

    // Panggil egl_swap_buffers pada surface 7.
    let result = resolver.egl_swap_buffers(7);
    assert!(
        result.is_ok(),
        "egl_swap_buffers harus berhasil: {:?}",
        result
    );

    // State harus diperbarui.
    let state_setelah = resolver.egl_state();
    assert_eq!(
        state_setelah.swap_count, 1,
        "swap_count harus bertambah menjadi 1"
    );
    assert_eq!(
        state_setelah.surface_terbind,
        Some(7),
        "surface_terbind harus menjadi Some(7)"
    );

    // Mock bridge juga tercatat.
    assert_eq!(
        *bridge
            .lock()
            .expect("kunci mock")
            .swap_count
            .lock()
            .expect("kunci hitung swap"),
        1
    );
    assert_eq!(
        *bridge
            .lock()
            .expect("kunci mock")
            .surface_terbind
            .lock()
            .expect("kunci surface terbind"),
        Some(7)
    );
}

#[test]
fn egl_state_default_saat_belum_ada_bridge() {
    let resolver = AndroidNativeMethods::new();
    let state = resolver.egl_state();
    assert_eq!(state.swap_count, 0);
    assert_eq!(state.surface_terbind, None);
    assert!(!state.diinisialisasi);
}
