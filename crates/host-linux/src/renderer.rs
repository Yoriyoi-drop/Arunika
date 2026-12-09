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
use cudarc::driver::CudaContext;

#[cfg(feature = "cuda")]
use std::sync::Arc;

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
/// mengakses GPU. `present` mengunggah bitmap ke tekstur GPU, lalu merender
/// tekstur ke offscreen framebuffer melalui render pipeline wgpu, dan
/// membaca hasilnya (readback) ke CPU buffer untuk ditampilkan oleh jendela
/// host (minifb).
#[derive(Debug)]
pub struct WgpuRenderer {
    #[allow(dead_code)]
    instance: wgpu::Instance,
    #[allow(dead_code)]
    adapter: wgpu::Adapter,
    #[allow(dead_code)]
    device: wgpu::Device,
    #[allow(dead_code)]
    queue: wgpu::Queue,
    /// Pipeline render untuk menggambar tekstur bitmap ke layar.
    #[allow(dead_code)]
    pipeline: wgpu::RenderPipeline,
    /// Layout bind group untuk tekstur + sampler.
    #[allow(dead_code)]
    bind_group_layout: wgpu::BindGroupLayout,
    /// Pipeline layout.
    #[allow(dead_code)]
    pipeline_layout: wgpu::PipelineLayout,
    /// Shader module.
    #[allow(dead_code)]
    shader_module: wgpu::ShaderModule,
    /// Sampler untuk sampling tekstur.
    #[allow(dead_code)]
    sampler: wgpu::Sampler,
    frame: Option<arunika_graphics_engine::Bitmap>,
    presented_count: u64,
    lebar: u32,
    tinggi: u32,
    /// Tekstur internal untuk offscreen render target.
    #[allow(dead_code)]
    render_target_texture: Option<wgpu::Texture>,
    /// View render target.
    #[allow(dead_code)]
    render_target_view: Option<wgpu::TextureView>,
    /// Buffer staging untuk readback hasil render ke CPU.
    #[allow(dead_code)]
    staging_buffer: Option<wgpu::Buffer>,
    /// Buffer uniforme untuk parameter render (ukuran layar, offset).
    #[allow(dead_code)]
    uniform_buffer: Option<wgpu::Buffer>,
    /// Bind group untuk render saat ini.
    #[allow(dead_code)]
    bind_group: Option<wgpu::BindGroup>,
}

impl WgpuRenderer {
    /// Inisialisasi instance wgpu, adapter, device, queue, dan render pipeline
    /// lengkap. Render pipeline menggambar tekstur bitmap ke layar dengan
    /// vertex shader (quad full-screen) dan fragment shader (texture sampling).
    pub async fn baru_async() -> Result<Self, RendererError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|error| RendererError::InitFailed {
                backend: Backend::Wgpu.name().to_string(),
                alasan: format!("gagal meminta adapter wgpu: {error}"),
            })?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                label: Some("arunika-wgpu-device"),
                trace: wgpu::Trace::Off,
                experimental_features: wgpu::ExperimentalFeatures::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            })
            .await
            .map_err(|error| RendererError::InitFailed {
                backend: Backend::Wgpu.name().to_string(),
                alasan: format!("gagal membuat device wgpu: {error}"),
            })?;

        // Shader WGSL untuk render tekstur bitmap ke layar.
        let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("arunika-shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "../shaders/frame.wgsl"
            ))),
        });

        // Layout bind group: slot 0 = tekstur, slot 1 = sampler.
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("arunika-bind-group-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("arunika-pipeline-layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("arunika-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("arunika-render-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader_module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader_module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            cache: None,
            multiview_mask: None,
        });

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            pipeline,
            bind_group_layout,
            pipeline_layout,
            shader_module,
            sampler,
            frame: None,
            presented_count: 0,
            lebar: 0,
            tinggi: 0,
            render_target_texture: None,
            render_target_view: None,
            staging_buffer: None,
            uniform_buffer: None,
            bind_group: None,
        })
    }

    /// Wrapper sinkron untuk `baru_async` (memanggil runtime tokio-like dengan
    /// pollster agar tidak memerlukan tokio sebagai dependensi).
    pub fn baru() -> Result<Self, RendererError> {
        pollster::block_on(Self::baru_async())
    }

    /// Buat atau ubah ukuran tekstur render target dan view.
    fn ensure_render_target(&mut self, lebar: u32, tinggi: u32) -> Result<(), RendererError> {
        let need_recreate =
            self.render_target_texture.is_none() || self.lebar != lebar || self.tinggi != tinggi;

        if !need_recreate {
            return Ok(());
        }

        // Hapus target lama.
        self.render_target_texture = None;
        self.render_target_view = None;
        self.staging_buffer = None;
        self.uniform_buffer = None;
        self.bind_group = None;

        let ukuran = wgpu::Extent3d {
            width: lebar,
            height: tinggi,
            depth_or_array_layers: 1,
        };

        // Tekstur render target: RENDER_ATTACHMENT + COPY_SRC (untuk readback).
        let tekstur = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("arunika-render-target"),
            size: ukuran,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tekstur.create_view(&wgpu::TextureViewDescriptor::default());
        let view_for_bind = tekstur.create_view(&wgpu::TextureViewDescriptor::default());

        // Staging buffer untuk readback (MAP_READ, COPY_DST).
        let byte_per_row = (lebar * 4).next_multiple_of(256);
        let buffer_size = (byte_per_row as u64) * (tinggi as u64);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("arunika-staging"),
            size: buffer_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Uniform buffer untuk parameter render (ukuran bitmap vs layar).
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("arunika-uniform"),
            size: 16, // 4 x f32: lebar_bitmap, tinggi_bitmap, lebar_layar, tinggi_layar
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        self.render_target_texture = Some(tekstur);
        self.render_target_view = Some(view);
        self.staging_buffer = Some(staging);
        self.uniform_buffer = Some(uniform);
        self.lebar = lebar;
        self.tinggi = tinggi;

        // Buat bind group untuk tekstur render target.
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("arunika-bind-group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view_for_bind),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.bind_group = Some(bind_group);

        Ok(())
    }

    /// Perbarui uniform buffer dengan ukuran bitmap dan layar.
    fn update_uniform(
        &mut self,
        lebar_bitmap: u32,
        tinggi_bitmap: u32,
    ) -> Result<(), RendererError> {
        let uniform = self
            .uniform_buffer
            .as_ref()
            .ok_or_else(|| RendererError::PresentFailed {
                alasan: "uniform buffer belum diinisialisasi".to_string(),
            })?;
        let uniform_data = [
            lebar_bitmap.to_le_bytes(),
            tinggi_bitmap.to_le_bytes(),
            self.lebar.to_le_bytes(),
            self.tinggi.to_le_bytes(),
        ]
        .concat();
        self.queue.write_buffer(uniform, 0, &uniform_data);
        Ok(())
    }
}

