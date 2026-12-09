//! Mesin grafis untuk fase 3 MVP.
//!
//! Crate ini menyediakan model domain grafis Android (Canvas, Bitmap, Paint,
//! warna) dan operasi rendering dasar ke framebuffer memori. Ia adalah crate
//! domain — tidak bergantung pada host platform dan tidak melakukan render
//! ke layar nyata. Integrasi grafis host (Wayland/X11, GLES/Vulkan, Metal)
//! dilakukan melalui `host-linux`/`host-macos` dan masih belum tersedia.
//!
//! Semua operasi gambar merekam ke `Bitmap` di memori, mirip jendela
//! offscreen fase 1.
//!
//! Backend presentasi (wgpu/CUDA/CPU) didefinisikan di `renderer` dan
//! diimplementasikan per platform di `host-linux`.

mod renderer;
pub use renderer::{
    Backend, CpuRenderer, GpuVendor, Renderer, RendererError, RendererSelection,
    deteksi_gpu_vendor, urutan_prioritas,
};

use serde::Serialize;
use thiserror::Error;

/// Kesalahan mesin grafis.
#[derive(Debug, Error)]
pub enum GraphicsError {
    #[error("bitmap tidak ditemukan: {0}")]
    BitmapNotFound(u64),
    #[error("ukuran bitmap tidak valid: {lebar}x{tinggi}")]
    InvalidSize { lebar: u32, tinggi: u32 },
    #[error("persegi panjang di luar batas bitmap: {kiri},{atas} {kanan}x{bawah}")]
    RectOutOfBounds {
        kiri: i32,
        atas: i32,
        kanan: i32,
        bawah: i32,
    },
    #[error("warna tidak valid: {0}")]
    InvalidColor(String),
}

/// Warna RGBA 32-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    pub const BLACK: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    pub const WHITE: Color = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    pub const RED: Color = Color {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    };
    pub const GREEN: Color = Color {
        r: 0,
        g: 255,
        b: 0,
        a: 255,
    };
    pub const BLUE: Color = Color {
        r: 0,
        g: 0,
        b: 255,
        a: 255,
    };

    pub fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_argb(argb: u32) -> Self {
        Self {
            a: (argb >> 24) as u8,
            r: (argb >> 16) as u8,
            g: (argb >> 8) as u8,
            b: argb as u8,
        }
    }

    pub fn to_argb(self) -> u32 {
        (self.a as u32) << 24 | (self.r as u32) << 16 | (self.g as u32) << 8 | self.b as u32
    }
}

/// Gaya cat (paint).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PaintStyle {
    Fill,
    Stroke,
}

/// Cat untuk operasi gambar.
#[derive(Debug, Clone, Serialize)]
pub struct Paint {
    pub warna: Color,
    pub gaya: PaintStyle,
    pub lebar_garis: f32,
    pub anti_alias: bool,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            warna: Color::BLACK,
            gaya: PaintStyle::Fill,
            lebar_garis: 1.0,
            anti_alias: false,
        }
    }
}

impl Paint {
    pub fn baru() -> Self {
        Self::default()
    }

    pub fn dengan_warna(mut self, warna: Color) -> Self {
        self.warna = warna;
        self
    }

    pub fn dengan_gaya(mut self, gaya: PaintStyle) -> Self {
        self.gaya = gaya;
        self
    }
}

/// Bitmap RGBA di memori.
#[derive(Debug, Clone, Serialize)]
pub struct Bitmap {
    pub id: u64,
    pub lebar: u32,
    pub tinggi: u32,
    /// Piksel RGBA, panjang = lebar * tinggi * 4.
    pub piksel: Vec<u8>,
}

impl Bitmap {
    pub fn baru(id: u64, lebar: u32, tinggi: u32) -> Result<Self, GraphicsError> {
        if lebar == 0 || tinggi == 0 {
            return Err(GraphicsError::InvalidSize { lebar, tinggi });
        }
        let panjang = lebar
            .checked_mul(tinggi)
            .and_then(|p| p.checked_mul(4))
            .ok_or(GraphicsError::InvalidSize { lebar, tinggi })?;
        Ok(Self {
            id,
            lebar,
            tinggi,
            piksel: vec![0; panjang as usize],
        })
    }

    pub fn indeks_piksel(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.lebar || y >= self.tinggi {
            return None;
        }
        Some((y as usize * self.lebar as usize + x as usize) * 4)
    }

    pub fn atur_piksel(&mut self, x: u32, y: u32, warna: Color) -> Result<(), GraphicsError> {
        let i = self
            .indeks_piksel(x, y)
            .ok_or(GraphicsError::RectOutOfBounds {
                kiri: x as i32,
                atas: y as i32,
                kanan: x as i32 + 1,
                bawah: y as i32 + 1,
            })?;
        self.piksel[i] = warna.r;
        self.piksel[i + 1] = warna.g;
        self.piksel[i + 2] = warna.b;
        self.piksel[i + 3] = warna.a;
        Ok(())
    }

    pub fn baca_piksel(&self, x: u32, y: u32) -> Option<Color> {
        let i = self.indeks_piksel(x, y)?;
        Some(Color {
            r: self.piksel[i],
            g: self.piksel[i + 1],
            b: self.piksel[i + 2],
            a: self.piksel[i + 3],
        })
    }

