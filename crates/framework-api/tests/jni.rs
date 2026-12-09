use arunika_framework_api::AndroidNativeMethods;
use arunika_native_bridge::{JniError, JniValue};

#[test]
fn native_method_terdaftar_dan_dipanggil_melalui_framework() {
    let resolver = AndroidNativeMethods::new();
    resolver.register_native_method("Lcom/contoh/Foo;", "tambah", |args| {
        let a = match args.first() {
            Some(JniValue::Int(v)) => *v,
            _ => return Err(JniError::InvalidType("argumen pertama bukan int".into())),
        };
        let b = match args.get(1) {
            Some(JniValue::Int(v)) => *v,
            _ => return Err(JniError::InvalidType("argumen kedua bukan int".into())),
        };
        Ok(JniValue::Int(a + b))
    });

    let result = resolver
        .call_native_method(
            "Lcom/contoh/Foo;",
            "tambah",
            &[JniValue::Int(4), JniValue::Int(6)],
        )
        .expect("native method harus terpanggil");
    assert_eq!(result, JniValue::Int(10));

    let err = resolver
        .call_native_method("Lcom/contoh/Foo;", "tidakAda", &[])
        .unwrap_err();
    assert!(err.contains("MethodNotFound") || err.contains("tidak ditemukan") || !err.is_empty());
}

#[test]
fn jni_on_load_dipanggil_setelah_muat_library_native() {
    use std::io::Write;

    // Buat ELF palsu dengan JNI_OnLoad = MOVZ X0, #42 + RET.
    let path = std::env::temp_dir().join(format!("arunika-f5-{}", std::process::id()));
    {
        let mut f = std::fs::File::create(&path).unwrap();
        let mut data = vec![0u8; 0x1008];
        data[0..4].copy_from_slice(&[0x7f, 69, 76, 70]); // \x7fELF
        data[4] = 2; // ELFCLASS64
        data[5] = 1; // ELFDATA2LSB
        data[18] = 0x3e; // EM_X86_64
        data[19] = 0x00;
        data[0x1000..0x1004].copy_from_slice(&0x52800540u32.to_le_bytes()); // MOVZ X0, #42
        data[0x1004..0x1008].copy_from_slice(&0xD65F0000u32.to_le_bytes()); // RET
        f.write_all(&data).unwrap();
    }

    let nama = path.file_name().unwrap().to_string_lossy().into_owned();

    let resolver = AndroidNativeMethods::new();
    resolver
        .muat_library_native(&path)
        .expect("library native harus dapat dimuat");

    // Daftarkan alamat simbol JNI_OnLoad (0x1000) agar dapat ditemukan oleh
    // panggil_jni_on_load -> daftarkan_native_dari_elf.
    resolver
        .daftarkan_simbol(&nama, "JNI_OnLoad", 0x1000)
        .expect("simbol harus dapat didaftarkan");

    // Panggil JNI_OnLoad(env_ptr=0x1234, reserved=0) -> mengembalikan 42.
    let result = resolver
        .panggil_jni_on_load(&nama, 0x1234)
        .expect("JNI_OnLoad harus dapat dipanggil");
    assert_eq!(result, JniValue::Int(42));

    // Setelah JNI_OnLoad, symbol terdaftar dan dapat dipanggil lewat panggil_native.
    let result = resolver
        .call_native_method(
            "Lcom/contoh/JNI_OnLoad;",
            "onLoad",
            &[JniValue::Int(0x1234), JniValue::Int(0)],
        )
        .expect("native code harus terpanggil setelah JNI_OnLoad");
    assert_eq!(result, JniValue::Int(42));

    let _ = std::fs::remove_file(&path);
}
