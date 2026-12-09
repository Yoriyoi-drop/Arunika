use arunika_dex_engine::{Heap, Object, Value};
use std::time::SystemTime;

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    pub(crate) fn system_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("arraycopy", "(Ljava/lang/Object;ILjava/lang/Object;II)V") => Some((|| {
                let source = args
                    .first()
                    .and_then(|value| value.as_ref())
                    .ok_or("arraycopy: sumber bukan array")?;
                let source_pos = Self::int_arg(args, 1)?;
                let destination = args
                    .get(2)
                    .and_then(|value| value.as_ref())
                    .ok_or("arraycopy: tujuan bukan array")?;
                let destination_pos = Self::int_arg(args, 3)?;
                let length = Self::int_arg(args, 4)?;

                let source_pos = usize::try_from(source_pos)
                    .map_err(|_| "arraycopy: posisi sumber negatif".to_string())?;
                let destination_pos = usize::try_from(destination_pos)
                    .map_err(|_| "arraycopy: posisi tujuan negatif".to_string())?;
                let length = usize::try_from(length)
                    .map_err(|_| "arraycopy: panjang negatif".to_string())?;

                let copied = match heap.get(source) {
                    Some(Object::Array { elements, .. }) => {
                        let end = source_pos.saturating_add(length);
                        if end > elements.len() {
                            return Err(format!(
                                "arraycopy: rentang sumber {source_pos}..{end} melebihi {} elemen",
                                elements.len()
                            ));
                        }
                        elements[source_pos..end].to_vec()
                    }
                    _ => return Err("arraycopy: sumber bukan array".to_string()),
                };

                match heap.get_mut(destination) {
                    Some(Object::Array { elements, .. }) => {
                        let end = destination_pos.saturating_add(length);
                        if end > elements.len() {
                            return Err(format!(
                                "arraycopy: rentang tujuan {destination_pos}..{end} melebihi {} elemen",
                                elements.len()
                            ));
                        }
                        elements[destination_pos..end].copy_from_slice(&copied);
                    }
                    _ => return Err("arraycopy: tujuan bukan array".to_string()),
                }

                Ok(Value::Int(0))
            })()),
            ("currentTimeMillis", "()J") => Some(Ok(Value::from_long(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
            ))),
            ("nanoTime", "()J") => Some(Ok(Value::from_long(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos() as i64,
            ))),
            _ => None,
        }
    }

    /// `android.os.Process` sebatas identitas proses.
    pub(crate) fn process_method(method: &str, signature: &str) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("myPid", "()I") | ("myTid", "()I") => Some(Ok(Value::Int(std::process::id() as i32))),
            _ => None,
        }
    }

    /// `android.os.Build`: informasi perangkat hanya dilaporkan dalam sesi.
    pub(crate) fn build_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "getSdkInt" => Some(Ok(Value::Int(30))),
            "getRelease" => None,
            "getIncremental" => None,
            "getCodename" => None,
            "MANUFACTURER" => None,
            "MODEL" => None,
            "BRAND" => None,
            "DEVICE" => None,
            "PRODUCT" => None,
            "BOARD" => None,
            _ => None,
        }
    }

    /// `android.os.SystemClock`: waktu sistem.
    pub(crate) fn system_clock_method(
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("elapsedRealtime", "()J")
            | ("uptimeMillis", "()J")
            | ("currentThreadTimeMillis", "()J") => Some(Ok(Value::from_long(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
            ))),
            ("sleep", "(J)V") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }
}
