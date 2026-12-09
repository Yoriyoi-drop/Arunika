#[allow(unused_imports)]
use arunika_audio_manager::AudioBackend;
use arunika_dex_engine::{Heap, Object, Value};
#[allow(unused_imports)]
use arunika_service_broker::{ClipData, ClipboardBackend};
#[allow(unused_imports)]
use std::sync::Arc;

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `android.media.AudioManager`: kontrol audio host melalui `AudioManager`
    /// domain crate.
    pub(crate) fn audio_manager_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "adjustVolume" => {
                // Arah volume diabaikan; runtime tidak mengekspos volume
                // per-stream ke host. Diterima sebagai no-op aman.
                Some(Ok(Value::Int(0)))
            }
            "setStreamVolume" | "getStreamVolume" | "getStreamMaxVolume" => Some(Ok(Value::Int(0))),
            "isMusicActive" | "isSpeakerphoneOn" => Some(Ok(Value::Int(0))),
            "setMode" | "getMode" | "setSpeakerphoneOn" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.os.Vibrator`: getak haptic hanya direkam sebagai peristiwa
    /// dalam sesi, tidak mengaktifkan motor getak host.
    pub(crate) fn vibrator_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "vibrate" | "hasVibrator" | "cancel" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.os.PowerManager`: manajemen daya hanya dalam sesi Arunika,
    /// tidak mengubah status tidur atau layar host.
    pub(crate) fn power_manager_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "isScreenOn" | "isInteractive" => Some(Ok(Value::Int(1))),
            "goToSleep" | "wakeUp" | "reboot" | "shutdown" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.content.ClipboardManager`: clipboard dalam proses dengan
    /// backend host opsional.
    pub(crate) fn clipboard_manager_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("setText", "(Ljava/lang/CharSequence;)V")
            | ("setText", "(Ljava/lang/CharSequence;)Z") => Some((|| {
                let text = args
                    .get(1)
                    .copied()
                    .and_then(|v| v.as_ref())
                    .and_then(|r| heap.string(r))
                    .map(str::to_owned)
                    .unwrap_or_default();
                if let Some(backend) = &self.clipboard_backend {
                    let _ = backend.set_text(&text);
                } else {
                    let mut manager = self
                        .clipboard_manager
                        .lock()
                        .map_err(|_| "kunci clipboard gagal".to_string())?;
                    manager
                        .set_primary_clip(ClipData::text(text))
                        .map_err(|e| e.to_string())?;
                }
                Ok(Value::Int(0))
            })()),
            ("getText", "()Ljava/lang/CharSequence;") | ("getText", "()Ljava/lang/String;") => {
                Some((|| {
                    let text = if let Some(backend) = &self.clipboard_backend {
                        backend.get_text().ok().flatten().unwrap_or_default()
                    } else {
                        let manager = self
                            .clipboard_manager
                            .lock()
                            .map_err(|_| "kunci clipboard gagal".to_string())?;
                        manager
                            .get_primary_clip()
                            .ok()
                            .and_then(|c| c.text)
                            .unwrap_or_default()
                    };
                    Ok(heap.alloc(Object::String(text)))
                })())
            }
            ("hasText", "()Z") => Some((|| {
                let has = if let Some(backend) = &self.clipboard_backend {
                    backend.get_text().ok().flatten().is_some()
                } else {
                    let manager = self
                        .clipboard_manager
                        .lock()
                        .map_err(|_| "kunci clipboard gagal".to_string())?;
                    manager.has_primary_clip()
                };
                Ok(Value::Int(i32::from(has)))
            })()),
            ("setPrimaryClip", "(Landroid/content/ClipData;)V") => Some(Ok(Value::Int(0))),
            ("getPrimaryClip", "()Landroid/content/ClipData;") => Some(Ok(Value::Int(0))),
            ("hasPrimaryClip", "()Z") => Some((|| {
                let has = if let Some(backend) = &self.clipboard_backend {
                    backend.get_text().ok().flatten().is_some()
                } else {
                    let manager = self
                        .clipboard_manager
                        .lock()
                        .map_err(|_| "kunci clipboard gagal".to_string())?;
                    manager.has_primary_clip()
                };
                Ok(Value::Int(i32::from(has)))
            })()),
            _ => None,
        }
    }
}
