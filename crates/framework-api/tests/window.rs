use std::collections::HashMap;

use arunika_dex_engine::{Heap, NativeResolver, Object, Value};
use arunika_framework_api::AndroidNativeMethods;

fn canvas_instance(heap: &mut Heap) -> Value {
    heap.alloc(Object::Instance {
        type_name: "Landroid/graphics/Canvas;".to_string(),
        fields: HashMap::new(),
    })
}

#[test]
fn bitmap_create_dan_ukuran() {
    let resolver = AndroidNativeMethods::new();
    let mut heap = Heap::new();
    let bitmap = resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Bitmap;",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[Value::Int(12), Value::Int(34), Value::Int(0)],
        )
        .expect("createBitmap tersedia")
        .expect("createBitmap berhasil");
    let w = resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Bitmap;",
            "getWidth",
            "()I",
            &[bitmap],
        )
        .expect("getWidth tersedia")
        .expect("getWidth berhasil");
    let h = resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Bitmap;",
            "getHeight",
            "()I",
            &[bitmap],
        )
        .expect("getHeight tersedia")
        .expect("getHeight berhasil");
    assert_eq!(w, Value::Int(12));
    assert_eq!(h, Value::Int(34));
}

#[test]
fn kanvas_menggambar_merekam_state_jendela() {
    let resolver = AndroidNativeMethods::new();
    let mut heap = Heap::new();
    let bitmap = resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Bitmap;",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[Value::Int(8), Value::Int(8), Value::Int(0)],
        )
        .expect("createBitmap berhasil")
        .expect("bitmap");
    let canvas = canvas_instance(&mut heap);
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "<init>",
            "(Landroid/graphics/Bitmap;)V",
            &[canvas, bitmap],
        )
        .expect("init tersedia")
        .expect("init berhasil");
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "drawColor",
            "(I)V",
            &[canvas, Value::Int(0x11223333)],
        )
        .expect("drawColor tersedia")
        .expect("drawColor berhasil");
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "drawRect",
            "(FFFFI)V",
            &[
                canvas,
                Value::Int(0),
                Value::Int(0),
                Value::Int(4),
                Value::Int(4),
                Value::Int(0x000000FF),
            ],
        )
        .expect("drawRect tersedia")
        .expect("drawRect berhasil");

    let state = resolver.window_state();
    assert!(
        state.present,
        "jendela harus ditandai terpakai setelah menggambar"
    );
    assert_eq!(state.draw_calls, 2, "dua operasi gambar terekam");
}

#[test]
fn piksel_kanvas_sinkron_ke_bitmap_yang_disajikan() {
    let resolver = AndroidNativeMethods::new();
    let mut heap = Heap::new();
    let bitmap = resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Bitmap;",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[Value::Int(4), Value::Int(4), Value::Int(0)],
        )
        .expect("createBitmap berhasil")
        .expect("bitmap");
    let canvas = canvas_instance(&mut heap);
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "<init>",
            "(Landroid/graphics/Bitmap;)V",
            &[canvas, bitmap],
        )
        .expect("init tersedia")
        .expect("init berhasil");
    // Isi seluruh kanvas dengan warna 0x11223333 (RGBA = 0x22,0x33,0x33,0xFF).
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "drawColor",
            "(I)V",
            &[canvas, Value::Int(0x11223333)],
        )
        .expect("drawColor tersedia")
        .expect("drawColor berhasil");

    let disajikan = resolver.graphics_bitmaps();
    assert!(
        !disajikan.is_empty(),
        "harus ada bitmap yang disajikan ke jendela"
    );
    let cocok = disajikan.iter().any(|b| {
        b.lebar == 4
            && b.tinggi == 4
            && b.piksel
                .iter()
                .all(|&p| p == 0x22 || p == 0x33 || p == 0xFF)
            && b.piksel.chunks(4).all(|c| c == [0x22, 0x33, 0x33, 0xFF])
    });
    assert!(
        cocok,
        "piksel kanvas harus sinkron ke bitmap yang disajikan, bukan placeholder"
    );
}

#[test]
fn kanvas_drawtriangle_mengisi_segitiga_dan_sinkron_ke_bitmap() {
    let resolver = AndroidNativeMethods::new();
    let mut heap = Heap::new();
    let bitmap = resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Bitmap;",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[Value::Int(8), Value::Int(8), Value::Int(0)],
        )
        .expect("createBitmap berhasil")
        .expect("bitmap");
    let canvas = canvas_instance(&mut heap);
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "<init>",
            "(Landroid/graphics/Bitmap;)V",
            &[canvas, bitmap],
        )
        .expect("init tersedia")
        .expect("init berhasil");
    // Segitiga (1,1), (5,1), (3,5) dengan warna merah 0x00FF0000.
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "drawTriangle",
            "(FFFFFFI)V",
            &[
                canvas,
                Value::Int(1),
                Value::Int(1),
                Value::Int(5),
                Value::Int(1),
                Value::Int(3),
                Value::Int(5),
                Value::Int(0x00FF0000),
            ],
        )
        .expect("drawTriangle tersedia")
        .expect("drawTriangle berhasil");

    let disajikan = resolver.graphics_bitmaps();
    assert!(
        !disajikan.is_empty(),
        "harus ada bitmap yang disajikan ke jendela"
    );
    let ada_merah = disajikan.iter().any(|b| {
        b.lebar == 8 && b.tinggi == 8 && b.piksel.chunks(4).any(|c| c == [0xFF, 0x00, 0x00, 0xFF])
    });
    assert!(ada_merah, "piksel segitiga harus terwarnai merah");
    let di_luar_benar = disajikan.iter().any(|b| {
        b.lebar == 8
            && b.tinggi == 8
            && b.piksel.len() > 4
            && b.piksel[0..4] != [0xFF, 0x00, 0x00, 0xFF]
    });
    assert!(di_luar_benar, "piksel di luar segitiga harus tidak berubah");
}

