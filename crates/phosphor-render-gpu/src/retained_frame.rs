// SPDX-License-Identifier: GPL-3.0-or-later
//! Immutable GPU energy and appearance for one application present submission.
use crate::{float_bytes, GpuRenderer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetainedTransfer {
    HardwareSrgb,
    ManualSdr,
    LinearScRgb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inspection {
    pub zoom: f32,
    pub pan: [f32; 2],
}
impl Default for Inspection {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: [0.0; 2],
        }
    }
}
impl Inspection {
    pub fn bounded(self) -> Self {
        let finite = |x: f32, fallback| if x.is_finite() { x } else { fallback };
        Self {
            zoom: finite(self.zoom, 1.0).clamp(1.0, 8.0),
            pan: self.pan.map(|x| finite(x, 0.0).clamp(-1.0, 1.0)),
        }
    }
}

const MAX_BYTES: u64 = 128 * 1024 * 1024;
fn checked_extent(width: u32, height: u32, bytes: u64, limit: u32) -> Result<u64, String> {
    if width == 0 || height == 0 || width > limit || height > limit {
        return Err("retained frame dimensions exceed device limits".into());
    }
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|n| n.checked_mul(bytes))
        .filter(|n| *n <= MAX_BYTES)
        .ok_or_else(|| "retained frame exceeds 128 MiB".into())
}

pub struct RetainedFrame {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    data: [f32; 28],
    format: wgpu::TextureFormat,
    pub transfer: RetainedTransfer,
}
impl RetainedFrame {
    pub fn extent(&self) -> [u32; 2] {
        [self.data[16] as u32, self.data[17] as u32]
    }
    pub fn energy_format(&self) -> wgpu::TextureFormat {
        self.format
    }
}

