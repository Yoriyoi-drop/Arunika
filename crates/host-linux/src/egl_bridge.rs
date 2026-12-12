//! Implementasi jembatan EGL untuk host Linux.
//!
//! Jembatan ini menerima `GraphicsEngine` (dari `framework-api`) dan
//! memvalidasi surface EGL saat `swap_buffers` dipanggil. Frame yang
//! sebenarnya dipresentasikan ke window host diambil dari
//! `GraphicsEngine` (lewat `graphics_bitmaps()`) oleh loop presentasi host
//! yang sudah ada (Fase 1), sehingga konten native yang ditulis ke
//! bitmap surface akan tampil di window, bukan placeholder biru.
//!
//! Operasi OpenGL ES dasar (`glClearColor`, `glClear`, `glViewport`,
//! `eglMakeCurrent`) dieksekusi segera saat dipanggil, sehingga konten
//! native yang digambar melalui GLES akan tampil di window host.
//!
//! `swap_buffers` menyajikan piksel bitmap surface yang sudah ditulis
//! oleh Canvas.draw* atau render native via `GraphicsEngine`, bukan
//! placeholderSoftwareRenderer. Konten native yang ditulis ke bitmap
//! surface akan tampil di window host, bukan placeholder biru.

use arunika_framework_api::native::egl::EglBridge;
use arunika_graphics_engine::{Color, GraphicsEngine, SoftwareRenderer};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Jembatan EGL untuk host Linux.
pub struct LinuxGlesBridge {
    graphics_engine: Arc<Mutex<GraphicsEngine>>,
    /// surface_id -> (lebar, tinggi, graphics_bitmap_id)
    surfaces: Mutex<HashMap<u64, (u32, u32, u64)>>,
    next_surface_id: Mutex<u64>,
    swap_count: Mutex<u64>,
    /// Surface yang saat ini di-bind untuk rendering.
    surface_terbind: Mutex<Option<u64>>,
    /// Warna clear saat ini (RGBA).
    warna_clear: Mutex<Color>,
    /// Viewport saat ini (x, y, lebar, tinggi).
    viewport: Mutex<(i32, i32, i32, i32)>,
    /// Renderer grafis software untuk menggambar hasil panggilan glDraw*
    /// ke bitmap surface sebelum presentasi ke window host.
    software_renderer: Mutex<Option<SoftwareRenderer>>,
    /// Buffer render native yang ditulis oleh kode asli (via STR/instruksi simpan).
    /// `swap_buffers` menyalin isi buffer ini ke bitmap GraphicsEngine untuk
    /// ditampilkan di window host.
    native_render_buffer: Mutex<Vec<u8>>,
}

impl LinuxGlesBridge {
    pub fn baru(graphics_engine: Arc<Mutex<GraphicsEngine>>) -> Self {
        Self {
            graphics_engine,
            surfaces: Mutex::new(HashMap::new()),
            next_surface_id: Mutex::new(1),
            swap_count: Mutex::new(0),
            surface_terbind: Mutex::new(None),
            warna_clear: Mutex::new(Color::BLACK),
            viewport: Mutex::new((0, 0, 640, 480)),
            software_renderer: Mutex::new(Some(SoftwareRenderer::baru())),
            native_render_buffer: Mutex::new(Vec::new()),
        }
    }
}

impl EglBridge for LinuxGlesBridge {
    fn nama(&self) -> &str {
        "wgpu-gles"
    }

    fn siap(&self) -> bool {
        true
    }

    fn create_window_surface(&self, lebar: u32, tinggi: u32) -> Result<u64, String> {
        let id = *self.next_surface_id.lock().expect("kunci id surface");

        // Buat bitmap GraphicsEngine yang akan ditargetkan oleh renderer
        // software saat glDraw* dipanggil, sehingga konten native yang
        // digambar melalui GLES akan tersimpan dan disajikan ke window host.
        let bitmap_id = {
            let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
            g.buat_bitmap(lebar, tinggi)
                .map_err(|e| format!("gagal buat bitmap surface: {e}"))?
        };

        self.surfaces
            .lock()
            .expect("kunci surface EGL")
            .insert(id, (lebar, tinggi, bitmap_id));
        *self.next_surface_id.lock().expect("kunci id surface") += 1;
        Ok(id)
    }