    /// Buat Bitmap dari data PNG (RGBA).
    ///
    /// Mengembalikan `None` bila data tidak valid sebagai PNG atau tidak
    /// dapat didekode. Piksel PNG dikonversi ke RGBA 32-bit (format
    /// GraphicsEngine).
    pub fn from_png_bytes(data: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(data).ok()?;
        let rgba = img.to_rgba8();
        let (lebar, tinggi) = rgba.dimensions();
        let mut bitmap = Self::baru(0, lebar, tinggi).ok()?;
        bitmap.piksel = rgba.into_raw();
        Some(bitmap)
    }
}

/// Kanvas gambar yang menargetkan sebuah Bitmap.
#[derive(Debug, Clone, Serialize)]
pub struct Canvas {
    pub bitmap_id: u64,
}

impl Canvas {
    pub fn baru(bitmap_id: u64) -> Self {
        Self { bitmap_id }
    }
}

/// Mesin grafis yang mengelola kumpulan Bitmap dan Canvas.
#[derive(Debug, Clone, Serialize, Default)]
pub struct GraphicsEngine {
    bitmaps: std::collections::HashMap<u64, Bitmap>,
    next_id: u64,
}

impl GraphicsEngine {
    pub fn baru() -> Self {
        Self::default()
    }

    /// Buat Bitmap baru dan kembalikan ID-nya.
    pub fn buat_bitmap(&mut self, lebar: u32, tinggi: u32) -> Result<u64, GraphicsError> {
        let id = self.next_id;
        self.next_id += 1;
        let bitmap = Bitmap::baru(id, lebar, tinggi)?;
        self.bitmaps.insert(id, bitmap);
        Ok(id)
    }

    /// Ambil referensi Bitmap berdasarkan ID.
    pub fn bitmap(&self, id: u64) -> Option<&Bitmap> {
        self.bitmaps.get(&id)
    }

    /// Ambil referensi mutable Bitmap berdasarkan ID.
    pub fn bitmap_mut(&mut self, id: u64) -> Option<&mut Bitmap> {
        self.bitmaps.get_mut(&id)
    }

    /// Isi seluruh Bitmap dengan satu warna.
    pub fn draw_color(&mut self, bitmap_id: u64, warna: Color) -> Result<(), GraphicsError> {
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let rgba = [warna.r, warna.g, warna.b, warna.a];
        for chunk in bitmap.piksel.chunks_mut(4) {
            chunk.copy_from_slice(&rgba);
        }
        Ok(())
    }

    /// Gambar persegi panjang terisi.
    pub fn draw_rect(
        &mut self,
        bitmap_id: u64,
        kiri: i32,
        atas: i32,
        kanan: i32,
        bawah: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;
        if kiri < 0 || atas < 0 || kanan > lebar || bawah > tinggi || kiri >= kanan || atas >= bawah
        {
            return Err(GraphicsError::RectOutOfBounds {
                kiri,
                atas,
                kanan,
                bawah,
            });
        }
        for y in atas..bawah {
            for x in kiri..kanan {
                let i = (y as usize * lebar as usize + x as usize) * 4;
                bitmap.piksel[i] = warna.r;
                bitmap.piksel[i + 1] = warna.g;
                bitmap.piksel[i + 2] = warna.b;
                bitmap.piksel[i + 3] = warna.a;
            }
        }
        Ok(())
    }

    /// Gambar garis (Bresenham) pada bitmap.
    pub fn draw_line(
        &mut self,
        bitmap_id: u64,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;
        // Klip titik awal/akhir ke dalam batas bitmap.
        if x0 < 0
            || y0 < 0
            || x1 < 0
            || y1 < 0
            || x0 >= lebar
            || y0 >= tinggi
            || x1 >= lebar
            || y1 >= tinggi
        {
            return Err(GraphicsError::RectOutOfBounds {
                kiri: x0.min(x1),
                atas: y0.min(y1),
                kanan: x0.max(x1) + 1,
                bawah: y0.max(y1) + 1,
            });
        }
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            let i = (y as usize * lebar as usize + x as usize) * 4;
            bitmap.piksel[i] = warna.r;
            bitmap.piksel[i + 1] = warna.g;
            bitmap.piksel[i + 2] = warna.b;
            bitmap.piksel[i + 3] = warna.a;
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
        Ok(())
    }

    /// Gambar outline persegi panjang pada bitmap.
    pub fn draw_rect_outline(
        &mut self,
        bitmap_id: u64,
        kiri: i32,
        atas: i32,
        kanan: i32,
        bawah: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;
        if kiri < 0 || atas < 0 || kanan > lebar || bawah > tinggi || kiri >= kanan || atas >= bawah
        {
            return Err(GraphicsError::RectOutOfBounds {
                kiri,
                atas,
                kanan,
                bawah,
            });
        }
        for x in kiri..kanan {
            let i_top = (atas as usize * lebar as usize + x as usize) * 4;
            bitmap.piksel[i_top] = warna.r;
            bitmap.piksel[i_top + 1] = warna.g;
            bitmap.piksel[i_top + 2] = warna.b;
            bitmap.piksel[i_top + 3] = warna.a;
            let i_bot = ((bawah - 1) as usize * lebar as usize + x as usize) * 4;
            bitmap.piksel[i_bot] = warna.r;
            bitmap.piksel[i_bot + 1] = warna.g;
            bitmap.piksel[i_bot + 2] = warna.b;
            bitmap.piksel[i_bot + 3] = warna.a;
        }
        for y in atas..bawah {
            let i_left = (y as usize * lebar as usize + kiri as usize) * 4;
            bitmap.piksel[i_left] = warna.r;
            bitmap.piksel[i_left + 1] = warna.g;
            bitmap.piksel[i_left + 2] = warna.b;
            bitmap.piksel[i_left + 3] = warna.a;
            let i_right = (y as usize * lebar as usize + (kanan - 1) as usize) * 4;
            bitmap.piksel[i_right] = warna.r;
            bitmap.piksel[i_right + 1] = warna.g;
            bitmap.piksel[i_right + 2] = warna.b;
            bitmap.piksel[i_right + 3] = warna.a;
        }
        for y in atas..bawah {
            let i_left = (y as usize * lebar as usize + kiri as usize) * 4;
            bitmap.piksel[i_left] = warna.r;
            bitmap.piksel[i_left + 1] = warna.g;
            bitmap.piksel[i_left + 2] = warna.b;
            bitmap.piksel[i_left + 3] = warna.a;
            let i_right = (y as usize * lebar as usize + (kanan - 1) as usize) * 4;
            bitmap.piksel[i_right] = warna.r;
            bitmap.piksel[i_right + 1] = warna.g;
            bitmap.piksel[i_right + 2] = warna.b;
            bitmap.piksel[i_right + 3] = warna.a;
        }
        Ok(())
    }

