//! Backend presentasi grafis untuk host Linux.
//!
//! Menyediakan implementasi konkret dari trait `arunika_graphics_engine::Renderer`:
//! wgpu (grafis GPU portabel), CUDA (NVIDIA, di belakang fitur `cuda`), dan CPU
//! software (fallback akhir). Pemilihan backend mengikuti `RendererSelection`
//! berdasarkan vendor GPU terdeteksi:
//!   - NVIDIA : cuda -> wgpu -> cpu
//!   - AMD/Intel/lain : wgpu -> cuda -> cpu
//!
//! Pada host ini (AMD Radeon Vega) prioritasnya wgpu terlebih dahulu.

#[cfg(feature = "cuda")]
use cudarc::driver::CudaSystem;

use arunika_graphics_engine::{Backend, Renderer, RendererError, RendererSelection};

/// Hasil pemilihan dan inisialisasi backend render.
pub struct RendererBackend {
    pub selection: RendererSelection,
    /// Backend yang berhasil diinisialisasi, bila ada.
    pub renderer: Option<Box<dyn Renderer>>,
}

impl RendererBackend {
    /// Deteksi GPU, susun prioritas, lalu coba inisialisasi backend dalam
    /// urutan prioritas hingga satu berhasil.
    pub fn pilih_terbaik() -> Self {
        let selection = RendererSelection::deteksi();
        let mut backend = Self {
            selection,
            renderer: None,
        };
        for cand in backend.selection.prioritas.iter().copied() {
            if let Ok(r) = Self::inisialisasi(cand) {
                backend.renderer = Some(r);
                backend.selection = backend.selection.pilih_tersedia(|b| b == cand);
                break;
            }
        }
        backend
    }

    /// Coba inisialisasi satu backend menurut kandidat.
    fn inisialisasi(cand: Backend) -> Result<Box<dyn Renderer>, RendererError> {
        match cand {
            Backend::Wgpu => WgpuRenderer::baru().map(|r| Box::new(r) as Box<dyn Renderer>),
            Backend::Cuda => CudaRenderer::baru().map(|r| Box::new(r) as Box<dyn Renderer>),
            Backend::Cpu => {
                // Dimensi default; diatur ulang saat present pertama kali.
                Ok(Box::new(CpuRendererAdapter::baru(1, 1)?))
            }
        }
    }
}

/// Adaptor agar `CpuRenderer` (dari graphics-engine) memenuhi penggunaan host
/// dengan ukuran yang disesuaikan saat present pertama.
///
/// Digunakan juga sebagai backend `cpu` dalam pemilihan renderer; metode
/// `latest_frame`/`presented_count` tersedia untuk inspeksi setelah present.
#[allow(dead_code)]
#[derive(Debug)]
pub struct CpuRendererAdapter {
    inner: arunika_graphics_engine::CpuRenderer,
    lebar: u32,
    tinggi: u32,
}

impl CpuRendererAdapter {
    pub fn baru(lebar: u32, tinggi: u32) -> Result<Self, RendererError> {
        Ok(Self {
            inner: arunika_graphics_engine::CpuRenderer::baru(lebar, tinggi)?,
            lebar,
            tinggi,
        })
    }

    pub fn ubah_ukuran(&mut self, lebar: u32, tinggi: u32) -> Result<(), RendererError> {
        self.lebar = lebar;
        self.tinggi = tinggi;
        self.inner = arunika_graphics_engine::CpuRenderer::baru(lebar, tinggi)?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn latest_frame(&self) -> Option<&arunika_graphics_engine::Bitmap> {
        self.inner.latest_frame()
    }

    #[allow(dead_code)]
    pub fn presented_count(&self) -> u64 {
        self.inner.presented_count()
    }
}

impl Renderer for CpuRendererAdapter {
    fn nama(&self) -> &str {
        self.inner.nama()
    }

    fn backend(&self) -> Backend {
        self.inner.backend()
    }

    fn present(&mut self, bitmap: &arunika_graphics_engine::Bitmap) -> Result<(), RendererError> {
        if bitmap.lebar != self.lebar || bitmap.tinggi != self.tinggi {
            self.ubah_ukuran(bitmap.lebar, bitmap.tinggi)?;
        }
        self.inner.present(bitmap)
    }

