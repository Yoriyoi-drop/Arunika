//! Abstraksi backend presentasi grafis.
//!
//! Crate ini menentukan trait `Renderer` yang diimplementasikan oleh backend
//! presentasi (wgpu, CUDA, dan CPU software), beserta pemilihan backend
//! otomatis berdasarkan vendor GPU yang terdeteksi. Semua kode di sini netral
//! terhadap platform host: tidak ada dependensi pada Wayland, X11, minifb, atau
//! CUDA driver. Implementasi backend nyata berada di `host-linux`.
//!
//! Urutan prioritas backend:
//!   - default          : wgpu -> cuda -> cpu
//!   - GPU NVIDIA       : cuda -> wgpu -> cpu
//!   - GPU AMD/Intel/lain: wgpu -> cuda -> cpu

use serde::Serialize;
use thiserror::Error;

/// Kesalahan backend presentasi.
#[derive(Debug, Error, PartialEq, Eq, Serialize)]
pub enum RendererError {
    #[error("backend {backend} tidak tersedia: {alasan}")]
    Unavailable { backend: String, alasan: String },
    #[error("gagal menginisialisasi backend {backend}: {alasan}")]
    InitFailed { backend: String, alasan: String },
    #[error("gagal mempresentasikan frame: {alasan}")]
    PresentFailed { alasan: String },
    #[error("ukuran framebuffer tidak valid: {lebar}x{tinggi}")]
    InvalidSize { lebar: u32, tinggi: u32 },
}

/// Vendor GPU yang terdeteksi dari sysfs (`/sys/class/drm/card*/device/vendor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

impl GpuVendor {
    /// ID vendor PCI yang dikenal.
    pub fn from_id(id: u32) -> Self {
        match id {
            0x10DE => GpuVendor::Nvidia,
            0x1002 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            _ => GpuVendor::Unknown,
        }
    }
}

/// Backend presentasi yang tersedia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Backend {
    Wgpu,
    Cuda,
    Cpu,
}

impl Backend {
    pub fn name(self) -> &'static str {
        match self {
            Backend::Wgpu => "wgpu",
            Backend::Cuda => "cuda",
            Backend::Cpu => "cpu",
        }
    }
}

/// Pemilihan backend berdasarkan vendor GPU terdeteksi.
///
/// Aturan:
///   - NVIDIA  : cuda -> wgpu -> cpu
///   - AMD/Intel/unknown : wgpu -> cuda -> cpu
#[derive(Debug, Clone, Serialize)]
pub struct RendererSelection {
    pub vendor: GpuVendor,
    pub prioritas: Vec<Backend>,
    pub terpilih: Option<Backend>,
}

impl RendererSelection {
    /// Deteksi vendor GPU dari sysfs dan susun prioritas backend.
    pub fn deteksi() -> Self {
        let vendor = deteksi_gpu_vendor();
        let prioritas = urutan_prioritas(vendor);
        Self {
            vendor,
            prioritas: prioritas.clone(),
            terpilih: None,
        }
    }

    /// Pilih backend pertama yang dapat diinisialisasi (dipanggil host).
    pub fn pilih_tersedia(mut self, tersedia: impl Fn(Backend) -> bool) -> Self {
        self.terpilih = self.prioritas.iter().copied().find(|b| tersedia(*b));
        self
    }
}

/// Deteksi vendor GPU dari sysfs Linux. Mengembalikan `Unknown` bila tidak ada
/// GPU render/DRI yang terdeteksi atau sistem bukan Linux.
pub fn deteksi_gpu_vendor() -> GpuVendor {
    #[cfg(target_os = "linux")]
    {
        use std::fs;
        if let Ok(entries) = fs::read_dir("/sys/class/drm") {
            for entry in entries.flatten() {
                let path = entry.path().join("device/vendor");
                if let Ok(isi) = fs::read_to_string(&path)
                    && let Ok(id) = u32::from_str_radix(isi.trim(), 16)
                {
                    return GpuVendor::from_id(id);
                }
            }
        }
        GpuVendor::Unknown
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = ();
        GpuVendor::Unknown
    }
}

/// Susun urutan prioritas backend menurut vendor GPU.
pub fn urutan_prioritas(vendor: GpuVendor) -> Vec<Backend> {
    match vendor {
        GpuVendor::Nvidia => vec![Backend::Cuda, Backend::Wgpu, Backend::Cpu],
        _ => vec![Backend::Wgpu, Backend::Cuda, Backend::Cpu],
    }
}

/// Trait backend presentasi. Setiap backend menampilkan satu `Bitmap` RGBA ke
/// targetnya (jendela host, berkas, atau memori).
pub trait Renderer: Send + Sync {
    /// Nama backend (mis. "wgpu", "cuda", "cpu").
    fn nama(&self) -> &str;

