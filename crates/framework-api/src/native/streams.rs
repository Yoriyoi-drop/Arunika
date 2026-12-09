use arunika_dex_engine::{Heap, NativeException, Object, Value};
use arunika_sandbox_manager::SandboxError;

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    pub(crate) fn stream_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("read", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                let (data, position) = Self::stream_state(heap, reference)?;
                if position >= data.len() {
                    return Ok(Value::Int(-1));
                }
                let byte = data[position];
                Self::stream_advance(heap, reference, 1)?;
                Ok(Value::Int(i32::from(byte)))
            })()),
            ("read", "([B)I") => Some(Self::stream_read_into(heap, args, false)),
            ("read", "([BII)I") => Some(Self::stream_read_into(heap, args, true)),
            ("available", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                let (data, position) = Self::stream_state(heap, reference)?;
                Ok(Value::Int((data.len().saturating_sub(position)) as i32))
            })()),
            ("write", "(I)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let byte = Self::int_arg(args, 1)?;
                Self::stream_append(heap, reference, &[(byte & 0xFF) as u8])?;
                Ok(Value::Int(0))
            })()),
            ("write", "([B)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let bytes = Self::byte_array_arg(heap, args, 1)?;
                Self::stream_append(heap, reference, &bytes)?;
                Ok(Value::Int(0))
            })()),
            ("write", "([BII)V") => Some((|| {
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
            ("flush", "()V") | ("close", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                self.stream_persist(heap, reference)?;
                Ok(Value::Int(0))
            })()),
            ("getFD", "()Ljava/io/FileDescriptor;") => {
                Some(Err("FileDescriptor belum tersedia di runtime".to_string()))
            }
            _ => None,
        }
    }

    /// Pembaca/penulis teks berbasis berkas.
    pub(crate) fn text_stream_method(
        &self,
        heap: &mut Heap,
        class_descriptor: &str,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        let reader = class_descriptor.contains("Reader");
        match (method, signature) {
            ("<init>", "(Ljava/lang/String;)V") | ("<init>", "(Ljava/io/File;)V") => {
                Some(self.open_text_stream(heap, class_descriptor, args, reader, false))
            }
            ("<init>", "(Ljava/lang/String;Z)V") | ("<init>", "(Ljava/io/File;Z)V") => {
                Some(self.open_text_stream(heap, class_descriptor, args, reader, true))
            }
            ("<init>", "(Ljava/io/Reader;)V") | ("<init>", "(Ljava/io/Writer;)V") => {
                Some(Self::wrap_text_stream(heap, class_descriptor, args))
            }
            ("read", "()I") => Some(Self::text_read_char(heap, args)),
            ("read", "([C)I") => Some(Self::text_read_chars(heap, args)),
            ("readLine", "()Ljava/lang/String;") => Some(Self::text_read_line(heap, args)),
            ("ready", "()Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let (data, position) = Self::stream_state(heap, reference)?;
                Ok(Value::Int(i32::from(position < data.len())))
            })()),
            ("write", "(I)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let value = Self::int_arg(args, 1)?;
                let character = u32::try_from(value)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| format!("bukan karakter: {value}"))?;
                let mut buffer = [0u8; 4];
                Self::stream_append(
                    heap,
                    reference,
                    character.encode_utf8(&mut buffer).as_bytes(),
                )?;
                Ok(Value::Int(0))
            })()),
            ("write", "(Ljava/lang/String;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let text = Self::string_arg(heap, args, 1)?;
                Self::stream_append(heap, reference, text.as_bytes())?;
                Ok(Value::Int(0))
            })()),
            ("write", "([C)V") | ("write", "([CII)V") => {
                Some(Self::text_write_chars(heap, args, signature == "([CII)V"))
            }
            ("newLine", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::stream_append(heap, reference, b"\n")?;
                Ok(Value::Int(0))
            })()),
            ("flush", "()V") | ("close", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                self.stream_persist(heap, reference)?;
                Ok(Value::Int(0))
            })()),
            _ => None,
        }
    }

    pub(crate) fn open_text_stream(
        &self,
        heap: &mut Heap,
        class_descriptor: &str,
        args: &[Value],
        reader: bool,
        append: bool,
    ) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let path = Self::path_arg(heap, args, 1)?;
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        let file_system = self.require_file_system()?;
        let data = if reader {
            file_system.read(&name).map_err(|error| {
                let class = match error {
                    SandboxError::PathEscape(_) => "Ljava/lang/SecurityException;",
                    _ => "Ljava/io/FileNotFoundException;",
                };
                NativeException::new(class, format!("{path}: {error}")).encode()
            })?
        } else if append {
            file_system.read(&name).unwrap_or_default()
        } else {
            Vec::new()
        };
        let position = if reader { 0 } else { data.len() };
        match heap.get_mut(reference) {
            Some(slot) => {
                *slot = Object::Stream {
                    type_name: class_descriptor.to_string(),
                    name,
                    data,
                    position,
                };
                Ok(Value::Int(0))
            }
            None => Err("objek aliran teks tidak ada di heap".to_string()),
        }
    }

    pub(crate) fn wrap_text_stream(
        heap: &mut Heap,
        class_descriptor: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let source = args
            .get(1)
            .and_then(|value| value.as_ref())
            .ok_or("pembungkus butuh aliran sumber")?;
        let (name, data, position) = match heap.get(source) {
            Some(Object::Stream {
                name,
                data,
                position,
                ..
            }) => (name.clone(), data.clone(), *position),
            _ => return Err("sumber bukan aliran berkas".to_string()),
        };
        match heap.get_mut(reference) {
            Some(slot) => {
                *slot = Object::Stream {
                    type_name: class_descriptor.to_string(),
                    name,
                    data,
                    position,
                };
                Ok(Value::Int(0))
            }
            None => Err("objek pembungkus tidak ada di heap".to_string()),
        }
    }

    pub(crate) fn path_arg(heap: &Heap, args: &[Value], index: usize) -> Result<String, String> {
        let reference = args
            .get(index)
            .and_then(|value| value.as_ref())
            .ok_or("argumen path harus objek")?;
        match heap.get(reference) {
            Some(Object::String(text)) => Ok(text.clone()),
            Some(Object::Instance { fields, .. }) => fields
                .get(&0)
                .and_then(|value| value.as_ref())
                .and_then(|text| heap.string(text))
                .map(|text| text.to_owned())
                .ok_or_else(|| "objek File tidak menyimpan path".to_string()),
            _ => Err("argumen path bukan String atau File".to_string()),
        }
    }

    pub(crate) fn text_read_char(heap: &mut Heap, args: &[Value]) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let (character, width) = {
            let (data, position) = Self::stream_state(heap, reference)?;
            let rest = &data[position.min(data.len())..];
            match String::from_utf8_lossy(rest).chars().next() {
                Some(character) => (character, character.len_utf8()),
                None => return Ok(Value::Int(-1)),
            }
        };
        Self::stream_advance(heap, reference, width)?;
        Ok(Value::Int(character as i32))
    }

    pub(crate) fn text_read_chars(heap: &mut Heap, args: &[Value]) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let array = args
            .get(1)
            .and_then(|value| value.as_ref())
            .ok_or("read butuh array tujuan")?;
        let capacity = heap
            .array_len(array)
            .ok_or_else(|| "argumen tujuan bukan array".to_string())?;
        let (chars, consumed) = {
            let (data, position) = Self::stream_state(heap, reference)?;
            let rest = &data[position.min(data.len())..];
            let chars: Vec<char> = String::from_utf8_lossy(rest)
                .chars()
                .take(capacity)
                .collect();
            let consumed: usize = chars.iter().map(|character| character.len_utf8()).sum();
            (chars, consumed)
        };
        if chars.is_empty() {
            return Ok(Value::Int(-1));
        }
        match heap.get_mut(array) {
            Some(Object::Array { elements, .. }) => {
                for (index, character) in chars.iter().enumerate() {
                    if index < elements.len() {
                        elements[index] = Value::Int(*character as i32);
                    }
                }
            }
            _ => return Err("argumen tujuan bukan array".to_string()),
        }
        Self::stream_advance(heap, reference, consumed)?;
        Ok(Value::Int(chars.len() as i32))
    }

    pub(crate) fn text_read_line(heap: &mut Heap, args: &[Value]) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let (line, consumed) = {
            let (data, position) = Self::stream_state(heap, reference)?;
            let rest = &data[position.min(data.len())..];
            match rest.iter().position(|byte| *byte == b'\n') {
                Some(end) => (
                    String::from_utf8_lossy(&rest[..end])
                        .trim_end_matches('\r')
                        .to_string(),
                    end + 1,
                ),
                None if rest.is_empty() => return Ok(Value::Int(0)),
                None => (
                    String::from_utf8_lossy(rest)
                        .trim_end_matches('\r')
                        .to_string(),
                    rest.len(),
                ),
            }
        };
        Self::stream_advance(heap, reference, consumed)?;
        Ok(heap.alloc(Object::String(line)))
    }

    pub(crate) fn text_write_chars(
        heap: &mut Heap,
        args: &[Value],
        ranged: bool,
    ) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let array = args
            .get(1)
            .and_then(|value| value.as_ref())
            .ok_or("write butuh array karakter")?;
        let (offset, length) = if ranged {
            let offset = usize::try_from(Self::int_arg(args, 2)?)
                .map_err(|_| "offset negatif".to_string())?;
            let length = usize::try_from(Self::int_arg(args, 3)?)
                .map_err(|_| "panjang negatif".to_string())?;
            (offset, length)
        } else {
            (
                0,
                heap.array_len(array)
                    .ok_or_else(|| "argumen bukan array".to_string())?,
            )
        };
        let text = {
            let Some(Object::Array { elements, .. }) = heap.get(array) else {
                return Err("argumen bukan array karakter".to_string());
            };
            let end = offset.saturating_add(length).min(elements.len());
            let slice = elements
                .get(offset..end)
                .ok_or_else(|| format!("rentang {offset}..{end} melebihi {}", elements.len()))?;
            slice
                .iter()
                .map(|value| {
                    value
                        .as_int()
                        .and_then(|code| u32::try_from(code).ok())
                        .and_then(char::from_u32)
                        .unwrap_or('\u{FFFD}')
                })
                .collect::<String>()
        };
        Self::stream_append(heap, reference, text.as_bytes())?;
        Ok(Value::Int(0))
    }

    pub(crate) fn stream_state(heap: &Heap, reference: u32) -> Result<(&[u8], usize), String> {
        match heap.get(reference) {
            Some(Object::Stream { data, position, .. }) => Ok((data, *position)),
            _ => Err("objek bukan aliran berkas".to_string()),
        }
    }

    pub(crate) fn stream_advance(
        heap: &mut Heap,
        reference: u32,
        count: usize,
    ) -> Result<(), String> {
        match heap.get_mut(reference) {
            Some(Object::Stream { position, .. }) => {
                *position += count;
                Ok(())
            }
            _ => Err("objek bukan aliran berkas".to_string()),
        }
    }

    pub(crate) fn stream_append(
        heap: &mut Heap,
        reference: u32,
        bytes: &[u8],
    ) -> Result<(), String> {
        match heap.get_mut(reference) {
            Some(Object::Stream { data, position, .. }) => {
                data.extend_from_slice(bytes);
                *position = data.len();
                Ok(())
            }
            _ => Err("objek bukan aliran berkas".to_string()),
        }
    }

    /// Menyalin isi aliran ke array byte milik pemanggil.
    pub(crate) fn stream_read_into(
        heap: &mut Heap,
        args: &[Value],
        ranged: bool,
    ) -> Result<Value, String> {
        let reference = Self::this_ref(args)?;
        let array = args
            .get(1)
            .and_then(|value| value.as_ref())
            .ok_or("read butuh array tujuan")?;
        let capacity = heap
            .array_len(array)
            .ok_or_else(|| "argumen tujuan bukan array".to_string())?;
        let (offset, length) = if ranged {
            let offset = usize::try_from(Self::int_arg(args, 2)?)
                .map_err(|_| "offset negatif".to_string())?;
            let length = usize::try_from(Self::int_arg(args, 3)?)
                .map_err(|_| "panjang negatif".to_string())?;
            (offset, length)
        } else {
            (0, capacity)
        };
        let end = offset.saturating_add(length);
        if end > capacity {
            return Err(format!(
                "rentang {offset}..{end} melebihi panjang array {capacity}"
            ));
        }

        let (available, position) = {
            let (data, position) = Self::stream_state(heap, reference)?;
            (data.len().saturating_sub(position), position)
        };
        if available == 0 {
            return Ok(Value::Int(-1));
        }
        let count = length.min(available);
        let chunk: Vec<u8> = {
            let (data, _) = Self::stream_state(heap, reference)?;
            data[position..position + count].to_vec()
        };
        if let Some(Object::Array { elements, .. }) = heap.get_mut(array) {
            for (slot, byte) in elements[offset..offset + count]
                .iter_mut()
                .zip(chunk.iter())
            {
                *slot = Value::Int(i32::from(*byte));
            }
        }
        Self::stream_advance(heap, reference, count)?;
        Ok(Value::Int(count as i32))
    }

    /// Isi array byte sebagai vektor; nilai di luar rentang byte dijepit.
    pub(crate) fn byte_array_arg(
        heap: &Heap,
        args: &[Value],
        index: usize,
    ) -> Result<Vec<u8>, String> {
        let reference = args
            .get(index)
            .and_then(|value| value.as_ref())
            .ok_or("argumen harus array byte")?;
        match heap.get(reference) {
            Some(Object::Array { elements, .. }) => Ok(elements
                .iter()
                .map(|value| value.as_int().unwrap_or(0).clamp(0, 255) as u8)
                .collect()),
            _ => Err("argumen bukan array byte".to_string()),
        }
    }

    pub(crate) fn stream_persist(&self, heap: &Heap, reference: u32) -> Result<(), String> {
        let (name, data) = match heap.get(reference) {
            Some(Object::Stream {
                type_name,
                name,
                data,
                ..
            }) => {
                let writable = type_name.ends_with("FileOutputStream;")
                    || type_name.ends_with("FileWriter;")
                    || type_name.ends_with("BufferedWriter;");
                if !writable {
                    return Ok(());
                }
                (name.clone(), data.clone())
            }
            _ => return Err("objek bukan aliran berkas".to_string()),
        };
        self.require_file_system()?
            .write(&name, &data)
            .map_err(|error| error.to_string())
    }
}