/// Reusable destination pipeline. The source snapshot never owns a Surface.
pub struct RetainedPresenter {
    pipeline: wgpu::RenderPipeline,
    transform_layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
}
impl GpuRenderer {
    /// Encode a same-format GPU copy. The caller commits only after application present.
    /// Reuse requires exclusive ownership, so a pinned snapshot cannot be overwritten.
    pub fn retain_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        reuse: Option<RetainedFrame>,
    ) -> Result<RetainedFrame, String> {
        if !self.retained_copy_supported {
            return Err("adapter does not support retained energy copy usages".into());
        }
        let width = self
            .width
            .checked_mul(self.supersample)
            .ok_or("retained width overflow")?;
        let height = self
            .height
            .checked_mul(self.supersample)
            .ok_or("retained height overflow")?;
        let bytes = match self.energy_format {
            wgpu::TextureFormat::Rg16Float => 4,
            wgpu::TextureFormat::Rgba16Float => 8,
            _ => return Err("unsupported retained energy format".into()),
        };
        checked_extent(
            width,
            height,
            bytes,
            self.device.limits().max_texture_dimension_2d,
        )?;
        let mut frame = match reuse.filter(|f| {
            f.texture.width() == width
                && f.texture.height() == height
                && f.format == self.energy_format
        }) {
            Some(f) => f,
            None => {
                self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
                self.device.push_error_scope(wgpu::ErrorFilter::Validation);
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("retained present energy"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.energy_format,
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let validation = pollster::block_on(self.device.pop_error_scope());
                let memory = pollster::block_on(self.device.pop_error_scope());
                if let Some(e) = validation.or(memory) {
                    return Err(format!("retained allocation: {e}"));
                }
                let view = texture.create_view(&Default::default());
                RetainedFrame {
                    texture,
                    view,
                    data: [0.0; 28],
                    format: self.energy_format,
                    transfer: RetainedTransfer::ManualSdr,
                }
            }
        };
        frame.data = self.composite_data((0.0, 0.0));
        frame.transfer = if self.output_transfer >= 1.5 {
            RetainedTransfer::LinearScRgb
        } else if self.hardware_encodes || self.output_transfer >= 0.5 {
            RetainedTransfer::HardwareSrgb
        } else {
            RetainedTransfer::ManualSdr
        };
        encoder.copy_texture_to_texture(
            self._energy_textures[self.current].as_image_copy(),
            frame.texture.as_image_copy(),
            frame.texture.size(),
        );
        Ok(frame)
    }

    pub fn retained_presenter(&self, format: wgpu::TextureFormat) -> RetainedPresenter {
        // Keep the existing live shader byte-for-byte. Only this additive entry maps image coordinates.
        let source = retained_shader();
        let shader = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("retained frame"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let transform_layout =
            self.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("retained inspection"),
                    entries: &[wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    }],
                });
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("retained frame"),
                bind_group_layouts: &[&self.composite_layout, &transform_layout],
                push_constant_ranges: &[],
            });
        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("retained frame"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("fullscreen_vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("retained_fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            });
        RetainedPresenter {
            pipeline,
            transform_layout,
            format,
        }
    }

    // One draw call's worth of facts. A params struct would only rename them.
    #[allow(clippy::too_many_arguments)]
    pub fn present_retained(
        &self,
        presenter: &RetainedPresenter,
        frame: &RetainedFrame,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        extent: [u32; 2],
        scope_alpha: f32,
        inspection: Inspection,
    ) {
        let inspection = inspection.bounded();
        let mut data = frame.data;
        data[21] = scope_alpha.clamp(0.0, 1.0);
        data[24] = if presenter.format == wgpu::TextureFormat::Rgba16Float {
            2.0
        } else if presenter.format.is_srgb() {
            1.0
        } else {
            0.0
        };
        let buffer = |label, values: &[f32]| {
            let b = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (values.len() * 4) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&b, 0, float_bytes(values));
            b
        };
        let uniforms = buffer("frozen composite", &data);
        let mapping = buffer(
            "inspection",
            &[
                extent[0] as f32,
                extent[1] as f32,
                inspection.zoom,
                0.0,
                inspection.pan[0],
                inspection.pan[1],
                0.0,
                0.0,
            ],
        );
        let image = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("retained image"),
            layout: &self.composite_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&frame.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: uniforms.as_entire_binding(),
                },
            ],
        });
        let mapping = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("inspection"),
            layout: &presenter.transform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: mapping.as_entire_binding(),
            }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("HOLD"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&presenter.pipeline);
        pass.set_bind_group(0, &image, &[]);
        pass.set_bind_group(1, &mapping, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_bounds() {
        assert_eq!(checked_extent(2048, 2048, 8, 8192), Ok(33554432));
        for (w, h, b, l) in [
            (0, 1, 4, 8192),
            (8193, 1, 4, 8192),
            (8192, 8192, 8, 8192),
            (u32::MAX, u32::MAX, 8, u32::MAX),
        ] {
            assert!(checked_extent(w, h, b, l).is_err());
        }
    }
    #[test]
    fn inspection_is_finite_and_bounded() {
        assert_eq!(
            Inspection {
                zoom: f32::NAN,
                pan: [f32::INFINITY, -9.0]
            }
            .bounded(),
            Inspection {
                zoom: 1.0,
                pan: [0.0, -1.0]
            }
        );
    }
    #[test]
    fn additive_shader_matches_live_entry() {
        assert!(include_str!("shaders.wgsl").contains("@fragment\nfn composite_fs(@builtin(position) position: vec4f) -> @location(0) vec4f {\n    // local scope pixels: identical to position.xy offscreen (origin 0)\n    let local = position.xy - composite.origin;"));
    }
}

fn retained_shader() -> String {
    let source = include_str!("shaders.wgsl").replace(
            "@fragment\nfn composite_fs(@builtin(position) position: vec4f) -> @location(0) vec4f {\n    // local scope pixels: identical to position.xy offscreen (origin 0)\n    let local = position.xy - composite.origin;",
            "fn retained_color(local: vec2f) -> vec4f {");
    source + include_str!("retained_frame.wgsl")
}

#[cfg(test)]
mod shader_validation {
    #[test]
    fn retained_and_unchanged_live_wgsl_validate_without_device() {
        for text in [
            super::retained_shader(),
            include_str!("shaders.wgsl").to_owned(),
        ] {
            let module = wgpu::naga::front::wgsl::parse_str(&text).expect("WGSL parse");
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .expect("WGSL validate");
        }
    }
}
