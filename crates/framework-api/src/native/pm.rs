use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `java.lang.Integer`, termasuk boxing.
    pub(crate) fn integer_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("parseInt", "(Ljava/lang/String;)I") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                text.trim()
                    .parse::<i32>()
                    .map(Value::Int)
                    .map_err(|error| format!("bukan angka int: {error}"))
            })()),
            ("toString", "(I)Ljava/lang/String;") => Some((|| {
                let value = Self::int_arg(args, 0)?;
                Ok(heap.alloc(Object::String(value.to_string())))
            })()),
            ("valueOf", "(I)Ljava/lang/Integer;") => Some((|| {
                let value = Value::Int(Self::int_arg(args, 0)?);
                Ok(heap.alloc(Object::Boxed {
                    type_name: "Ljava/lang/Integer;".to_string(),
                    value,
                }))
            })()),
            ("valueOf", "(Ljava/lang/String;)Ljava/lang/Integer;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let parsed = text
                    .trim()
                    .parse::<i32>()
                    .map_err(|error| format!("bukan angka int: {error}"))?;
                Ok(heap.alloc(Object::Boxed {
                    type_name: "Ljava/lang/Integer;".to_string(),
                    value: Value::Int(parsed),
                }))
            })()),
            ("intValue", "()I") => Some(Self::boxed_value(heap, args).and_then(|value| {
                value
                    .as_int()
                    .map(Value::Int)
                    .ok_or_else(|| "nilai boxed bukan int".to_string())
            })),
            ("longValue", "()J") => Some(Self::boxed_value(heap, args).map(|value| {
                Value::from_long(match value {
                    Value::Wide(bits) => bits as i64,
                    Value::Int(number) => i64::from(number),
                    Value::Ref(_) => 0,
                })
            })),
            ("toString", "()Ljava/lang/String;") => Some((|| {
                let value = Self::boxed_value(heap, args)?;
                let text = match value {
                    Value::Int(number) => number.to_string(),
                    Value::Wide(bits) => (bits as i64).to_string(),
                    Value::Ref(_) => return Err("nilai boxed bukan angka".to_string()),
                };
                Ok(heap.alloc(Object::String(text)))
            })()),
            _ => None,
        }
    }

    /// `java.lang.Long`, termasuk boxing.
    pub(crate) fn long_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("parseLong", "(Ljava/lang/String;)J") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                text.trim()
                    .parse::<i64>()
                    .map(Value::from_long)
                    .map_err(|error| format!("bukan angka long: {error}"))
            })()),
            ("parseLong", "(Ljava/lang/String;I)J") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let radix = Self::int_arg(args, 1)?;
                let radix = u32::try_from(radix)
                    .ok()
                    .filter(|radix| (2..=36).contains(radix))
                    .ok_or_else(|| format!("radix tidak valid: {radix}"))?;
                i64::from_str_radix(text.trim(), radix)
                    .map(Value::from_long)
                    .map_err(|error| format!("bukan angka long: {error}"))
            })()),
            ("toString", "(J)Ljava/lang/String;") => Some((|| {
                let value = Self::long_arg(args, 0)?;
                Ok(heap.alloc(Object::String(value.to_string())))
            })()),
            ("valueOf", "(J)Ljava/lang/Long;") => Some((|| {
                Ok(heap.alloc(Object::Boxed {
                    type_name: "Ljava/lang/Long;".to_string(),
                    value: Value::from_long(Self::long_arg(args, 0)?),
                }))
            })()),
            ("valueOf", "(Ljava/lang/String;)Ljava/lang/Long;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let parsed = text
                    .trim()
                    .parse::<i64>()
                    .map_err(|error| format!("bukan angka long: {error}"))?;
                Ok(heap.alloc(Object::Boxed {
                    type_name: "Ljava/lang/Long;".to_string(),
                    value: Value::from_long(parsed),
                }))
            })()),
            ("longValue", "()J") => Some((|| {
                let value = Self::boxed_value(heap, args)?;
                Ok(Value::from_long(match value {
                    Value::Wide(bits) => bits as i64,
                    Value::Int(number) => i64::from(number),
                    Value::Ref(_) => return Err("nilai boxed bukan angka".to_string()),
                }))
            })()),
            ("intValue", "()I") => Some((|| {
                let value = Self::boxed_value(heap, args)?;
                match value {
                    Value::Wide(bits) => Ok(Value::Int(bits as i64 as i32)),
                    Value::Int(number) => Ok(Value::Int(number)),
                    Value::Ref(_) => Err("nilai boxed bukan angka".to_string()),
                }
            })()),
            ("toString", "()Ljava/lang/String;") => Some((|| {
                let value = Self::boxed_value(heap, args)?;
                let text = match value {
                    Value::Wide(bits) => (bits as i64).to_string(),
                    Value::Int(number) => number.to_string(),
                    Value::Ref(_) => return Err("nilai boxed bukan angka".to_string()),
                };
                Ok(heap.alloc(Object::String(text)))
            })()),
            _ => None,
        }
    }

    /// `android.content.pm.PackageManager` sebatas metadata manifest.
    pub(crate) fn pm_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getPackageInfo", "(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;") => {
                Some(Ok(Self::framework_instance(
                    heap,
                    "Landroid/content/pm/PackageInfo;",
                )))
            }
            ("getApplicationInfo", "(Ljava/lang/String;I)Landroid/content/pm/ApplicationInfo;") => {
                Some(Ok(Self::framework_instance(
                    heap,
                    "Landroid/content/pm/ApplicationInfo;",
                )))
            }
            ("getInstalledPackages", "(I)Ljava/util/List;") => {
                let info = Self::framework_instance(heap, "Landroid/content/pm/PackageInfo;");
                Some(Ok(heap.alloc(Object::List {
                    type_name: "Ljava/util/List;".to_string(),
                    elements: vec![info],
                })))
            }
            ("getPackageName", "()Ljava/lang/String;") => {
                Some(Ok(Self::opt_string(heap, self.manifest.package.as_deref())))
            }
            ("checkPermission", "(Ljava/lang/String;II)I") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let granted = self.permission_granted(&name);
                Ok(Value::Int(if granted { 0 } else { -1 }))
            })()),
            ("hasSystemFeature", "(Ljava/lang/String;)Z") => Some(Ok(Value::Int(0))),
            ("checkSignatures", "(Ljava/lang/String;Ljava/lang/String;)I") => {
                Some(Ok(Value::Int(-1)))
            }
            ("resolveActivity", "(Landroid/content/Intent;I)Landroid/content/pm/ResolveInfo;") => {
                Some(Ok(Value::Int(0)))
            }
            ("queryIntentActivities", "(Landroid/content/Intent;I)Ljava/util/List;") => {
                Some(Ok(heap.alloc(Object::List {
                    type_name: "Ljava/util/List;".to_string(),
                    elements: Vec::new(),
                })))
            }
            _ => None,
        }
    }

    pub(crate) fn clamp_int(value: Option<i64>) -> i32 {
        match value {
            Some(value) => {
                i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
            }
            None => 0,
        }
    }

    pub(crate) fn opt_string(heap: &mut Heap, text: Option<&str>) -> Value {
        match text {
            Some(text) => heap.alloc(Object::String(text.to_string())),
            None => Value::Int(0),
        }
    }
}
