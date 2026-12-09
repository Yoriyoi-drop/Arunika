use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `java.lang.String`: operasi teks dasar dan `StringBuilder`.
    pub(crate) fn string_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            // Konstruktor mengganti instance kosong menjadi String di heap.
            ("<init>", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::replace_with_string(heap, reference, String::new())?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "(Ljava/lang/String;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::string_arg(heap, args, 1)?;
                Self::replace_with_string(heap, reference, text)?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "([B)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let bytes = Self::byte_array_arg(heap, args, 1)?;
                let text = String::from_utf8_lossy(&bytes).into_owned();
                Self::replace_with_string(heap, reference, text)?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "([BII)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let bytes = Self::byte_array_arg(heap, args, 1)?;
                let offset = usize::try_from(Self::int_arg(args, 2)?)
                    .map_err(|_| "offset negatif".to_string())?;
                let length = usize::try_from(Self::int_arg(args, 3)?)
                    .map_err(|_| "panjang negatif".to_string())?;
                let end = offset.saturating_add(length);
                let slice = bytes
                    .get(offset..end)
                    .ok_or_else(|| format!("rentang {offset}..{end} melebihi {}", bytes.len()))?;
                let text = String::from_utf8_lossy(slice).into_owned();
                Self::replace_with_string(heap, reference, text)?;
                Ok(Value::Int(0))
            })()),
            ("length", "()I") => Some(
                Self::string_arg(heap, args, 0)
                    .map(|text| Value::Int(text.encode_utf16().count() as i32)),
            ),
            ("isEmpty", "()Z") => Some(
                Self::string_arg(heap, args, 0).map(|text| Value::Int(i32::from(text.is_empty()))),
            ),
            ("charAt", "(I)C") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let index = Self::int_arg(args, 1)?;
                let units: Vec<u16> = text.encode_utf16().collect();
                let unit = usize::try_from(index)
                    .ok()
                    .and_then(|slot| units.get(slot))
                    .copied()
                    .ok_or_else(|| format!("indeks {index} di luar panjang {}", units.len()))?;
                Ok(Value::Int(i32::from(unit)))
            })()),
            ("equals", "(Ljava/lang/Object;)Z") => Some((|| {
                let left = Self::string_arg(heap, args, 0)?;
                let right = args
                    .get(1)
                    .and_then(|value| value.as_ref())
                    .and_then(|reference| heap.string(reference));
                Ok(Value::Int(i32::from(right == Some(left.as_str()))))
            })()),
            ("startsWith", "(Ljava/lang/String;)Z") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let prefix = Self::string_arg(heap, args, 1)?;
                Ok(Value::Int(i32::from(text.starts_with(&prefix))))
            })()),
            ("startsWith", "(Ljava/lang/String;I)Z") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let prefix = Self::string_arg(heap, args, 1)?;
                let offset = usize::try_from(Self::int_arg(args, 2)?)
                    .map_err(|_| "offset negatif".to_string())?;
                let rest = Self::utf16_slice(&text, offset, None);
                Ok(Value::Int(i32::from(rest.starts_with(&prefix))))
            })()),
            ("endsWith", "(Ljava/lang/String;)Z") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let suffix = Self::string_arg(heap, args, 1)?;
                Ok(Value::Int(i32::from(text.ends_with(&suffix))))
            })()),
            ("contains", "(Ljava/lang/CharSequence;)Z") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let needle = args
                    .get(1)
                    .copied()
                    .and_then(|value| Self::char_sequence_text(heap, value))
                    .ok_or("contains butuh CharSequence")?;
                Ok(Value::Int(i32::from(text.contains(&needle))))
            })()),
            // Java membuang karakter kontrol dan spasi, bukan semua whitespace Unicode.
            ("trim", "()Ljava/lang/String;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let trimmed = text.trim_matches(|c: char| c <= ' ');
                Ok(heap.alloc(Object::String(trimmed.to_string())))
            })()),
            ("toLowerCase", "()Ljava/lang/String;")
            | ("toLowerCase", "(Ljava/util/Locale;)Ljava/lang/String;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                Ok(heap.alloc(Object::String(text.to_lowercase())))
            })()),
            ("toUpperCase", "()Ljava/lang/String;")
            | ("toUpperCase", "(Ljava/util/Locale;)Ljava/lang/String;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                Ok(heap.alloc(Object::String(text.to_uppercase())))
            })()),
            ("replace", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Ljava/lang/String;") => {
                Some((|| {
                    let text = Self::string_arg(heap, args, 0)?;
                    let from = args
                        .get(1)
                        .copied()
                        .and_then(|value| Self::char_sequence_text(heap, value))
                        .ok_or("replace butuh CharSequence lama")?;
                    let to = args
                        .get(2)
                        .copied()
                        .and_then(|value| Self::char_sequence_text(heap, value))
                        .ok_or("replace butuh CharSequence baru")?;
                    Ok(heap.alloc(Object::String(text.replace(&from, &to))))
                })())
            }
            // Pola Java dan Rust sama untuk sebagian besar ekspresi. Konstruksi
            // yang tidak dikenal mesin Rust (lookaround, backreference) dilaporkan
            // sebagai error, bukan diganti diam-diam.
            ("replaceAll", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;")
            | ("replaceFirst", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;") => {
                Some((|| {
                    let text = Self::string_arg(heap, args, 0)?;
                    let pattern = Self::string_arg(heap, args, 1)?;
                    let replacement = Self::string_arg(heap, args, 2)?;
                    let compiled = regex::Regex::new(&pattern).map_err(|error| {
                        format!("pola regex belum didukung: {pattern}: {error}")
                    })?;
                    let result = if method == "replaceAll" {
                        compiled
                            .replace_all(&text, replacement.as_str())
                            .into_owned()
                    } else {
                        compiled.replace(&text, replacement.as_str()).into_owned()
                    };
                    Ok(heap.alloc(Object::String(result)))
                })())
            }
            // String.format bersifat statis: argumen pertama adalah pola.
            ("format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;")
            | (
                "format",
                "(Ljava/util/Locale;Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
            ) => Some((|| {
                let offset = if signature.starts_with("(Ljava/util/Locale;") {
                    1
                } else {
                    0
                };
                let pattern = Self::string_arg(heap, args, offset)?;
                let values = args
                    .get(offset + 1)
                    .and_then(|value| value.as_ref())
                    .and_then(|array| match heap.get(array) {
                        Some(Object::Array { elements, .. }) => Some(elements.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                Ok(heap.alloc(Object::String(Self::format_java(heap, &pattern, &values)?)))
            })()),
            ("compareTo", "(Ljava/lang/String;)I") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let other = Self::string_arg(heap, args, 1)?;
                let left: Vec<u16> = text.encode_utf16().collect();
                let right: Vec<u16> = other.encode_utf16().collect();
                for (a, b) in left.iter().zip(right.iter()) {
                    if a != b {
                        return Ok(Value::Int(i32::from(*a) - i32::from(*b)));
                    }
                }
                Ok(Value::Int(left.len() as i32 - right.len() as i32))
            })()),
            // Android memakai UTF-8 sebagai charset bawaan.
            ("getBytes", "()[B")
            | ("getBytes", "(Ljava/lang/String;)[B")
            | ("getBytes", "(Ljava/nio/charset/Charset;)[B") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let elements = text
                    .as_bytes()
                    .iter()
                    .map(|byte| Value::Int(i32::from(*byte)))
                    .collect();
                Ok(heap.alloc(Object::Array {
                    element_type: "B".to_string(),
                    elements,
                }))
            })()),
            ("contentEquals", "(Ljava/lang/CharSequence;)Z") => Some((|| {
                let left = args
                    .first()
                    .copied()
                    .and_then(|value| Self::char_sequence_text(heap, value))
                    .ok_or_else(|| {
                        let receiver = args.first().copied();
                        let object = receiver
                            .and_then(|value| value.as_ref())
                            .and_then(|reference| heap.get(reference));
                        format!(
                            "penerima contentEquals bukan CharSequence: {receiver:?} {object:?}"
                        )
                    })?;
                let right = args
                    .get(1)
                    .copied()
                    .and_then(|value| Self::char_sequence_text(heap, value));
                Ok(Value::Int(i32::from(
                    right.as_deref() == Some(left.as_str()),
                )))
            })()),
            ("concat", "(Ljava/lang/String;)Ljava/lang/String;") => Some((|| {
                let left = Self::string_arg(heap, args, 0)?;
                let right = Self::string_arg(heap, args, 1)?;
                Ok(heap.alloc(Object::String(format!("{left}{right}"))))
            })()),
            ("substring", "(I)Ljava/lang/String;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let begin = Self::int_arg(args, 1)?;
                let begin = usize::try_from(begin).map_err(|_| "indeks negatif".to_string())?;
                Ok(heap.alloc(Object::String(Self::utf16_slice(&text, begin, None))))
            })()),
            ("indexOf", "(Ljava/lang/String;)I") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                let needle = Self::string_arg(heap, args, 1)?;
                let result = match text.find(&needle) {
                    Some(byte_index) => text[..byte_index].encode_utf16().count() as i32,
                    None => -1,
                };
                Ok(Value::Int(result))
            })()),
            _ => None,
        }
    }

    pub(crate) fn builder_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::set_builder_text(heap, reference, String::new())?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "(Ljava/lang/String;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::string_arg(heap, args, 1)?;
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Int(0))
            })()),
            // Kapasitas awal tidak mengubah isi: penyimpanan memakai String.
            ("<init>", "(I)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::set_builder_text(heap, reference, String::new())?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "(Ljava/lang/CharSequence;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text =
                    Self::char_sequence_text(heap, args.get(1).copied().unwrap_or(Value::Int(0)))
                        .unwrap_or_default();
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Int(0))
            })()),
            ("append", "(Ljava/lang/String;)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                text.push_str(&Self::string_arg(heap, args, 1)?);
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })()),
            ("append", "(I)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = Self::int_arg(args, 1)?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                text.push_str(&value.to_string());
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })()),
            ("append", "(J)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = args
                    .get(1)
                    .and_then(|value| value.as_long())
                    .ok_or("append butuh long")?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                text.push_str(&value.to_string());
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })()),
            ("append", "(C)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = Self::int_arg(args, 1)?;
                let character = u32::try_from(value)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| format!("bukan karakter: {value}"))?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                text.push(character);
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })()),
            ("append", "(Z)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = Self::int_arg(args, 1)?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                text.push_str(if value == 0 { "false" } else { "true" });
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })()),
            ("append", "(Ljava/lang/Object;)Ljava/lang/StringBuilder;")
            | ("append", "(Ljava/lang/CharSequence;)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                let value = args.get(1).copied().unwrap_or(Value::Int(0));
                text.push_str(&Self::object_text(heap, value));
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })(
            )),
            ("append", "(F)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = args
                    .get(1)
                    .and_then(|value| value.as_float())
                    .ok_or("append butuh float")?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                text.push_str(&Self::float_text_f32(value));
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })()),
            ("append", "(D)Ljava/lang/StringBuilder;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = args
                    .get(1)
                    .and_then(|value| value.as_double())
                    .ok_or("append butuh double")?;
                let mut text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                text.push_str(&Self::float_text_f64(value));
                Self::set_builder_text(heap, reference, text)?;
                Ok(Value::Ref(reference))
            })()),
            ("toString", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                Ok(heap.alloc(Object::String(text)))
            })()),
            ("length", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::builder_text(heap, reference)
                    .ok_or_else(|| "StringBuilder belum diinisialisasi".to_string())?;
                Ok(Value::Int(text.encode_utf16().count() as i32))
            })()),
            _ => None,
        }
    }

    /// Potong string berdasarkan satuan UTF-16, sesuai semantik Java.
    pub(crate) fn utf16_slice(text: &str, begin: usize, end: Option<usize>) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        let end = end.unwrap_or(units.len()).min(units.len());
        let begin = begin.min(end);
        String::from_utf16_lossy(&units[begin..end])
    }

    /// Teks sebuah `CharSequence`: `String` langsung, atau `StringBuilder`
    /// yang menyimpan teksnya pada field 0.
    pub(crate) fn char_sequence_text(heap: &Heap, value: Value) -> Option<String> {
        let reference = value.as_ref()?;
        match heap.get(reference)? {
            Object::String(text) => Some(text.clone()),
            Object::Instance { fields, .. } => fields
                .get(&0)
                .and_then(|value| value.as_ref())
                .and_then(|text| heap.string(text))
                .map(|text| text.to_owned()),
            _ => None,
        }
    }

    /// Representasi teks sebuah objek seperti String.valueOf.
    pub(crate) fn object_text(heap: &Heap, value: Value) -> String {
        match value {
            Value::Int(0) => "null".to_string(),
            Value::Ref(reference) => match heap.get(reference) {
                Some(Object::String(text)) => text.clone(),
                Some(Object::Boxed { type_name, value }) => Self::boxed_text(type_name, *value),
                Some(Object::Instance { type_name, fields }) => {
                    let name = Self::java_name(type_name);
                    if name.ends_with("StringBuilder") || name.ends_with("StringBuffer") {
                        fields
                            .get(&0)
                            .and_then(|value| value.as_ref())
                            .and_then(|text| heap.string(text))
                            .map(|text| text.to_owned())
                            .unwrap_or_default()
                    } else {
                        format!("{name}@{reference:x}")
                    }
                }
                Some(Object::Class { descriptor }) => {
                    format!("class {}", Self::java_name(descriptor))
                }
                Some(_) => format!("objek@{reference:x}"),
                None => "null".to_string(),
            },
            Value::Int(raw) => raw.to_string(),
            Value::Wide(raw) => (raw as i64).to_string(),
        }
    }

    /// Teks sebuah nilai boxed sesuai tipe pembungkusnya.
    pub(crate) fn boxed_text(type_name: &str, value: Value) -> String {
        match (type_name, value) {
            ("Ljava/lang/Boolean;", Value::Int(raw)) => (raw != 0).to_string(),
            ("Ljava/lang/Character;", Value::Int(raw)) => u32::try_from(raw)
                .ok()
                .and_then(char::from_u32)
                .map(|character| character.to_string())
                .unwrap_or_default(),
            ("Ljava/lang/Float;", Value::Int(raw)) => {
                Self::float_text_f32(f32::from_bits(raw as u32))
            }
            ("Ljava/lang/Double;", Value::Wide(raw)) => Self::float_text_f64(f64::from_bits(raw)),
            ("Ljava/lang/Long;", Value::Wide(raw)) => (raw as i64).to_string(),
            (_, Value::Int(raw)) => raw.to_string(),
            (_, Value::Wide(raw)) => (raw as i64).to_string(),
            (_, Value::Ref(_)) => "null".to_string(),
        }
    }

    /// Teks sebuah float. Java menulis 1.0 sebagai "1.0", sama seperti
    /// format Debug Rust; notasi eksponen bisa berbeda dari Java.
    pub(crate) fn float_text_f32(value: f32) -> String {
        if value.is_finite() {
            format!("{value:?}")
        } else if value.is_nan() {
            "NaN".to_string()
        } else if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    }

    pub(crate) fn float_text_f64(value: f64) -> String {
        if value.is_finite() {
            format!("{value:?}")
        } else if value.is_nan() {
            "NaN".to_string()
        } else if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    }

    /// Descriptor DEX dari nama kelas Java yang diberikan kode aplikasi.
    pub(crate) fn descriptor_from_java_name(name: &str) -> String {
        match name {
            "int" => "I".to_string(),
            "long" => "J".to_string(),
            "boolean" => "Z".to_string(),
            "byte" => "B".to_string(),
            "char" => "C".to_string(),
            "short" => "S".to_string(),
            "float" => "F".to_string(),
            "double" => "D".to_string(),
            "void" => "V".to_string(),
            _ => format!("L{};", name.replace('.', "/")),
        }
    }

    pub(crate) fn replace_with_string(
        heap: &mut Heap,
        reference: u32,
        text: String,
    ) -> Result<(), String> {
        match heap.get_mut(reference) {
            Some(slot) => {
                *slot = Object::String(text);
                Ok(())
            }
            None => Err("objek String tidak ada di heap".to_string()),
        }
    }

    /// Teks yang disimpan pada StringBuilder; field 0 berisi referensi String.
    pub(crate) fn builder_text(heap: &Heap, reference: u32) -> Option<String> {
        match heap.get(reference)? {
            Object::Instance { fields, .. } => fields
                .get(&0)
                .and_then(|value| value.as_ref())
                .and_then(|text| heap.string(text))
                .map(|text| text.to_owned()),
            _ => None,
        }
    }

    pub(crate) fn set_builder_text(
        heap: &mut Heap,
        reference: u32,
        text: String,
    ) -> Result<(), String> {
        let string = heap.alloc(Object::String(text));
        match heap.get_mut(reference) {
            Some(Object::Instance { fields, .. }) => {
                fields.insert(0, string);
                Ok(())
            }
            _ => Err("objek bukan instance".to_string()),
        }
    }

    pub(crate) fn this_ref(args: &[Value]) -> Result<u32, String> {
        args.first()
            .and_then(|value| value.as_ref())
            .ok_or_else(|| "method instance tanpa objek penerima".to_string())
    }

    /// `android.text.TextUtils` untuk pemeriksaan teks yang umum dipakai.
    pub(crate) fn text_utils_method(
        heap: &Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            // Android menganggap null sebagai teks kosong.
            ("isEmpty", "(Ljava/lang/CharSequence;)Z") => Some(Ok(Value::Int(i32::from(
                args.first()
                    .copied()
                    .and_then(|value| Self::char_sequence_text(heap, value))
                    .unwrap_or_default()
                    .is_empty(),
            )))),
            ("equals", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Z") => {
                let left = args
                    .first()
                    .copied()
                    .and_then(|value| Self::char_sequence_text(heap, value));
                let right = args
                    .get(1)
                    .copied()
                    .and_then(|value| Self::char_sequence_text(heap, value));
                Some(Ok(Value::Int(i32::from(left == right))))
            }
            _ => None,
        }
    }

    /// `String.format` untuk penanda %s, %d, %f, %x, %c, %b, dan %%.
    pub(crate) fn format_java(
        heap: &Heap,
        pattern: &str,
        args: &[Value],
    ) -> Result<String, String> {
        let mut out = String::new();
        let mut chars = pattern.chars().peekable();
        let mut next = 0usize;
        while let Some(character) = chars.next() {
            if character != '%' {
                out.push(character);
                continue;
            }
            let mut left = false;
            let mut zero = false;
            let mut plus = false;
            while let Some(&flag) = chars.peek() {
                match flag {
                    '-' => left = true,
                    '0' => zero = true,
                    '+' => plus = true,
                    ' ' | ',' | '(' => {}
                    _ => break,
                }
                chars.next();
            }
            let mut width = 0usize;
            while let Some(&digit) = chars.peek() {
                let Some(value) = digit.to_digit(10) else {
                    break;
                };
                width = width * 10 + value as usize;
                chars.next();
            }
            let mut precision: Option<usize> = None;
            if chars.peek() == Some(&'.') {
                chars.next();
                let mut digits = 0usize;
                while let Some(&digit) = chars.peek() {
                    let Some(value) = digit.to_digit(10) else {
                        break;
                    };
                    digits = digits * 10 + value as usize;
                    chars.next();
                }
                precision = Some(digits);
            }
            let conversion = chars.next().ok_or("format tidak lengkap")?;
            if conversion == '%' {
                out.push('%');
                continue;
            }
            let argument = args.get(next).copied().unwrap_or(Value::Int(0));
            next += 1;
            let numeric = matches!(conversion, 'd' | 'f' | 'x' | 'X');
            let mut piece = match conversion {
                's' | 'S' => {
                    let mut text = Self::object_text(heap, argument);
                    if let Some(limit) = precision {
                        text.truncate(limit);
                    }
                    if conversion == 'S' {
                        text = text.to_uppercase();
                    }
                    text
                }
                'd' => {
                    let text = Self::number_text(heap, argument, 10).ok_or_else(|| {
                        format!(
                            "%d butuh bilangan bulat, diterima {argument:?} pada pola {pattern}"
                        )
                    })?;
                    let sign = if plus && !text.starts_with('-') {
                        "+"
                    } else {
                        ""
                    };
                    format!("{sign}{text}")
                }
                'f' => {
                    let number = Self::double_of(heap, argument);
                    let digits = precision.unwrap_or(6);
                    let sign = if plus && number >= 0.0 { "+" } else { "" };
                    format!("{sign}{number:.digits$}")
                }
                'x' | 'X' => {
                    let text = Self::number_text(heap, argument, 16).ok_or_else(|| {
                        format!(
                            "%x butuh bilangan bulat, diterima {argument:?} pada pola {pattern}"
                        )
                    })?;
                    if conversion == 'X' {
                        text.to_uppercase()
                    } else {
                        text
                    }
                }
                'c' => {
                    let code = Self::integer_of(heap, argument).unwrap_or(0);
                    let character = u32::try_from(code)
                        .ok()
                        .and_then(char::from_u32)
                        .ok_or_else(|| format!("bukan karakter: {code}"))?;
                    character.to_string()
                }
                'b' | 'B' => {
                    let text = match argument {
                        Value::Int(0) => "false".to_string(),
                        Value::Ref(reference) if heap.get(reference).is_none() => {
                            "false".to_string()
                        }
                        _ => "true".to_string(),
                    };
                    if conversion == 'B' {
                        text.to_uppercase()
                    } else {
                        text
                    }
                }
                other => return Err(format!("penanda format belum didukung: %{other}")),
            };
            if piece.chars().count() < width {
                let pad = width - piece.chars().count();
                if left {
                    piece.push_str(&" ".repeat(pad));
                } else if zero && numeric {
                    let mut padded = String::new();
                    for character in piece.chars() {
                        if padded.is_empty() && (character == '-' || character == '+') {
                            padded.push(character);
                            continue;
                        }
                    }
                    let sign_len = padded.chars().count();
                    let zeros = pad.saturating_sub(sign_len);
                    padded.push_str(&"0".repeat(zeros));
                    padded.push_str(piece.trim_start_matches(['-', '+']));
                    piece = padded;
                } else {
                    piece = format!("{}{piece}", " ".repeat(pad));
                }
            }
            out.push_str(&piece);
        }
        Ok(out)
    }

    /// Teks bilangan pada radix tertentu; BigInteger memakai presisi penuh.
    pub(crate) fn number_text(heap: &Heap, value: Value, radix: u32) -> Option<String> {
        if let Value::Ref(reference) = value
            && let Some(Object::Instance { type_name, fields }) = heap.get(reference)
            && type_name == "Ljava/math/BigInteger;"
        {
            let text = fields
                .get(&0)
                .and_then(|value| value.as_ref())
                .and_then(|text| heap.string(text))?;
            let big = text.parse::<num_bigint::BigInt>().ok()?;
            return Some(big.to_str_radix(radix));
        }
        let number = Self::integer_of(heap, value)?;
        Some(match radix {
            10 => number.to_string(),
            16 => format!("{:x}", number as u64),
            _ => number.to_string(),
        })
    }

    pub(crate) fn integer_of(heap: &Heap, value: Value) -> Option<i64> {
        match value {
            Value::Int(number) => Some(i64::from(number)),
            Value::Wide(bits) => Some(bits as i64),
            Value::Ref(reference) => match heap.get(reference) {
                Some(Object::Boxed { value, .. }) => Self::integer_of(heap, *value),
                _ => None,
            },
        }
    }

    pub(crate) fn double_of(heap: &Heap, value: Value) -> f64 {
        match value {
            Value::Wide(bits) => f64::from_bits(bits),
            Value::Int(bits) => f64::from(f32::from_bits(bits as u32)),
            Value::Ref(reference) => match heap.get(reference) {
                Some(Object::Boxed { value, .. }) => Self::double_of(heap, *value),
                _ => 0.0,
            },
        }
    }

    pub(crate) fn url_encode(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for byte in text.as_bytes() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => {
                    out.push(*byte as char);
                }
                b' ' => out.push('+'),
                other => {
                    use std::fmt::Write as _;
                    let _ = write!(out, "%{other:02X}");
                }
            }
        }
        out
    }

    pub(crate) fn url_decode(text: &str) -> Result<String, String> {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'+' => {
                    out.push(b' ');
                    index += 1;
                }
                b'%' => {
                    let hex = bytes
                        .get(index + 1..index + 3)
                        .ok_or("escape persen tidak lengkap")?;
                    let hex = std::str::from_utf8(hex)
                        .map_err(|_| "escape persen bukan hex".to_string())?;
                    let byte =
                        u8::from_str_radix(hex, 16).map_err(|_| format!("%{hex} bukan hex"))?;
                    out.push(byte);
                    index += 3;
                }
                byte => {
                    out.push(byte);
                    index += 1;
                }
            }
        }
        String::from_utf8(out).map_err(|_| "hasil decode bukan UTF-8".to_string())
    }
}
