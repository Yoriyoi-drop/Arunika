use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `java.util.Arrays`: utilitas array.
    pub(crate) fn arrays_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("equals", "([Ljava/lang/Object;[Ljava/lang/Object;)Z") => {
                Some(Ok(Value::Int(i32::from(Self::arrays_equal(
                    heap,
                    args.first().copied().unwrap_or(Value::Int(0)),
                    args.get(1).copied().unwrap_or(Value::Int(0)),
                    false,
                )))))
            }
            ("deepEquals", "([Ljava/lang/Object;[Ljava/lang/Object;)Z") => {
                Some(Ok(Value::Int(i32::from(Self::arrays_equal(
                    heap,
                    args.first().copied().unwrap_or(Value::Int(0)),
                    args.get(1).copied().unwrap_or(Value::Int(0)),
                    true,
                )))))
            }
            ("toString", "([Ljava/lang/Object;)Ljava/lang/String;") => {
                Some(Ok(heap.alloc(Object::String(Self::array_to_string(
                    heap,
                    args.first().copied().unwrap_or(Value::Int(0)),
                )))))
            }
            ("fill", "([Ljava/lang/Object;Ljava/lang/Object;)V") => Some((|| {
                let array = args.first().copied().unwrap_or(Value::Int(0));
                let value = args.get(1).copied().unwrap_or(Value::Int(0));
                let reference = array.as_ref().ok_or("array null")?;
                match heap.get_mut(reference) {
                    Some(Object::Array { elements, .. }) => {
                        for slot in elements.iter_mut() {
                            *slot = value;
                        }
                        Ok(Value::Int(0))
                    }
                    _ => Err("bukan array".to_string()),
                }
            })()),
            ("copyOf", "([Ljava/lang/Object;I)[Ljava/lang/Object;") => Some((|| {
                let original = args.first().copied().unwrap_or(Value::Int(0));
                let new_len = usize::try_from(Self::int_arg(args, 1)?)
                    .map_err(|_| "panjang negatif".to_string())?;
                let reference = original.as_ref().ok_or("array null")?;
                let (element_type, elements) = match heap.get(reference) {
                    Some(Object::Array {
                        element_type,
                        elements,
                    }) => (element_type.clone(), elements.clone()),
                    _ => return Err("bukan array".to_string()),
                };
                let mut out = vec![Value::Int(0); new_len];
                for (i, value) in elements.into_iter().take(new_len).enumerate() {
                    out[i] = value;
                }
                Ok(heap.alloc(Object::Array {
                    element_type,
                    elements: out,
                }))
            })()),
            ("sort", "([Ljava/lang/Object;)V") => Some((|| {
                let array = args.first().copied().unwrap_or(Value::Int(0));
                let reference = array.as_ref().ok_or("array null")?;
                let snapshot = match heap.get(reference) {
                    Some(Object::Array { elements, .. }) => elements.clone(),
                    _ => return Err("bukan array".to_string()),
                };
                let keys: Vec<String> = snapshot
                    .iter()
                    .map(|v| Self::object_text(heap, *v))
                    .collect();
                let mut order: Vec<usize> = (0..snapshot.len()).collect();
                order.sort_by(|&i, &j| keys[i].cmp(&keys[j]));
                let sorted: Vec<Value> = order.into_iter().map(|i| snapshot[i]).collect();
                match heap.get_mut(reference) {
                    Some(Object::Array { elements, .. }) => {
                        elements.clone_from(&sorted);
                        Ok(Value::Int(0))
                    }
                    _ => Err("bukan array".to_string()),
                }
            })()),
            _ => None,
        }
    }

    pub(crate) fn arrays_equal(heap: &Heap, left: Value, right: Value, _deep: bool) -> bool {
        if left == right {
            return true;
        }
        let (Some(lref), Some(rref)) = (left.as_ref(), right.as_ref()) else {
            return false;
        };
        let (Some(Object::Array { elements: le, .. }), Some(Object::Array { elements: re, .. })) =
            (heap.get(lref), heap.get(rref))
        else {
            return false;
        };
        if le.len() != re.len() {
            return false;
        }
        le.iter()
            .zip(re)
            .all(|(a, b)| *a == *b || Self::objects_equal(heap, *a, *b))
    }

    pub(crate) fn array_to_string(heap: &Heap, value: Value) -> String {
        let Some(reference) = value.as_ref() else {
            return "null".to_string();
        };
        let Some(Object::Array { elements, .. }) = heap.get(reference) else {
            return Self::object_text(heap, value);
        };
        let parts: Vec<String> = elements
            .iter()
            .map(|element| Self::object_text(heap, *element))
            .collect();
        format!("[{}]", parts.join(", "))
    }

    /// `java.util.Objects`: utilitas perbandingan, hash, dan null-check.
    pub(crate) fn objects_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("equals", "(Ljava/lang/Object;Ljava/lang/Object;)Z") => {
                Some(Ok(Value::Int(i32::from(Self::objects_equal(
                    heap,
                    args.first().copied().unwrap_or(Value::Int(0)),
                    args.get(1).copied().unwrap_or(Value::Int(0)),
                )))))
            }
            ("isNull", "(Ljava/lang/Object;)Z") => Some(Ok(Value::Int(i32::from(
                args.first().copied().unwrap_or(Value::Int(0)) == Value::Int(0),
            )))),
            ("nonNull", "(Ljava/lang/Object;)Z") => Some(Ok(Value::Int(i32::from(
                args.first().copied().unwrap_or(Value::Int(0)) != Value::Int(0),
            )))),
            ("hashCode", "(Ljava/lang/Object;)I") => Some(Ok(Value::Int(Self::object_hash(
                heap,
                args.first().copied().unwrap_or(Value::Int(0)),
            )))),
            ("toString", "(Ljava/lang/Object;)Ljava/lang/String;")
            | ("toString", "(Ljava/lang/Object;Ljava/lang/String;)Ljava/lang/String;") => {
                Some(Ok(heap.alloc(Object::String(Self::object_text(
                    heap,
                    args.first().copied().unwrap_or(Value::Int(0)),
                )))))
            }
            ("requireNonNull", "(Ljava/lang/Object;)Ljava/lang/Object;") => Some((|| {
                let value = args.first().copied().unwrap_or(Value::Int(0));
                if value == Value::Int(0) {
                    return Err(arunika_dex_engine::NativeException::new(
                        "java.lang.NullPointerException",
                        "objek tidak boleh null".to_string(),
                    )
                    .encode());
                }
                Ok(value)
            })()),
            ("requireNonNull", "(Ljava/lang/Object;Ljava/lang/String;)Ljava/lang/Object;") => {
                Some((|| {
                    let value = args.first().copied().unwrap_or(Value::Int(0));
                    if value == Value::Int(0) {
                        let message = Self::string_arg(heap, args, 1).unwrap_or_default();
                        return Err(arunika_dex_engine::NativeException::new(
                            "java.lang.NullPointerException",
                            if message.is_empty() {
                                "objek tidak boleh null".to_string()
                            } else {
                                message
                            },
                        )
                        .encode());
                    }
                    Ok(value)
                })())
            }
            ("deepEquals", "(Ljava/lang/Object;Ljava/lang/Object;)Z") => {
                Some(Ok(Value::Int(i32::from(Self::objects_equal(
                    heap,
                    args.first().copied().unwrap_or(Value::Int(0)),
                    args.get(1).copied().unwrap_or(Value::Int(0)),
                )))))
            }
            _ => None,
        }
    }

    pub(crate) fn object_hash(heap: &Heap, value: Value) -> i32 {
        match value {
            Value::Int(0) => 0,
            Value::Ref(reference) => match heap.get(reference) {
                Some(Object::String(text)) => text.bytes().fold(0i32, |acc, b| {
                    acc.wrapping_mul(31).wrapping_add(i32::from(b))
                }),
                Some(_) => reference as i32,
                None => 0,
            },
            Value::Int(raw) => raw,
            Value::Wide(raw) => (raw as i64) as i32,
        }
    }

    pub(crate) fn objects_equal(heap: &Heap, left: Value, right: Value) -> bool {
        if left == right {
            return true;
        }
        if left == Value::Int(0) || right == Value::Int(0) {
            return false;
        }
        match (left, right) {
            (Value::Ref(a), Value::Ref(b)) => match (heap.get(a), heap.get(b)) {
                (Some(Object::String(x)), Some(Object::String(y))) => x == y,
                _ => a == b,
            },
            _ => false,
        }
    }

    /// Koleksi `java.util` yang disediakan runtime.
    pub(crate) fn list_method(
        heap: &mut Heap,
        class_descriptor: &str,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(slot) => {
                        *slot = Object::List {
                            type_name: class_descriptor.to_owned(),
                            elements: Vec::new(),
                        };
                        Ok(Value::Int(0))
                    }
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            ("add", "(Ljava/lang/Object;)Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = args.get(1).copied().ok_or("add butuh satu argumen")?;
                match heap.get_mut(reference) {
                    Some(Object::List { elements, .. }) => {
                        elements.push(value);
                        Ok(Value::Int(1))
                    }
                    Some(_) => Err("objek bukan koleksi".to_string()),
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            ("get", "(I)Ljava/lang/Object;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let index = Self::int_arg(args, 1)?;
                match heap.get(reference) {
                    Some(Object::List { elements, .. }) => {
                        let slot = usize::try_from(index)
                            .ok()
                            .and_then(|slot| elements.get(slot))
                            .copied()
                            .ok_or_else(|| {
                                format!("indeks {index} di luar panjang {}", elements.len())
                            })?;
                        Ok(slot)
                    }
                    Some(_) => Err("objek bukan koleksi".to_string()),
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            ("set", "(ILjava/lang/Object;)Ljava/lang/Object;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let index = Self::int_arg(args, 1)?;
                let value = args.get(2).copied().ok_or("set butuh dua argumen")?;
                match heap.get_mut(reference) {
                    Some(Object::List { elements, .. }) => {
                        let length = elements.len();
                        let slot = usize::try_from(index)
                            .ok()
                            .and_then(|slot| elements.get_mut(slot))
                            .ok_or_else(|| format!("indeks {index} di luar panjang {length}"))?;
                        Ok(std::mem::replace(slot, value))
                    }
                    Some(_) => Err("objek bukan koleksi".to_string()),
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            ("remove", "(I)Ljava/lang/Object;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let index = Self::int_arg(args, 1)?;
                match heap.get_mut(reference) {
                    Some(Object::List { elements, .. }) => {
                        let length = elements.len();
                        let slot = usize::try_from(index)
                            .ok()
                            .filter(|slot| *slot < length)
                            .ok_or_else(|| format!("indeks {index} di luar panjang {length}"))?;
                        Ok(elements.remove(slot))
                    }
                    Some(_) => Err("objek bukan koleksi".to_string()),
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            ("size", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::List { elements, .. }) => Ok(Value::Int(elements.len() as i32)),
                    Some(_) => Err("objek bukan koleksi".to_string()),
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            ("isEmpty", "()Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::List { elements, .. }) => {
                        Ok(Value::Int(i32::from(elements.is_empty())))
                    }
                    Some(_) => Err("objek bukan koleksi".to_string()),
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            ("clear", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(Object::List { elements, .. }) => {
                        elements.clear();
                        Ok(Value::Int(0))
                    }
                    Some(_) => Err("objek bukan koleksi".to_string()),
                    None => Err("objek koleksi tidak ada di heap".to_string()),
                }
            })()),
            _ => None,
        }
    }

    /// Perbandingan kunci map: String/boxed dibandingkan isinya, objek lain
    /// dibandingkan identitasnya seperti `equals` bawaan.
    pub(crate) fn values_equal(heap: &Heap, left: Value, right: Value) -> bool {
        if left == right {
            return true;
        }
        match (left, right) {
            (Value::Ref(a), Value::Ref(b)) => match (heap.get(a), heap.get(b)) {
                (Some(Object::String(x)), Some(Object::String(y))) => x == y,
                (Some(Object::Boxed { value: x, .. }), Some(Object::Boxed { value: y, .. })) => {
                    x == y
                }
                _ => false,
            },
            _ => false,
        }
    }

    pub(crate) fn map_method(
        heap: &mut Heap,
        class_descriptor: &str,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(slot) => {
                        *slot = Object::Map {
                            type_name: class_descriptor.to_owned(),
                            entries: Vec::new(),
                        };
                        Ok(Value::Int(0))
                    }
                    None => Err("objek map tidak ada di heap".to_string()),
                }
            })()),
            ("put", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied().ok_or("put butuh kunci")?;
                let value = args.get(2).copied().ok_or("put butuh nilai")?;
                let existing = match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => entries
                        .iter()
                        .position(|(candidate, _)| Self::values_equal(heap, *candidate, key)),
                    Some(_) => return Err("objek bukan map".to_string()),
                    None => return Err("objek map tidak ada di heap".to_string()),
                };
                match heap.get_mut(reference) {
                    Some(Object::Map { entries, .. }) => match existing {
                        Some(slot) => Ok(std::mem::replace(&mut entries[slot].1, value)),
                        None => {
                            entries.push((key, value));
                            Ok(Value::Int(0))
                        }
                    },
                    _ => Err("objek bukan map".to_string()),
                }
            })(
            )),
            ("get", "(Ljava/lang/Object;)Ljava/lang/Object;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied().ok_or("get butuh kunci")?;
                match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => Ok(entries
                        .iter()
                        .find(|(candidate, _)| Self::values_equal(heap, *candidate, key))
                        .map(|(_, value)| *value)
                        .unwrap_or(Value::Int(0))),
                    Some(_) => Err("objek bukan map".to_string()),
                    None => Err("objek map tidak ada di heap".to_string()),
                }
            })()),
            ("containsKey", "(Ljava/lang/Object;)Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied().ok_or("containsKey butuh kunci")?;
                match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => {
                        Ok(Value::Int(i32::from(entries.iter().any(
                            |(candidate, _)| Self::values_equal(heap, *candidate, key),
                        ))))
                    }
                    Some(_) => Err("objek bukan map".to_string()),
                    None => Err("objek map tidak ada di heap".to_string()),
                }
            })()),
            ("remove", "(Ljava/lang/Object;)Ljava/lang/Object;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let key = args.get(1).copied().ok_or("remove butuh kunci")?;
                let existing = match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => entries
                        .iter()
                        .position(|(candidate, _)| Self::values_equal(heap, *candidate, key)),
                    Some(_) => return Err("objek bukan map".to_string()),
                    None => return Err("objek map tidak ada di heap".to_string()),
                };
                match heap.get_mut(reference) {
                    Some(Object::Map { entries, .. }) => match existing {
                        Some(slot) => Ok(entries.remove(slot).1),
                        None => Ok(Value::Int(0)),
                    },
                    _ => Err("objek bukan map".to_string()),
                }
            })()),
            ("size", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => Ok(Value::Int(entries.len() as i32)),
                    Some(_) => Err("objek bukan map".to_string()),
                    None => Err("objek map tidak ada di heap".to_string()),
                }
            })()),
            ("isEmpty", "()Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Map { entries, .. }) => {
                        Ok(Value::Int(i32::from(entries.is_empty())))
                    }
                    Some(_) => Err("objek bukan map".to_string()),
                    None => Err("objek map tidak ada di heap".to_string()),
                }
            })()),
            ("clear", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(Object::Map { entries, .. }) => {
                        entries.clear();
                        Ok(Value::Int(0))
                    }
                    Some(_) => Err("objek bukan map".to_string()),
                    None => Err("objek map tidak ada di heap".to_string()),
                }
            })()),
            _ => None,
        }
    }
}
