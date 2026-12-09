use arunika_dex_engine::{Heap, NativeException, Object, Value};
use num_bigint::{BigInt, Sign};
use num_traits::{Signed, ToPrimitive};
use sha1::{Digest as _, Sha1};
#[allow(unused_imports)]
use sha2::{Digest as _, Sha256, Sha512};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `java.util.UUID` dengan representasi teks pada field 0.
    pub(crate) fn uuid_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("randomUUID", "()Ljava/util/UUID;") => {
                Some(Ok(Self::make_uuid(heap, Self::random_uuid_text())))
            }
            ("fromString", "(Ljava/lang/String;)Ljava/util/UUID;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                if text.len() != 36 {
                    return Err(format!("UUID tidak valid: {text}"));
                }
                Ok(Self::make_uuid(heap, text.to_ascii_lowercase()))
            })()),
            ("toString", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::uuid_text(heap, reference)
                    .ok_or_else(|| "objek bukan UUID".to_string())?;
                Ok(heap.alloc(Object::String(text)))
            })()),
            ("equals", "(Ljava/lang/Object;)Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let left = Self::uuid_text(heap, reference)
                    .ok_or_else(|| "objek bukan UUID".to_string())?;
                let right = args
                    .get(1)
                    .and_then(|value| value.as_ref())
                    .and_then(|other| Self::uuid_text(heap, other));
                Ok(Value::Int(i32::from(
                    right.as_deref() == Some(left.as_str()),
                )))
            })()),
            ("hashCode", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::uuid_text(heap, reference)
                    .ok_or_else(|| "objek bukan UUID".to_string())?;
                let mut hash = 0i32;
                for unit in text.encode_utf16() {
                    hash = hash.wrapping_mul(31).wrapping_add(i32::from(unit));
                }
                Ok(Value::Int(hash))
            })()),
            _ => None,
        }
    }

    pub(crate) fn make_uuid(heap: &mut Heap, text: String) -> Value {
        let stored = heap.alloc(Object::String(text));
        let mut fields = std::collections::HashMap::new();
        fields.insert(0, stored);
        heap.alloc(Object::Instance {
            type_name: "Ljava/util/UUID;".to_string(),
            fields,
        })
    }

    pub(crate) fn uuid_text(heap: &Heap, reference: u32) -> Option<String> {
        match heap.get(reference)? {
            Object::Instance { fields, .. } => fields
                .get(&0)
                .and_then(|value| value.as_ref())
                .and_then(|text| heap.string(text))
                .map(|text| text.to_owned()),
            _ => None,
        }
    }

    /// UUID versi 4 dari entropi yang disediakan std.
    pub(crate) fn random_uuid_text() -> String {
        use std::hash::{BuildHasher, Hasher};

        let mut bytes = [0u8; 16];
        for (index, chunk) in bytes.chunks_mut(8).enumerate() {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_usize(index);
            chunk.copy_from_slice(&hasher.finish().to_le_bytes());
        }
        bytes[6] = (bytes[6] & 0x0F) | 0x40;
        bytes[8] = (bytes[8] & 0x3F) | 0x80;

        let mut hex = String::with_capacity(32);
        for byte in bytes {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
        }
        format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        )
    }
    pub(crate) fn big_integer_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "(I[B)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let signum = Self::int_arg(args, 1)?;
                let magnitude = Self::byte_array_arg(heap, args, 2)?;
                let value = Self::big_from_bytes(signum, &magnitude);
                Self::set_big_integer(heap, reference, value)?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "([B)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let magnitude = Self::byte_array_arg(heap, args, 1)?;
                let value = Self::big_from_bytes(1, &magnitude);
                Self::set_big_integer(heap, reference, value)?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "(Ljava/lang/String;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::string_arg(heap, args, 1)?;
                let value = text.parse::<BigInt>().map_err(|_| {
                    NativeException::new(
                        "Ljava/lang/NumberFormatException;",
                        format!("bukan bilangan: {text}"),
                    )
                    .encode()
                })?;
                Self::set_big_integer(heap, reference, value)?;
                Ok(Value::Int(0))
            })()),
            ("valueOf", "(J)Ljava/math/BigInteger;") => Some((|| {
                let value = args
                    .first()
                    .and_then(|value| value.as_long())
                    .ok_or("valueOf butuh long")?;
                Ok(Self::new_big_integer(heap, BigInt::from(value)))
            })()),
            ("add", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("subtract", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("multiply", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("divide", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("remainder", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("mod", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("gcd", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("and", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("or", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;")
            | ("xor", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;") => Some((|| {
                let left = Self::big_operand(heap, args, 0)?;
                let right = Self::big_operand(heap, args, 1)?;
                if matches!(method, "divide" | "remainder" | "mod") && right == BigInt::from(0) {
                    return Err(NativeException::new(
                        "Ljava/lang/ArithmeticException;",
                        "pembagi nol".to_string(),
                    )
                    .encode());
                }
                let value = match method {
                    "add" => left + right,
                    "subtract" => left - right,
                    "multiply" => left * right,
                    "divide" | "mod" => left / right,
                    "remainder" => left % right,
                    "gcd" => Self::big_gcd(left, right),
                    "and" => left & right,
                    "or" => left | right,
                    _ => left ^ right,
                };
                Ok(Self::new_big_integer(heap, value))
            })()),
            ("negate", "()Ljava/math/BigInteger;")
            | ("abs", "()Ljava/math/BigInteger;")
            | ("not", "()Ljava/math/BigInteger;") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                let result = match method {
                    "negate" => -value,
                    "abs" => value.abs(),
                    _ => !value,
                };
                Ok(Self::new_big_integer(heap, result))
            })()),
            ("pow", "(I)Ljava/math/BigInteger;") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                let exponent = Self::int_arg(args, 1)?;
                let exponent = u32::try_from(exponent).map_err(|_| {
                    NativeException::new(
                        "Ljava/lang/ArithmeticException;",
                        "eksponen negatif".to_string(),
                    )
                    .encode()
                })?;
                Ok(Self::new_big_integer(heap, value.pow(exponent)))
            })()),
            ("shiftLeft", "(I)Ljava/math/BigInteger;")
            | ("shiftRight", "(I)Ljava/math/BigInteger;") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                let amount = Self::int_arg(args, 1)?;
                let magnitude = amount.unsigned_abs();
                let to_left = (method == "shiftLeft") == (amount >= 0);
                let result = if to_left {
                    value << magnitude
                } else {
                    value >> magnitude
                };
                Ok(Self::new_big_integer(heap, result))
            })()),
            ("compareTo", "(Ljava/math/BigInteger;)I") => Some((|| {
                let left = Self::big_operand(heap, args, 0)?;
                let right = Self::big_operand(heap, args, 1)?;
                let ordering = match left.cmp(&right) {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                };
                Ok(Value::Int(ordering))
            })()),
            ("equals", "(Ljava/lang/Object;)Z") => Some((|| {
                let left = Self::big_operand(heap, args, 0)?;
                let right = Self::big_operand(heap, args, 1).unwrap_or(BigInt::from(0));
                Ok(Value::Int(i32::from(left == right)))
            })()),
            ("signum", "()I") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                Ok(Value::Int(match value.sign() {
                    Sign::Minus => -1,
                    Sign::NoSign => 0,
                    Sign::Plus => 1,
                }))
            })()),
            ("bitLength", "()I") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                Ok(Value::Int(value.bits() as i32))
            })()),
            ("testBit", "(I)Z") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                let bit = Self::int_arg(args, 1)?;
                let bit = u64::try_from(bit).map_err(|_| "bit negatif".to_string())?;
                Ok(Value::Int(i32::from(value.bit(bit))))
            })()),
            ("intValue", "()I") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                Ok(Value::Int(value.to_i32().unwrap_or_else(|| {
                    let masked = value & BigInt::from(u32::MAX);
                    masked.to_i64().unwrap_or(0) as i32
                })))
            })()),
            ("longValue", "()J") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                Ok(Value::from_long(value.to_i64().unwrap_or_else(|| {
                    let masked = value & BigInt::from(u64::MAX);
                    masked.to_i64().unwrap_or(0)
                })))
            })()),
            ("doubleValue", "()D") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                Ok(Value::from_double(value.to_f64().unwrap_or(0.0)))
            })()),
            ("floatValue", "()F") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                Ok(Value::from_float(value.to_f32().unwrap_or(0.0)))
            })()),
            ("byteValue", "()B") | ("shortValue", "()S") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                let masked = value & BigInt::from(0xFFu32);
                Ok(Value::Int(masked.to_i32().unwrap_or(0)))
            })()),
            ("toString", "()Ljava/lang/String;") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                Ok(heap.alloc(Object::String(value.to_str_radix(10))))
            })()),
            ("toByteArray", "()[B") => Some((|| {
                let value = Self::big_operand(heap, args, 0)?;
                let bytes = value.to_signed_bytes_be();
                Ok(Self::byte_array(heap, &bytes))
            })()),
            _ => None,
        }
    }

    pub(crate) fn big_operand(heap: &Heap, args: &[Value], index: usize) -> Result<BigInt, String> {
        let reference = args
            .get(index)
            .and_then(|value| value.as_ref())
            .ok_or("argumen BigInteger harus objek")?;
        match heap.get(reference) {
            Some(Object::Instance { fields, .. }) => {
                let text = fields
                    .get(&0)
                    .and_then(|value| value.as_ref())
                    .and_then(|text| heap.string(text))
                    .ok_or("BigInteger tanpa nilai")?;
                text.parse::<BigInt>()
                    .map_err(|_| "nilai BigInteger tidak valid".to_string())
            }
            _ => Err("objek bukan BigInteger".to_string()),
        }
    }

    pub(crate) fn big_from_bytes(signum: i32, magnitude: &[u8]) -> BigInt {
        if signum == 0 || magnitude.is_empty() {
            return BigInt::from(0);
        }
        let sign = if signum < 0 { Sign::Minus } else { Sign::Plus };
        BigInt::from_bytes_be(sign, magnitude)
    }

    pub(crate) fn big_gcd(left: BigInt, right: BigInt) -> BigInt {
        let mut a = left.abs();
        let mut b = right.abs();
        while b != BigInt::from(0) {
            let remainder = &a % &b;
            a = b;
            b = remainder;
        }
        a
    }

    pub(crate) fn new_big_integer(heap: &mut Heap, value: BigInt) -> Value {
        let text = heap.alloc(Object::String(value.to_str_radix(10)));
        let mut fields = std::collections::HashMap::new();
        fields.insert(0, text);
        heap.alloc(Object::Instance {
            type_name: "Ljava/math/BigInteger;".to_owned(),
            fields,
        })
    }

    pub(crate) fn set_big_integer(
        heap: &mut Heap,
        reference: u32,
        value: BigInt,
    ) -> Result<(), String> {
        let text = heap.alloc(Object::String(value.to_str_radix(10)));
        match heap.get_mut(reference) {
            Some(Object::Instance { fields, .. }) => {
                fields.insert(0, text);
                Ok(())
            }
            _ => Err("objek BigInteger tidak ada di heap".to_string()),
        }
    }

    /// `java.security.MessageDigest` untuk MD5, SHA-1, SHA-256, dan SHA-512.
    pub(crate) fn message_digest_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getInstance", "(Ljava/lang/String;)Ljava/security/MessageDigest;") => Some((|| {
                let algorithm = Self::string_arg(heap, args, 0)?;
                let normalized = Self::digest_algorithm(&algorithm)?;
                Ok(heap.alloc(Object::Stream {
                    type_name: "Ljava/security/MessageDigest;".to_string(),
                    name: normalized,
                    data: Vec::new(),
                    position: 0,
                }))
            })(
            )),
            ("update", "([B)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let bytes = Self::byte_array_arg(heap, args, 1)?;
                Self::stream_append(heap, reference, &bytes)?;
                Ok(Value::Int(0))
            })()),
            ("update", "([BII)V") => Some((|| {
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
                Self::stream_append(heap, reference, slice)?;
                Ok(Value::Int(0))
            })()),
            ("update", "(I)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let byte = Self::int_arg(args, 1)?;
                Self::stream_append(heap, reference, &[(byte & 0xFF) as u8])?;
                Ok(Value::Int(0))
            })()),
            ("digest", "()[B") => Some((|| {
                let reference = Self::this_ref(args)?;
                let (algorithm, data) = match heap.get(reference) {
                    Some(Object::Stream { name, data, .. }) => (name.clone(), data.clone()),
                    _ => return Err("objek bukan MessageDigest".to_string()),
                };
                let digest = Self::digest_bytes(&algorithm, &data)?;
                if let Some(Object::Stream { data, position, .. }) = heap.get_mut(reference) {
                    data.clear();
                    *position = 0;
                }
                Ok(Self::byte_array(heap, &digest))
            })()),
            ("digest", "([B)I") => Some((|| {
                let reference = Self::this_ref(args)?;
                let target = args
                    .get(1)
                    .and_then(|value| value.as_ref())
                    .ok_or("digest butuh array tujuan")?;
                let (algorithm, data) = match heap.get(reference) {
                    Some(Object::Stream { name, data, .. }) => (name.clone(), data.clone()),
                    _ => return Err("objek bukan MessageDigest".to_string()),
                };
                let digest = Self::digest_bytes(&algorithm, &data)?;
                let written = Self::fill_byte_array(heap, target, &digest)?;
                if let Some(Object::Stream { data, position, .. }) = heap.get_mut(reference) {
                    data.clear();
                    *position = 0;
                }
                Ok(Value::Int(written as i32))
            })()),
            ("reset", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                if let Some(Object::Stream { data, position, .. }) = heap.get_mut(reference) {
                    data.clear();
                    *position = 0;
                    Ok(Value::Int(0))
                } else {
                    Err("objek bukan MessageDigest".to_string())
                }
            })()),
            ("getAlgorithm", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let algorithm = match heap.get(reference) {
                    Some(Object::Stream { name, .. }) => name.clone(),
                    _ => return Err("objek bukan MessageDigest".to_string()),
                };
                Ok(heap.alloc(Object::String(algorithm)))
            })()),
            ("getDigestLength", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                let algorithm = match heap.get(reference) {
                    Some(Object::Stream { name, .. }) => name.clone(),
                    _ => return Err("objek bukan MessageDigest".to_string()),
                };
                Ok(Value::Int(Self::digest_length(&algorithm) as i32))
            })()),
            ("isEqual", "([B[B)Z") => Some((|| {
                let left = Self::byte_array_arg(heap, args, 0)?;
                let right = Self::byte_array_arg(heap, args, 1)?;
                Ok(Value::Int(i32::from(left == right)))
            })()),
            _ => None,
        }
    }

    /// Nama algoritma yang dinormalkan ke bentuk tanpa tanda hubung.
    pub(crate) fn digest_algorithm(name: &str) -> Result<String, String> {
        let normalized: String = name
            .chars()
            .filter(|character| *character != '-' && *character != '_')
            .collect::<String>()
            .to_ascii_uppercase();
        match normalized.as_str() {
            "MD5" | "SHA1" | "SHA256" | "SHA512" => Ok(normalized),
            _ => Err(NativeException::new(
                "Ljava/security/NoSuchAlgorithmException;",
                format!("algoritma tidak didukung: {name}"),
            )
            .encode()),
        }
    }

    pub(crate) fn digest_length(algorithm: &str) -> usize {
        match algorithm {
            "MD5" => 16,
            "SHA1" => 20,
            "SHA256" => 32,
            _ => 64,
        }
    }

    pub(crate) fn digest_bytes(algorithm: &str, data: &[u8]) -> Result<Vec<u8>, String> {
        match algorithm {
            "MD5" => Ok(md5::compute(data).0.to_vec()),
            "SHA1" => {
                let mut hasher = Sha1::new();
                hasher.update(data);
                Ok(hasher.finalize().to_vec())
            }
            "SHA256" => {
                let mut hasher = Sha256::new();
                hasher.update(data);
                Ok(hasher.finalize().to_vec())
            }
            "SHA512" => {
                let mut hasher = Sha512::new();
                hasher.update(data);
                Ok(hasher.finalize().to_vec())
            }
            _ => Err(format!("algoritma tidak didukung: {algorithm}")),
        }
    }

    pub(crate) fn byte_array(heap: &mut Heap, bytes: &[u8]) -> Value {
        let elements = bytes
            .iter()
            .map(|byte| Value::Int(i32::from(*byte)))
            .collect();
        heap.alloc(Object::Array {
            element_type: "B".to_string(),
            elements,
        })
    }

    pub(crate) fn fill_byte_array(
        heap: &mut Heap,
        reference: u32,
        bytes: &[u8],
    ) -> Result<usize, String> {
        match heap.get_mut(reference) {
            Some(Object::Array { elements, .. }) => {
                let written = elements.len().min(bytes.len());
                for (index, byte) in bytes.iter().take(written).enumerate() {
                    elements[index] = Value::Int(i32::from(*byte));
                }
                Ok(written)
            }
            _ => Err("argumen tujuan bukan array".to_string()),
        }
    }
}