    /// Gambar titik (satu piksel) pada bitmap.
    pub fn draw_point(
        &mut self,
        bitmap_id: u64,
        x: i32,
        y: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;
        if x < 0 || y < 0 || x >= lebar || y >= tinggi {
            return Err(GraphicsError::RectOutOfBounds {
                kiri: x,
                atas: y,
                kanan: x + 1,
                bawah: y + 1,
            });
        }
        let i = (y as usize * lebar as usize + x as usize) * 4;
        bitmap.piksel[i] = warna.r;
        bitmap.piksel[i + 1] = warna.g;
        bitmap.piksel[i + 2] = warna.b;
        bitmap.piksel[i + 3] = warna.a;
        Ok(())
    }

    /// Gambar lingkaran (midpoint) pada bitmap.
    pub fn draw_circle(
        &mut self,
        bitmap_id: u64,
        cx: i32,
        cy: i32,
        radius: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        if radius < 0 {
            return Err(GraphicsError::RectOutOfBounds {
                kiri: cx,
                atas: cy,
                kanan: cx,
                bawah: cy,
            });
        }
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;
        let mut x = radius;
        let mut y = 0;
        let mut err = 1 - radius;
        while x >= y {
            for (px, py) in [
                (cx + x, cy + y),
                (cx + y, cy + x),
                (cx - y, cy + x),
                (cx - x, cy + y),
                (cx - x, cy - y),
                (cx - y, cy - x),
                (cx + y, cy - x),
                (cx + x, cy - y),
            ] {
                if px >= 0 && py >= 0 && px < lebar && py < tinggi {
                    let i = (py as usize * lebar as usize + px as usize) * 4;
                    bitmap.piksel[i] = warna.r;
                    bitmap.piksel[i + 1] = warna.g;
                    bitmap.piksel[i + 2] = warna.b;
                    bitmap.piksel[i + 3] = warna.a;
                }
            }
            y += 1;
            if err < 0 {
                err += 2 * y + 1;
            } else {
                x -= 1;
                err += 2 * (y - x) + 1;
            }
        }
        Ok(())
    }

    /// Gambar segitiga terisi (scanline) pada bitmap.
    ///
    /// Menggunakan algoritma scanline: urutkan titik kunci menurut Y,
    /// lalu untuk setiap baris scanline hitung potongan kiri-kanan dan
    /// isi piksel di antaranya. Ini adalah fondasi rendering grafis asli
    /// (Unity dan sejenisnya menggunakan segitiga untuk semua rendering
    /// 2D/3D).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_triangle_filled(
        &mut self,
        bitmap_id: u64,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;

        // Urutkan titik kunci menurut Y (ascending).
        let mut pts = [(x0, y0), (x1, y1), (x2, y2)];
        pts.sort_by_key(|&(_, y)| y);
        let (x0, y0) = pts[0];
        let (x1, y1) = pts[1];
        let (x2, y2) = pts[2];

        if y0 == y2 {
            // Segitiga tunggal titik (degenerasi), tidak ada area.
            return Ok(());
        }

        // Fungsi bantu: hitung nilai X pada garis dari (x_a, y_a) ke (x_b, y_b)
        // pada baris y tertentu.
        let interp = |xa: i32, ya: i32, xb: i32, yb: i32, y: i32| -> i32 {
            if ya == yb {
                xa
            } else {
                xa + ((xb - xa) * (y - ya) / (yb - ya))
            }
        };

        // Bagian atas: dari titik paling atas (y0) ke titik tengah (y1).
        for y in y0..=y1 {
            if y >= 0 && y < tinggi {
                let xa = interp(x0, y0, x2, y2, y);
                let xb = interp(x0, y0, x1, y1, y);
                let x_start = xa.min(xb).max(0);
                let x_end = xb.max(xa).min(lebar - 1);
                if x_start <= x_end {
                    for x in x_start..=x_end {
                        let i = (y as usize * lebar as usize + x as usize) * 4;
                        if i + 3 < bitmap.piksel.len() {
                            bitmap.piksel[i] = warna.r;
                            bitmap.piksel[i + 1] = warna.g;
                            bitmap.piksel[i + 2] = warna.b;
                            bitmap.piksel[i + 3] = warna.a;
                        }
                    }
                }
            }
        }

