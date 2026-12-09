//! Dispatcher input dari jendela host ke activity Android.
//!
//! Mencatat state tombol keyboard antar frame sehingga setiap tombol
//! menghasilkan event tekan (KeyDown) dan lepas (KeyUp) tepat sekali, bukan
//! dipantulkan terus-menerus setiap frame. Cocok untuk integrasi input
//! real-time aplikasi desktop ke interpreter DEX.

use crate::MinifbWindow;
use std::collections::HashSet;

/// Sumber kode tombol yang sedang ditekan (diimplementasikan oleh backend
/// jendela host, mis. minifb/X11/Wayland).
pub trait KeySource {
    /// Kode tombol Android yang saat ini ditekan.
    fn android_key_codes_pressed(&self) -> Vec<i32>;
}

impl KeySource for MinifbWindow {
    fn android_key_codes_pressed(&self) -> Vec<i32> {
        self.android_key_codes_pressed()
    }
}

/// Satu event input dari jendela host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// Tombol ditekan (mirip `KeyEvent.ACTION_DOWN`).
    KeyDown { code: i32 },
    /// Tombol dilepas (mirip `KeyEvent.ACTION_UP`).
    KeyUp { code: i32 },
}

/// Melacak state tombol keyboard antar frame untuk mendeteksi transisi
/// tekan/lepas.
#[derive(Debug, Default, Clone)]
pub struct InputDispatcher {
    pressed: HashSet<i32>,
}

impl InputDispatcher {
    pub fn baru() -> Self {
        Self::default()
    }

    /// Polling sumber input dan kembalikan daftar event sejak panggilan
    /// terakhir. Tombol yang baru ditahan sekarang menghasilkan `KeyDown`;
    /// tombol yang sudah tidak ditahan menghasilkan `KeyUp`.
    pub fn poll<B: KeySource>(&mut self, source: &B) -> Vec<InputEvent> {
        let now: HashSet<i32> = source.android_key_codes_pressed().into_iter().collect();

        let mut events = Vec::new();
        for &code in &now {
            if !self.pressed.contains(&code) {
                events.push(InputEvent::KeyDown { code });
            }
        }
        for &code in &self.pressed {
            if !now.contains(&code) {
                events.push(InputEvent::KeyUp { code });
            }
        }
        self.pressed = now;
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeWindow {
        pressed: HashSet<i32>,
    }

    impl FakeWindow {
        fn baru(pressed: &[i32]) -> Self {
            Self {
                pressed: pressed.iter().cloned().collect(),
            }
        }
    }

    impl KeySource for FakeWindow {
        fn android_key_codes_pressed(&self) -> Vec<i32> {
            self.pressed.iter().cloned().collect()
        }
    }

    #[test]
    fn input_deteksi_tekan_dan_lepas() {
        let window = FakeWindow::baru(&[66]); // ENTER ditekan
        let mut disp = InputDispatcher::baru();

        let events = disp.poll(&window);
        assert_eq!(
            events,
            vec![InputEvent::KeyDown { code: 66 }],
            "tombol baru ditekan harus menghasilkan KeyDown"
        );

        // Frame berikutnya tanpa perubahan -> tidak ada event.
        let events = disp.poll(&window);
        assert!(events.is_empty(), "state tidak berubah, tidak ada event");

        // Lepas tombol -> KeyUp.
        let window = FakeWindow::baru(&[]);
        let events = disp.poll(&window);
        assert_eq!(
            events,
            vec![InputEvent::KeyUp { code: 66 }],
            "tombol dilepas harus menghasilkan KeyUp"
        );
    }

    #[test]
    fn input_banyak_tombol_dan_urutan() {
        let window = FakeWindow::baru(&[4, 66]); // BACK + ENTER
        let mut disp = InputDispatcher::baru();
        let events = disp.poll(&window);
        assert_eq!(events.len(), 2);
        assert!(events.contains(&InputEvent::KeyDown { code: 4 }));
        assert!(events.contains(&InputEvent::KeyDown { code: 66 }));

        // Hanya ENTER yang dilepas.
        let window = FakeWindow::baru(&[4]);
        let events = disp.poll(&window);
        assert_eq!(
            events,
            vec![InputEvent::KeyUp { code: 66 }],
            "hanya ENTER yang dilepas"
        );
    }
}
