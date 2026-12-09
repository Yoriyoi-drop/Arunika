use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `WeakReference`: referen disimpan pada field 0 tanpa pengumpulan sampah.
    pub(crate) fn weak_reference_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "(Ljava/lang/Object;)V")
            | ("<init>", "(Ljava/lang/Object;Ljava/lang/ref/ReferenceQueue;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let target = args.get(1).copied().unwrap_or(Value::Int(0));
                match heap.get_mut(reference) {
                    Some(Object::Instance { fields, .. }) => {
                        fields.insert(0, target);
                        Ok(Value::Int(0))
                    }
                    _ => Err("objek referensi tidak ada di heap".to_string()),
                }
            })(
            )),
            ("get", "()Ljava/lang/Object;") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Instance { fields, .. }) => {
                        Ok(fields.get(&0).copied().unwrap_or(Value::Int(0)))
                    }
                    _ => Err("objek referensi tidak ada di heap".to_string()),
                }
            })()),
            ("clear", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(Object::Instance { fields, .. }) => {
                        fields.insert(0, Value::Int(0));
                        Ok(Value::Int(0))
                    }
                    _ => Err("objek referensi tidak ada di heap".to_string()),
                }
            })()),
            ("enqueue", "()Z") | ("isEnqueued", "()Z") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.content.ComponentName`: komponen aplikasi (paket + class).
    pub(crate) fn component_name_method(
        heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("<init>", "(Ljava/lang/String;Ljava/lang/String;)V")
            | ("<init>", "(Landroid/content/Context;Ljava/lang/Class;)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("getPackageName", "()Ljava/lang/String;") => {
                Some(Ok(Self::framework_instance(heap, "Ljava/lang/String;")))
            }
            ("getClassName", "()Ljava/lang/String;") => {
                Some(Ok(Self::framework_instance(heap, "Ljava/lang/String;")))
            }
            ("flattenToString", "()Ljava/lang/String;") => {
                Some(Ok(Self::framework_instance(heap, "Ljava/lang/String;")))
            }
            ("equals", "(Ljava/lang/Object;)Z")
            | ("hashCode", "()I")
            | ("toString", "()Ljava/lang/String;") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.content.ServiceConnection`: callback untuk layanan terikat.
    pub(crate) fn service_connection_method(
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("<init>", "()V")
            | ("onServiceConnected", "(Landroid/content/ComponentName;Landroid/os/IBinder;)V")
            | ("onServiceDisconnected", "(Landroid/content/ComponentName;)V") => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    /// `android.content.BroadcastReceiver`: penerima siaran aplikasi.
    pub(crate) fn broadcast_receiver_method(
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("<init>", "()V")
            | ("onReceive", "(Landroid/content/Context;Landroid/content/Intent;)V")
            | ("goAsync", "()Landroid/content/PendingResult;")
            | ("setOrderedHint", "(Z)V")
            | ("getOrderedHint", "()Z")
            | ("isInitialStickyBroadcast", "()Z") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.content.IntentFilter`: filter untuk Intent.
    pub(crate) fn intent_filter_method(
        heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("<init>", "()V")
            | ("<init>", "(Ljava/lang/String;)V")
            | ("<init>", "(Landroid/content/Intent;)V")
            | ("addAction", "(Ljava/lang/String;)V")
            | ("addCategory", "(Ljava/lang/String;)V")
            | ("addDataScheme", "(Ljava/lang/String;)V")
            | ("addDataAuthority", "(Ljava/lang/String;Ljava/lang/String;)V")
            | ("addDataType", "(Ljava/lang/String;)V")
            | ("addDataPath", "(Ljava/lang/String;I)V")
            | ("hasAction", "(Ljava/lang/String;)Z")
            | ("hasCategory", "(Ljava/lang/String;)Z")
            | ("countActions", "()I")
            | ("countCategories", "()I")
            | ("countDataAuthorities", "()I")
            | ("countDataTypes", "()I")
            | ("countDataPaths", "()I")
            | ("getAction", "()[Ljava/lang/String;") => Some(Ok(heap.alloc(Object::List {
                type_name: "[Ljava/lang/String;".to_string(),
                elements: Vec::new(),
            }))),
            ("getCategories", "()[Ljava/lang/String;") => Some(Ok(heap.alloc(Object::List {
                type_name: "[Ljava/lang/String;".to_string(),
                elements: Vec::new(),
            }))),
            ("getDataScheme", "()Ljava/lang/String;")
            | ("getDataAuthority", "()Ljava/lang/String;")
            | ("getDataType", "()Ljava/lang/String;") => {
                Some(Ok(Self::framework_instance(heap, "Ljava/lang/String;")))
            }
            ("getDataPath", "(I)Ljava/lang/String;") => {
                Some(Ok(Self::framework_instance(heap, "Ljava/lang/String;")))
            }
            ("matchData", "(Landroid/content/Intent;)I") => Some(Ok(Value::Int(0))),
            ("getPriority", "()I") | ("getOrder", "()I") | ("setPriority", "(I)V") => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    /// Eksepsi Java yang dibuat runtime hanya membawa pesan pada field 0.
    pub(crate) fn throwable_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getMessage", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let message = match heap.get(reference) {
                    Some(Object::Instance { fields, .. }) => {
                        fields.get(&0).copied().unwrap_or(Value::Int(0))
                    }
                    _ => return Err("objek bukan eksepsi".to_string()),
                };
                Ok(message)
            })()),
            ("toString", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let (type_name, message) = match heap.get(reference) {
                    Some(Object::Instance { type_name, fields }) => {
                        let message = fields
                            .get(&0)
                            .and_then(|value| value.as_ref())
                            .and_then(|text| heap.string(text))
                            .map(|text| text.to_owned());
                        (type_name.clone(), message)
                    }
                    _ => return Err("objek bukan eksepsi".to_string()),
                };
                let name = Self::java_name(&type_name);
                let text = match message {
                    Some(message) if !message.is_empty() => format!("{name}: {message}"),
                    _ => name,
                };
                Ok(heap.alloc(Object::String(text)))
            })()),
            ("printStackTrace", "()V") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// Ringkasan teks sebuah Throwable: nama Java diikuti pesan bila ada.
    pub(crate) fn describe_throwable(heap: &Heap, object: &Object) -> String {
        match object {
            Object::Instance { type_name, fields } => {
                let message = fields
                    .get(&0)
                    .and_then(|value| value.as_ref())
                    .and_then(|text| heap.string(text));
                match message {
                    Some(message) if !message.is_empty() => {
                        format!("{}: {message}", Self::java_name(type_name))
                    }
                    _ => Self::java_name(type_name),
                }
            }
            _ => String::new(),
        }
    }
}