    /// Backend apa yang diwakilinya.
    fn backend(&self) -> Backend;

    /// Presentasikan bitmap RGBA. Piksel disalin ke target backend.
    fn present(&mut self, bitmap: &crate::Bitmap) -> Result<(), RendererError>;

    /// Dimensi target presentasi (lebar, tinggi) dalam piksel.
    fn dimensi(&self) -> (u32, u32);

    /// Apakah backend siap menerima frame.
    fn siap(&self) -> bool;
}

/// Renderer software CPU. Tidak memerlukan GPU; presentasi menyimpan frame ke
/// memori internal (mirip `OffscreenSurface` di host-linux) dan dapat diekspor
/// ke BMP tanpa display server.
#[derive(Debug, Clone, Default)]
pub struct CpuRenderer {
    frame: Option<crate::Bitmap>,
    presented_count: u64,
    lebar: u32,
    tinggi: u32,
}

impl CpuRenderer {
    pub fn baru(lebar: u32, tinggi: u32) -> Result<Self, RendererError> {
        if lebar == 0 || tinggi == 0 {
            return Err(RendererError::InvalidSize { lebar, tinggi });
        }
        Ok(Self {
            lebar,
            tinggi,
            ..Self::default()
        })
    }

    pub fn presented_count(&self) -> u64 {
        self.presented_count
    }

    pub fn latest_frame(&self) -> Option<&crate::Bitmap> {
        self.frame.as_ref()
    }
}

impl Renderer for CpuRenderer {
    fn nama(&self) -> &str {
        Backend::Cpu.name()
    }

    fn backend(&self) -> Backend {
        Backend::Cpu
    }

    fn present(&mut self, bitmap: &crate::Bitmap) -> Result<(), RendererError> {
        if bitmap.lebar != self.lebar || bitmap.tinggi != self.tinggi {
            return Err(RendererError::PresentFailed {
                alasan: format!(
                    "ukuran frame {}x{} tidak sesuai renderer {}x{}",
                    bitmap.lebar, bitmap.tinggi, self.lebar, self.tinggi
                ),
            });
        }
        if bitmap.piksel.len() != (bitmap.lebar as usize) * (bitmap.tinggi as usize) * 4 {
            return Err(RendererError::PresentFailed {
                alasan: "frame piksel tidak konsisten".to_string(),
            });
        }
        self.presented_count += 1;
        self.frame = Some(bitmap.clone());
        Ok(())
    }

    fn dimensi(&self) -> (u32, u32) {
        (self.lebar, self.tinggi)
    }

    fn siap(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritasi_amd_wgpu_dahulu() {
        let sel = RendererSelection::deteksi();
        // Pada host ini (AMD) prioritas wgpu sebelum cuda.
        assert_eq!(sel.prioritas[0], Backend::Wgpu);
        assert!(sel.prioritas.contains(&Backend::Cuda));
        assert_eq!(*sel.prioritas.last().unwrap(), Backend::Cpu);
    }

    #[test]
    fn prioritasi_nvidia_cuda_dahulu() {
        let sel = RendererSelection {
            vendor: GpuVendor::Nvidia,
            prioritas: urutan_prioritas(GpuVendor::Nvidia),
            terpilih: None,
        };
        assert_eq!(sel.prioritas[0], Backend::Cuda);
        assert_eq!(sel.prioritas[1], Backend::Wgpu);
        assert_eq!(*sel.prioritas.last().unwrap(), Backend::Cpu);
    }

    #[test]
    fn cpu_renderer_present_simpan_frame() {
        let mut r = CpuRenderer::baru(2, 2).unwrap();
        assert!(r.siap());
        let mut b = crate::Bitmap::baru(0, 2, 2).unwrap();
        b.piksel[0] = 255;
        r.present(&b).unwrap();
        assert_eq!(r.presented_count(), 1);
        assert_eq!(r.latest_frame().unwrap().piksel[0], 255);
    }

    #[test]
    fn cpu_renderer_tolak_ukuran_tidak_sesuai() {
        let mut r = CpuRenderer::baru(2, 2).unwrap();
        let b = crate::Bitmap::baru(1, 1, 1).unwrap();
        assert!(r.present(&b).is_err());
    }

    #[test]
    fn deteksi_vendor_dari_id() {
        assert_eq!(GpuVendor::from_id(0x10DE), GpuVendor::Nvidia);
        assert_eq!(GpuVendor::from_id(0x1002), GpuVendor::Amd);
        assert_eq!(GpuVendor::from_id(0x8086), GpuVendor::Intel);
        assert_eq!(GpuVendor::from_id(0x0000), GpuVendor::Unknown);
    }
}
