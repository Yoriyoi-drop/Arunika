use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    pub(crate) fn bundle_lookup(heap: &Heap, reference: u32, key: Value) -> Option<Value> {
        match heap.get(reference)? {
            Object::Map { entries, .. } => entries
                .iter()
                .find(|(candidate, _)| Self::values_equal(heap, *candidate, key))
                .map(|(_, value)| *value),
            _ => None,
        }
    }

    pub(crate) fn bundle_put(
        heap: &mut Heap,
        reference: u32,
        key: Value,
        value: Value,
    ) -> Result<(), String> {
        let position = match heap.get(reference) {
            Some(Object::Map { entries, .. }) => entries
                .iter()
                .position(|(candidate, _)| Self::values_equal(heap, *candidate, key)),
            Some(_) => return Err("objek bukan Bundle".to_string()),
            None => return Err("objek Bundle tidak ada di heap".to_string()),
        };
        match heap.get_mut(reference) {
            Some(Object::Map { entries, .. }) => {
                match position {
                    Some(slot) => entries[slot].1 = value,
                    None => entries.push((key, value)),
                }
                Ok(())
            }
            _ => Err("objek bukan Bundle".to_string()),
        }
    }

    /// `android.os.Bundle` sebagai map kunci-nilai dalam memori.
    pub(crate) fn bundle_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") | ("<init>", "(I)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(slot) => {
                        *slot = Object::Map {
                            type_name: "Landroid/os/Bundle;".to_string(),
                            entries: Vec::new(),
                        };
                        Ok(Value::Int(0))
                    }
                    None => Err("objek Bundle tidak ada di heap".to_string()),
                }
            })()),
            (
                "putString"
                | "putInt"
                | "putLong"
                | "putBoolean"
                | "putFloat"
                | "putDouble"
                | "putByte"
                | "putShort"
                | "putChar"
                | "putSerializable"
                | "putParcelable"
                | "putStringArrayList"
                | "putIntegerArrayList"
                | "putParcelableArrayList",
                _,
            ) => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied().ok_or("put butuh kunci")?;
                let value = args.get(2).copied().ok_or("put butuh nilai")?;
                Self::bundle_put(heap, reference, key, value)?;
                Ok(Value::Int(0))
            })()),
            ("getString", "(Ljava/lang/String;)Ljava/lang/String;")
            | ("getCharSequence", "(Ljava/lang/String;)Ljava/lang/CharSequence;")
            | ("getSerializable", "(Ljava/lang/String;)Ljava/io/Serializable;")
            | ("getParcelable", "(Ljava/lang/String;)Landroid/os/Parcelable;")
            | ("getStringArrayList", "(Ljava/lang/String;)Ljava/util/ArrayList;")
            | ("getIntegerArrayList", "(Ljava/lang/String;)Ljava/util/ArrayList;")
            | ("getParcelableArrayList", "(Ljava/lang/String;)Ljava/util/ArrayList;") => {
                Some((|| {
                    let reference = Self::this_ref(args)?;
                    let key = args.get(1).copied().ok_or("get butuh kunci")?;
                    Ok(Self::bundle_lookup(heap, reference, key).unwrap_or(Value::Int(0)))
                })())
            }
            ("getString", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;") => {
                Some((|| {
                    let reference = Self::this_ref(args)?;
                    let key = args.get(1).copied().ok_or("get butuh kunci")?;
                    let fallback = args.get(2).copied().unwrap_or(Value::Int(0));
                    Ok(Self::bundle_lookup(heap, reference, key).unwrap_or(fallback))
                })())
            }
            ("getInt", "(Ljava/lang/String;)I") => Some(Self::bundle_int(heap, args, None)),
            ("getInt", "(Ljava/lang/String;I)I") => Some(Self::bundle_int(heap, args, Some(2))),
            ("getLong", "(Ljava/lang/String;)J") => {
                Some(Self::bundle_wide(heap, args, None).map(Value::from_long))
            }
            ("getLong", "(Ljava/lang/String;J)J") => {
                Some(Self::bundle_wide(heap, args, Some(2)).map(Value::from_long))
            }
            ("getBoolean", "(Ljava/lang/String;)Z") => Some(Self::bundle_int(heap, args, None)),
            ("getBoolean", "(Ljava/lang/String;Z)Z") => Some(Self::bundle_int(heap, args, Some(2))),
            ("containsKey", "(Ljava/lang/String;)Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied().ok_or("containsKey butuh kunci")?;
                Ok(Value::Int(i32::from(
                    Self::bundle_lookup(heap, reference, key).is_some(),
                )))
            })()),
            ("isEmpty", "()Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => {
                        Ok(Value::Int(i32::from(entries.is_empty())))
                    }
                    _ => Err("objek bukan Bundle".to_string()),
                }
            })()),
            ("size", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => Ok(Value::Int(entries.len() as i32)),
                    _ => Err("objek bukan Bundle".to_string()),
                }
            })()),
            ("remove", "(Ljava/lang/String;)V") | ("clear", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied();
                let position = match (key, heap.get(reference)) {
                    (Some(key), Some(Object::Map { entries, .. })) => entries
                        .iter()
                        .position(|(candidate, _)| Self::values_equal(heap, *candidate, key)),
                    (None, Some(Object::Map { .. })) => None,
                    (_, Some(_)) => return Err("objek bukan Bundle".to_string()),
                    (_, None) => return Err("objek Bundle tidak ada di heap".to_string()),
                };
                match heap.get_mut(reference) {
                    Some(Object::Map { entries, .. }) => {
                        match (key, position) {
                            (Some(_), Some(slot)) => {
                                entries.remove(slot);
                            }
                            (Some(_), None) => {}
                            (None, _) => entries.clear(),
                        }
                        Ok(Value::Int(0))
                    }
                    _ => Err("objek bukan Bundle".to_string()),
                }
            })()),
            _ => None,
        }
    }

    pub(crate) fn as_int_or_text(heap: &Heap, value: Value) -> Option<i32> {
        match value {
            Value::Int(number) => Some(number),
            Value::Ref(reference) => heap
                .string(reference)
                .and_then(|text| text.trim().parse::<i32>().ok()),
            Value::Wide(_) => None,
        }
    }

    pub(crate) fn bundle_int(
        heap: &Heap,
        args: &[Value],
        fallback_at: Option<usize>,
    ) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let key = args.get(1).copied().ok_or("get butuh kunci")?;
        let fallback = fallback_at
            .and_then(|index| args.get(index))
            .and_then(|value| value.as_int())
            .unwrap_or(0);
        let value = Self::bundle_lookup(heap, reference, key)
            .and_then(|value| Self::as_int_or_text(heap, value))
            .unwrap_or(fallback);
        Ok(Value::Int(value))
    }

    pub(crate) fn bundle_wide(
        heap: &Heap,
        args: &[Value],
        fallback_at: Option<usize>,
    ) -> Result<i64, String> {
        let reference = Self::this_ref(args)?;
        let key = args.get(1).copied().ok_or("get butuh kunci")?;
        let fallback = fallback_at
            .and_then(|index| args.get(index))
            .and_then(|value| value.as_long())
            .unwrap_or(0);
        Ok(Self::bundle_lookup(heap, reference, key)
            .and_then(|value| match value {
                Value::Wide(bits) => Some(bits as i64),
                other => Self::as_int_or_text(heap, other).map(i64::from),
            })
            .unwrap_or(fallback))
    }
}
