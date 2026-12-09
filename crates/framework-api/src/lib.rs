use serde::Serialize;
use thiserror::Error;

pub mod native;

pub use native::{AndroidNativeMethods, AppManifest};

#[derive(Debug, Error)]
pub enum FrameworkError {
    #[error("API Android belum tersedia: {0}")]
    Unavailable(String),
    #[error("runtime belum siap: {0}")]
    NotImplemented(String),
    #[error("konteks runtime tidak valid: {0}")]
    InvalidContext(String),
}

/// Model selidik tahap awal untuk cakupan framework API.
///
/// Kelompok API mengikuti pendekatan bertahap di DESIGN.md.
/// Saat ini masih dalam tahap definisi, bukan implementasi.
#[derive(Debug, Clone, Serialize)]
pub struct ApiCoverageGroup {
    pub group: String,
    pub available: Vec<String>,
    pub unavailable: Vec<String>,
    pub phase: String,
}

impl ApiCoverageGroup {
    pub fn new(group: &str, phase: &str) -> Self {
        Self {
            group: group.to_owned(),
            available: Vec::new(),
            unavailable: Vec::new(),
            phase: phase.to_owned(),
        }
    }

    pub fn declare_available(&mut self, api: &str) {
        if !self.available.contains(&api.to_owned()) {
            self.available.push(api.to_owned());
        }
    }

    pub fn declare_unavailable(&mut self, api: &str) {
        if !self.unavailable.contains(&api.to_owned()) {
            self.unavailable.push(api.to_owned());
        }
    }
}

impl Default for ApiCoverageGroup {
    fn default() -> Self {
        Self::new("android.util", "fase-0")
    }
}

/// Model kesadaran lintas kelompok API yang sedang dibangun.
#[derive(Debug, Clone, Serialize)]
pub struct FrameworkCoverageModel {
    pub groups: Vec<ApiCoverageGroup>,
}

impl FrameworkCoverageModel {
    pub fn empty() -> Self {
        Self { groups: Vec::new() }
    }

    pub fn with_group(group: &str, phase: &str) -> Self {
        Self {
            groups: vec![ApiCoverageGroup::new(group, phase)],
        }
    }

