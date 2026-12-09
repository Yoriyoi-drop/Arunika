//! Implementasi `android.app.NotificationManager` dan sejenisnya.
//! Fase 1: hanya menyediakan stub agar aplikasi yang memanggil API notifikasi
//! tidak panik dengan "method tidak ditemukan", tetapi mengembalikan nilai
//! default yang aman.

use arunika_dex_engine::{Heap, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    pub(crate) fn notification_method(
        &self,
        _heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            // NotificationManager.notify: tidak ada efek samping di fase 1.
            ("notify", "(ILandroid/app/Notification;I)V") => Some(Ok(Value::Int(0))),
            ("notify", "(Ljava/lang/String;ILandroid/app/Notification;I)V") => {
                Some(Ok(Value::Int(0)))
            }
            // NotificationManager.cancel: tidak ada efek samping.
            ("cancel", "(I)V") => Some(Ok(Value::Int(0))),
            ("cancel", "(Ljava/lang/String;I)V") => Some(Ok(Value::Int(0))),
            // NotificationManager.cancelAll: tidak ada efek samping.
            ("cancelAll", "()V") => Some(Ok(Value::Int(0))),
            // NotificationManager.areNotificationsEnabled: default true.
            ("areNotificationsEnabled", "()Z") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }
}