#[test]
fn window_setcontentview_menandai_jendela_dengan_dimensi_default() {
    let resolver = AndroidNativeMethods::new();
    let mut heap = Heap::new();
    let window = resolver
        .invoke_described(
            &mut heap,
            "Landroid/app/Activity;",
            "getWindow",
            "()Landroid/view/Window;",
            &[Value::Int(0)],
        )
        .expect("getWindow tersedia")
        .expect("getWindow berhasil");
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/view/Window;",
            "setContentView",
            "(I)V",
            &[window, Value::Int(2131230768)],
        )
        .expect("setContentView tersedia")
        .expect("setContentView berhasil");
    let state = resolver.window_state();
    assert!(state.present);
    assert!(
        state.width > 0 && state.height > 0,
        "dimensi virtual default diisi"
    );
}

#[test]
fn surface_view_lock_canvas_dan_unlock_canvas_post_menampilkan_jendela() {
    let resolver = AndroidNativeMethods::new();
    let mut heap = Heap::new();

    // SurfaceView.getHolder() -> SurfaceHolder.
    let surface_view = resolver
        .invoke_described(
            &mut heap,
            "Landroid/view/SurfaceView;",
            "<init>",
            "()V",
            &[Value::Int(0)],
        )
        .expect("SurfaceView <init> tersedia")
        .expect("SurfaceView berhasil dibuat");
    let holder = resolver
        .invoke_described(
            &mut heap,
            "Landroid/view/SurfaceView;",
            "getHolder",
            "()Landroid/view/SurfaceHolder;",
            &[surface_view],
        )
        .expect("getHolder tersedia")
        .expect("getHolder berhasil");

    // Buat bitmap surface dan Canvas yang menargetkannya (mirip Fase 4).
    let bitmap = resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Bitmap;",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[Value::Int(4), Value::Int(4), Value::Int(0)],
        )
        .expect("createBitmap tersedia")
        .expect("createBitmap berhasil");
    let canvas = heap.alloc(Object::Instance {
        type_name: "Landroid/graphics/Canvas;".to_string(),
        fields: HashMap::from([(0, bitmap)]),
    });

    // SurfaceHolder.lockCanvas() -> Canvas (kembalikan canvas yang sama).
    let _ = resolver
        .invoke_described(
            &mut heap,
            "Landroid/view/SurfaceHolder;",
            "lockCanvas",
            "()Landroid/graphics/Canvas;",
            &[holder],
        )
        .expect("lockCanvas tersedia")
        .expect("lockCanvas berhasil");

    // Gambar warna via Canvas -> sinkron ke bitmap surface (Fase 4).
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/graphics/Canvas;",
            "drawColor",
            "(I)V",
            &[canvas, Value::Int(0x00FF0000)],
        )
        .expect("drawColor tersedia")
        .expect("drawColor berhasil");

    // SurfaceHolder.unlockCanvasAndPost(canvas) -> present jendela.
    resolver
        .invoke_described(
            &mut heap,
            "Landroid/view/SurfaceHolder;",
            "unlockCanvasAndPost",
            "(Landroid/graphics/Canvas;)V",
            &[holder, canvas],
        )
        .expect("unlockCanvasAndPost tersedia")
        .expect("unlockCanvasAndPost berhasil");

    let state = resolver.window_state();
    assert!(
        state.present,
        "jendela harus ditandai present setelah unlockCanvasAndPost"
    );
    let disajikan = resolver.graphics_bitmaps();
    assert!(
        !disajikan.is_empty(),
        "harus ada bitmap surface yang disajikan ke window"
    );
}

#[test]
fn create_default_window_bitmap_mengisi_bitmap_dengan_gradien() {
    let resolver = AndroidNativeMethods::new();

    // Sebelum create_default_window_bitmap, tidak ada bitmap
    assert!(resolver.graphics_bitmaps().is_empty());

    // Buat bitmap default dengan ukuran 4x4
    let _bitmap_id = resolver
        .create_default_window_bitmap(4, 4)
        .expect("create_default_window_bitmap berhasil");

    // Bitmap harus ada di graphics engine
    let bitmaps = resolver.graphics_bitmaps();
    assert_eq!(bitmaps.len(), 1);
    let bitmap = &bitmaps[0];

    // Bitmap harus berukuran 4x4
    assert_eq!(bitmap.lebar, 4);
    assert_eq!(bitmap.tinggi, 4);

    // Piksel harus diisi dengan gradient (tidak semua hitam)
    let mut all_black = true;
    for chunk in bitmap.piksel.chunks(4) {
        if chunk[0] != 0 || chunk[1] != 0 || chunk[2] != 0 {
            all_black = false;
            break;
        }
    }
    assert!(
        !all_black,
        "bitmap harus terisi dengan gradient, bukan hitam"
    );

    // Piksel pertama (kiri-atas) harus (0, 0, 128) karena B channel hardcoded 128
    assert_eq!(bitmap.piksel[0], 0x00, "R harus 0 di kiri-atas");
    assert_eq!(bitmap.piksel[1], 0x00, "G harus 0 di kiri-atas");
    assert_eq!(bitmap.piksel[2], 128, "B harus 128 di kiri-atas");

    // Piksel kanan-bawah harus memiliki nilai non-nol
    let last_idx = bitmap.piksel.len() - 4;
    assert!(
        bitmap.piksel[last_idx] > 0,
        "piksel kanan-bawah harus non-nol"
    );
    assert!(
        bitmap.piksel[last_idx + 1] > 0,
        "G harus non-nol di kanan-bawah"
    );
}
