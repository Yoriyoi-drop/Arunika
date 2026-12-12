use arunika_dex_engine::{Heap, Object, Value};
#[allow(unused_imports)]
use arunika_view_engine::{LayoutParams, View, ViewBounds, ViewHierarchy, ViewKind};

#[allow(dead_code, clippy::unnecessary_wraps)]
impl super::AndroidNativeMethods {
    pub(crate) fn fill_bitmap(heap: &mut Heap, bitmap: Option<u32>, color: i32) {
        if let Some(index) = bitmap
            && let Some(Object::Bitmap { pixels, .. }) = heap.get_mut(index)
        {
            let rgba = [
                ((color >> 16) & 0xFF) as u8,
                ((color >> 8) & 0xFF) as u8,
                (color & 0xFF) as u8,
                0xFF,
            ];
            for chunk in pixels.chunks_mut(4) {
                chunk.copy_from_slice(&rgba);
            }
        }
    }

    pub(crate) fn fill_rect(
        heap: &mut Heap,
        bitmap: Option<u32>,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        color: i32,
    ) {
        if let Some(index) = bitmap
            && let Some(Object::Bitmap {
                width,
                height,
                pixels,
            }) = heap.get_mut(index)
        {
            let (w, h) = (*width as i32, *height as i32);
            let l = left.max(0).min(w);
            let t = top.max(0).min(h);
            let r = right.max(0).min(w);
            let b = bottom.max(0).min(h);
            if l >= r || t >= b {
                return;
            }
            let rgba = [
                ((color >> 16) & 0xFF) as u8,
                ((color >> 8) & 0xFF) as u8,
                (color & 0xFF) as u8,
                0xFF,
            ];
            for y in t..b {
                for x in l..r {
                    let start = ((y * w + x) * 4) as usize;
                    if start + 4 <= pixels.len() {
                        pixels[start..start + 4].copy_from_slice(&rgba);
                    }
                }
            }
        }
    }