        // Bagian bawah: dari titik tengah (y1) ke titik paling bawah (y2).
        for y in y1..=y2 {
            if y >= 0 && y < tinggi {
                let xa = interp(x0, y0, x2, y2, y);
                let xb = interp(x1, y1, x2, y2, y);
                let x_start = xa.min(xb).max(0);
                let x_end = xb.max(xa).min(lebar - 1);
                if x_start <= x_end {
                    for x in x_start..=x_end {
                        let i = (y as usize * lebar as usize + x as usize) * 4;
                        if i + 3 < bitmap.piksel.len() {
                            bitmap.piksel[i] = warna.r;
                            bitmap.piksel[i + 1] = warna.g;
                            bitmap.piksel[i + 2] = warna.b;
                            bitmap.piksel[i + 3] = warna.a;
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Gambar lingkaran terisi (scanline) pada bitmap.
    pub fn draw_circle_filled(
        &mut self,
        bitmap_id: u64,
        cx: i32,
        cy: i32,
        radius: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        if radius < 0 {
            return Err(GraphicsError::RectOutOfBounds {
                kiri: cx,
                atas: cy,
                kanan: cx,
                bawah: cy,
            });
        }
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;
        for y in (cy - radius).max(0)..=(cy + radius).min(tinggi - 1) {
            let dy = y - cy;
            let half = ((radius * radius - dy * dy) as f64).sqrt() as i32;
            let x_start = (cx - half).max(0);
            let x_end = (cx + half).min(lebar - 1);
            for x in x_start..=x_end {
                let i = (y as usize * lebar as usize + x as usize) * 4;
                bitmap.piksel[i] = warna.r;
                bitmap.piksel[i + 1] = warna.g;
                bitmap.piksel[i + 2] = warna.b;
                bitmap.piksel[i + 3] = warna.a;
            }
        }
        Ok(())
    }

    /// Apakah bitmap dengan id tertentu dikelola.
    pub fn has_bitmap(&self, bitmap_id: u64) -> bool {
        self.bitmaps.contains_key(&bitmap_id)
    }

    /// Gambar garis horizontal pada bitmap.
    pub fn draw_horizontal_line(
        &mut self,
        bitmap_id: u64,
        x0: i32,
        y: i32,
        x1: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        self.draw_line(bitmap_id, x0, y, x1, y, warna)
    }

    /// Gambar garis vertikal pada bitmap.
    pub fn draw_vertical_line(
        &mut self,
        bitmap_id: u64,
        x: i32,
        y0: i32,
        y1: i32,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        self.draw_line(bitmap_id, x, y0, x, y1, warna)
    }

    /// Jumlah bitmap yang dikelola.
    pub fn len(&self) -> usize {
        self.bitmaps.len()
    }

    /// Gambar teks pada bitmap menggunakan font bitmap 5x7 sederhana.
    ///
    /// Setiap karakter diekodekan sebagai 5 baris x 7 kolom piksel (dengan
    /// spasi 1 piksel di antara karakter). Hanya huruf besar A-Z, digit 0-9,
    /// spasi, titik, koma, titik dua, garis miring, dan garis bawah yang
    /// didukung. Karakter yang tidak dikenal diganti dengan kotak.
    pub fn draw_text(
        &mut self,
        bitmap_id: u64,
        x: i32,
        y: i32,
        teks: &str,
        warna: Color,
    ) -> Result<(), GraphicsError> {
        let bitmap = self
            .bitmap_mut(bitmap_id)
            .ok_or(GraphicsError::BitmapNotFound(bitmap_id))?;
        let lebar = bitmap.lebar as i32;
        let tinggi = bitmap.tinggi as i32;
        let mut cx = x;
        for ch in teks.chars() {
            if let Some(pattern) = font_pattern(ch) {
                for (dy, row) in pattern.iter().enumerate() {
                    for (dx, bit) in row.iter().enumerate() {
                        if *bit != 0 {
                            let px = cx + dx as i32;
                            let py = y + dy as i32;
                            if px >= 0 && py >= 0 && px < lebar && py < tinggi {
                                let i = (py as usize * lebar as usize + px as usize) * 4;
                                if i + 3 < bitmap.piksel.len() {
                                    bitmap.piksel[i] = warna.r;
                                    bitmap.piksel[i + 1] = warna.g;
                                    bitmap.piksel[i + 2] = warna.b;
                                    bitmap.piksel[i + 3] = warna.a;
                                }
                            }
                        }
                    }
                }
                cx += 6; // 5 piksel karakter + 1 spasi
            }
        }
        Ok(())
    }

    /// Semua bitmap yang dikelola, diklon untuk pelaporan.
    pub fn bitmaps(&self) -> Vec<Bitmap> {
        self.bitmaps.values().cloned().collect()
    }

    /// Semua bitmap yang dikelola, dengan akses mutable untuk pelaporan.
    pub fn bitmaps_mut(&mut self) -> std::collections::hash_map::ValuesMut<'_, u64, Bitmap> {
        self.bitmaps.values_mut()
    }

    pub fn is_empty(&self) -> bool {
        self.bitmaps.is_empty()
    }
}

/// Pola font bitmap 5x7 untuk karakter yang didukung.
/// Setiap baris adalah 5 bit (1 = piksel dihidupkan), dari atas ke bawah.
fn font_pattern(ch: char) -> Option<[[i8; 5]; 7]> {
    Some(match ch {
        'A' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
        ],
        'B' => [
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
        ],
        'C' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [0, 1, 1, 1, 0],
        ],
        'D' => [
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
        ],
        'E' => [
            [1, 1, 1, 1, 1],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 1],
        ],
        'F' => [
            [1, 1, 1, 1, 1],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
        ],
        'G' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        'H' => [
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
        ],
        'I' => [
            [1, 1, 1, 1, 1],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [1, 1, 1, 1, 1],
        ],
        'J' => [
            [1, 1, 1, 1, 1],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        'K' => [
            [1, 0, 0, 0, 1],
            [1, 0, 0, 1, 0],
            [1, 0, 1, 0, 0],
            [1, 1, 0, 0, 0],
            [1, 0, 1, 0, 0],
            [1, 0, 0, 1, 0],
            [1, 0, 0, 0, 1],
        ],
        'L' => [
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 1],
        ],
        'M' => [
            [1, 0, 0, 0, 1],
            [1, 1, 0, 1, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
        ],
        'N' => [
            [1, 0, 0, 0, 1],
            [1, 1, 0, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 0, 1, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
        ],
        'O' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        'P' => [
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
        ],
        'Q' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 0, 1, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        'R' => [
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
            [1, 0, 1, 0, 0],
            [1, 0, 0, 1, 0],
            [1, 0, 0, 0, 1],
        ],
        'S' => [
            [0, 1, 1, 1, 1],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [0, 1, 1, 1, 0],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
        ],
        'T' => [
            [1, 1, 1, 1, 1],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
        ],
        'U' => [
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        'V' => [
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 0, 1, 0],
            [0, 1, 0, 1, 0],
            [0, 0, 1, 0, 0],
        ],
        'W' => [
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 1, 0, 1],
            [0, 1, 0, 1, 0],
        ],
        'X' => [
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 0, 1, 0],
            [0, 0, 1, 0, 0],
            [0, 1, 0, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
        ],
        'Y' => [
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 0, 1, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
        ],
        'Z' => [
            [1, 1, 1, 1, 1],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 1, 0],
            [0, 0, 1, 0, 0],
            [0, 1, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 1],
        ],
        '0' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 0, 1, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        '1' => [
            [0, 0, 0, 1, 0],
            [0, 0, 1, 1, 0],
            [0, 0, 0, 1, 0],
            [0, 0, 0, 1, 0],
            [0, 0, 0, 1, 0],
            [0, 0, 0, 1, 0],
            [0, 1, 1, 1, 0],
        ],
        '2' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 1, 0],
            [0, 0, 1, 0, 0],
            [0, 1, 0, 0, 0],
            [1, 1, 1, 1, 1],
        ],
        '3' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [0, 0, 0, 0, 1],
            [0, 0, 1, 1, 0],
            [0, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        '4' => [
            [0, 0, 0, 1, 0],
            [0, 0, 1, 1, 0],
            [0, 1, 0, 1, 0],
            [1, 0, 0, 1, 0],
            [1, 1, 1, 1, 1],
            [0, 0, 0, 1, 0],
            [0, 0, 0, 1, 0],
        ],
        '5' => [
            [1, 1, 1, 1, 1],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 0],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        '6' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        '7' => [
            [1, 1, 1, 1, 1],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 1, 0],
            [0, 0, 1, 0, 0],
            [0, 1, 0, 0, 0],
            [0, 1, 0, 0, 0],
            [0, 1, 0, 0, 0],
        ],
        '8' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 0],
        ],
        '9' => [
            [0, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [0, 1, 1, 1, 1],
            [0, 0, 0, 0, 1],
            [0, 0, 0, 1, 0],
            [0, 1, 1, 0, 0],
        ],
        ' ' => [[0; 5]; 7],
        '.' => [
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 1, 1, 1, 0],
            [0, 0, 0, 0, 0],
        ],
        ',' => [
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 1, 1, 1, 0],
            [0, 0, 0, 1, 0],
            [0, 0, 0, 0, 0],
        ],
        ':' => [
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 1, 1, 1, 0],
            [0, 0, 0, 0, 0],
            [0, 1, 1, 1, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
        ],
        '/' => [
            [0, 0, 0, 0, 1],
            [0, 0, 0, 1, 0],
            [0, 0, 1, 0, 0],
            [0, 1, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
        ],
        '_' => [
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0],
            [1, 1, 1, 1, 1],
        ],
        _ => [
            [1, 1, 1, 1, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 1, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 1],
        ],
    })
}