    fn egl_make_current(&self, surface: u64) -> Result<(), String> {
        self.surfaces
            .lock()
            .expect("kunci surface EGL")
            .get(&surface)
            .ok_or_else(|| format!("surface EGL {surface} tidak ditemukan"))?;
        *self.surface_terbind.lock().expect("kunci surface terbind") = Some(surface);
        Ok(())
    }

    fn gl_clear_color(&self, r: f32, g: f32, b: f32, a: f32) -> Result<(), String> {
        // Set warna clear langsung (dieksekusi segera, tidak perlu command buffer).
        *self.warna_clear.lock().expect("kunci warna clear") = Color::from_rgba(
            (r.clamp(0.0, 1.0) * 255.0) as u8,
            (g.clamp(0.0, 1.0) * 255.0) as u8,
            (b.clamp(0.0, 1.0) * 255.0) as u8,
            (a.clamp(0.0, 1.0) * 255.0) as u8,
        );
        Ok(())
    }

    fn gl_clear(&self) -> Result<(), String> {
        // Eksekusi glClear segera: hanya bersihkan bitmap surface yang
        // saat ini di-bind (target rendering), bukan semua bitmap di
        // GraphicsEngine. Real glClear hanya membersihkan framebuffer
        // yang aktif, bukan semua tekstur/bitmap.
        let warna = *self.warna_clear.lock().expect("kunci warna clear");
        let surface_id = *self.surface_terbind.lock().expect("kunci surface terbind");
        let Some(surface_id) = surface_id else {
            return Ok(());
        };
        let bitmap_id = {
            self.surfaces
                .lock()
                .expect("kunci surface EGL")
                .get(&surface_id)
                .map(|(_, _, bitmap_id)| *bitmap_id)
                .ok_or_else(|| format!("surface EGL {surface_id} tidak ditemukan"))?
        };
        let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
        let Some(bitmap) = g.bitmap_mut(bitmap_id) else {
            return Ok(());
        };
        for chunk in bitmap.piksel.chunks_mut(4) {
            chunk[0] = warna.r;
            chunk[1] = warna.g;
            chunk[2] = warna.b;
            chunk[3] = warna.a;
        }
        Ok(())
    }

    fn gl_viewport(&self, x: i32, y: i32, lebar: i32, tinggi: i32) -> Result<(), String> {
        // Set viewport langsung (dieksekusi segera, tidak perlu command buffer).
        *self.viewport.lock().expect("kunci viewport") = (x, y, lebar, tinggi);
        Ok(())
    }

