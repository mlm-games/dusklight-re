use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use repose_core::PaintCallbackInfo;
use repose_render_wgpu::{CallbackRenderPass, CallbackResources, ScreenDescriptor, WgpuCallback};

const SHADER: &str = r"
@group(0) @binding(0) var frame_texture: texture_2d<f32>;
@group(0) @binding(1) var frame_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> VertexOut {
    var corners = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let xy = corners[index];
    var out: VertexOut;
    out.position = vec4<f32>(xy, 0.0, 1.0);
    out.uv = vec2<f32>((xy.x + 1.0) * 0.5, 1.0 - (xy.y + 1.0) * 0.5);
    return out;
}

@fragment
fn fragment_main(input: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(frame_texture, frame_sampler, input.uv).rgb, 1.0);
}
";

#[derive(Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub type TextureSource = fn(&wgpu::Device, &wgpu::Queue, [u32; 2]) -> Option<(wgpu::Texture, bool)>;

pub struct GameViewport {
    frame: Arc<Mutex<Frame>>,
    screen_size: Arc<AtomicU64>,
    source: Option<TextureSource>,
}

impl GameViewport {
    pub fn new(frame: Arc<Mutex<Frame>>, screen_size: Arc<AtomicU64>, source: Option<TextureSource>) -> Self {
        Self { frame, screen_size, source }
    }
}

struct Present {
    fit: bool,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    efb_sampler: wgpu::Sampler,
    texture: Option<wgpu::Texture>,
    bind_group: Option<wgpu::BindGroup>,
    efb_texture: Option<wgpu::Texture>,
    efb_bind_group: Option<wgpu::BindGroup>,
    efb_width: u32,
    efb_height: u32,
    texture_format: wgpu::TextureFormat,
    staging: Vec<u8>,
    width: u32,
    height: u32,
}

impl Present {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, sample_count: u32) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("console frame layout"),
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
            label: Some("console frame pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("console frame shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("console frame pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24PlusStencil8,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState {
                    front: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::Equal,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::Keep,
                    },
                    back: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::Equal,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::Keep,
                    },
                    read_mask: 0xFF,
                    write_mask: 0x00,
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: sample_count,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("console frame sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let texture_format = match format {
            wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb => {
                wgpu::TextureFormat::Rgba8UnormSrgb
            }
            _ => wgpu::TextureFormat::Rgba8Unorm,
        };
        let efb_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("console efb sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        Self {
            fit: false,
            pipeline,
            layout,
            sampler,
            efb_sampler,
            texture: None,
            bind_group: None,
            efb_texture: None,
            efb_bind_group: None,
            efb_width: 0,
            efb_height: 0,
            texture_format,
            staging: Vec::new(),
            width: 0,
            height: 0,
        }
    }

    fn ensure_texture(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if self.texture.is_none() || self.width != width || self.height != height {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("console frame texture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.texture_format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("console frame bind group"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &texture.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.texture = Some(texture);
            self.bind_group = Some(bind_group);
            self.width = width;
            self.height = height;
        }
    }

    fn present_efb(&mut self, device: &wgpu::Device, texture: wgpu::Texture) {
        if self.efb_texture.as_ref() != Some(&texture) {
            self.efb_width = texture.width();
            self.efb_height = texture.height();
            let view = texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.texture_format),
                ..Default::default()
            });
            self.efb_bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("console efb bind group"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.efb_sampler),
                    },
                ],
            }));
            self.efb_texture = Some(texture);
        }
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        if frame.width == 0
            || frame.height == 0
            || frame.rgba.len() != (frame.width as usize) * (frame.height as usize) * 4
        {
            return;
        }
        self.ensure_texture(device, frame.width, frame.height);
        let row_bytes = frame.width * 4;
        let padded_row = row_bytes.div_ceil(256) * 256;
        let bytes_per_row = if padded_row == row_bytes {
            &frame.rgba[..]
        } else {
            self.staging
                .resize(padded_row as usize * frame.height as usize, 0);
            for y in 0..frame.height as usize {
                let src = &frame.rgba[y * row_bytes as usize..(y + 1) * row_bytes as usize];
                let dst = &mut self.staging
                    [y * padded_row as usize..y * padded_row as usize + row_bytes as usize];
                dst.copy_from_slice(src);
            }
            &self.staging[..]
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: self.texture.as_ref().unwrap(),
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes_per_row,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(frame.height),
            },
            wgpu::Extent3d {
                width: frame.width,
                height: frame.height,
                depth_or_array_layers: 1,
            },
        );
    }
}

impl WgpuCallback for GameViewport {
    fn resource_key(&self) -> Option<&str> {
        Some("console-frame")
    }

    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _encoder: &mut wgpu::CommandEncoder,
        screen: &ScreenDescriptor,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        self.screen_size.store(
            ((screen.size_in_pixels[0] as u64) << 32) | screen.size_in_pixels[1] as u64,
            Ordering::Relaxed,
        );
        if resources.get::<Present>().is_none() {
            resources.insert(Present::new(
                device,
                screen.target_format,
                screen.sample_count,
            ));
        }
        let present = resources.get_mut::<Present>().unwrap();
        if let Some((texture, fit)) = self.source.and_then(|source| source(device, queue, screen.size_in_pixels)) {
            present.fit = fit;
            present.present_efb(device, texture);
            return Vec::new();
        }
        present.efb_texture = None;
        present.efb_bind_group = None;
        present.efb_width = 0;
        present.efb_height = 0;
        let frame = self.frame.lock().unwrap();
        present.upload(device, queue, &frame);
        Vec::new()
    }

    #[allow(unused_variables)]
    fn paint(
        &self,
        info: PaintCallbackInfo,
        rpass: &mut CallbackRenderPass<'_, '_>,
        resources: &CallbackResources,
    ) {
        let Some(present) = resources.get::<Present>() else {
            return;
        };
        let (bind_group, content_w, content_h) = if let Some(bind_group) = &present.efb_bind_group {
            (bind_group, present.efb_width, present.efb_height)
        } else if let Some(bind_group) = &present.bind_group {
            (bind_group, present.width, present.height)
        } else {
            return;
        };
        if present.efb_bind_group.is_some()
            && present.fit
            && content_w > 0
            && content_h > 0
        {
            let viewport = info.viewport;
            let scale = (viewport.w / content_w as f32).min(viewport.h / content_h as f32);
            if scale > 0.0 && scale.is_finite() {
                let w = content_w as f32 * scale;
                let h = content_h as f32 * scale;
                rpass.set_viewport(
                    viewport.x + (viewport.w - w) * 0.5,
                    viewport.y + (viewport.h - h) * 0.5,
                    w,
                    h,
                    0.0,
                    1.0,
                );
            }
        }
        rpass.set_pipeline(&present.pipeline);
        rpass.set_bind_group(0, bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }
}
