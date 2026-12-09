use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    pub(crate) fn url_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("encode", "(Ljava/lang/String;)Ljava/lang/String;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                Ok(heap.alloc(Object::String(Self::url_encode(&text))))
            })()),
            ("decode", "(Ljava/lang/String;)Ljava/lang/String;") => Some((|| {
                let text = Self::string_arg(heap, args, 0)?;
                Ok(heap.alloc(Object::String(Self::url_decode(&text)?)))
            })()),
            _ => None,
        }
    }

    pub(crate) fn uri_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "parse"
            | "fromParts"
            | "getScheme"
            | "getSchemeSpecificPart"
            | "getAuthority"
            | "getHost"
            | "getPort"
            | "getPath"
            | "getQuery"
            | "getFragment"
            | "getLastPathSegment"
            | "toString" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.net.LocalSocket`: soket domain Unix lokal tidak didukung.
    pub(crate) fn local_socket_method(
        _heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") | ("<init>", "(Ljava/io/FileDescriptor;)V") | ("<init>", "(I)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("connect", "(Landroid/net/LocalSocketAddress;)V")
            | ("connect", "(Landroid/net/LocalSocketAddress;I)V") => {
                Some(Err(arunika_dex_engine::NativeException::new(
                    "Ljava/io/IOException;",
                    "LocalSocket tidak didukung runtime".to_string(),
                )
                .encode()))
            }
            ("getInputStream", "()Ljava/io/InputStream;")
            | ("getOutputStream", "()Ljava/io/OutputStream;") => {
                Some(Err(arunika_dex_engine::NativeException::new(
                    "Ljava/io/IOException;",
                    "aliran LocalSocket tidak tersedia".to_string(),
                )
                .encode()))
            }
            ("isConnected", "()Z") | ("isBound", "()Z") => Some(Ok(Value::Int(0))),
            ("close", "()V")
            | ("setSoTimeout", "(I)V")
            | ("setReceiveBufferSize", "(I)V")
            | ("setSendBufferSize", "(I)V") => Some(Ok(Value::Int(0))),
            ("getRemoteSocketAddress", "()Landroid/net/LocalSocketAddress;") => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    /// `LocalSocketAddress` hanya menyimpan nama.
    pub(crate) fn local_socket_address_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "(Ljava/lang/String;)V")
            | ("<init>", "(Ljava/lang/String;Landroid/net/LocalSocketAddress$Namespace;)V") => {
                Some((|| {
                    let reference = Self::this_ref(args)?;
                    let name = args.get(1).copied().unwrap_or(Value::Int(0));
                    match heap.get_mut(reference) {
                        Some(Object::Instance { fields, .. }) => {
                            fields.insert(0, name);
                            Ok(Value::Int(0))
                        }
                        _ => Err("objek LocalSocketAddress tidak ada di heap".to_string()),
                    }
                })())
            }
            ("getName", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Instance { fields, .. }) => {
                        Ok(fields.get(&0).copied().unwrap_or(Value::Int(0)))
                    }
                    _ => Err("objek LocalSocketAddress tidak ada di heap".to_string()),
                }
            })()),
            _ => None,
        }
    }
}
