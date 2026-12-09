use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `ContentResolver` minimal: runtime tidak punya content provider.
    pub(crate) fn content_resolver_method(
        method: &str,
        signature: &str,
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getType", "(Landroid/net/Uri;)Ljava/lang/String;")
            | (
                "query",
                "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
            )
            | (
                "call",
                "(Landroid/net/Uri;Ljava/lang/String;Ljava/lang/String;Landroid/os/Bundle;)Landroid/os/Bundle;",
            )
            | (
                "acquireContentProviderClient",
                "(Landroid/net/Uri;)Landroid/content/ContentProviderClient;",
            ) => Some(Ok(Value::Int(0))),
            ("insert", "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;") => {
                Some(Ok(Value::Int(0)))
            }
            (
                "update",
                "(Landroid/net/Uri;Landroid/content/ContentValues;Ljava/lang/String;[Ljava/lang/String;)I",
            ) => Some(Ok(Value::Int(0))),
            ("delete", "(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I") => {
                Some(Ok(Value::Int(0)))
            }
            (
                "registerContentObserver",
                "(Landroid/net/Uri;ZLandroid/database/ContentObserver;)V",
            )
            | ("unregisterContentObserver", "(Landroid/database/ContentObserver;)V")
            | ("notifyChange", "(Landroid/net/Uri;Landroid/database/ContentObserver;)V")
            | ("notifyChange", "(Landroid/net/Uri;Landroid/database/ContentObserver;I)V") => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    /// `android.content.ContentValues` sebagai pasangan kunci-nilai dalam memori.
    pub(crate) fn content_values_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        let _ = args.first().and_then(|value| value.as_ref())?;
        match (method, signature) {
            ("<init>", "()V") => Some(Ok(Value::Int(0))),
            ("put", "(Ljava/lang/String;Ljava/lang/String;)V")
            | ("put", "(Ljava/lang/String;I)V")
            | ("put", "(Ljava/lang/String;J)V")
            | ("put", "(Ljava/lang/String;F)V")
            | ("put", "(Ljava/lang/String;Z)V")
            | ("put", "(Ljava/lang/String;[B)V") => {
                let _ = Self::string_arg(heap, args, 1).ok()?;
                Some(Ok(Value::Int(0)))
            }
            ("get", "(Ljava/lang/String;)Ljava/lang/Object;") => Some(Ok(Value::Int(0))),
            ("size", "()I") => Some(Ok(Value::Int(0))),
            ("keySet", "()Ljava/util/Set;") => {
                Some(Ok(Self::framework_instance(heap, "Ljava/util/HashSet;")))
            }
            _ => None,
        }
    }

    /// `android.provider.Settings` untuk nilai yang bisa dipalsukan dengan aman.
    pub(crate) fn settings_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            (
                "getString",
                "(Landroid/content/ContentResolver;Ljava/lang/String;)Ljava/lang/String;",
            ) => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                if name == "android_id" {
                    Ok(heap.alloc(Object::String(self.virtual_android_id())))
                } else {
                    Ok(Value::Int(0))
                }
            })()),
            ("getInt", "(Landroid/content/ContentResolver;Ljava/lang/String;I)I")
            | ("getLong", "(Landroid/content/ContentResolver;Ljava/lang/String;J)J")
            | ("getFloat", "(Landroid/content/ContentResolver;Ljava/lang/String;F)F") => {
                Some(Ok(args.get(2).copied().unwrap_or(Value::Int(0))))
            }
            _ => None,
        }
    }

    /// `Resources` minimal: identifikasi dan baca resource mentah (`res/`).
    ///
    /// Jika tabel `resources.arsc` sudah diurai tersedia, gunakannya sebagai
    /// sumber kebenaran untuk ID resource dan isi byte; jika tidak, mundur
    /// ke `AssetSource` (baca bytes mentah entri `res/`).
    pub(crate) fn resources_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getIdentifier", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I") => {
                Some((|| {
                    let nama = Self::string_arg(heap, args, 1)?;
                    let tipe = Self::string_arg(heap, args, 2)?;
                    let _paket = Self::string_arg(heap, args, 3)?;
                    if let Some(table) = &self.resources_table {
                        return Ok(Value::Int(
                            table
                                .lock()
                                .expect("kunci tabel resource")
                                .get_identifier(&nama, Some(&tipe))
                                .map(|id| id as i32)
                                .unwrap_or(0),
                        ));
                    }
                    let Some(resources) = self.resources.as_ref() else {
                        return Ok(Value::Int(0));
                    };
                    let entri = format!("{tipe}/{nama}");
                    let entries = resources.entries().ok().unwrap_or_default();
                    let id = entries
                        .iter()
                        .position(|n| {
                            *n == entri
                                || n.ends_with(&format!("/{entri}"))
                                || *n == format!("{entri}.xml")
                                || n.ends_with(&format!("/{entri}.xml"))
                                || *n == format!("{entri}.png")
                                || n.ends_with(&format!("/{entri}.png"))
                        })
                        .map(|i| i as i32)
                        .unwrap_or(0);
                    Ok(Value::Int(id))
                })())
            }
            ("openRawResource", "(I)Ljava/io/InputStream;") => Some((|| {
                let id = Self::int_arg(args, 1)?;
                if let Some(table) = &self.resources_table {
                    let data = table
                        .lock()
                        .expect("kunci tabel resource")
                        .open_raw_resource(id as u32)
                        .unwrap_or_default()
                        .to_vec();
                    return Ok(heap.alloc(Object::Stream {
                        type_name: "Ljava/io/InputStream;".to_string(),
                        name: String::new(),
                        data,
                        position: 0,
                    }));
                }
                let resources = self
                    .resources
                    .as_ref()
                    .ok_or("tabel resource belum tersedia")?;
                let entries = resources.entries().ok().unwrap_or_default();
                let nama = entries.get(id as usize).cloned().unwrap_or_default();
                let data = resources.read(&nama).ok().flatten().unwrap_or_default();
                Ok(heap.alloc(Object::Stream {
                    type_name: "Ljava/io/InputStream;".to_string(),
                    name: nama,
                    data,
                    position: 0,
                }))
            })()),
            ("getResourceTypeName", "(I)Ljava/lang/String;") => Some((|| {
                let id = Self::int_arg(args, 1)?;
                if let Some(table) = &self.resources_table {
                    let def_type = table
                        .lock()
                        .expect("kunci tabel resource")
                        .entry_by_id(id as u32)
                        .map(|e| e.def_type.clone());
                    if let Some(def_type) = def_type {
                        return Ok(heap.alloc(Object::String(def_type)));
                    }
                    return Ok(heap.alloc(Object::String(String::new())));
                }
                let resources = self
                    .resources
                    .as_ref()
                    .ok_or("tabel resource belum tersedia")?;
                let entries = resources.entries().ok().unwrap_or_default();
                let nama = entries.get(id as usize).cloned().unwrap_or_default();
                let tipe = nama.split('/').next().unwrap_or("");
                Ok(heap.alloc(Object::String(tipe.to_string())))
            })()),
            ("getResourceEntryName", "(I)Ljava/lang/String;") => Some((|| {
                let id = Self::int_arg(args, 1)?;
                if let Some(table) = &self.resources_table {
                    let name = table
                        .lock()
                        .expect("kunci tabel resource")
                        .entry_by_id(id as u32)
                        .map(|e| {
                            e.name
                                .split('/')
                                .next_back()
                                .unwrap_or("")
                                .strip_suffix(".xml")
                                .or_else(|| {
                                    e.name
                                        .split('/')
                                        .next_back()
                                        .map(|s| s.strip_suffix(".png").unwrap_or(s))
                                })
                                .unwrap_or("")
                                .to_string()
                        });
                    if let Some(name) = name {
                        return Ok(heap.alloc(Object::String(name)));
                    }
                    return Ok(heap.alloc(Object::String(String::new())));
                }
                let resources = self
                    .resources
                    .as_ref()
                    .ok_or("tabel resource belum tersedia")?;
                let entries = resources.entries().ok().unwrap_or_default();
                let nama = entries.get(id as usize).cloned().unwrap_or_default();
                let mut parts = nama.split('/');
                let entry_name = parts
                    .next_back()
                    .unwrap_or("")
                    .strip_suffix(".xml")
                    .or_else(|| {
                        parts
                            .next_back()
                            .map(|s| s.strip_suffix(".png").unwrap_or(s))
                    })
                    .unwrap_or("");
                Ok(heap.alloc(Object::String(entry_name.to_string())))
            })()),
            _ => None,
        }
    }

    /// `AssetManager` minimal: baca aset read-only dari sumber aplikasi.
    pub(crate) fn asset_manager_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("open", "(Ljava/lang/String;)Ljava/io/InputStream;") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let assets = self.assets.as_ref().ok_or("tidak diberi akses aset")?;
                let data = assets
                    .read(name.as_str())
                    .map_err(|_| "gagal membaca aset".to_string())?
                    .ok_or_else(|| {
                        arunika_dex_engine::NativeException::new(
                            "Ljava/io/FileNotFoundException;",
                            format!("java.io.FileNotFoundException: aset tidak ditemukan: {name}"),
                        )
                        .encode()
                    })?;
                let stream = heap.alloc(Object::Stream {
                    type_name: "Ljava/io/InputStream;".to_string(),
                    name,
                    data,
                    position: 0,
                });
                Ok(stream)
            })()),
            ("available", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Stream { data, position, .. }) => {
                        Ok(Value::Int((data.len().saturating_sub(*position)) as i32))
                    }
                    _ => Err("bukan input stream".to_string()),
                }
            })()),
            ("read", "([B)I") => Some((|| {
                let reference = Self::this_ref(args)?;
                let buffer_ref = args
                    .get(1)
                    .and_then(|v| v.as_ref())
                    .ok_or("buffer argumen tidak ada")?;
                match heap.get_mut(reference) {
                    Some(_) => {
                        let (data_clone, pos) = match heap.get(reference) {
                            Some(Object::Stream { data, position, .. }) => {
                                (data.clone(), *position)
                            }
                            _ => Err("stream tidak dapat dibaca".to_string())?,
                        };
                        match heap.get_mut(buffer_ref) {
                            Some(Object::Array { elements, .. }) => {
                                let end = (pos + elements.len()).min(data_clone.len());
                                let count = end.saturating_sub(pos);
                                for (i, byte) in data_clone[pos..end].iter().enumerate() {
                                    elements[i] = Value::Int(*byte as i32);
                                }
                                if let Some(Object::Stream { position, .. }) =
                                    heap.get_mut(reference)
                                {
                                    *position = end;
                                }
                                Ok(Value::Int(count as i32))
                            }
                            _ => Err("buffer bukan array".to_string()),
                        }
                    }
                    _ => Err("bukan input stream".to_string()),
                }
            })()),
            ("list", "(Ljava/lang/String;)[Ljava/lang/String;") => Some((|| {
                let prefix = Self::string_arg(heap, args, 1)?;
                let assets = self.assets.as_ref().ok_or("tidak diberi akses aset")?;
                let children = assets
                    .list(&prefix)
                    .map_err(|_| "gagal list aset".to_string())?;
                let elements: Vec<Value> = children
                    .into_iter()
                    .map(|c| heap.alloc(Object::String(c)))
                    .collect();
                Ok(heap.alloc(Object::Array {
                    element_type: "Ljava/lang/String;".to_string(),
                    elements,
                }))
            })()),
            ("<init>", "()V") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// ID perangkat virtual yang stabil per paket.
    pub(crate) fn virtual_android_id(&self) -> String {
        let package = self.manifest.package.as_deref().unwrap_or("arunika");
        let digest = md5::compute(package.as_bytes()).0;
        digest
            .iter()
            .take(8)
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}
