use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `android.util.Log`: belum menulis ke mana pun, tetapi mengembalikan panjang pesan.
    pub(crate) fn log_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("v" | "d" | "i" | "w" | "e" | "wtf", "(Ljava/lang/String;Ljava/lang/String;)I")
            | (
                "v" | "d" | "i" | "w" | "e" | "wtf",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/Throwable;)I",
            ) => Some((|| {
                let message = Self::string_arg(heap, args, 1)?;
                Ok(Value::Int(message.encode_utf16().count() as i32))
            })()),
            ("isLoggable", "(Ljava/lang/String;I)Z") => Some(Ok(Value::Int(1))),
            ("getStackTraceString", "(Ljava/lang/Throwable;)Ljava/lang/String;") => {
                let text = args
                    .first()
                    .and_then(|value| value.as_ref())
                    .and_then(|reference| heap.get(reference))
                    .map(|object| Self::describe_throwable(heap, object))
                    .unwrap_or_default();
                Some(Ok(heap.alloc(Object::String(text))))
            }
            _ => None,
        }
    }
}
