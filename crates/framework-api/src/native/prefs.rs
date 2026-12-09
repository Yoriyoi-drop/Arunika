use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `SharedPreferences` disimpan di memori selama proses berjalan.
    pub(crate) fn prefs_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getString", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;") => {
                Some(Self::prefs_get(heap, args, 1, 2))
            }
            ("getInt", "(Ljava/lang/String;I)I") => Some(Self::prefs_get(heap, args, 1, 2)),
            ("getBoolean", "(Ljava/lang/String;Z)Z") => Some(Self::prefs_get(heap, args, 1, 2)),
            ("getLong", "(Ljava/lang/String;J)J") => Some(Self::prefs_get(heap, args, 1, 2)),
            ("getFloat", "(Ljava/lang/String;F)F") => Some(Self::prefs_get(heap, args, 1, 2)),
            ("contains", "(Ljava/lang/String;)Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied().ok_or("contains butuh kunci")?;
                match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => {
                        Ok(Value::Int(i32::from(entries.iter().any(
                            |(candidate, _)| Self::values_equal(heap, *candidate, key),
                        ))))
                    }
                    Some(_) => Err("objek bukan SharedPreferences".to_string()),
                    None => Err("SharedPreferences tidak ada di heap".to_string()),
                }
            })()),
            ("edit", "()Landroid/content/SharedPreferences$Editor;") => {
                Some(Self::this_ref(args).map(Value::Ref))
            }
            ("getAll", "()Ljava/util/Map;") => Some(Self::this_ref(args).map(Value::Ref)),
            (
                "registerOnSharedPreferenceChangeListener",
                "(Landroid/content/SharedPreferences$OnSharedPreferenceChangeListener;)V",
            )
            | (
                "unregisterOnSharedPreferenceChangeListener",
                "(Landroid/content/SharedPreferences$OnSharedPreferenceChangeListener;)V",
            ) => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    pub(crate) fn prefs_get(
        heap: &mut Heap,
        args: &[Value],
        key_index: usize,
        default_index: usize,
    ) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let key = args.get(key_index).copied().ok_or("prefs butuh kunci")?;
        let default = args
            .get(default_index)
            .copied()
            .ok_or("prefs butuh nilai default")?;
        match heap.get(reference) {
            Some(Object::Map { entries, .. }) => Ok(entries
                .iter()
                .find(|(candidate, _)| Self::values_equal(heap, *candidate, key))
                .map(|(_, value)| *value)
                .unwrap_or(default)),
            Some(_) => Err("objek bukan SharedPreferences".to_string()),
            None => Err("SharedPreferences tidak ada di heap".to_string()),
        }
    }

    /// Editor memakai map yang sama dengan preferensinya.
    pub(crate) fn editor_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            (
                "putString",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/SharedPreferences$Editor;",
            )
            | ("putInt", "(Ljava/lang/String;I)Landroid/content/SharedPreferences$Editor;")
            | ("putBoolean", "(Ljava/lang/String;Z)Landroid/content/SharedPreferences$Editor;")
            | ("putLong", "(Ljava/lang/String;J)Landroid/content/SharedPreferences$Editor;")
            | ("putFloat", "(Ljava/lang/String;F)Landroid/content/SharedPreferences$Editor;") => {
                Some((|| {
                    let reference = Self::this_ref(args)?;
                    let key = args.get(1).copied().ok_or("put butuh kunci")?;
                    let value = args.get(2).copied().ok_or("put butuh nilai")?;
                    let existing = match heap.get(reference) {
                        Some(Object::Map { entries, .. }) => entries
                            .iter()
                            .position(|(candidate, _)| Self::values_equal(heap, *candidate, key)),
                        Some(_) => return Err("objek bukan editor".to_string()),
                        None => return Err("editor tidak ada di heap".to_string()),
                    };
                    match heap.get_mut(reference) {
                        Some(Object::Map { entries, .. }) => {
                            match existing {
                                Some(slot) => entries[slot].1 = value,
                                None => entries.push((key, value)),
                            }
                            Ok(Value::Ref(reference))
                        }
                        _ => Err("objek bukan editor".to_string()),
                    }
                })())
            }
            ("remove", "(Ljava/lang/String;)Landroid/content/SharedPreferences$Editor;") => {
                Some((|| {
                    let reference = Self::this_ref(args)?;
                    let key = args.get(1).copied().ok_or("remove butuh kunci")?;
                    let existing = match heap.get(reference) {
                        Some(Object::Map { entries, .. }) => entries
                            .iter()
                            .position(|(candidate, _)| Self::values_equal(heap, *candidate, key)),
                        Some(_) => return Err("objek bukan editor".to_string()),
                        None => return Err("editor tidak ada di heap".to_string()),
                    };
                    match heap.get_mut(reference) {
                        Some(Object::Map { entries, .. }) => {
                            if let Some(slot) = existing {
                                entries.remove(slot);
                            }
                            Ok(Value::Ref(reference))
                        }
                        _ => Err("objek bukan editor".to_string()),
                    }
                })())
            }
            ("clear", "()Landroid/content/SharedPreferences$Editor;") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(Object::Map { entries, .. }) => {
                        entries.clear();
                        Ok(Value::Ref(reference))
                    }
                    Some(_) => Err("objek bukan editor".to_string()),
                    None => Err("editor tidak ada di heap".to_string()),
                }
            })()),
            ("commit", "()Z") => Some(Ok(Value::Int(1))),
            ("apply", "()V") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }
}
