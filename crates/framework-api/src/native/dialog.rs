use arunika_dex_engine::{Heap, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `android.app.Dialog`: dialog hanya direkam dalam sesi.
    pub(crate) fn dialog_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "show" | "dismiss" | "cancel" | "setContentView" | "setTitle" | "setMessage" => {
                Some(Ok(Value::Int(0)))
            }
            "isShowing" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }
}
