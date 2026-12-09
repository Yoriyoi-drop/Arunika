use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    const KEY_FIELD_ACTION: u32 = 0;
    const KEY_FIELD_CODE: u32 = 1;
    const KEY_FIELD_REPEAT: u32 = 2;
    const KEY_FIELD_DOWN_TIME: u32 = 3;
    const KEY_FIELD_EVENT_TIME: u32 = 4;
    const KEY_FIELD_META: u32 = 5;
    const KEY_FIELD_SOURCE: u32 = 6;

    /// `android.view.InputEvent` dan `android.view.KeyEvent`.
    pub(crate) fn key_event_method(
        &self,
        heap: &mut Heap,
        class_descriptor: &str,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (class_descriptor, method, signature) {
            ("Landroid/view/KeyEvent;", "<init>", "(II)V") => Some((|| {
                let action = Self::int_arg(args, 1)?;
                let key_code = Self::int_arg(args, 2)?;
                Self::store_key_event(heap, Self::this_ref(args)?, action, key_code, 0, 0, 0, 0, 0)
            })()),
            ("Landroid/view/KeyEvent;", "<init>", "(JJIIII)V") => Some((|| {
                let down_time = Self::long_arg(args, 1)?;
                let event_time = Self::long_arg(args, 3)?;
                let action = Self::int_arg(args, 5)?;
                let key_code = Self::int_arg(args, 6)?;
                let repeat = Self::int_arg(args, 7)?;
                let meta = Self::int_arg(args, 8)?;
                Self::store_key_event(
                    heap,
                    Self::this_ref(args)?,
                    action,
                    key_code,
                    repeat,
                    down_time,
                    event_time,
                    meta,
                    0,
                )
            })()),
            ("Landroid/view/KeyEvent;", "getAction", "()I") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_ACTION,
            ))),
            ("Landroid/view/KeyEvent;", "getKeyCode", "()I") => {
                Some(Ok(Self::key_event_field(heap, args, Self::KEY_FIELD_CODE)))
            }
            ("Landroid/view/KeyEvent;", "getRepeatCount", "()I") => Some(Ok(
                Self::key_event_field(heap, args, Self::KEY_FIELD_REPEAT),
            )),
            ("Landroid/view/KeyEvent;", "getDownTime", "()J") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_DOWN_TIME,
            ))),
            ("Landroid/view/KeyEvent;", "getEventTime", "()J") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_EVENT_TIME,
            ))),
            ("Landroid/view/KeyEvent;", "getMetaState", "()I") => {
                Some(Ok(Self::key_event_field(heap, args, Self::KEY_FIELD_META)))
            }
            ("Landroid/view/KeyEvent;", "getSource", "()I") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_SOURCE,
            ))),
            ("Landroid/view/KeyEvent;", "isDown", "()Z") => {
                let action = match Self::key_event_field(heap, args, Self::KEY_FIELD_ACTION) {
                    Value::Int(value) => value,
                    _ => 0,
                };
                Some(Ok(Value::Int(if action == 0 { 1 } else { 0 })))
            }
            ("Landroid/view/InputEvent;", "getEventTime", "()J") => Some(Ok(
                Self::key_event_field(heap, args, Self::KEY_FIELD_EVENT_TIME),
            )),
            ("Landroid/view/InputEvent;", "getDownTime", "()J") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_DOWN_TIME,
            ))),
            ("Landroid/view/InputEvent;", "getSource", "()I") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_SOURCE,
            ))),
            _ => None,
        }
    }

    /// `android.view.MotionEvent` untuk input sentuh.
    pub(crate) fn motion_event_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "(II)V") => Some((|| {
                let reference = match Self::this_ref(args) {
                    Ok(reference) => reference,
                    Err(_) => return Err("MotionEvent ini tidak valid".to_string()),
                };
                let action = match Self::int_arg(args, 1) {
                    Ok(action) => action,
                    Err(_) => return Err("MotionEvent aksi tidak valid".to_string()),
                };
                let _key_code = Self::int_arg(args, 2).unwrap_or_default();
                let _ = Self::store_key_event(heap, reference, action, 0, 0, 0, 0, 0, 0);
                Ok(Value::Int(0))
            })()),
            ("getAction", "()I") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_ACTION,
            ))),
            ("getActionMasked", "()I") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_ACTION,
            ))),
            ("getActionIndex", "()I") => Some(Ok(Value::Int(0))),
            ("getX", "()F") => Some(Ok(Value::from_float(0.0))),
            ("getY", "()F") => Some(Ok(Value::from_float(0.0))),
            ("getPointerCount", "()I") => Some(Ok(Value::Int(1))),
            ("getEventTime", "()J") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_EVENT_TIME,
            ))),
            ("getDownTime", "()J") => Some(Ok(Self::key_event_field(
                heap,
                args,
                Self::KEY_FIELD_DOWN_TIME,
            ))),
            _ => None,
        }
    }

    /// Baca field instance `KeyEvent`/`InputEvent` lewat indeksnya.
    pub(crate) fn key_event_field(heap: &Heap, args: &[Value], index: u32) -> Value {
        match Self::this_ref(args)
            .ok()
            .and_then(|reference| heap.get(reference))
        {
            Some(Object::Instance { fields, .. }) => {
                fields.get(&index).copied().unwrap_or_else(|| match index {
                    Self::KEY_FIELD_DOWN_TIME | Self::KEY_FIELD_EVENT_TIME => Value::from_long(0),
                    _ => Value::Int(0),
                })
            }
            _ => Value::Int(0),
        }
    }

    /// Tulis seluruh field `KeyEvent` ke instance yang sudah dialokasikan.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn store_key_event(
        heap: &mut Heap,
        reference: u32,
        action: i32,
        key_code: i32,
        repeat: i32,
        down_time: i64,
        event_time: i64,
        meta_state: i32,
        source: i32,
    ) -> Result<Value, String> {
        match heap.get_mut(reference) {
            Some(Object::Instance { fields, .. }) => {
                fields.insert(Self::KEY_FIELD_ACTION, Value::Int(action));
                fields.insert(Self::KEY_FIELD_CODE, Value::Int(key_code));
                fields.insert(Self::KEY_FIELD_REPEAT, Value::Int(repeat));
                fields.insert(Self::KEY_FIELD_DOWN_TIME, Value::from_long(down_time));
                fields.insert(Self::KEY_FIELD_EVENT_TIME, Value::from_long(event_time));
                fields.insert(Self::KEY_FIELD_META, Value::Int(meta_state));
                fields.insert(Self::KEY_FIELD_SOURCE, Value::Int(source));
                Ok(Value::Int(0))
            }
            _ => Err("objek KeyEvent tidak ada di heap".to_string()),
        }
    }

    /// Alokasikan `KeyEvent` dengan aksi dan kode tombol tertentu.
    pub fn new_key_event(&self, heap: &mut Heap, action: i32, key_code: i32) -> Value {
        let reference = heap.alloc(Object::Instance {
            type_name: "Landroid/view/KeyEvent;".to_string(),
            fields: std::collections::HashMap::new(),
        });
        if let Value::Ref(index) = reference {
            let _ = Self::store_key_event(heap, index, action, key_code, 0, 0, 0, 0, 0);
        }
        reference
    }
}