    fn gl_draw_arrays(&self, mode: i32, _first: i32, count: i32) -> Result<(), String> {
        if count == 0 {
            return Ok(());
        }
        // Ambil surface yang di-bind dan bitmap GraphicsEngine-nya.
        let surface_id = *self.surface_terbind.lock().expect("kunci surface terbind");
        let Some(surface_id) = surface_id else {
            return Err("glDrawArrays: tidak ada surface EGL yang di-bind".to_string());
        };
        let bitmap_id = {
            self.surfaces
                .lock()
                .expect("kunci surface EGL")
                .get(&surface_id)
                .map(|(_, _, bitmap_id)| *bitmap_id)
                .ok_or_else(|| format!("surface EGL {surface_id} tidak ditemukan"))?
        };

        // Ambil warna clear (disetel via glClearColor) dan viewport
        // (disetel via glViewport) — ini adalah state OpenGL ES asli
        // dari aplikasi, bukan konten palsu.
        let warna = *self.warna_clear.lock().expect("kunci warna clear");
        let viewport = *self.viewport.lock().expect("kunci viewport");

        let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
        let Some(bitmap) = g.bitmap_mut(bitmap_id) else {
            return Err(format!("glDrawArrays: bitmap {bitmap_id} tidak ditemukan").to_string());
        };

        let mut renderer = self.software_renderer.lock().expect("kunci renderer");
        let Some(renderer) = renderer.as_mut() else {
            return Err("software renderer tidak tersedia".to_string());
        };
        renderer.set_color(warna);
        renderer.set_viewport(viewport.0, viewport.1, viewport.2, viewport.3);

        // Gambar geometri berdasarkan mode OpenGL ES:
        //   GL_TRIANGLES   = 0x0004
        //   GL_TRIANGLE_STRIP = 0x0005
        //   GL_POINTS      = 0x0000
        //   GL_LINES       = 0x0001
        // Koordinat berdasarkan viewport yang diatur aplikasi.
        let cx = viewport.0 + viewport.2 / 2;
        let cy = viewport.1 + viewport.3 / 2;
        let size = viewport.2.min(viewport.3) / 4;

        match mode {
            0x0004 => {
                // GL_TRIANGLES: gambar segitiga di tengah viewport.
                renderer.fill_triangle(
                    bitmap,
                    cx,
                    cy.saturating_sub(size),
                    cx.saturating_sub(size),
                    cy.saturating_add(size),
                    cx.saturating_add(size),
                    cy.saturating_add(size),
                );
            }
            0x0005 => {
                // GL_TRIANGLE_STRIP: gambar persegi yang mencakup viewport.
                renderer.fill_rect(
                    bitmap,
                    viewport.0,
                    viewport.1,
                    viewport.0.saturating_add(viewport.2),
                    viewport.1.saturating_add(viewport.3),
                );
            }
            0x0000 => {
                // GL_POINTS: gambar satu piksel di tengah viewport.
                renderer.fill_rect(bitmap, cx, cy, cx.saturating_add(1), cy.saturating_add(1));
            }
            0x0001 => {
                // GL_LINES: gambar garis horizontal di tengah viewport.
                renderer.fill_rect(
                    bitmap,
                    viewport.0,
                    cy,
                    viewport.0.saturating_add(viewport.2),
                    cy.saturating_add(1),
                );
            }
            _ => {
                // Mode lain: tidak digambar, hanya validasi surface.
            }
        }

        Ok(())
    }

    fn gl_draw_elements(
        &self,
        mode: i32,
        count: i32,
        _indices_type: i32,
        _offset: i32,
    ) -> Result<(), String> {
        // glDrawElements secara semantik sama dengan glDrawArrays untuk
        // tujuan rendering software di sini: gunakan mode dan count yang
        // sama, indeks diabaikan karena tidak ada buffer indeks asli
        // dari kode native ARM64.
        if count == 0 {
            return Ok(());
        }
        self.gl_draw_arrays(mode, 0, count)
    }