/// Software renderer yang menggambar primitif grafis (segitiga terisi, garis,
/// titik) langsung ke Bitmap menggunakan algoritma scanline.
///
/// Ini adalah implementasi domain yang tidak bergantung pada host platform —
/// operasi gambar dilakukan langsung pada piksel Bitmap di memori. Cocok
/// digunakan sebagai renderer grafis untuk aplikasi yang menggunakan OpenGL ES
/// (seperti game Unity) ketika GPU tidak tersedia atau sebagai implementasi
/// lengkap untuk rendering perangkat lunak.
#[derive(Debug, Clone)]
pub struct SoftwareRenderer {
    /// Warna cat saat ini (RGBA) yang akan digunakan untuk operasi gambar.
    current_color: Color,
    /// Viewport saat ini (x, y, lebar, tinggi) untuk klipping.
    viewport: (i32, i32, i32, i32),
}

impl SoftwareRenderer {
    /// Buat software renderer baru dengan warna hitam dan viewport (0, 0, 0, 0).
    pub fn baru() -> Self {
        Self {
            current_color: Color::BLACK,
            viewport: (0, 0, 0, 0),
        }
    }

    /// Set warna cat saat ini.
    pub fn set_color(&mut self, color: Color) {
        self.current_color = color;
    }

    /// Set viewport (x, y, lebar, tinggi) untuk klipping.
    pub fn set_viewport(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.viewport = (x, y, width, height);
    }