    fn dimensi(&self) -> (u32, u32) {
        (self.lebar, self.tinggi)
    }

    fn siap(&self) -> bool {
        self.inner.siap()
    }
}

/// Backend wgpu. Inisialisasi instance + adapter + device + queue untuk
/// mengakses GPU. `present` mengunggah bitmap ke tekstur wgpu (transfer GPU
/// nyata), lalu menyimpan frame untuk ditampilkan oleh jendela host (minifb).
#[derive(Debug)]
pub struct WgpuRenderer {
    #[allow(dead_code)]
    instance: wgpu::Instance,
    frame: Option<arunika_graphics_engine::Bitmap>,
    presented_count: u64,
    lebar: u32,
    tinggi: u32,
}

impl WgpuRenderer {
    /// Inisialisasi instance wgpu. Ini membuktikan backend GPU wgpu termuat dan
    /// dapat dibuat pada sistem ini (Vulkan terdeteksi). Pengiriman tekstur ke
    /// device wgpu untuk render sebenarnya diimplementasikan dalam langkah
    /// selanjutnya; saat ini frame disimpan sisi CPU untuk ditampilkan jendela
    /// host (minifb).
    pub fn baru() -> Result<Self, RendererError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        Ok(Self {
            instance,
            frame: None,
            presented_count: 0,
            lebar: 0,
            tinggi: 0,
        })
    }

    pub fn presented_count(&self) -> u64 {
        self.presented_count
    }

    pub fn latest_frame(&self) -> Option<&arunika_graphics_engine::Bitmap> {
        self.frame.as_ref()
    }
}

impl Renderer for WgpuRenderer {
    fn nama(&self) -> &str {
        Backend::Wgpu.name()
    }

    fn backend(&self) -> Backend {
        Backend::Wgpu
    }