    pub fn declare_available(&mut self, group_name: &str, api: &str) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.group == group_name) {
            group.declare_available(api);
        } else {
            let mut group = ApiCoverageGroup::new(group_name, "fase-0");
            group.declare_available(api);
            self.groups.push(group);
        }
    }

    pub fn declare_unavailable(&mut self, group_name: &str, api: &str) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.group == group_name) {
            group.declare_unavailable(api);
        } else {
            let mut group = ApiCoverageGroup::new(group_name, "fase-0");
            group.declare_unavailable(api);
            self.groups.push(group);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AndroidNativeMethods, ApiCoverageGroup, FrameworkCoverageModel};
    use arunika_dex_engine::{Heap, NativeResolver, Object, Value};
    use arunika_native_bridge::{JniError, JniValue};

    #[test]
    fn native_resolver_dispatch_ke_math_abs() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/lang/Math;",
            "abs",
            "(I)I",
            &[Value::Int(-7)],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(7));
    }

    #[test]
    fn native_resolver_dispatch_ke_linked_list_init() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let object_ref = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Ljava/util/LinkedList;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/util/LinkedList;",
            "<init>",
            "()V",
            &[object_ref],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(0));
        match heap.get(object_ref.as_ref().unwrap()) {
            Some(arunika_dex_engine::Object::List { elements, .. }) => {
                assert!(elements.is_empty());
            }
            other => panic!("harus menjadi Object::List, ditemukan {:?}", other),
        }
    }

    #[test]
    fn native_resolver_dispatch_ke_file_get_absolute_path() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let object_ref = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Ljava/io/File;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/io/File;",
            "getAbsolutePath",
            "()Ljava/lang/String;",
            &[object_ref],
        );
        assert!(result.is_some());
    }

    #[test]
    fn native_resolver_dispatch_ke_file_input_stream_available() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let object_ref = heap.alloc(arunika_dex_engine::Object::Stream {
            type_name: "Ljava/io/FileInputStream;".to_owned(),
            name: "test.txt".to_owned(),
            data: Vec::new(),
            position: 0,
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/io/FileInputStream;",
            "available",
            "()I",
            &[object_ref],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(0));
    }

    #[test]
    fn native_resolver_dispatch_ke_reentrant_lock_init() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let object_ref = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Ljava/util/concurrent/locks/ReentrantLock;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/util/concurrent/locks/ReentrantLock;",
            "<init>",
            "()V",
            &[object_ref],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(0));
    }

    #[test]
    fn native_resolver_dispatch_ke_thread_current_thread() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/lang/Thread;",
            "currentThread",
            "()Ljava/lang/Thread;",
            &[],
        );
        assert!(result.is_some());
        let value = result.unwrap().unwrap();
        assert!(matches!(value, Value::Ref(_)));
    }

    #[test]
    fn native_resolver_dispatch_ke_local_socket_init() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let object_ref = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Landroid/net/LocalSocket;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Landroid/net/LocalSocket;",
            "<init>",
            "()V",
            &[object_ref],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(0));
    }

    #[test]
    fn native_resolver_dispatch_ke_text_utils_is_empty() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let empty = heap.alloc(arunika_dex_engine::Object::String("".to_string()));
        let nonempty = heap.alloc(arunika_dex_engine::Object::String("a".to_string()));
        let r1 = resolver.invoke_described(
            &mut heap,
            "Landroid/text/TextUtils;",
            "isEmpty",
            "(Ljava/lang/CharSequence;)Z",
            &[empty],
        );
        let r2 = resolver.invoke_described(
            &mut heap,
            "Landroid/text/TextUtils;",
            "isEmpty",
            "(Ljava/lang/CharSequence;)Z",
            &[nonempty],
        );
        assert_eq!(r1.unwrap().unwrap(), Value::Int(1));
        assert_eq!(r2.unwrap().unwrap(), Value::Int(0));
    }

    #[test]
    fn native_resolver_dispatch_ke_timer_task_init() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let object_ref = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Ljava/util/TimerTask;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/util/TimerTask;",
            "<init>",
            "()V",
            &[object_ref],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(0));
    }

    #[test]
    fn native_resolver_dispatch_ke_executors_new_fixed_thread_pool() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/util/concurrent/Executors;",
            "newFixedThreadPool",
            "(I)Ljava/util/concurrent/ExecutorService;",
            &[Value::Int(2)],
        );
        assert!(result.is_some());
        assert!(matches!(result.unwrap().unwrap(), Value::Ref(_)));
    }

    #[test]
    fn native_resolver_dispatch_ke_executor_service_execute() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let object_ref = AndroidNativeMethods::new_executor(&mut heap);
        let runnable = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Ljava/lang/Runnable;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/util/concurrent/ExecutorService;",
            "execute",
            "(Ljava/lang/Runnable;)V",
            &[object_ref, runnable],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(0));
    }

    #[test]
    fn native_resolver_dispatch_ke_message_digest_get_instance() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let algo = heap.alloc(arunika_dex_engine::Object::String("SHA-256".to_string()));
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/security/MessageDigest;",
            "getInstance",
            "(Ljava/lang/String;)Ljava/security/MessageDigest;",
            &[algo],
        );
        assert!(result.is_some());
        assert!(matches!(result.unwrap().unwrap(), Value::Ref(_)));
    }

    #[test]
    fn native_resolver_dispatch_ke_settings_secure_get_string() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let resolver_obj = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Landroid/content/ContentResolver;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let name = heap.alloc(arunika_dex_engine::Object::String("test".to_string()));
        let result = resolver.invoke_described(
            &mut heap,
            "Landroid/provider/Settings$Secure;",
            "getString",
            "(Landroid/content/ContentResolver;Ljava/lang/String;)Ljava/lang/String;",
            &[resolver_obj, name],
        );
        assert!(result.is_some());
        assert!(matches!(
            result.unwrap().unwrap(),
            Value::Ref(_) | Value::Int(_)
        ));
    }

    #[test]
    fn native_resolver_dispatch_ke_weak_reference_init() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let referent = heap.alloc(arunika_dex_engine::Object::String("target".to_string()));
        let object_ref = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Ljava/lang/ref/WeakReference;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Ljava/lang/ref/WeakReference;",
            "<init>",
            "(Ljava/lang/Object;)V",
            &[object_ref, referent],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(0));
    }

    #[test]
    fn native_resolver_dispatch_ke_asset_manager_open() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();
        let asset = heap.alloc(arunika_dex_engine::Object::String("boot.bin".to_string()));
        let manager = heap.alloc(arunika_dex_engine::Object::Instance {
            type_name: "Landroid/content/res/AssetManager;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        let result = resolver.invoke_described(
            &mut heap,
            "Landroid/content/res/AssetManager;",
            "open",
            "(Ljava/lang/String;)Ljava/io/InputStream;",
            &[manager, asset],
        );
        assert!(result.is_some());
    }

    #[test]
    fn native_resolver_dispatch_ke_resources_table_get_identifier() {
        use arunika_resource_manager::ResourceTable;
        use std::sync::Arc;

        let mut table = ResourceTable::new();
        let id = table
            .add_entry("hello", "raw", b"halo dunia")
            .expect("entri berhasil");
        assert_eq!(id, 1);

        let resolver = AndroidNativeMethods::new()
            .with_resources_table(Arc::new(std::sync::Mutex::new(table)));
        let mut heap = Heap::new();
        let nama = heap.alloc(Object::String("hello".to_string()));
        let tipe = heap.alloc(Object::String("raw".to_string()));
        let paket = heap.alloc(Object::String("com.x".to_string()));
        let result = resolver.invoke_described(
            &mut heap,
            "Landroid/content/res/Resources;",
            "getIdentifier",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[Value::Int(0), nama, tipe, paket],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(1));
    }

    /// Fase 6: pemanggilan method native terdaftar via JNI dari DEX.
    ///
    /// Daftarkan method native `tambah(II)I` (Int + Int -> Int) lewat
    /// `register_native_method`, lalu panggil melalui `invoke_described`
    /// dengan argumen `Value::Int`. Ini mensimulasikan pemanggilan method
    /// native (termasuk hasil translasi ELF) dari bytecode DEX.
    #[test]
    fn native_resolver_dispatch_ke_jni_method() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();

        // Daftarkan method native: tambah(a: int, b: int) -> int = a + b
        resolver.register_native_method(
            "Lcom/contoh/Foo;",
            "tambah",
            |args: &[JniValue]| -> Result<JniValue, JniError> {
                let a = args
                    .first()
                    .and_then(|v| match v {
                        JniValue::Int(v) => Some(*v),
                        _ => None,
                    })
                    .ok_or_else(|| JniError::InvalidType("argumen 0 harus int".to_string()))?;
                let b = args
                    .get(1)
                    .and_then(|v| match v {
                        JniValue::Int(v) => Some(*v),
                        _ => None,
                    })
                    .ok_or_else(|| JniError::InvalidType("argumen 1 harus int".to_string()))?;
                Ok(JniValue::Int(a + b))
            },
        );
        let result = resolver.invoke_described(
            &mut heap,
            "Lcom/contoh/Foo;",
            "tambah",
            "(II)I",
            &[Value::Int(3), Value::Int(5)],
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().unwrap(), Value::Int(8));
    }

    /// Fase 7: marshalling objek/string antar DEX dan JNI.
    ///
    /// Memastikan bahwa sebuah objek String pada heap DEX dapat dikonversi
    /// ke JniValue::Object (dengan id yang stabil) dan kembali ke Value::Ref
    /// dengan heap idx yang sama, tanpa kehilangan identitas objek.
    #[test]
    fn jni_marshalling_objek_string_round_trip() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();

        // Buat objek String pada heap DEX.
        let str_ref = heap.alloc(Object::String("halo dunia".to_string()));

        // to_jni_value: DEX Value::Ref -> JniValue::Object (id stabil).
        let jni_val = resolver
            .to_jni_value(&mut heap, &str_ref)
            .expect("to_jni_value harus berhasil");
        assert!(matches!(jni_val, JniValue::Object(_) if jni_val != JniValue::Object(0)));

        // from_jni_value: JniValue::Object -> DEX Value::Ref dengan idx yang sama.
        let back = resolver
            .from_jni_value(&mut heap, &jni_val)
            .expect("from_jni_value harus berhasil");
        assert_eq!(back, str_ref);

        // Pemanggilan lagi harus menghasilkan id yang sama (idempoten).
        let jni_val2 = resolver
            .to_jni_value(&mut heap, &str_ref)
            .expect("to_jni_value harus berhasil");
        assert_eq!(jni_val, jni_val2);
    }

    /// Fase 7: pemanggilan native yang menerima objek String dari DEX.
    ///
    /// Daftarkan method native `panjangString(Ljava/lang/String;)I` yang
    /// mengembalikan panjang string. Pemanggilan dari DEX melalui
    /// invoke_described harus meng-marshal argumen objek ke JNI dan
    /// mengembalikan hasilnya ke DEX.
    #[test]
    fn native_resolver_dispatch_ke_jni_string() {
        let resolver = AndroidNativeMethods::new();
        let mut heap = Heap::new();

        resolver.register_native_method(
            "Lcom/contoh/StringUtil;",
            "panjangString",
            |args: &[JniValue]| -> Result<JniValue, JniError> {
                let obj = args
                    .first()
                    .and_then(|v| match v {
                        JniValue::Object(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| JniError::InvalidType("argumen 0 harus objek".to_string()))?;
                // Panjang dummy = id objek (hanya untuk verifikasi marshalling).
                Ok(JniValue::Int(obj as i32))
            },
        );

        let str_ref = heap.alloc(Object::String("abc".to_string()));
        let result = resolver.invoke_described(
            &mut heap,
            "Lcom/contoh/StringUtil;",
            "panjangString",
            "(Ljava/lang/String;)I",
            &[str_ref],
        );
        assert!(result.is_some());
        // id objek awal = 1 (karena jni_next_object_id mulai dari 1).
        assert_eq!(result.unwrap().unwrap(), Value::Int(1));
    }

    #[test]
    fn group_default_milik_kelompok_awal() {
        let g = ApiCoverageGroup::default();
        assert_eq!(g.group, "android.util");
        assert_eq!(g.phase, "fase-0");
    }

    #[test]
    fn available_ditambahkan_ke_group() {
        let mut g = ApiCoverageGroup::new("android.os", "fase-0");
        g.declare_available("Bundle");
        assert!(g.available.contains(&"Bundle".to_owned()));
    }

    #[test]
    fn unavailable_ditambahkan_ke_group() {
        let mut g = ApiCoverageGroup::new("android.app", "fase-0");
        g.declare_unavailable("Activity");
        assert!(g.unavailable.contains(&"Activity".to_owned()));
    }

    #[test]
    fn model_sederhana_menyimpan_satu_group() {
        let m = FrameworkCoverageModel::with_group("android.os", "fase-0");
        assert_eq!(m.groups.len(), 1);
        assert_eq!(m.groups[0].group, "android.os");
    }

    #[test]
    fn model_menambahkan_available_dengan_group_baru() {
        let mut m = FrameworkCoverageModel::empty();
        m.declare_available("android.os", "Bundle");
        assert!(m.groups.iter().any(|g| g.group == "android.os"));
        assert!(
            m.groups
                .iter()
                .any(|g| g.available.contains(&"Bundle".to_owned()))
        );
    }

    #[test]
    fn model_menambahkan_unavailable_dengan_group_baru() {
        let mut m = FrameworkCoverageModel::empty();
        m.declare_unavailable("android.app", "Activity");
        assert!(m.groups.iter().any(|g| g.group == "android.app"));
        assert!(
            m.groups
                .iter()
                .any(|g| g.unavailable.contains(&"Activity".to_owned()))
        );
    }
}