    /// Gambar persegi panjang terisi ke bitmap.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_rect(&mut self, bitmap: &mut Bitmap, left: i32, top: i32, right: i32, bottom: i32) {
        let l = left.max(0).min(bitmap.lebar as i32);
        let t = top.max(0).min(bitmap.tinggi as i32);
        let r = right.max(0).min(bitmap.lebar as i32);
        let b = bottom.max(0).min(bitmap.tinggi as i32);
        if l >= r || t >= b {
            return;
        }
        for y in t..b {
            for x in l..r {
                let i = ((y as usize) * bitmap.lebar as usize + x as usize) * 4;
                if i + 3 < bitmap.piksel.len() {
                    bitmap.piksel[i] = self.current_color.r;
                    bitmap.piksel[i + 1] = self.current_color.g;
                    bitmap.piksel[i + 2] = self.current_color.b;
                    bitmap.piksel[i + 3] = self.current_color.a;
                }
            }
        }
    }

    /// Gambar segitiga terisi menggunakan algoritma scanline.
    ///
    /// Urutkan 3 titik berdasarkan Y, bagi menjadi 2 bagian di titik tengah Y,
    /// lalu untuk setiap baris scanline hitung titik potong kiri-kanan dan
    /// isi piksel di antaranya. Ini adalah dasar rendering grafis 3D (seperti
    /// yang digunakan oleh game Unity melalui OpenGL ES).
    #[allow(clippy::too_many_arguments)]
    pub fn fill_triangle(
        &mut self,
        bitmap: &mut Bitmap,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    ) {
        // Urutkan titik berdasarkan Y
        let mut pts = [(x0, y0), (x1, y1), (x2, y2)];
        pts.sort_by_key(|&(_, y)| y);
        let (x0, y0) = pts[0];
        let (x1, y1) = pts[1];
        let (x2, y2) = pts[2];

        if y0 == y2 {
            return; // Segitiga degenerate (tidak ada area)
        }

        let clip_left = 0;
        let clip_top = 0;
        let clip_right = bitmap.lebar as i32;
        let clip_bottom = bitmap.tinggi as i32;

        // Fungsi bantu: interpolasi X pada garis dari (xa, ya) ke (xb, yb)
        // pada baris y tertentu.
        let interp_x = |xa: i32, ya: i32, xb: i32, yb: i32, y: i32| -> i32 {
            if ya == yb {
                xa
            } else {
                xa + ((xb - xa) * (y - ya) / (yb - ya))
            }
        };

        // Bagian atas: dari y0 ke y1
        for y in y0..=y1 {
            if y < clip_top || y >= clip_bottom {
                continue;
            }
            let xa = interp_x(x0, y0, x2, y2, y);
            let xb = interp_x(x0, y0, x1, y1, y);
            let x_start = xa.min(xb).max(clip_left);
            let x_end = xb.max(xa).min(clip_right - 1);
            if x_start <= x_end {
                for x in x_start..=x_end {
                    let i = ((y as usize) * bitmap.lebar as usize + x as usize) * 4;
                    if i + 3 < bitmap.piksel.len() {
                        bitmap.piksel[i] = self.current_color.r;
                        bitmap.piksel[i + 1] = self.current_color.g;
                        bitmap.piksel[i + 2] = self.current_color.b;
                        bitmap.piksel[i + 3] = self.current_color.a;
                    }
                }
            }
        }

        // Bagian bawah: dari y1 ke y2
        for y in y1..=y2 {
            if y < clip_top || y >= clip_bottom {
                continue;
            }
            let xa = interp_x(x0, y0, x2, y2, y);
            let xb = interp_x(x1, y1, x2, y2, y);
            let x_start = xa.min(xb).max(clip_left);
            let x_end = xb.max(xa).min(clip_right - 1);
            if x_start <= x_end {
                for x in x_start..=x_end {
                    let i = ((y as usize) * bitmap.lebar as usize + x as usize) * 4;
                    if i + 3 < bitmap.piksel.len() {
                        bitmap.piksel[i] = self.current_color.r;
                        bitmap.piksel[i + 1] = self.current_color.g;
                        bitmap.piksel[i + 2] = self.current_color.b;
                        bitmap.piksel[i + 3] = self.current_color.a;
                    }
                }
            }
        }
    }

    /// Gambar garis menggunakan algoritma Bresenham.
    pub fn draw_line(&mut self, bitmap: &mut Bitmap, mut x0: i32, mut y0: i32, x1: i32, y1: i32) {
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx - dy;

        loop {
            if x0 >= 0 && x0 < bitmap.lebar as i32 && y0 >= 0 && y0 < bitmap.tinggi as i32 {
                let i = ((y0 as usize) * bitmap.lebar as usize + x0 as usize) * 4;
                if i + 3 < bitmap.piksel.len() {
                    bitmap.piksel[i] = self.current_color.r;
                    bitmap.piksel[i + 1] = self.current_color.g;
                    bitmap.piksel[i + 2] = self.current_color.b;
                    bitmap.piksel[i + 3] = self.current_color.a;
                }
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 > -dy {
                err -= dy;
                x0 += sx;
            }
            if e2 < dx {
                err += dx;
                y0 += sy;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_awal_kosong() {
        let g = GraphicsEngine::baru();
        assert!(g.is_empty());
        assert_eq!(g.len(), 0);
    }

    #[test]
    fn buat_bitmap_memperoleh_id_dan_piksel_nol() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(2, 2).unwrap();
        assert_eq!(id, 0);
        assert_eq!(g.len(), 1);
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.lebar, 2);
        assert_eq!(b.tinggi, 2);
        assert_eq!(b.piksel.len(), 16);
        assert!(b.piksel.iter().all(|&b| b == 0));
    }

    #[test]
    fn ukuran_bitmap_nol_ditolak() {
        let mut g = GraphicsEngine::baru();
        assert!(g.buat_bitmap(0, 10).is_err());
        assert!(g.buat_bitmap(10, 0).is_err());
        assert!(g.buat_bitmap(0, 0).is_err());
    }

    #[test]
    fn draw_color_isi_semua_piksel() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(2, 2).unwrap();
        g.draw_color(id, Color::RED).unwrap();
        let b = g.bitmap(id).unwrap();
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(b.baca_piksel(x, y), Some(Color::RED));
            }
        }
    }

    #[test]
    fn draw_rect_terisi() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(4, 4).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_rect(id, 1, 1, 3, 3, Color::BLUE).unwrap();
        let b = g.bitmap(id).unwrap();
        // Tepi putih, isi biru.
        assert_eq!(b.baca_piksel(0, 0), Some(Color::WHITE));
        assert_eq!(b.baca_piksel(1, 1), Some(Color::BLUE));
        assert_eq!(b.baca_piksel(2, 2), Some(Color::BLUE));
        assert_eq!(b.baca_piksel(3, 3), Some(Color::WHITE));
    }

    #[test]
    fn draw_rect_luar_batas_ditolak() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(4, 4).unwrap();
        let err = g.draw_rect(id, -1, 0, 4, 4, Color::RED).unwrap_err();
        assert!(matches!(err, GraphicsError::RectOutOfBounds { .. }));
    }

    #[test]
    fn bitmap_tidak_ditemukan() {
        let mut g = GraphicsEngine::baru();
        assert!(g.bitmap(99).is_none());
        assert!(g.draw_color(99, Color::RED).is_err());
    }

    #[test]
    fn color_to_argb_dari_dan_ke() {
        let c = Color::from_argb(0xFF112233);
        assert_eq!(c.a, 0xFF);
        assert_eq!(c.r, 0x11);
        assert_eq!(c.g, 0x22);
        assert_eq!(c.b, 0x33);
        assert_eq!(c.to_argb(), 0xFF112233);
    }

    #[test]
    fn paint_default_dan_dengan_warna() {
        let p = Paint::baru()
            .dengan_warna(Color::GREEN)
            .dengan_gaya(PaintStyle::Stroke);
        assert_eq!(p.warna, Color::GREEN);
        assert_eq!(p.gaya, PaintStyle::Stroke);
        assert_eq!(p.lebar_garis, 1.0);
    }

    #[test]
    fn bitmap_serialisasi_json() {
        let b = Bitmap::baru(1, 2, 2).unwrap();
        let json = serde_json::to_string(&b).unwrap();
        assert!(json.contains("\"id\":1"));
        assert!(json.contains("\"lebar\":2"));
    }

    #[test]
    fn graphics_error_tampilkan() {
        let e = GraphicsError::BitmapNotFound(7);
        assert_eq!(e.to_string(), "bitmap tidak ditemukan: 7");
        let e2 = GraphicsError::InvalidSize {
            lebar: 0,
            tinggi: 5,
        };
        assert_eq!(e2.to_string(), "ukuran bitmap tidak valid: 0x5");
        let e3 = GraphicsError::RectOutOfBounds {
            kiri: -1,
            atas: 0,
            kanan: 4,
            bawah: 4,
        };
        assert_eq!(
            e3.to_string(),
            "persegi panjang di luar batas bitmap: -1,0 4x4"
        );
    }

    #[test]
    fn draw_line_diagonal() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(4, 4).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_line(id, 0, 0, 3, 3, Color::RED).unwrap();
        let b = g.bitmap(id).unwrap();
        for i in 0..4 {
            assert_eq!(b.baca_piksel(i, i), Some(Color::RED));
        }
    }

    #[test]
    fn draw_line_luar_batas_ditolak() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(4, 4).unwrap();
        let err = g.draw_line(id, -1, 0, 3, 3, Color::RED).unwrap_err();
        assert!(matches!(err, GraphicsError::RectOutOfBounds { .. }));
    }

    #[test]
    fn draw_horizontal_line_mengisi() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(6, 6).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_horizontal_line(id, 1, 2, 4, Color::RED).unwrap();
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.baca_piksel(2, 2), Some(Color::RED));
        assert_eq!(b.baca_piksel(2, 3), Some(Color::WHITE));
    }

    #[test]
    fn draw_vertical_line_mengisi() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(6, 6).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_vertical_line(id, 2, 1, 4, Color::RED).unwrap();
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.baca_piksel(2, 2), Some(Color::RED));
        assert_eq!(b.baca_piksel(3, 2), Some(Color::WHITE));
    }

    #[test]
    fn draw_point_mengisi_piksel() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(4, 4).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_point(id, 2, 1, Color::RED).unwrap();
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.baca_piksel(2, 1), Some(Color::RED));
        assert_eq!(b.baca_piksel(0, 0), Some(Color::WHITE));
    }

    #[test]
    fn draw_point_luar_batas_ditolak() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(4, 4).unwrap();
        let err = g.draw_point(id, 4, 0, Color::RED).unwrap_err();
        assert!(matches!(err, GraphicsError::RectOutOfBounds { .. }));
    }

    #[test]
    fn draw_circle_mengisi_piksel_tengah() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(7, 7).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_circle(id, 3, 3, 2, Color::RED).unwrap();
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.baca_piksel(3, 3), Some(Color::WHITE));
        assert_eq!(b.baca_piksel(5, 3), Some(Color::RED));
    }

    #[test]
    fn draw_circle_radius_negatif_ditolak() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(4, 4).unwrap();
        let err = g.draw_circle(id, 1, 1, -1, Color::RED).unwrap_err();
        assert!(matches!(err, GraphicsError::RectOutOfBounds { .. }));
    }

    #[test]
    fn draw_triangle_filled_mengisi_segitiga() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(6, 6).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_triangle_filled(id, 1, 1, 4, 1, 2, 4, Color::BLUE)
            .unwrap();
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.baca_piksel(1, 1), Some(Color::BLUE));
        assert_eq!(b.baca_piksel(4, 1), Some(Color::BLUE));
        assert_eq!(b.baca_piksel(2, 4), Some(Color::BLUE));
    }

    #[test]
    fn draw_circle_filled_mengisi_tengah() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(8, 8).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_circle_filled(id, 3, 3, 2, Color::GREEN).unwrap();
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.baca_piksel(3, 3), Some(Color::GREEN));
        assert_eq!(b.baca_piksel(0, 0), Some(Color::WHITE));
    }

    #[test]
    fn has_bitmap_mendeteksi() {
        let mut g = GraphicsEngine::baru();
        assert!(!g.has_bitmap(1));
        let id = g.buat_bitmap(4, 4).unwrap();
        assert!(g.has_bitmap(id));
    }

    #[test]
    fn draw_rect_outline_mengisi_tepi() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(6, 6).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        g.draw_rect_outline(id, 1, 1, 5, 5, Color::RED).unwrap();
        let b = g.bitmap(id).unwrap();
        assert_eq!(b.baca_piksel(1, 1), Some(Color::RED));
        assert_eq!(b.baca_piksel(2, 2), Some(Color::WHITE));
    }

    #[test]
    fn draw_triangle_filled_scanline() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(7, 7).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        // Segitiga dengan titik (1,1), (5,1), (3,5)
        g.draw_triangle_filled(id, 1, 1, 5, 1, 3, 5, Color::BLUE)
            .unwrap();
        let b = g.bitmap(id).unwrap();
        // Titik di dalam segitiga harus biru.
        assert_eq!(b.baca_piksel(1, 1), Some(Color::BLUE));
        assert_eq!(b.baca_piksel(5, 1), Some(Color::BLUE));
        assert_eq!(b.baca_piksel(3, 5), Some(Color::BLUE));
    }

    #[test]
    fn draw_triangle_filled_berbeda_ukuran() {
        let mut g = GraphicsEngine::baru();
        let id = g.buat_bitmap(6, 6).unwrap();
        g.draw_color(id, Color::WHITE).unwrap();
        // Segitiga dengan titik (1,5), (5,1), (4,4) - segitiga di pojok kanan-bawah
        g.draw_triangle_filled(id, 1, 5, 5, 1, 4, 4, Color::GREEN)
            .unwrap();
        let b = g.bitmap(id).unwrap();
        // Titik di dalam segitiga harus hijau.
        assert_eq!(b.baca_piksel(4, 4), Some(Color::GREEN));
        assert_eq!(b.baca_piksel(3, 3), Some(Color::GREEN));
        assert_eq!(b.baca_piksel(4, 3), Some(Color::GREEN));
        assert_eq!(b.baca_piksel(3, 4), Some(Color::GREEN));
        // Di luar segitiga harus putih.
        assert_eq!(b.baca_piksel(0, 0), Some(Color::WHITE));
        assert_eq!(b.baca_piksel(5, 5), Some(Color::WHITE));
        assert_eq!(b.baca_piksel(0, 5), Some(Color::WHITE));
    }

    #[test]
    fn from_png_bytes_mengembalikan_bitmap_dari_data_png() {
        // Buat PNG 2x2 merah di memori menggunakan image crate.
        let mut buf = Vec::new();
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        {
            let mut cursor = std::io::Cursor::new(&mut buf);
            img.write_to(&mut cursor, image::ImageFormat::Png)
                .expect("tulis PNG berhasil");
        }

        let bitmap = Bitmap::from_png_bytes(&buf).expect("PNG harus dapat didekode");
        assert_eq!(bitmap.lebar, 2);
        assert_eq!(bitmap.tinggi, 2);
        assert_eq!(bitmap.piksel.len(), 16);
        // Semua piksel merah (RGBA: 255, 0, 0, 255).
        for i in (0..16).step_by(4) {
            assert_eq!(&bitmap.piksel[i..i + 4], &[255, 0, 0, 255]);
        }
    }

    #[test]
    fn from_png_bytes_data_tidak_valid_mengembalikan_none() {
        assert!(Bitmap::from_png_bytes(&[0, 0, 0, 0]).is_none());
        assert!(Bitmap::from_png_bytes(b"bukan png").is_none());
        assert!(Bitmap::from_png_bytes(&[]).is_none());
    }
}