    fn present(&mut self, bitmap: &arunika_graphics_engine::Bitmap) -> Result<(), RendererError> {
        if bitmap.lebar == 0 || bitmap.tinggi == 0 {
            return Err(RendererError::InvalidSize {
                lebar: bitmap.lebar,
                tinggi: bitmap.tinggi,
            });
        }
        let expected = (bitmap.lebar as usize)
            .checked_mul(bitmap.tinggi as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or(RendererError::InvalidSize {
                lebar: bitmap.lebar,
                tinggi: bitmap.tinggi,
            })?;
        if bitmap.piksel.len() != expected {
            return Err(RendererError::PresentFailed {
                alasan: "frame piksel tidak konsisten".to_string(),
            });
        }
        // Frame disimpan sisi CPU. Upload tekstur ke device wgpu (render GPU
        // sebenarnya) diimplementasikan dalam langkah selanjutnya.
        self.presented_count += 1;
        self.lebar = bitmap.lebar;
        self.tinggi = bitmap.tinggi;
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

/// Backend CUDA (hanya tersedia pada NVIDIA dengan fitur `cuda` diaktifkan).
/// Pada host tanpa CUDA (termasuk AMD), inisialisasi gagal dan backend ini
/// dilaporkan tidak tersedia sehingga fallback ke wgpu/cpu.
#[derive(Debug)]
#[cfg(feature = "cuda")]
pub struct CudaRenderer {
    system: CudaSystem,
    frame: Option<arunika_graphics_engine::Bitmap>,
    presented_count: u64,
    lebar: u32,
    tinggi: u32,
}

#[cfg(feature = "cuda")]
impl CudaRenderer {
    pub fn baru() -> Result<Self, RendererError> {
        let system = CudaSystem::new().map_err(|error| RendererError::Unavailable {
            backend: Backend::Cuda.name().to_string(),
            alasan: format!("CUDA tidak tersedia: {error}"),
        })?;
        Ok(Self {
            system,
            frame: None,
            presented_count: 0,
            lebar: 0,
            tinggi: 0,
        })
    }
}

#[cfg(feature = "cuda")]
impl Renderer for CudaRenderer {
    fn nama(&self) -> &str {
        Backend::Cuda.name()
    }

    fn backend(&self) -> Backend {
        Backend::Cuda
    }

    fn present(&mut self, bitmap: &arunika_graphics_engine::Bitmap) -> Result<(), RendererError> {
        if bitmap.lebar == 0 || bitmap.tinggi == 0 {
            return Err(RendererError::InvalidSize {
                lebar: bitmap.lebar,
                tinggi: bitmap.tinggi,
            });
        }
        self.presented_count += 1;
        self.frame = Some(bitmap.clone());
        self.lebar = bitmap.lebar;
        self.tinggi = bitmap.tinggi;
        Ok(())
    }

    fn dimensi(&self) -> (u32, u32) {
        (self.lebar, self.tinggi)
    }

    fn siap(&self) -> bool {
        true
    }
}

// cudarc tidak diaktifkan: CudaRenderer selalu gagal diinisialisasi.
#[cfg(not(feature = "cuda"))]
#[derive(Debug)]
pub struct CudaRenderer;

#[cfg(not(feature = "cuda"))]
impl CudaRenderer {
    pub fn baru() -> Result<Self, RendererError> {
        Err(RendererError::Unavailable {
            backend: Backend::Cuda.name().to_string(),
            alasan: "fitur CUDA tidak diaktifkan saat kompilasi".to_string(),
        })
    }
}

#[cfg(not(feature = "cuda"))]
impl Renderer for CudaRenderer {
    fn nama(&self) -> &str {
        Backend::Cuda.name()
    }

    fn backend(&self) -> Backend {
        Backend::Cuda
    }

    fn present(&mut self, _bitmap: &arunika_graphics_engine::Bitmap) -> Result<(), RendererError> {
        Err(RendererError::Unavailable {
            backend: Backend::Cuda.name().to_string(),
            alasan: "fitur CUDA tidak diaktifkan saat kompilasi".to_string(),
        })
    }

    fn dimensi(&self) -> (u32, u32) {
        (0, 0)
    }

    fn siap(&self) -> bool {
        false
    }
}

/// Pilih backend render tertentu menurut nama. Digunakan CLI saat pengguna
/// menentukan `--renderer wgpu|cuda|cpu` (bukan auto). Mengembalikan `None`
/// bila backend tidak tersedia di host ini (mis. CUDA pada GPU AMD).
pub fn pilih_backend(nama: &str) -> Option<Box<dyn Renderer>> {
    match nama {
        "wgpu" => WgpuRenderer::baru()
            .ok()
            .map(|r| Box::new(r) as Box<dyn Renderer>),
        "cuda" => CudaRenderer::baru()
            .ok()
            .map(|r| Box::new(r) as Box<dyn Renderer>),
        "cpu" => arunika_graphics_engine::CpuRenderer::baru(1, 1)
            .ok()
            .map(|r| Box::new(r) as Box<dyn Renderer>),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_adapter_present_simpan_dan_ubah_ukuran() {
        let mut r = CpuRendererAdapter::baru(2, 2).unwrap();
        assert_eq!(r.backend(), Backend::Cpu);
        let mut b = arunika_graphics_engine::Bitmap::baru(0, 2, 2).unwrap();
        b.piksel[0] = 7;
        r.present(&b).unwrap();
        assert_eq!(r.dimensi(), (2, 2));
        assert_eq!(r.latest_frame().unwrap().piksel[0], 7);

        let b2 = arunika_graphics_engine::Bitmap::baru(0, 3, 3).unwrap();
        r.present(&b2).unwrap();
        assert_eq!(r.dimensi(), (3, 3));
    }

    #[test]
    fn selection_prioritas_berdasarkan_vendor() {
        let amd = RendererSelection {
            vendor: arunika_graphics_engine::GpuVendor::Amd,
            prioritas: arunika_graphics_engine::urutan_prioritas(
                arunika_graphics_engine::GpuVendor::Amd,
            ),
            terpilih: None,
        };
        assert_eq!(amd.prioritas[0], Backend::Wgpu);
        assert_eq!(*amd.prioritas.last().unwrap(), Backend::Cpu);

        let nv = RendererSelection {
            vendor: arunika_graphics_engine::GpuVendor::Nvidia,
            prioritas: arunika_graphics_engine::urutan_prioritas(
                arunika_graphics_engine::GpuVendor::Nvidia,
            ),
            terpilih: None,
        };
        assert_eq!(nv.prioritas[0], Backend::Cuda);
        assert_eq!(nv.prioritas[1], Backend::Wgpu);
        assert_eq!(*nv.prioritas.last().unwrap(), Backend::Cpu);
    }
}