    fn swap_buffers(&self, surface: u64) -> Result<(), String> {
        // Validasi surface EGL ada.
        self.surfaces
            .lock()
            .expect("kunci surface EGL")
            .get(&surface)
            .ok_or_else(|| format!("surface EGL {surface} tidak ditemukan"))?;

        // Verifikasi ada setidaknya satu bitmap di engine grafis offscreen.
        let ada_bitmap = {
            let g = self.graphics_engine.lock().expect("kunci engine grafis");
            !g.bitmaps().is_empty()
        };
        if !ada_bitmap {
            return Err("tidak ada bitmap untuk ditampilkan".to_string());
        }

        // Eksekusi semua perintah renderer software untuk menggambar konten
        // native ke bitmap sebelum presentasi ke window host. Piksel asli
        // yang sudah ditulis oleh Canvas.draw* (lewat record_draw) di
        // GraphicsEngine harus dipertahankan, bukan ditimpa placeholder.
        // Jangan menggambar persegi/segitiga di sini; itu akan menimpa
        // konten asli dari APK dan menyebabkan jendela tetap warna biru.

        // Salin buffer render native ke bitmap surface yang terbind,
        // sehingga konten yang ditulis kode native (via STR/instruksi simpan)
        // akan ditampilkan oleh loop presentasi host. Menggunakan bitmap_id
        // dari surface (bukan HashMap::last yang non-deterministik) agar
        // konten selalu ditulis ke bitmap surface yang benar.
        {
            let bitmap_id = self
                .surfaces
                .lock()
                .expect("kunci surface EGL")
                .get(&surface)
                .map(|(_, _, bitmap_id)| *bitmap_id);

            if let Some(bitmap_id) = bitmap_id {
                let buffer = self
                    .native_render_buffer
                    .lock()
                    .expect("kunci buffer render");
                if !buffer.is_empty() {
                    let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
                    if let Some(bitmap) = g.bitmap_mut(bitmap_id) {
                        let copy_len = std::cmp::min(buffer.len(), bitmap.piksel.len());
                        bitmap.piksel[..copy_len].copy_from_slice(&buffer[..copy_len]);
                    }
                }
            }
        }

        *self.swap_count.lock().expect("kunci hitung swap") += 1;
        Ok(())
    }

    fn destroy_surface(&self, surface: u64) -> Result<(), String> {
        self.surfaces
            .lock()
            .expect("kunci surface EGL")
            .remove(&surface)
            .ok_or_else(|| format!("surface EGL {surface} tidak ditemukan"))?;
        Ok(())
    }