impl WgpuRenderer {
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

        // Pastikan render target dan staging buffer siap untuk ukuran ini.
        self.ensure_render_target(bitmap.lebar, bitmap.tinggi)?;

        // Upload bitmap ke tekstur render target (scope terpisah untuk menghindari borrow conflict).
        {
            let render_tex = self.render_target_texture.as_ref().ok_or_else(|| {
                RendererError::PresentFailed {
                    alasan: "render target tekstur tidak tersedia".to_string(),
                }
            })?;
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: render_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &bitmap.piksel,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bitmap.lebar * 4),
                    rows_per_image: Some(bitmap.tinggi),
                },
                wgpu::Extent3d {
                    width: bitmap.lebar,
                    height: bitmap.tinggi,
                    depth_or_array_layers: 1,
                },
            );
        }

        // Perbarui uniform buffer.
        self.update_uniform(bitmap.lebar, bitmap.tinggi)?;

        // Render pass: gambar tekstur bitmap ke render target.
        let render_target_view =
            self.render_target_view
                .as_ref()
                .ok_or_else(|| RendererError::PresentFailed {
                    alasan: "render target view tidak tersedia".to_string(),
                })?;
        let bind_group = self
            .bind_group
            .as_ref()
            .ok_or_else(|| RendererError::PresentFailed {
                alasan: "bind group tidak tersedia".to_string(),
            })?;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("arunika-render-encoder"),
            });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("arunika-render-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: render_target_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, bind_group, &[]);
            rpass.draw(0..4, 0..1); // Full-screen quad (4 vertices, 1 instance)
        }

        // Copy render target ke staging buffer untuk readback.
        let staging = self
            .staging_buffer
            .as_ref()
            .ok_or_else(|| RendererError::PresentFailed {
                alasan: "staging buffer tidak tersedia".to_string(),
            })?;
        let render_tex =
            self.render_target_texture
                .as_ref()
                .ok_or_else(|| RendererError::PresentFailed {
                    alasan: "render target tekstur tidak tersedia".to_string(),
                })?;
        let byte_per_row = (bitmap.lebar * 4).next_multiple_of(256);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: render_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(byte_per_row),
                    rows_per_image: Some(bitmap.tinggi),
                },
            },
            wgpu::Extent3d {
                width: bitmap.lebar,
                height: bitmap.tinggi,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(std::iter::once(encoder.finish()));

        // Tunggu GPU selesai.
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RendererError::PresentFailed {
                alasan: format!("gagal menunggu GPU: {e}"),
            })?;

        // Map staging buffer untuk membaca hasil render.
        let mut hasil_piksel = vec![0u8; bitmap.piksel.len()];
        {
            let slice = staging.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
            // Tunggu map selesai.
            while rx.try_recv().is_err() {
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(|e| RendererError::PresentFailed {
                        alasan: format!("gagal menunggu GPU: {e}"),
                    })?;
            }
            let data = slice
                .get_mapped_range()
                .map_err(|e| RendererError::PresentFailed {
                    alasan: format!("gagal memaplan staging buffer: {e}"),
                })?;
            // Copy data ke vektor hasil (hanya area yang relevan, lebar*4 per baris).
            let byte_per_row = (bitmap.lebar * 4) as usize;
            for y in 0..bitmap.tinggi as usize {
                let src = y * byte_per_row;
                let dst = y * bitmap.lebar as usize * 4;
                hasil_piksel[dst..dst + bitmap.lebar as usize * 4]
                    .copy_from_slice(&data[src..src + bitmap.lebar as usize * 4]);
            }
            // Unmap buffer.
            drop(data);
            staging.unmap();
        }

        // Buat Bitmap baru dengan hasil render (karena input bitmap adalah &ref).
        let hasil_bitmap = arunika_graphics_engine::Bitmap {
            id: bitmap.id,
            lebar: bitmap.lebar,
            tinggi: bitmap.tinggi,
            piksel: hasil_piksel,
        };

        // Frame sudah diperbarui di hasil_bitmap (dari readback).
        self.presented_count += 1;
        self.frame = Some(hasil_bitmap.clone());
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
    system: Arc<CudaContext>,
    frame: Option<arunika_graphics_engine::Bitmap>,
    presented_count: u64,
    lebar: u32,
    tinggi: u32,
}

#[cfg(feature = "cuda")]
impl CudaRenderer {
    pub fn baru() -> Result<Self, RendererError> {
        let system = CudaContext::new(0).map_err(|error| RendererError::Unavailable {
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