    /// Isi rectangle dengan sudut bulat pada bitmap heap dengan warna.
    ///
    /// Menggunakan algoritma sederhana: untuk setiap baris scanline, hitung
    /// lebar lingkaran di setiap sudut dan isi piksel di antara batas
    /// lingkaran tersebut.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_round_rect(
        heap: &mut Heap,
        bitmap: Option<u32>,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        rx: i32,
        ry: i32,
        color: i32,
    ) {
        if let Some(index) = bitmap
            && let Some(Object::Bitmap {
                width,
                height,
                pixels,
            }) = heap.get_mut(index)
        {
            let (w, h) = (*width as i32, *height as i32);
            let l = left.max(0).min(w);
            let t = top.max(0).min(h);
            let r = right.max(0).min(w);
            let b = bottom.max(0).min(h);
            if l >= r || t >= b {
                return;
            }
            let rx = rx.clamp(0, (r - l) / 2);
            let ry = ry.clamp(0, (b - t) / 2);
            let rgba = [
                ((color >> 16) & 0xFF) as u8,
                ((color >> 8) & 0xFF) as u8,
                (color & 0xFF) as u8,
                0xFF,
            ];
            for y in t..b {
                // Hitung lebar lingkaran di setiap sisi kiri dan kanan untuk
                // baris y ini.
                let left_cut = if y < t + ry {
                    let dy = y - t - ry;
                    let dx =
                        ((rx as f32) * (1.0 - ((dy as f32) / (ry as f32)).powi(2).sqrt())) as i32;
                    l + dx.max(0)
                } else {
                    l
                };
                let right_cut = if y > b - ry - 1 {
                    let dy = y - (b - ry);
                    let dx =
                        ((rx as f32) * (1.0 - ((dy as f32) / (ry as f32)).powi(2).sqrt())) as i32;
                    r - dx.max(0)
                } else {
                    r
                };
                let start = left_cut.max(l);
                let end = right_cut.min(r);
                if start >= end {
                    continue;
                }
                for x in start..end {
                    let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
                    if i + 3 < pixels.len() {
                        pixels[i..i + 4].copy_from_slice(&rgba);
                    }
                }
            }
        }
    }

    /// Isi oval (ellipse) pada bitmap heap dengan warna.
    ///
    /// Menggunakan algoritma scanline: untuk setiap baris y, hitung lebar
    /// ellips pada baris tersebut berdasarkan persamaan ellips.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_oval(
        heap: &mut Heap,
        bitmap: Option<u32>,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        color: i32,
    ) {
        if let Some(index) = bitmap
            && let Some(Object::Bitmap {
                width,
                height,
                pixels,
            }) = heap.get_mut(index)
        {
            let (w, h) = (*width as i32, *height as i32);
            let l = left.max(0).min(w);
            let t = top.max(0).min(h);
            let r = right.max(0).min(w);
            let b = bottom.max(0).min(h);
            if l >= r || t >= b {
                return;
            }
            let cx = (l + r) / 2;
            let cy = (t + b) / 2;
            let rx = ((r - l) / 2).max(1);
            let ry = ((b - t) / 2).max(1);
            let rgba = [
                ((color >> 16) & 0xFF) as u8,
                ((color >> 8) & 0xFF) as u8,
                (color & 0xFF) as u8,
                0xFF,
            ];
            for y in t..b {
                let dy = y - cy;
                if dy.abs() >= ry {
                    continue;
                }
                // Persamaan ellips: (x-cx)^2/rx^2 + (y-cy)^2/ry^2 = 1
                // x = cx ± rx * sqrt(1 - (y-cy)^2/ry^2)
                let dx = ((rx as f32)
                    * (1.0 - ((dy as f32) * (dy as f32)) / ((ry as f32) * (ry as f32)))
                        .max(0.0)
                        .sqrt()) as i32;
                let start = (cx - dx).max(l);
                let end = (cx + dx + 1).min(r);
                if start >= end {
                    continue;
                }
                for x in start..end {
                    let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
                    if i + 3 < pixels.len() {
                        pixels[i..i + 4].copy_from_slice(&rgba);
                    }
                }
            }
        }
    }

    /// Isi segitiga pada bitmap heap dengan warna.
    ///
    /// Menggunakan algoritma scanline: urutkan titik kunci menurut Y,
    /// lalu untuk setiap baris scanline hitung potongan kiri-kanan dan
    /// isi piksel di antaranya.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_triangle(
        heap: &mut Heap,
        bitmap: Option<u32>,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        color: i32,
    ) {
        if let Some(index) = bitmap
            && let Some(Object::Bitmap {
                width,
                height,
                pixels,
            }) = heap.get_mut(index)
        {
            let (w, h) = (*width as i32, *height as i32);

            // Urutkan titik kunci menurut Y (ascending).
            let mut pts = [(x0, y0), (x1, y1), (x2, y2)];
            pts.sort_by_key(|&(_, y)| y);
            let (x0, y0) = pts[0];
            let (x1, y1) = pts[1];
            let (x2, y2) = pts[2];

            if y0 == y2 {
                return; // Segitiga tunggal titik, tidak ada area.
            }

            // Fungsi bantu: hitung nilai X pada garis dari (x_a, y_a) ke
            // (x_b, y_b) pada baris y tertentu.
            let interp = |xa: i32, ya: i32, xb: i32, yb: i32, y: i32| -> i32 {
                if ya == yb {
                    xa
                } else {
                    xa + ((xb - xa) * (y - ya) / (yb - ya))
                }
            };

            // Bagian atas: dari titik paling atas (y0) ke titik tengah (y1).
            for y in y0..=y1 {
                if y >= 0 && y < h {
                    let xa = interp(x0, y0, x2, y2, y);
                    let xb = interp(x0, y0, x1, y1, y);
                    let x_start = xa.min(xb).max(0);
                    let x_end = xb.max(xa).min(w - 1);
                    if x_start <= x_end {
                        for x in x_start..=x_end {
                            let i = ((y as usize) * w as usize + x as usize) * 4;
                            if i + 3 < pixels.len() {
                                pixels[i] = ((color >> 16) & 0xFF) as u8;
                                pixels[i + 1] = ((color >> 8) & 0xFF) as u8;
                                pixels[i + 2] = (color & 0xFF) as u8;
                                pixels[i + 3] = 0xFF;
                            }
                        }
                    }
                }
            }

            // Bagian bawah: dari titik tengah (y1) ke titik paling bawah (y2).
            for y in y1..=y2 {
                if y >= 0 && y < h {
                    let xa = interp(x0, y0, x2, y2, y);
                    let xb = interp(x1, y1, x2, y2, y);
                    let x_start = xa.min(xb).max(0);
                    let x_end = xb.max(xa).min(w - 1);
                    if x_start <= x_end {
                        for x in x_start..=x_end {
                            let i = ((y as usize) * w as usize + x as usize) * 4;
                            if i + 3 < pixels.len() {
                                pixels[i] = ((color >> 16) & 0xFF) as u8;
                                pixels[i + 1] = ((color >> 8) & 0xFF) as u8;
                                pixels[i + 2] = (color & 0xFF) as u8;
                                pixels[i + 3] = 0xFF;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Metode kelas android.graphics.Path: simpan titik-titik jalur
    /// dalam fields agar drawPath dapat merender garis antar titik.
    pub(crate) fn path_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") => Some((|| {
                let reference = args
                    .first()
                    .and_then(|v| v.as_ref())
                    .ok_or_else(|| "referensi tidak tersedia".to_string())?;
                let obj = heap
                    .get_mut(reference)
                    .ok_or_else(|| "objek tidak ditemukan di heap".to_string())?;
                if let Object::Instance { fields, .. } = obj {
                    fields.insert(0, Value::Int(0));
                }
                Ok(Value::Int(0))
            })()),
            ("moveTo", "(FF)V") => Some((|| {
                let reference = args
                    .first()
                    .and_then(|v| v.as_ref())
                    .ok_or_else(|| "referensi tidak tersedia".to_string())?;
                let x = Self::float_arg(args, 1)?;
                let y = Self::float_arg(args, 2)?;
                let obj = heap
                    .get_mut(reference)
                    .ok_or_else(|| "objek tidak ditemukan di heap".to_string())?;
                if let Object::Instance { fields, .. } = obj {
                    // moveTo memulai subpath baru: hapus titik lama, simpan titik baru
                    fields.insert(0, Value::Int(1));
                    fields.insert(1, Value::from_float(x));
                    fields.insert(2, Value::from_float(y));
                }
                Ok(Value::Int(0))
            })()),
            ("lineTo", "(FF)V") => Some((|| {
                let reference = args
                    .first()
                    .and_then(|v| v.as_ref())
                    .ok_or_else(|| "referensi tidak tersedia".to_string())?;
                let x = Self::float_arg(args, 1)?;
                let y = Self::float_arg(args, 2)?;
                let obj = heap
                    .get_mut(reference)
                    .ok_or_else(|| "objek tidak ditemukan di heap".to_string())?;
                if let Object::Instance { fields, .. } = obj {
                    let count = fields.get(&0).and_then(|v| v.as_int()).unwrap_or(0);
                    fields.insert((1 + count * 2) as u32, Value::from_float(x));
                    fields.insert((2 + count * 2) as u32, Value::from_float(y));
                }
                Ok(Value::Int(0))
            })()),
            ("close", "()V") => Some((|| {
                let reference = args
                    .first()
                    .and_then(|v| v.as_ref())
                    .ok_or_else(|| "referensi tidak tersedia".to_string())?;
                let obj = heap
                    .get_mut(reference)
                    .ok_or_else(|| "objek tidak ditemukan di heap".to_string())?;
                if let Object::Instance { fields, .. } = obj {
                    let count = fields.get(&0).and_then(|v| v.as_int()).unwrap_or(0);
                    fields.insert((1 + count * 2) as u32, Value::from_float(f32::NAN));
                    fields.insert((2 + count * 2) as u32, Value::from_float(f32::NAN));
                }
                Ok(Value::Int(0))
            })()),
            _ => None,
        }
    }

    /// Render path ke heap bitmap: gambar garis lurus antara titik-titik
    /// yang tersimpan di fields Path.
    pub(crate) fn draw_path_to_heap(heap: &mut Heap, path_index: u32, dst_index: u32, color: i32) {
        let Some(obj) = heap.get(path_index) else {
            return;
        };
        let Object::Instance { fields, .. } = obj else {
            return;
        };
        let count = fields.get(&0).and_then(|v| v.as_int()).unwrap_or(0);
        if count < 2 {
            return;
        }
        let rgba = [
            ((color >> 16) & 0xFF) as u8,
            ((color >> 8) & 0xFF) as u8,
            (color & 0xFF) as u8,
            0xFF,
        ];
        let mut points: Vec<(i32, i32)> = Vec::new();
        for i in 0..count {
            let xi = (1 + i * 2) as u32;
            let yi = (2 + i * 2) as u32;
            let x_val = fields.get(&xi).and_then(|v| v.as_float());
            let y_val = fields.get(&yi).and_then(|v| v.as_float());
            match (x_val, y_val) {
                (Some(x), Some(y)) if x.is_nan() || y.is_nan() => {
                    // close command: skip
                    continue;
                }
                (Some(x), Some(y)) => {
                    points.push((x as i32, y as i32));
                }
                _ => continue,
            }
        }
        if points.len() < 2 {
            return;
        }
        let Some(dst) = heap.get_mut(dst_index) else {
            return;
        };
        let Object::Bitmap {
            width,
            height,
            pixels,
        } = dst
        else {
            return;
        };
        let (w, h) = (*width as i32, *height as i32);
        for i in 0..(points.len() - 1) {
            let (x0, y0) = points[i];
            let (x1, y1) = points[i + 1];
            Self::draw_line_in_heap(pixels, w, h, x0, y0, x1, y1, &rgba);
        }
    }

    /// Gambar garis lurus antara dua titik pada piksel heap (algoritma DDA).
    #[allow(clippy::too_many_arguments)]
    fn draw_line_in_heap(
        pixels: &mut [u8],
        w: i32,
        h: i32,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        rgba: &[u8; 4],
    ) {
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = if dx > dy { dx } else { -dy } / 2;
        let mut x = x0;
        let mut y = y0;
        loop {
            if x >= 0 && x < w && y >= 0 && y < h {
                let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if i + 3 < pixels.len() {
                    pixels[i] = rgba[0];
                    pixels[i + 1] = rgba[1];
                    pixels[i + 2] = rgba[2];
                    pixels[i + 3] = rgba[3];
                }
            }
            if x == x1 && y == y1 {
                break;
            }
            let e2 = err;
            if e2 > -dx {
                err -= dy;
                x += sx;
            }
            if e2 < dy {
                err += dx;
                y += sy;
            }
        }
    }

    pub(crate) fn record_draw<F: FnOnce(&mut Heap, Option<u32>)>(
        &self,
        heap: &mut Heap,
        canvas_ref: Option<u32>,
        op: F,
    ) {
        let bitmap = canvas_ref.and_then(|canvas| match heap.get(canvas) {
            Some(Object::Instance { fields, .. }) => {
                fields.get(&0).and_then(|value| value.as_ref())
            }
            _ => None,
        });
        op(heap, bitmap);
        // Sinkronkan piksel bitmap heap (hasil operasi kanvas asli dari APK)
        // ke GraphicsEngine agar konten yang benar-benar digambar aplikasi
        // tampil dalam jendela yang disajikan, bukan hanya placeholder tata letak.
        // Kunci tidak pernah dipegang bersamaan (hindari deadlock dengan
        // createBitmap yang mengunci urutan yang berbeda).
        if let Some(index) = bitmap {
            let (pixels, graphics_id) = {
                let pixels = heap.get(index).and_then(|o| match o {
                    Object::Bitmap { pixels, .. } => Some(pixels.clone()),
                    _ => None,
                });
                let graphics_id = self
                    .bitmap_graphics_ids
                    .lock()
                    .expect("kunci pemetaan bitmap")
                    .get(&index)
                    .copied();
                (pixels, graphics_id)
            }; // kunci bitmap_graphics_ids dilepaskan di sini
            if let (Some(pixels), Some(graphics_id)) = (pixels, graphics_id) {
                let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
                if let Some(gfx) = g.bitmap_mut(graphics_id)
                    && gfx.piksel.len() == pixels.len()
                {
                    gfx.piksel.copy_from_slice(&pixels);
                }
            }
            // Tandai bitmap ini sebagai konten presentable (asli dari APK)
            // agar window menampilkan konten aplikasi, bukan placeholder.
            if let Some(graphics_id) = graphics_id {
                *self
                    .presentable_bitmap_id
                    .lock()
                    .expect("kunci bitmap presentable") = Some(graphics_id);
            }
        }
        let bitmap_size = bitmap.and_then(|bitmap_id| {
            self.graphics_engine
                .lock()
                .expect("kunci engine grafis")
                .bitmap(bitmap_id as u64)
                .map(|bitmap| (bitmap.lebar, bitmap.tinggi))
        });
        let mut state = self.window.lock().expect("kunci jendela");
        if let Some((width, height)) = bitmap_size
            && width > 0
            && height > 0
            && (state.width == 0 || state.height == 0)
        {
            state.width = width;
            state.height = height;
        }
        state.draw_calls += 1;
        state.present = true;
    }

    pub(crate) fn bump_draw(&self, heap: &mut Heap, canvas_ref: Option<u32>) {
        let bitmap = canvas_ref.and_then(|canvas| match heap.get(canvas) {
            Some(Object::Instance { fields, .. }) => {
                fields.get(&0).and_then(|value| value.as_ref())
            }
            _ => None,
        });
        // Sinkronkan piksel heap bitmap ke GraphicsEngine agar konten
        // kanvas asli (drawText, drawBitmap, dst.) yang telah dimodifikasi
        // di heap muncul di window host, bukan hanya placeholder.
        if let Some(index) = bitmap {
            let (pixels, graphics_id) = {
                let pixels = heap.get(index).and_then(|o| match o {
                    Object::Bitmap { pixels, .. } => Some(pixels.clone()),
                    _ => None,
                });
                let graphics_id = self
                    .bitmap_graphics_ids
                    .lock()
                    .expect("kunci pemetaan bitmap")
                    .get(&index)
                    .copied();
                (pixels, graphics_id)
            }; // kunci bitmap_graphics_ids dilepaskan di sini
            if let (Some(pixels), Some(graphics_id)) = (pixels, graphics_id) {
                let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
                if let Some(gfx) = g.bitmap_mut(graphics_id)
                    && gfx.piksel.len() == pixels.len()
                {
                    gfx.piksel.copy_from_slice(&pixels);
                }
            }
            // Tandai bitmap heap sebagai konten presentable (asli dari APK).
            if let Some(graphics_id) = graphics_id {
                *self
                    .presentable_bitmap_id
                    .lock()
                    .expect("kunci bitmap presentable") = Some(graphics_id);
            }
        }
        let bitmap_size = bitmap.and_then(|bitmap_id| {
            self.graphics_engine
                .lock()
                .expect("kunci engine grafis")
                .bitmap(bitmap_id as u64)
                .map(|bitmap| (bitmap.lebar, bitmap.tinggi))
        });
        let mut state = self.window.lock().expect("kunci jendela");
        if let Some((width, height)) = bitmap_size
            && width > 0
            && height > 0
            && (state.width == 0 || state.height == 0)
        {
            state.width = width;
            state.height = height;
        }
        state.draw_calls += 1;
        state.present = true;
    }

    pub(crate) fn canvas_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        let canvas_ref = args.first().and_then(|value| value.as_ref());
        match (method, signature) {
            ("<init>", "(Landroid/graphics/Bitmap;)V") => {
                if let (Some(canvas), Some(bitmap)) =
                    (canvas_ref, args.get(1).and_then(|value| value.as_ref()))
                    && let Some(Object::Instance { fields, .. }) = heap.get_mut(canvas)
                {
                    fields.insert(0, Value::Ref(bitmap));
                }
                Some(Ok(Value::Int(0)))
            }
            ("drawColor", "(I)V") => Some((|| {
                let color = Self::int_arg(args, 1)?;
                self.record_draw(heap, canvas_ref, |heap, bitmap| {
                    Self::fill_bitmap(heap, bitmap, color);
                });
                Ok(Value::Int(0))
            })()),
            ("drawRGB", "(III)V") => Some((|| {
                let r = Self::int_arg(args, 1)?;
                let g = Self::int_arg(args, 2)?;
                let b = Self::int_arg(args, 3)?;
                let color = (0xFF << 24) | ((r & 0xFF) << 16) | ((g & 0xFF) << 8) | (b & 0xFF);
                self.record_draw(heap, canvas_ref, |heap, bitmap| {
                    Self::fill_bitmap(heap, bitmap, color);
                });
                Ok(Value::Int(0))
            })()),
            ("drawRect", "(FFFFI)V") => Some((|| {
                let left = Self::int_arg(args, 1)?;
                let top = Self::int_arg(args, 2)?;
                let right = Self::int_arg(args, 3)?;
                let bottom = Self::int_arg(args, 4)?;
                let color = Self::int_arg(args, 5)?;
                self.record_draw(heap, canvas_ref, |heap, bitmap| {
                    Self::fill_rect(heap, bitmap, left, top, right, bottom, color);
                });
                Ok(Value::Int(0))
            })()),
            ("drawText", "(Ljava/lang/String;FF)V")
            | ("drawText", "(Ljava/lang/String;FFLandroid/graphics/Paint;)V") => {
                Some((|| {
                    let text = Self::string_arg(heap, args, 1)?;
                    let x = Self::int_arg(args, 2)?;
                    let y = Self::int_arg(args, 3)?;
                    // Render teks ke heap bitmap menggunakan font 5x7, lalu
                    // sinkronkan ke graphics engine lewat bump_draw.
                    let canvas_ref = args.first().and_then(|value| value.as_ref());
                    let bitmap_index = canvas_ref.and_then(|canvas| match heap.get(canvas) {
                        Some(Object::Instance { fields, .. }) => {
                            fields.get(&0).and_then(|value| value.as_ref())
                        }
                        _ => None,
                    });
                    if let Some(bi) = bitmap_index {
                        Self::draw_text_to_heap(heap, bi, &text, x, y, 0xFF000000u32 as i32);
                    }
                    self.bump_draw(heap, canvas_ref);
                    Ok(Value::Int(0))
                })())
            }
            ("drawBitmap", "(Landroid/graphics/Bitmap;FFLandroid/graphics/Paint;)V") => {
                Some((|| {
                    let src_ref = args.get(1).and_then(|v| v.as_ref());
                    let src_index = src_ref.and_then(|r| heap.get(r)).and_then(|o| match o {
                        Object::Instance { fields, .. } => fields.get(&0).and_then(|v| v.as_ref()),
                        _ => None,
                    });
                    let x = Self::int_arg(args, 2)?;
                    let y = Self::int_arg(args, 3)?;
                    let canvas_ref = args.first().and_then(|value| value.as_ref());
                    let dst_index = canvas_ref.and_then(|canvas| match heap.get(canvas) {
                        Some(Object::Instance { fields, .. }) => {
                            fields.get(&0).and_then(|v| v.as_ref())
                        }
                        _ => None,
                    });
                    if let Some(src_idx) = src_index
                        && let Some(dst_idx) = dst_index
                    {
                        Self::draw_bitmap_to_heap(heap, src_idx, dst_idx, x, y);
                    }
                    self.bump_draw(heap, canvas_ref);
                    Ok(Value::Int(0))
                })())
            }
            ("drawTriangle", "(FFFFFFI)V") => Some((|| {
                let canvas_ref = args.first().and_then(|value| value.as_ref());
                let x0 = Self::int_arg(args, 1)?;
                let y0 = Self::int_arg(args, 2)?;
                let x1 = Self::int_arg(args, 3)?;
                let y1 = Self::int_arg(args, 4)?;
                let x2 = Self::int_arg(args, 5)?;
                let y2 = Self::int_arg(args, 6)?;
                let color = Self::int_arg(args, 7)?;
                self.record_draw(heap, canvas_ref, |heap, bitmap| {
                    Self::fill_triangle(heap, bitmap, x0, y0, x1, y1, x2, y2, color);
                });
                Ok(Value::Int(0))
            })()),
            ("drawRoundRect", "(FFFFFI)V") => Some((|| {
                let left = Self::int_arg(args, 1)?;
                let top = Self::int_arg(args, 2)?;
                let right = Self::int_arg(args, 3)?;
                let bottom = Self::int_arg(args, 4)?;
                let rx = Self::int_arg(args, 5)?;
                let ry = Self::int_arg(args, 6)?;
                let color = Self::int_arg(args, 7)?;
                self.record_draw(heap, canvas_ref, |heap, bitmap| {
                    Self::fill_round_rect(heap, bitmap, left, top, right, bottom, rx, ry, color);
                });
                Ok(Value::Int(0))
            })()),
            ("drawOval", "(FFFFI)V") => Some((|| {
                let left = Self::int_arg(args, 1)?;
                let top = Self::int_arg(args, 2)?;
                let right = Self::int_arg(args, 3)?;
                let bottom = Self::int_arg(args, 4)?;
                let color = Self::int_arg(args, 5)?;
                self.record_draw(heap, canvas_ref, |heap, bitmap| {
                    Self::fill_oval(heap, bitmap, left, top, right, bottom, color);
                });
                Ok(Value::Int(0))
            })()),
            ("drawPath", "(Landroid/graphics/Path;Landroid/graphics/Paint;)V") => {
                let path_ref = args.get(1).and_then(|v| v.as_ref());
                let path_index = path_ref.and_then(|r| heap.get(r).map(|_| r));
                let canvas_ref = args.first().and_then(|value| value.as_ref());
                let color: i32 = 0xFF000000u32 as i32;
                if let Some(path_idx) = path_index
                    && let Some(canvas_idx) = canvas_ref.and_then(|canvas| match heap.get(canvas) {
                        Some(Object::Instance { fields, .. }) => {
                            fields.get(&0).and_then(|v| v.as_ref())
                        }
                        _ => None,
                    })
                {
                    Self::draw_path_to_heap(heap, path_idx, canvas_idx, color);
                }
                self.bump_draw(heap, canvas_ref);
                Some(Ok(Value::Int(0)))
            }
            ("save", "()I") => Some(Ok(Value::Int(0))),
            ("restore", "()V") => Some(Ok(Value::Int(0))),
            ("translate", "(FF)V") => Some((|| {
                let _ = (Self::int_arg(args, 1)?, Self::int_arg(args, 2)?);
                Ok(Value::Int(0))
            })()),
            ("scale", "(FF)V") => Some((|| {
                let _ = (Self::int_arg(args, 1)?, Self::int_arg(args, 2)?);
                Ok(Value::Int(0))
            })()),
            ("rotate", "(F)V") => Some((|| {
                let _ = Self::int_arg(args, 1)?;
                Ok(Value::Int(0))
            })()),
            _ => None,
        }
    }

    /// `android.graphics.Paint`: atribut cat hanya direkam dalam sesi.
    pub(crate) fn paint_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "setColor" | "setARGB" | "setAlpha" | "setAntiAlias" | "setTextSize"
            | "setTypeface" | "setStyle" | "setStrokeWidth" | "setShadowLayer" | "getColor" => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    /// `android.view.View$OnClickListener`: klik hanya direkam dalam sesi.
    pub(crate) fn on_click_listener_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "onClick" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.graphics.Bitmap`: bitmap offscreen dalam memori.
    pub(crate) fn bitmap_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("createBitmap", "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;") => {
                Some((|| {
                    let width = Self::int_arg(args, 0)?;
                    let height = Self::int_arg(args, 1)?;
                    if width <= 0 || height <= 0 || width > 8192 || height > 8192 {
                        return Err("Bitmap.createBitmap: ukuran tidak valid".to_string());
                    }
                    let pixels = vec![0u8; width as usize * height as usize * 4];
                    let index = match heap.alloc(Object::Bitmap {
                        width: width as u32,
                        height: height as u32,
                        pixels,
                    }) {
                        Value::Ref(index) => index,
                        _ => return Err("gagal alokasi bitmap heap".to_string()),
                    };
                    // Daftarkan Bitmap di engine grafis dengan id yang sama
                    // agar operasi kanvas dapat disinkronkan ke yang disajikan.
                    let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
                    let graphics_id = g
                        .buat_bitmap(width as u32, height as u32)
                        .map_err(|e| e.to_string())?;
                    self.bitmap_graphics_ids
                        .lock()
                        .expect("kunci pemetaan bitmap")
                        .insert(index, graphics_id);
                    drop(g);
                    Ok(Value::Ref(index))
                })())
            }
            ("getWidth", "()I") => {
                let width = args
                    .first()
                    .and_then(|value| value.as_ref())
                    .and_then(|index| match heap.get(index) {
                        Some(Object::Bitmap { width, .. }) => Some(*width as i32),
                        _ => None,
                    });
                Some(
                    width
                        .map(Value::Int)
                        .ok_or_else(|| "bukan Bitmap".to_string()),
                )
            }
            ("getHeight", "()I") => {
                let height = args
                    .first()
                    .and_then(|value| value.as_ref())
                    .and_then(|index| match heap.get(index) {
                        Some(Object::Bitmap { height, .. }) => Some(*height as i32),
                        _ => None,
                    });
                Some(
                    height
                        .map(Value::Int)
                        .ok_or_else(|| "bukan Bitmap".to_string()),
                )
            }
            ("recycle", "()V") | ("isRecycled", "()Z") => Some(Ok(Value::Int(0))),
            ("getConfig", "()Landroid/graphics/Bitmap$Config;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/graphics/Bitmap$Config;"),
            )),
            _ => None,
        }
    }

    /// `android.graphics.drawable.Drawable` — representasi grafis.
    pub(crate) fn drawable_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("<init>", "()V")
            | ("<init>", "(Landroid/graphics/Bitmap;)V")
            | ("setBounds", "(IIII)V")
            | ("getBounds", "()Landroid/graphics/Rect;")
            | ("draw", "(Landroid/graphics/Canvas;)V")
            | ("setAlpha", "(I)V")
            | ("setColorFilter", "(Landroid/graphics/ColorFilter;)V")
            | ("getIntrinsicWidth", "()I")
            | ("getIntrinsicHeight", "()I")
            | ("getMinimumWidth", "()I")
            | ("getMinimumHeight", "()I")
            | ("setChangingConfigurations", "(I)V")
            | ("getChangingConfigurations", "()I")
            | ("setDither", "(Z)V")
            | ("isDither", "()Z")
            | ("setFilterBitmap", "(Z)V")
            | ("isFilterBitmap", "()Z")
            | ("setAutoMirrored", "(Z)V")
            | ("isAutoMirrored", "()Z")
            | ("setTint", "(I)V")
            | ("setTintList", "(Landroid/content/res/ColorStateList;)V")
            | ("setTintMode", "(Landroid/graphics/PorterDuff$Mode;)V")
            | ("setHotspot", "(FF)V")
            | ("setHotspotBounds", "(IIII)V") => Some(Ok(Value::Int(0))),
            ("getConstantState", "()Landroid/graphics/drawable/Drawable$ConstantState;")
            | ("mutate", "()Landroid/graphics/drawable/Drawable;")
            | ("findDrawableById", "(I)Landroid/graphics/drawable/Drawable;")
            | ("setVisible", "(ZZ)Z") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    pub(crate) fn view_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        let this_ref = args.first().and_then(|value| value.as_ref());
        match (method, signature) {
            ("findViewById", "(I)Landroid/view/View;") => {
                let id = Self::int_arg(args, 1).unwrap_or(0);
                let instance = Self::framework_instance(heap, "Landroid/view/View;");
                if let Some(reference) = instance.as_ref() {
                    self.view_nodes
                        .lock()
                        .expect("kunci view")
                        .insert(reference, id as u32);
                }
                Some(Ok(instance))
            }
            ("getId", "()I") => Some(Ok(Value::Int(
                this_ref
                    .map(|reference| self.view_id_for(reference))
                    .unwrap_or(0),
            ))),
            ("setId", "(I)V") => {
                if let Some(reference) = this_ref {
                    self.view_android_ids
                        .lock()
                        .expect("kunci id view")
                        .insert(reference, Self::int_arg(args, 1).unwrap_or(0));
                }
                Some(Ok(Value::Int(0)))
            }
            ("getVisibility", "()I") => Some(Ok(Value::Int(0))),
            ("measure", "(II)V") | ("layout", "(IIII)V") => Some(Ok(Value::Int(0))),
            ("setVisibility", "(I)V")
            | ("setLayoutParams", "(Landroid/view/ViewGroup$LayoutParams;)V")
            | ("setOnClickListener", "(Landroid/view/View$OnClickListener;)V")
            | ("setEnabled", "(Z)V")
            | ("invalidate", "()V")
            | ("requestLayout", "()V")
            | ("post", "(Ljava/lang/Runnable;)Z")
            | ("postDelayed", "(Ljava/lang/Runnable;J)Z") => Some(Ok(Value::Int(1))),
            ("setOnTouchListener", "(Landroid/view/View$OnTouchListener;)V")
            | ("getContext", "()Landroid/content/Context;")
            | ("setTag", "(Ljava/lang/Object;)V")
            | ("getTag", "()Ljava/lang/Object;")
            | ("bringToFront", "()V")
            | ("setAlpha", "(F)V")
            | ("setTranslationX", "(F)V")
            | ("setTranslationY", "(F)V")
            | ("setTextSize", "(F)V")
            | ("setTextSize", "(II)V")
            | ("setGravity", "(I)V")
            | ("setTextColor", "(I)V")
            | ("setHint", "(I)V")
            | ("setHint", "(Ljava/lang/CharSequence;)V")
            | ("getText", "()Landroid/text/Editable;") => Some(Ok(Self::framework_instance(
                heap,
                "Landroid/text/Editable;",
            ))),
            ("setText", "(Ljava/lang/CharSequence;)V")
            | ("setText", "(Ljava/lang/CharSequence;Z)V")
            | ("getHint", "()Landroid/text/Editable;")
            | ("setSelection", "(I)V")
            | ("getSelectedItemPosition", "()I")
            | ("setAdapter", "(Landroid/widget/SpinnerAdapter;)V")
            | ("setProgress", "(I)V")
            | ("getProgress", "()I")
            | ("setMax", "(I)V")
            | ("getMax", "()I")
            | ("setIndeterminate", "(Z)V")
            | ("isIndeterminate", "()Z")
            | ("updateDate", "(III)Z")
            | ("updateTime", "(II)Z")
            | ("getYear", "()I")
            | ("getMonth", "()I")
            | ("getDayOfMonth", "()I")
            | ("getHour", "()I")
            | ("getMinute", "()I")
            | ("loadUrl", "(Ljava/lang/String;)V")
            | ("loadData", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V")
            | (
                "loadDataWithBaseURL",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
            )
            | ("getSettings", "()Landroid/webkit/WebSettings;")
            | ("setWebViewClient", "(Landroid/webkit/WebViewClient;)V")
            | ("setWebChromeClient", "(Landroid/webkit/WebChromeClient;)V")
            | ("canGoBack", "()Z")
            | ("canGoForward", "()Z")
            | ("goBack", "()V")
            | ("goForward", "()V")
            | ("reload", "()V")
            | ("stopLoading", "()V")
            | ("clearCache", "(Z)V")
            | ("clearHistory", "()V")
            | ("getUrl", "()Ljava/lang/String;")
            | ("getTitle", "()Ljava/lang/String;") => {
                Some(Ok(Self::framework_instance(heap, "Ljava/lang/String;")))
            }
            ("setImageResource", "(I)V")
            | ("setImageBitmap", "(Landroid/graphics/Bitmap;)V")
            | ("setImageDrawable", "(Landroid/graphics/drawable/Drawable;)V")
            | ("setImageURI", "(Landroid/net/Uri;)V")
            | ("getDrawable", "()Landroid/graphics/drawable/Drawable;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/graphics/drawable/Drawable;"),
            )),
            ("setScaleType", "(Landroid/widget/ImageView$ScaleType;)V")
            | ("setAdjustViewBounds", "(Z)V")
            | ("setMaxWidth", "(I)V")
            | ("setMaxHeight", "(I)V")
            | ("setRating", "(F)V")
            | ("getRating", "()F")
            | ("setNumStars", "(I)V")
            | ("getNumStars", "()I")
            | ("setStepSize", "(F)V")
            | ("isChecked", "()Z")
            | ("setChecked", "(Z)V")
            | ("toggle", "()V")
            | ("isEnabled", "()Z")
            | ("setTextOn", "(Ljava/lang/CharSequence;)V")
            | ("setTextOff", "(Ljava/lang/CharSequence;)V")
            | ("setAdapter", "(Landroid/widget/ListAdapter;)V")
            | ("getAdapter", "()Landroid/widget/ListAdapter;")
            | ("getCount", "()I")
            | ("setItemsCanFocus", "(Z)V")
            | ("setDivider", "(Landroid/graphics/drawable/Drawable;)V")
            | ("setDividerHeight", "(I)V")
            | ("setColumnWidth", "(I)V")
            | ("setNumColumns", "(I)V")
            | ("setStretchMode", "(I)V")
            | (
                "setLayoutManager",
                "(Landroidx/recyclerview/widget/RecyclerView$LayoutManager;)V",
            )
            | ("setAdapter", "(Landroidx/recyclerview/widget/RecyclerView$Adapter;)V")
            | ("getAdapter", "()Landroidx/recyclerview/widget/RecyclerView$Adapter;")
            | ("setHasFixedSize", "(Z)V")
            | (
                "addItemDecoration",
                "(Landroidx/recyclerview/widget/RecyclerView$ItemDecoration;)V",
            )
            | (
                "removeItemDecoration",
                "(Landroidx/recyclerview/widget/RecyclerView$ItemDecoration;)V",
            )
            | ("scrollToPosition", "(I)V")
            | ("smoothScrollToPosition", "(I)V")
            | ("setCurrentTab", "(I)V")
            | ("getCurrentTab", "()I")
            | ("getTabCount", "()I")
            | ("addTab", "(Landroid/widget/TabHost$TabSpec;)V")
            | ("setOnTabChangedListener", "(Landroid/widget/TabHost$OnTabChangeListener;)V")
            | ("setCurrentItem", "(I)V")
            | ("getCurrentItem", "()I")
            | ("setAdapter", "(Landroidx/viewpager/widget/PagerAdapter;)V")
            | ("getAdapter", "()Landroidx/viewpager/widget/PagerAdapter;")
            | (
                "setDrawerListener",
                "(Landroidx/drawerlayout/widget/DrawerLayout$DrawerListener;)V",
            )
            | ("openDrawer", "(I)V")
            | ("closeDrawer", "(I)V")
            | ("isDrawerOpen", "(I)Z")
            | (
                "setNavigationItemSelectedListener",
                "(Landroid/view/NavigationView$OnNavigationItemSelectedListener;)V",
            )
            | ("setCheckedItem", "(I)V")
            | ("getCheckedItem", "()I")
            | ("inflateMenu", "(I)V")
            | ("getMenu", "()Landroid/view/Menu;") => {
                Some(Ok(Self::framework_instance(heap, "Landroid/view/Menu;")))
            }
            ("add", "(I)Landroid/view/MenuItem;")
            | ("add", "(IIILjava/lang/CharSequence;)Landroid/view/MenuItem;")
            | ("findItem", "(I)Landroid/view/MenuItem;")
            | ("setGroupCheckable", "(IZZ)V")
            | ("setGroupEnabled", "(IZ)V")
            | ("setGroupVisible", "(IZ)V")
            | ("removeItem", "(I)Z")
            | ("clear", "()V")
            | ("getItem", "(I)Landroid/view/MenuItem;")
            | ("size", "()I")
            | ("hasVisibleItems", "()Z")
            | ("performIdentifierAction", "(II)Z")
            | ("performShortcut", "(II I)Z")
            | ("getTitle", "()Ljava/lang/CharSequence;") => Some(Ok(Self::framework_instance(
                heap,
                "Ljava/lang/CharSequence;",
            ))),
            ("setIcon", "(I)V")
            | ("setIcon", "(Landroid/graphics/drawable/Drawable;)V")
            | ("setCheckable", "(Z)V")
            | ("setVisible", "(Z)V")
            | (
                "setOnMenuItemClickListener",
                "(Landroid/view/MenuItem$OnMenuItemClickListener;)V",
            )
            | ("getOrder", "()I")
            | ("setOrder", "(I)V")
            | ("getGroupId", "()I")
            | ("getItemId", "()I")
            | ("getWidth", "()I")
            | ("getHeight", "()I")
            | ("getLeft", "()I")
            | ("getTop", "()I")
            | ("getRight", "()I")
            | ("getBottom", "()I")
            | ("getPaddingLeft", "()I")
            | ("getPaddingTop", "()I")
            | ("getPaddingRight", "()I")
            | ("getPaddingBottom", "()I")
            | ("setPadding", "(IIII)V")
            | ("setClickable", "(Z)V")
            | ("isClickable", "()Z")
            | ("setFocusable", "(Z)V")
            | ("isFocusable", "()Z")
            | ("setSelected", "(Z)V")
            | ("isSelected", "()Z")
            | ("setActivated", "(Z)V")
            | ("isActivated", "()Z")
            | ("setLayerType", "(I)V")
            | ("getLayerType", "()I")
            | ("setDrawingCacheEnabled", "(Z)V")
            | ("isDrawingCacheEnabled", "()Z")
            | ("setHorizontalFadingEdgeEnabled", "(Z)V")
            | ("isHorizontalFadingEdgeEnabled", "()Z")
            | ("setVerticalFadingEdgeEnabled", "(Z)V")
            | ("isVerticalFadingEdgeEnabled", "()Z")
            | ("setFadingEdgeLength", "(I)V")
            | ("getFadingEdgeLength", "()I")
            | ("setClipToPadding", "(Z)V")
            | ("isClipToPadding", "()Z")
            | ("setClipChildren", "(Z)V")
            | ("isClipChildren", "()Z")
            | ("setOnFocusChangeListener", "(Landroid/view/View$OnFocusChangeListener;)V")
            | ("setOnLongClickListener", "(Landroid/view/View$OnLongClickListener;)V")
            | ("setOnKeyListener", "(Landroid/view/View$OnKeyListener;)V")
            | ("setOnLayoutChangeListener", "(Landroid/view/View$OnLayoutChangeListener;)V")
            | (
                "setOnAttachStateChangeListener",
                "(Landroid/view/View$OnAttachStateChangeListener;)V",
            )
            | (
                "setOnSystemUiVisibilityChangeListener",
                "(Landroid/view/View$OnSystemUiVisibilityChangeListener;)V",
            )
            | (
                "setOnWindowFocusChangeListener",
                "(Landroid/view/View$OnWindowFocusChangeListener;)V",
            )
            | ("setOnWindowAttachListener", "(Landroid/view/View$OnWindowAttachListener;)V")
            | ("setOnWindowDetachListener", "(Landroid/view/View$OnWindowDetachListener;)V") => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    pub(crate) fn view_group_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        let parent_ref = args.first().and_then(|value| value.as_ref()).unwrap_or(0);
        match (method, signature) {
            ("addView", "(Landroid/view/View;)V")
            | ("addView", "(Landroid/view/View;I)V")
            | ("addView", "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V") => {
                let child_ref = args.get(1).and_then(|value| value.as_ref());
                if let Some(child_ref) = child_ref {
                    let child_class = heap
                        .get(child_ref)
                        .map(|object| match object {
                            Object::Instance { type_name, .. } => type_name.clone(),
                            _ => "Landroid/view/View;".to_string(),
                        })
                        .unwrap_or_else(|| "Landroid/view/View;".to_string());
                    self.add_view_child(parent_ref, child_ref, &child_class);
                }
                Some(Ok(Value::Int(0)))
            }
            ("removeView", "(Landroid/view/View;)V")
            | ("removeViewAt", "(I)V")
            | ("removeAllViews", "()V") => Some(Ok(Value::Int(0))),
            ("getChildCount", "()I") => {
                Some(Ok(Value::Int(self.view_child_count(parent_ref) as i32)))
            }
            ("getChildAt", "(I)Landroid/view/View;") => {
                let index = Self::int_arg(args, 1).unwrap_or(0);
                match self.view_child_at(heap, parent_ref, index) {
                    Some(value) => Some(Ok(value)),
                    None => Some(Ok(Value::Int(0))),
                }
            }
            ("offsetDescendantRectToMyCoords", "(Landroid/graphics/Rect;)Z")
            | ("offsetRectIntoDescendantCoords", "(Landroid/view/View;Landroid/graphics/Rect;)Z")
            | ("requestTransparentRegion", "()V")
            | ("isChildrenDrawingOrderEnabled", "()Z")
            | ("setChildrenDrawingOrderEnabled", "(Z)V")
            | ("getChildrenDrawingOrder", "(II)I") => Some(Ok(Value::Int(0))),
            _ => self.view_method(heap, method, signature, args),
        }
    }

    pub(crate) fn ensure_view_node(&self, reference: u32, class_name: &str) -> u32 {
        {
            let ids = self.view_nodes.lock().expect("kunci view");
            if let Some(id) = ids.get(&reference) {
                return *id;
            }
        }
        let kind = if class_name.contains("ViewGroup")
            || class_name.contains("FrameLayout")
            || class_name.contains("LinearLayout")
            || class_name.contains("RelativeLayout")
        {
            ViewKind::ViewGroup
        } else {
            ViewKind::View
        };
        let id = self
            .view_hierarchy
            .lock()
            .expect("kunci hierarki view")
            .add_view(View::new(0, class_name, kind), None)
            .unwrap_or(0);
        self.view_nodes
            .lock()
            .expect("kunci view")
            .insert(reference, id);
        id
    }

    pub(crate) fn add_view_child(&self, parent_ref: u32, child_ref: u32, child_class: &str) {
        let parent_id = self.ensure_view_node(parent_ref, "android.view.ViewGroup");
        let mut ids = self.view_nodes.lock().expect("kunci view");
        if ids.contains_key(&child_ref) {
            return;
        }
        let id = self
            .view_hierarchy
            .lock()
            .expect("kunci hierarki view")
            .add_view(View::new(0, child_class, ViewKind::View), Some(parent_id))
            .unwrap_or(0);
        ids.insert(child_ref, id);
    }

    pub(crate) fn view_child_count(&self, parent_ref: u32) -> usize {
        let parent_id = match self
            .view_nodes
            .lock()
            .expect("kunci view")
            .get(&parent_ref)
            .copied()
        {
            Some(id) => id,
            None => return 0,
        };
        self.view_hierarchy
            .lock()
            .expect("kunci hierarki view")
            .view_by_id(parent_id)
            .map(|view| view.children.len())
            .unwrap_or(0)
    }

    pub(crate) fn view_child_at(
        &self,
        heap: &mut Heap,
        parent_ref: u32,
        index: i32,
    ) -> Option<Value> {
        let parent_id = self
            .view_nodes
            .lock()
            .expect("kunci view")
            .get(&parent_ref)
            .copied()?;
        let child_id = self
            .view_hierarchy
            .lock()
            .expect("kunci hierarki view")
            .view_by_id(parent_id)?
            .children
            .get(index as usize)
            .copied()?;
        let instance = Self::framework_instance(heap, "Landroid/view/View;");
        if let Some(reference) = instance.as_ref() {
            self.view_nodes
                .lock()
                .expect("kunci view")
                .insert(reference, child_id);
        }
        Some(instance)
    }

    pub(crate) fn view_id_for(&self, reference: u32) -> i32 {
        if let Some(id) = self
            .view_android_ids
            .lock()
            .expect("kunci id view")
            .get(&reference)
            .copied()
        {
            return id;
        }
        self.view_nodes
            .lock()
            .expect("kunci view")
            .get(&reference)
            .copied()
            .unwrap_or(0) as i32
    }

    /// Render hierarki layout ke bitmap offscreen dan simpan di graphics engine.
    /// Mengembalikan daftar bounds setiap view untuk pelaporan draw_calls.
    pub(crate) fn render_layout_to_bitmap(
        &self,
        _heap: &mut Heap,
        _root_id: u32,
    ) -> Vec<ViewBounds> {
        let hierarchy = self.view_hierarchy.lock().expect("kunci hierarki view");
        let bounds = hierarchy.layout(640, 480);
        drop(hierarchy);

        let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
        let bitmap_id = g.buat_bitmap(640, 480).unwrap_or(0);
        let _ = g.draw_color(bitmap_id, arunika_graphics_engine::Color::WHITE);
        for b in &bounds {
            let _ = g.draw_rect(
                bitmap_id,
                b.x,
                b.y,
                b.x + b.width,
                b.y + b.height,
                arunika_graphics_engine::Color::BLACK,
            );
        }
        // Simpan bitmap terakhir agar graphics_bitmaps() dapat dibaca pemanggil.
        let mut last = self
            .last_rendered_bitmap
            .lock()
            .expect("kunci bitmap terakhir");
        *last = Some(bitmap_id);
        // Tandai sebagai bitmap presentable (konten asli dari layout aplikasi).
        *self
            .presentable_bitmap_id
            .lock()
            .expect("kunci bitmap presentable") = Some(bitmap_id);
        drop(last);
        bounds
    }

    /// Render teks ke bitmap heap menggunakan font bitmap 5x7 sederhana.
    /// Digunakan oleh `android.graphics.Canvas.drawText` agar konten teks
    /// asli dari APK muncul di window host, bukan hanya placeholder.
    fn draw_text_to_heap(
        heap: &mut Heap,
        bitmap_index: u32,
        text: &str,
        x: i32,
        y: i32,
        color: i32,
    ) {
        let rgba = [
            ((color >> 16) & 0xFF) as u8,
            ((color >> 8) & 0xFF) as u8,
            (color & 0xFF) as u8,
            0xFF,
        ];
        let Some(Object::Bitmap {
            width,
            height,
            pixels,
        }) = heap.get_mut(bitmap_index)
        else {
            return;
        };
        let (w, h) = (*width as i32, *height as i32);
        let mut cx = x;
        for ch in text.chars() {
            let pattern = Self::font_pattern_5x7(ch);
            for (dy, row) in pattern.iter().enumerate() {
                for (dx, bit) in row.iter().enumerate() {
                    if *bit != 0 {
                        let px = cx + dx as i32;
                        let py = y + dy as i32;
                        if px >= 0 && py >= 0 && px < w && py < h {
                            let i = ((py as usize) * (w as usize) + (px as usize)) * 4;
                            if i + 3 < pixels.len() {
                                pixels[i] = rgba[0];
                                pixels[i + 1] = rgba[1];
                                pixels[i + 2] = rgba[2];
                                pixels[i + 3] = rgba[3];
                            }
                        }
                    }
                }
            }
            cx += 6;
        }
    }

    /// Pola font bitmap 5x7 untuk karakter dasar.
    /// Setiap baris adalah 5 bit (1 = piksel dihidupkan), dari atas ke bawah.
    fn font_pattern_5x7(ch: char) -> [[u8; 5]; 7] {
        match ch {
            ' ' => [[0, 0, 0, 0, 0]; 7],
            '0' => [
                [0, 1, 1, 1, 0],
                [1, 0, 0, 0, 1],
                [1, 0, 0, 0, 1],
                [1, 0, 0, 0, 1],
                [1, 0, 0, 0, 1],
                [1, 0, 0, 0, 1],
                [0, 1, 1, 1, 0],
            ],
            '1' => [
                [0, 0, 1, 0, 0],
                [0, 1, 1, 0, 0],
                [1, 0, 1, 0, 0],
                [0, 0, 1, 0, 0],
                [0, 0, 1, 0, 0],
                [0, 0, 1, 0, 0],
                [1, 1, 1, 1, 1],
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
                [1, 0, 0, 0, 0],
                [1, 0, 0, 0, 0],
            ],
            '8' => [
                [0, 1, 1, 1, 0],
                [1, 0, 0, 0, 1],
                [0, 1, 1, 1, 0],
                [1, 0, 0, 0, 1],
                [0, 1, 1, 1, 0],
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
            'A' => [
                [0, 1, 1, 1, 0],
                [1, 0, 0, 0, 1],
                [1, 0, 0, 0, 1],
                [1, 1, 1, 1, 1],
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
                [1, 0, 0, 0, 1],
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
            _ => [[0, 0, 0, 0, 0]; 7],
        }
    }

    /// Salin piksel bitmap sumber ke bitmap target di heap.
    /// Digunakan oleh `android.graphics.Canvas.drawBitmap` untuk menyalin
    /// konten gambar asli dari APK ke target kanvas, lalu disinkronkan ke
    /// graphics engine via `bump_draw`.
    fn draw_bitmap_to_heap(heap: &mut Heap, src_index: u32, dst_index: u32, dx: i32, dy: i32) {
        let (src_pixels, src_w, src_h) = match heap.get(src_index) {
            Some(Object::Bitmap {
                width,
                height,
                pixels,
            }) => (pixels.clone(), *width as i32, *height as i32),
            _ => return,
        };
        let Some(Object::Bitmap {
            width,
            height,
            pixels,
        }) = heap.get_mut(dst_index)
        else {
            return;
        };
        let (dw, dh) = (*width as i32, *height as i32);
        for sy in 0..src_h {
            for sx in 0..src_w {
                let px = dx + sx;
                let py = dy + sy;
                if px >= 0 && py >= 0 && px < dw && py < dh {
                    let src_i = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
                    let dst_i = ((py as usize) * (dw as usize) + (px as usize)) * 4;
                    if src_i + 3 < src_pixels.len() && dst_i + 3 < pixels.len() {
                        pixels[dst_i] = src_pixels[src_i];
                        pixels[dst_i + 1] = src_pixels[src_i + 1];
                        pixels[dst_i + 2] = src_pixels[src_i + 2];
                        pixels[dst_i + 3] = src_pixels[src_i + 3];
                    }
                }
            }
        }
    }
}
