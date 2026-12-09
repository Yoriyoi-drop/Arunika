use arunika_dex_engine::Value;

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `java.lang.Math`: operasi numerik murni, tidak butuh akses state runtime.
    pub(crate) fn math_method(
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("abs", "(I)I") => Some(Self::int_args(args).and_then(|values| {
                let value = values.first().copied().ok_or("Math.abs butuh 1 argumen")?;
                Ok(Value::Int(value.wrapping_abs()))
            })),
            ("abs", "(J)J") => Some(Self::long_args(args).and_then(|values| {
                let value = values.first().copied().ok_or("Math.abs butuh 1 argumen")?;
                Ok(Value::from_long(value.wrapping_abs()))
            })),
            ("abs", "(F)F") => Some(Self::float_args(args).and_then(|values| {
                let value = values.first().copied().ok_or("Math.abs butuh 1 argumen")?;
                Ok(Value::from_float(value.abs()))
            })),
            ("abs", "(D)D") => Some(Self::double_args(args).and_then(|values| {
                let value = values.first().copied().ok_or("Math.abs butuh 1 argumen")?;
                Ok(Value::from_double(value.abs()))
            })),
            ("max", "(II)I") => Some(Self::int_args(args).and_then(|values| {
                let [a, b] = values.as_slice() else {
                    return Err("Math.max butuh 2 argumen".to_string());
                };
                Ok(Value::Int(*a.max(b)))
            })),
            ("min", "(II)I") => Some(Self::int_args(args).and_then(|values| {
                let [a, b] = values.as_slice() else {
                    return Err("Math.min butuh 2 argumen".to_string());
                };
                Ok(Value::Int(*a.min(b)))
            })),
            ("max", "(JJ)J") => Some(Self::long_args(args).and_then(|values| {
                let [a, b] = values.as_slice() else {
                    return Err("Math.max butuh 2 argumen".to_string());
                };
                Ok(Value::from_long(*a.max(b)))
            })),
            ("min", "(JJ)J") => Some(Self::long_args(args).and_then(|values| {
                let [a, b] = values.as_slice() else {
                    return Err("Math.min butuh 2 argumen".to_string());
                };
                Ok(Value::from_long(*a.min(b)))
            })),
            ("max", "(DD)D") => Some(Self::double_args(args).and_then(|values| {
                let [a, b] = values.as_slice() else {
                    return Err("Math.max butuh 2 argumen".to_string());
                };
                Ok(Value::from_double(a.max(*b)))
            })),
            ("min", "(DD)D") => Some(Self::double_args(args).and_then(|values| {
                let [a, b] = values.as_slice() else {
                    return Err("Math.min butuh 2 argumen".to_string());
                };
                Ok(Value::from_double(a.min(*b)))
            })),
            ("sqrt", "(D)D") => Some(Self::double_args(args).and_then(|values| {
                let value = values.first().copied().ok_or("Math.sqrt butuh 1 argumen")?;
                Ok(Value::from_double(value.sqrt()))
            })),
            ("round", "(F)I") => Some(Self::float_args(args).and_then(|values| {
                let value = values
                    .first()
                    .copied()
                    .ok_or("Math.round butuh 1 argumen")?;
                Ok(Value::Int(value.round() as i32))
            })),
            ("round", "(D)J") => Some(Self::double_args(args).and_then(|values| {
                let value = values
                    .first()
                    .copied()
                    .ok_or("Math.round butuh 1 argumen")?;
                Ok(Value::from_long(value.round() as i64))
            })),
            _ => None,
        }
    }

    pub(crate) fn int_args(args: &[Value]) -> Result<Vec<i32>, String> {
        args.iter()
            .map(|value| {
                value
                    .as_int()
                    .ok_or_else(|| "argumen harus bertipe int".to_string())
            })
            .collect()
    }

    pub(crate) fn long_args(args: &[Value]) -> Result<Vec<i64>, String> {
        args.iter()
            .map(|value| {
                value
                    .as_long()
                    .ok_or_else(|| "argumen harus long".to_string())
            })
            .collect()
    }

    pub(crate) fn long_arg(args: &[Value], index: usize) -> Result<i64, String> {
        args.get(index)
            .and_then(|value| value.as_long())
            .ok_or_else(|| format!("argumen ke-{} harus long", index + 1))
    }

    pub(crate) fn float_args(args: &[Value]) -> Result<Vec<f32>, String> {
        args.iter()
            .map(|value| {
                value
                    .as_float()
                    .ok_or_else(|| "argumen harus float".to_string())
            })
            .collect()
    }

    pub(crate) fn double_args(args: &[Value]) -> Result<Vec<f64>, String> {
        args.iter()
            .map(|value| {
                value
                    .as_double()
                    .ok_or_else(|| "argumen harus double".to_string())
            })
            .collect()
    }
}