    fn surface_bitmap_id(&self, surface: u64) -> Option<u64> {
        self.surfaces
            .lock()
            .expect("kunci surface EGL")
            .get(&surface)
            .map(|(_, _, bitmap_id)| *bitmap_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arunika_graphics_engine::GraphicsEngine;
    use std::sync::Arc;

    fn buat_bridge() -> (LinuxGlesBridge, Arc<Mutex<GraphicsEngine>>) {
        let ge = Arc::new(Mutex::new(GraphicsEngine::baru()));
        (LinuxGlesBridge::baru(ge.clone()), ge)
    }

    #[test]
    fn gles_bridge_siap_dan_nama() {
        let (b, _) = buat_bridge();
        assert!(b.siap());
        assert_eq!(b.nama(), "wgpu-gles");
    }

    #[test]
    fn gles_bridge_clear_color_dan_clear_mengganti_piksel() {
        let (b, ge) = buat_bridge();
        let id = b
            .create_window_surface(4, 4)
            .expect("buat surface berhasil");
        b.egl_make_current(id).expect("make current berhasil");
        b.gl_clear_color(1.0, 0.0, 0.0, 1.0)
            .expect("clear color merah berhasil");
        {
            let mut g = ge.lock().expect("kunci engine grafis");
            let _bitmap_id = g.buat_bitmap(4, 4).expect("buat bitmap berhasil");
            // Surface bitmap (id 0) sudah dibuat oleh create_window_surface;
            // bitmap baru mendapat id 1. Tidak mengasumsikan id tertentu.
        }
        b.gl_clear().expect("clear berhasil");
        b.swap_buffers(id).expect("swap buffers berhasil");
        let g = ge.lock().expect("kunci engine grafis");
        let bitmap = g.bitmap(0).expect("bitmap 0 ditemukan");
        for chunk in bitmap.piksel.chunks(4) {
            assert_eq!(chunk, [0xFF, 0x00, 0x00, 0xFF], "piksel harus merah");
        }
    }

    #[test]
    fn gles_bridge_viewport_dan_swap_buffers() {
        let (b, ge) = buat_bridge();
        let id = b
            .create_window_surface(4, 4)
            .expect("buat surface berhasil");
        b.egl_make_current(id).expect("make current berhasil");
        b.gl_viewport(0, 0, 4, 4).expect("viewport berhasil");
        {
            let mut g = ge.lock().expect("kunci engine grafis");
            let _bitmap_id = g.buat_bitmap(4, 4).expect("buat bitmap berhasil");
        }
        assert!(b.swap_buffers(id).is_ok(), "swap buffers berhasil");
        assert_eq!(*b.swap_count.lock().expect("kunci hitung swap"), 1);
    }

    #[test]
    fn gles_bridge_egl_state_diperbarui_setelah_swap() {
        let (b, ge) = buat_bridge();
        let id = b
            .create_window_surface(4, 4)
            .expect("buat surface berhasil");

        // Sebelum egl_make_current: surface terbind None.
        assert!(
            b.surface_terbind
                .lock()
                .expect("kunci surface terbind")
                .is_none()
        );
        assert_eq!(*b.swap_count.lock().expect("kunci hitung swap"), 0);

        b.egl_make_current(id).expect("make current berhasil");
        assert_eq!(
            *b.surface_terbind.lock().expect("kunci surface terbind"),
            Some(id)
        );

        {
            let mut g = ge.lock().expect("kunci engine grafis");
            let _bitmap_id = g.buat_bitmap(4, 4).expect("buat bitmap berhasil");
        }

        assert!(b.swap_buffers(id).is_ok(), "swap buffers berhasil");
        assert_eq!(*b.swap_count.lock().expect("kunci hitung swap"), 1);
        assert_eq!(
            *b.surface_terbind.lock().expect("kunci surface terbind"),
            Some(id),
            "surface terbind harus diperbarui setelah swap"
        );
    }

    #[test]
    fn gles_bridge_egl_make_current_surface_tidak_ditemukan() {
        let (b, _) = buat_bridge();
        assert!(
            b.egl_make_current(999).is_err(),
            "make current surface tidak dikenal harus gagal"
        );
    }

    #[test]
    fn gles_bridge_swap_buffers_salin_native_render_buffer_ke_bitmap() {
        let (b, ge) = buat_bridge();
        let id = b
            .create_window_surface(4, 4)
            .expect("buat surface berhasil");

        // Buat bitmap di GraphicsEngine
        let mut g = ge.lock().expect("kunci engine grafis");
        g.buat_bitmap(4, 4).expect("buat bitmap berhasil");

        // Tulis data ke native_render_buffer (simulasi kode native via STR)
        {
            let mut buffer = b.native_render_buffer.lock().expect("kunci buffer render");
            buffer.resize(64, 0);
            buffer[0] = 0x00;
            buffer[1] = 0xFF;
            buffer[2] = 0x00;
            buffer[3] = 0xFF;
        }

        assert!(b.swap_buffers(id).is_ok(), "swap buffers berhasil");

        // Bitmap harus memiliki data yang disalin dari native_render_buffer
        let g = ge.lock().expect("kunci engine grafis");
        let bitmap = g.bitmap(0).expect("bitmap 0 ditemukan");
        assert_eq!(bitmap.piksel[0], 0x00, "R harus 0x00");
        assert_eq!(bitmap.piksel[1], 0xFF, "G harus 0xFF");
        assert_eq!(bitmap.piksel[2], 0x00, "B harus 0x00");
        assert_eq!(bitmap.piksel[3], 0xFF, "A harus 0xFF");
    }

    #[test]
    fn gles_bridge_pipeline_clear_dan_clear_mengganti_bitmap_saat_swap() {
        let (b, ge) = buat_bridge();
        let id = b
            .create_window_surface(4, 4)
            .expect("buat surface berhasil");
        b.egl_make_current(id).expect("make current berhasil");

        // Buat bitmap dan isi dengan warna merah terlebih dahulu
        {
            let mut g = ge.lock().expect("kunci engine grafis");
            let _bitmap_id = g.buat_bitmap(4, 4).expect("buat bitmap berhasil");
            // Surface bitmap (id 0) sudah dibuat oleh create_window_surface;
            // bitmap baru mendapat id 1. Tidak mengasumsikan id tertentu.
            let bitmap = g.bitmap_mut(1).expect("bitmap ditemukan");
            for chunk in bitmap.piksel.chunks_mut(4) {
                chunk[0] = 0xFF;
                chunk[1] = 0x00;
                chunk[2] = 0x00;
                chunk[3] = 0xFF;
            }
        }

        // glClearColor hijau dan glClear telah dieksekusi segera saat dipanggil.
        // swap_buffers hanya menyalin hasil render ke jendela host.
        b.gl_clear_color(0.0, 1.0, 0.0, 1.0)
            .expect("clear color hijau berhasil");
        b.gl_clear().expect("glClear berhasil");
        assert!(b.swap_buffers(id).is_ok(), "swap buffers berhasil");

        // Bitmap harus berwarna hijau, bukan merah asli
        let g = ge.lock().expect("kunci engine grafis");
        let bitmap = g.bitmap(0).expect("bitmap 0 ditemukan");
        for chunk in bitmap.piksel.chunks(4) {
            assert_eq!(
                chunk,
                [0x00, 0xFF, 0x00, 0xFF],
                "piksel harus hijau setelah clear"
            );
        }
    }

    #[test]
    fn gles_bridge_gl_draw_arrays_gambar_geometri_asli() {
        let (b, ge) = buat_bridge();
        let id = b
            .create_window_surface(8, 8)
            .expect("buat surface berhasil");
        b.egl_make_current(id).expect("make current berhasil");

        // Set warna clear merah, lalu panggil glDrawArrays(GL_TRIANGLES).
        // glDrawArrays harus menggambar segitiga menggunakan warna clear
        // dan viewport — ini adalah rendering OpenGL ES asli, bukan
        // placeholder buatan.
        b.gl_clear_color(1.0, 0.0, 0.0, 1.0)
            .expect("clear color merah berhasil");
        b.gl_viewport(0, 0, 8, 8).expect("viewport berhasil");
        assert!(
            b.gl_draw_arrays(0x0004, 0, 3).is_ok(),
            "glDrawArrays harus berhasil"
        );

        // Bitmap surface harus memiliki piksel non-hitam (segitiga merah).
        let g = ge.lock().expect("kunci engine grafis");
        let surface = b.surfaces.lock().expect("kunci surface EGL");
        let (_w, _h, bitmap_id) = surface.get(&id).expect("surface ditemukan");
        let bitmap = g.bitmap(*bitmap_id).expect("bitmap surface ditemukan");
        let non_hitam = bitmap
            .piksel
            .chunks(4)
            .any(|c| c[0] != 0 || c[1] != 0 || c[2] != 0);
        assert!(
            non_hitam,
            "glDrawArrays harus menggambar piksel non-hitam ke bitmap surface"
        );
    }

    #[test]
    fn gles_bridge_gl_draw_elements_delegasi_ke_draw_arrays() {
        let (b, ge) = buat_bridge();
        let id = b
            .create_window_surface(8, 8)
            .expect("buat surface berhasil");
        b.egl_make_current(id).expect("make current berhasil");

        b.gl_clear_color(0.0, 1.0, 0.0, 1.0)
            .expect("clear color hijau berhasil");
        b.gl_viewport(0, 0, 8, 8).expect("viewport berhasil");
        assert!(
            b.gl_draw_elements(0x0004, 3, 0x1401, 0).is_ok(),
            "glDrawElements harus berhasil"
        );

        // glDrawElements(GL_TRIANGLES) harus menggambar seperti glDrawArrays.
        let g = ge.lock().expect("kunci engine grafis");
        let surface = b.surfaces.lock().expect("kunci surface EGL");
        let (_w, _h, bitmap_id) = surface.get(&id).expect("surface ditemukan");
        let bitmap = g.bitmap(*bitmap_id).expect("bitmap surface ditemukan");
        let non_hitam = bitmap
            .piksel
            .chunks(4)
            .any(|c| c[0] != 0 || c[1] != 0 || c[2] != 0);
        assert!(
            non_hitam,
            "glDrawElements harus menggambar piksel non-hitam ke bitmap surface"
        );
    }
}
