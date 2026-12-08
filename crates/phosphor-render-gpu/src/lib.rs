// SPDX-License-Identifier: GPL-3.0-or-later
//! wgpu renderer: v3's decay → beam → composite pipeline, offscreen-first
//! (a texture target and readback — the window path in wave 2 reuses the
//! same passes against a surface view).
//!
//! Ports the v3 laws that matter:
//! - rg16float ping-pong energy (checked against the adapter's format
//!   features at init; rgba16float is the fallback, wastefully wide but
//!   never wrong).
//! - Energy-buffer allocation runs under wgpu error scopes; on failure
//!   the renderer SHEDS SUPERSAMPLING and retries once, and never draws
//!   into a broken target (v3's blank-scope-until-restart bug class).
//! - The beam pass is one instanced quad per segment, additive blend;
//!   worst case is 32,000 instances in a stalled frame (phosphor-dsp),
//!   so the instance buffer grows geometrically and is written whole.

use phosphor_beam::{beam_normalization, beam_sigma, glow_keep, Theme,
                    BEAM_RADIUS_SIGMAS, FLASH_KEEP};

mod retained_frame;
pub use retained_frame::{Inspection, RetainedFrame, RetainedPresenter, RetainedTransfer};

const SEGMENT_STRIDE: u64 = 20; // p0.xy, p1.xy, intensity — five f32

pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    energy_format: wgpu::TextureFormat,
    retained_copy_supported: bool,

    width: u32,
    height: u32,
    supersample: u32,
    /// True when allocation pressure forced supersample back to 1.
    pub shed_supersample: bool,

    energy_views: [wgpu::TextureView; 2],
    _energy_textures: [wgpu::Texture; 2],
    current: usize,
    output_texture: wgpu::Texture,
    output_view: wgpu::TextureView,

    decay_pipeline: wgpu::RenderPipeline,
    beam_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    /// The composite pipeline again, for a surface whose format is not the
    /// window's (the float). Built on first use, rebuilt if the format moves.
    float_pipeline: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    shader: wgpu::ShaderModule,
    decay_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    decay_uniforms: wgpu::Buffer,
    beam_uniforms: wgpu::Buffer,
    composite_uniforms: wgpu::Buffer,
    beam_bind_group: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    instance_capacity: u64,

    pub beam_focus: f32,
    pub persistence: f32,
    pub theme: Theme,
    pub grid_enabled: bool,
    pub grid_spacing_fraction: f32,
    /// Radians applied only to centered grid coordinates. Zero is Cartesian.
    pub grid_angle: f32,
    pub scope_alpha: f32,
    /// The float's look, set by the caller around its own composite: 0 a
    /// window (bytes unchanged), 1 float with no backing, 2 vignette,
    /// 3 solid, 4 trace (dark only near the trace). `scope_alpha` is then
    /// the backing's strength.
    pub float_look: f32,
    /// The whole float's opacity, 0..1. Read only when `float_look` > 0.
    pub float_opacity: f32,
    /// Surface view is sRGB: the hardware encodes, the shader must
    /// NOT apply its manual gamma (double-encode washes the beam —
    /// wave-2.5 receipt). Offline stays false → bytes unchanged.
    pub hardware_encodes: bool,
    /// 0 manual SDR, 1 hardware sRGB, 2 linear scRGB. Packed into hw_encode.
    pub output_transfer: f32,
    pub output_format: wgpu::TextureFormat,
    /// Display pixels per logical point for the LIVE path. v3 traced in
    /// logical px with `pixel_scale = scale·supersample`; v4 traces in
    /// physical px, so σ needs the scale factor separately or HiDPI
    /// beams come out 1/scale too thin. Offline stays 1.0 (goldens).
    pub display_scale: f32,
    /// GPU timing across decay+beam (None when the adapter lacks
    /// TIMESTAMP_QUERY or the device wasn't given the feature).
    timer: Option<GpuTimer>,
}

/// Pass-level timestamps around the energy passes, resolved through a
/// two-slot staging ring so reading NEVER blocks the frame. The
/// measured span is decay→beam — the deposit cost, the number that
/// moves with the music.
struct GpuTimer {
    query_set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    staging: [wgpu::Buffer; 2],
    pending: [bool; 2],
    slot: usize,
    ready: std::sync::mpsc::Receiver<usize>,
    ready_sender: std::sync::mpsc::Sender<usize>,
    period_ns: f32,
    last_ms: Option<f32>,
}

impl GpuTimer {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<GpuTimer> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("beam timing"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("beam timing resolve"),
            size: 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = [0, 1].map(|i| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(if i == 0 { "beam timing 0" }
                            else { "beam timing 1" }),
                size: 16,
                usage: wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let (ready_sender, ready) = std::sync::mpsc::channel();
        Some(GpuTimer {
            query_set,
            resolve,
            staging,
            pending: [false; 2],
            slot: 0,
            ready,
            ready_sender,
            period_ns: queue.get_timestamp_period(),
            last_ms: None,
        })
    }

    /// Harvest any finished mapping (non-blocking).
    fn drain(&mut self) {
        while let Ok(slot) = self.ready.try_recv() {
            {
                let mapped = self.staging[slot].slice(..).get_mapped_range();
                let ticks: [u64; 2] = [
                    u64::from_le_bytes(mapped[0..8].try_into().unwrap()),
                    u64::from_le_bytes(mapped[8..16].try_into().unwrap()),
                ];
                if ticks[1] > ticks[0] {
                    self.last_ms = Some(
                        (ticks[1] - ticks[0]) as f32 * self.period_ns
                            / 1.0e6);
                }
            }
            self.staging[slot].unmap();
            self.pending[slot] = false;
        }
    }
}

fn create_energy_pair(device: &wgpu::Device, format: wgpu::TextureFormat,
                      width: u32, height: u32)
                      -> Result<[wgpu::Texture; 2], String> {
    device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let descriptor = wgpu::TextureDescriptor {
        label: Some("phosphor energy"),
        size: wgpu::Extent3d { width, height,
                               depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    };
    let pair = [device.create_texture(&descriptor),
                device.create_texture(&descriptor)];
    let validation = pollster::block_on(device.pop_error_scope());
    let out_of_memory = pollster::block_on(device.pop_error_scope());
    if let Some(error) = validation.or(out_of_memory) {
        return Err(format!("energy allocation failed: {error}"));
    }
    Ok(pair)
}

/// What the composite shader must do about gamma for a target format:
/// 0 encode by hand, 1 the hardware encodes (sRGB view), 2 linear float.
fn transfer_for(format: wgpu::TextureFormat) -> f32 {
    if format == wgpu::TextureFormat::Rgba16Float {
        2.0
    } else if format.is_srgb() {
        1.0
    } else {
        0.0
    }
}

/// The composite pipeline for one target format.
fn composite_pipeline_for(device: &wgpu::Device,
                          shader: &wgpu::ShaderModule,
                          layout: &wgpu::BindGroupLayout,
                          format: wgpu::TextureFormat)
                          -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(
        &wgpu::PipelineLayoutDescriptor {
            label: Some("composite"),
            bind_group_layouts: &[layout],
            push_constant_ranges: &[],
        });
    device.create_render_pipeline(
        &wgpu::RenderPipelineDescriptor {
            label: Some("composite"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("composite_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        })
}

impl GpuRenderer {
    /// Headless renderer. `supersample` may be shed to 1 under
    /// allocation pressure — check `shed_supersample`.
    pub fn new_offscreen(width: u32, height: u32, supersample: u32)
                         -> Result<GpuRenderer, String> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                ..Default::default()
            })).map_err(|error| format!("no adapter: {error}"))?;
        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .map_err(|error| format!("no device: {error}"))?;

        // rg16float is core-spec renderable+blendable, but verify — the
        // fallback is rgba16float (wider, never wrong)
        let energy_format = Self::probe_energy_format(&adapter);
        let mut renderer = Self::build(device, queue, energy_format, width, height,
                    supersample, wgpu::TextureFormat::Rgba8Unorm)?;
        renderer.retained_copy_supported = adapter.get_texture_format_features(energy_format).allowed_usages.contains(
            wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING);
        Ok(renderer)
    }

    /// The shell's live path: same passes, the caller's device (shared
    /// with egui), compositing straight into the window surface via
    /// [`GpuRenderer::composite_into`]. Per-frame readback stays
    /// offline-only (V4PLAN law).
    pub fn new_for_surface(adapter: &wgpu::Adapter, device: wgpu::Device,
                           queue: wgpu::Queue, width: u32, height: u32,
                           supersample: u32,
                           surface_format: wgpu::TextureFormat)
                           -> Result<GpuRenderer, String> {
        let energy_format = Self::probe_energy_format(adapter);
        let mut renderer = Self::build(device, queue, energy_format,
                                       width, height, supersample,
                                       surface_format)?;
        renderer.retained_copy_supported = adapter.get_texture_format_features(energy_format).allowed_usages.contains(
            wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING);
        renderer.hardware_encodes = surface_format.is_srgb();
        renderer.output_transfer = transfer_for(surface_format);
        renderer.timer = GpuTimer::new(&renderer.device, &renderer.queue);
        eprintln!(
            "phosphor: scope {}x{} ss{} energy {:?} surface {:?} \
hw_encode={}",
            width, height, renderer.supersample, energy_format,
            surface_format, renderer.hardware_encodes);
        Ok(renderer)
    }

    fn probe_energy_format(adapter: &wgpu::Adapter) -> wgpu::TextureFormat {
        let features = adapter.get_texture_format_features(
            wgpu::TextureFormat::Rg16Float);
        if features.allowed_usages.contains(
            wgpu::TextureUsages::RENDER_ATTACHMENT) {
            wgpu::TextureFormat::Rg16Float
        } else {
            wgpu::TextureFormat::Rgba16Float
        }
    }

    fn build(device: wgpu::Device, queue: wgpu::Queue,
             energy_format: wgpu::TextureFormat, width: u32, height: u32,
             supersample: u32, composite_format: wgpu::TextureFormat)
             -> Result<GpuRenderer, String> {
        let supersample = supersample.max(1);
        let mut effective_supersample = supersample;
        let mut shed = false;
        let energy_textures = match create_energy_pair(
            &device, energy_format,
            width * supersample, height * supersample) {
            Ok(pair) => pair,
            Err(first_error) => {
                if supersample > 1 {
                    // shed VRAM, keep the beam alive (v3 law)
                    effective_supersample = 1;
                    shed = true;
                    create_energy_pair(&device, energy_format, width,
                                       height)
                        .map_err(|error| format!(
                            "{first_error}; and after shedding: {error}"))?
                } else {
                    return Err(first_error);
                }
            }
        };
        let energy_views = [
            energy_textures[0].create_view(&Default::default()),
            energy_textures[1].create_view(&Default::default()),
        ];

        let output_texture =
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("phosphor composite"),
                size: wgpu::Extent3d { width, height,
                                       depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: composite_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
        let output_view = output_texture.create_view(&Default::default());

        let shader = device.create_shader_module(
            wgpu::include_wgsl!("shaders.wgsl"));

        let uniform_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float {
                    filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };

        let decay_layout = device.create_bind_group_layout(
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("decay"),
                entries: &[texture_entry(0), uniform_entry(1)],
            });
        let beam_layout = device.create_bind_group_layout(
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("beam"),
                entries: &[uniform_entry(0)],
            });
        let composite_layout = device.create_bind_group_layout(
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("composite"),
                entries: &[texture_entry(0), uniform_entry(1)],
            });

        let pipeline_layout = |layout: &wgpu::BindGroupLayout, label| {
            device.create_pipeline_layout(
                &wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &[layout],
                    push_constant_ranges: &[],
                })
        };

        let decay_pipeline = device.create_render_pipeline(
            &wgpu::RenderPipelineDescriptor {
                label: Some("decay"),
                layout: Some(&pipeline_layout(&decay_layout, "decay")),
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
                    entry_point: Some("decay_fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: energy_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            });

        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let beam_pipeline = device.create_render_pipeline(
            &wgpu::RenderPipelineDescriptor {
                label: Some("beam"),
                layout: Some(&pipeline_layout(&beam_layout, "beam")),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("beam_vs"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: SEGMENT_STRIDE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x4,
                                offset: 0,
                                shader_location: 0,
                            },
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32,
                                offset: 16,
                                shader_location: 1,
                            },
                        ],
                    }],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("beam_fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: energy_format,
                        blend: Some(additive),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            });

        let composite_pipeline = composite_pipeline_for(
            &device, &shader, &composite_layout, composite_format);

        let uniform_buffer = |label, size| device.create_buffer(
            &wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        let decay_uniforms = uniform_buffer("decay uniforms", 16);
        let beam_uniforms = uniform_buffer("beam uniforms", 32);
        let composite_uniforms = uniform_buffer("composite uniforms", 112);

        let beam_bind_group = device.create_bind_group(
            &wgpu::BindGroupDescriptor {
                label: Some("beam"),
                layout: &beam_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: beam_uniforms.as_entire_binding(),
                }],
            });

        let instance_capacity = 4096 * SEGMENT_STRIDE;
        let instance_buffer = device.create_buffer(
            &wgpu::BufferDescriptor {
                label: Some("beam instances"),
                size: instance_capacity,
                usage: wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

        Ok(GpuRenderer {
            device,
            queue,
            energy_format,
            retained_copy_supported: false,
            width,
            height,
            supersample: effective_supersample,
            shed_supersample: shed,
            energy_views,
            _energy_textures: energy_textures,
            current: 0,
            output_texture,
            output_view,
            decay_pipeline,
            beam_pipeline,
            composite_pipeline,
            float_pipeline: None,
            shader,
            decay_layout,
            composite_layout,
            decay_uniforms,
            beam_uniforms,
            composite_uniforms,
            beam_bind_group,
            instance_buffer,
            instance_capacity,
            beam_focus: 1.6,
            persistence: 0.7,
            theme: Theme::preset("P7 Green").unwrap(),
            grid_enabled: true,
            grid_spacing_fraction: 0.1125,
            grid_angle: 0.0,
            scope_alpha: 1.0,
            float_look: 0.0,
            float_opacity: 1.0,
            hardware_encodes: false,
            output_transfer: 0.0,
            output_format: composite_format,
            display_scale: 1.0,
            timer: None,
        })
    }

    pub fn energy_format(&self) -> wgpu::TextureFormat {
        self.energy_format
    }

    pub fn supersample(&self) -> u32 {
        self.supersample
    }

    /// Decay + deposit this frame's segments (logical pixels).
    pub fn advance(&mut self, segments: &[[f32; 5]]) {
        let buffer_width = self.width * self.supersample;
        let buffer_height = self.height * self.supersample;
        let pixel_scale = self.supersample as f32;
        // positions are already in trace px — only σ carries the
        // display scale (beam width parity with v3 at any DPI)
        let sigma = beam_sigma(self.beam_focus,
                               pixel_scale * self.display_scale.max(0.1));

        self.queue.write_buffer(
            &self.decay_uniforms, 0,
            float_bytes(&[FLASH_KEEP, glow_keep(self.persistence),
                          0.0, 0.0]));
        self.queue.write_buffer(
            &self.beam_uniforms, 0,
            float_bytes(&[buffer_width as f32, buffer_height as f32,
                          sigma * BEAM_RADIUS_SIGMAS, sigma,
                          beam_normalization(self.beam_focus),
                          pixel_scale, 0.0, 0.0]));

        if !segments.is_empty() {
            let needed = segments.len() as u64 * SEGMENT_STRIDE;
            if needed > self.instance_capacity {
                self.instance_capacity =
                    needed.next_power_of_two();
                self.instance_buffer = self.device.create_buffer(
                    &wgpu::BufferDescriptor {
                        label: Some("beam instances"),
                        size: self.instance_capacity,
                        usage: wgpu::BufferUsages::VERTEX
                            | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
            }
            let flat: &[f32] = unsafe {
                std::slice::from_raw_parts(
                    segments.as_ptr().cast::<f32>(), segments.len() * 5)
            };
            self.queue.write_buffer(&self.instance_buffer, 0,
                                    float_bytes(flat));
        }

        // timing: pump the callback queue, harvest finished readbacks,
        // and only write timestamps when a staging slot is free —
        // reading NEVER stalls a frame
        if self.timer.is_some() {
            let _ = self.device.poll(wgpu::PollType::Poll);
        }
        if let Some(timer) = &mut self.timer {
            timer.drain();
        }
        let time_this_frame = self.timer.as_ref()
            .map(|timer| !timer.pending[timer.slot])
            .unwrap_or(false);
        let query_set = self.timer.as_ref().map(|t| &t.query_set);

        let source = self.current;
        let target = 1 - source;
        let decay_bind_group = self.device.create_bind_group(
            &wgpu::BindGroupDescriptor {
                label: Some("decay"),
                layout: &self.decay_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &self.energy_views[source]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.decay_uniforms
                            .as_entire_binding(),
                    },
                ],
            });

        let mut encoder = self.device.create_command_encoder(
            &Default::default());
        {
            let mut pass = encoder.begin_render_pass(
                &wgpu::RenderPassDescriptor {
                    label: Some("decay"),
                    color_attachments: &[Some(
                        wgpu::RenderPassColorAttachment {
                            view: &self.energy_views[target],
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(
                                    wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                    timestamp_writes: query_set
                        .filter(|_| time_this_frame)
                        .map(|qs| wgpu::RenderPassTimestampWrites {
                            query_set: qs,
                            beginning_of_pass_write_index: Some(0),
                            // empty frame: this pass carries both ends
                            end_of_pass_write_index: segments
                                .is_empty().then_some(1),
                        }),
                    ..Default::default()
                });
            pass.set_pipeline(&self.decay_pipeline);
            pass.set_bind_group(0, &decay_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        if !segments.is_empty() {
            let mut pass = encoder.begin_render_pass(
                &wgpu::RenderPassDescriptor {
                    label: Some("beam"),
                    color_attachments: &[Some(
                        wgpu::RenderPassColorAttachment {
                            view: &self.energy_views[target],
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                    timestamp_writes: query_set
                        .filter(|_| time_this_frame)
                        .map(|qs| wgpu::RenderPassTimestampWrites {
                            query_set: qs,
                            beginning_of_pass_write_index: None,
                            end_of_pass_write_index: Some(1),
                        }),
                    ..Default::default()
                });
            pass.set_pipeline(&self.beam_pipeline);
            pass.set_bind_group(0, &self.beam_bind_group, &[]);
            pass.set_vertex_buffer(
                0, self.instance_buffer.slice(
                    ..segments.len() as u64 * SEGMENT_STRIDE));
            pass.draw(0..6, 0..segments.len() as u32);
        }
        if time_this_frame && let Some(timer) = &self.timer {
            encoder.resolve_query_set(&timer.query_set, 0..2,
                                      &timer.resolve, 0);
            encoder.copy_buffer_to_buffer(
                &timer.resolve, 0, &timer.staging[timer.slot], 0, 16);
        }
        self.queue.submit([encoder.finish()]);
        if time_this_frame && let Some(timer) = &mut self.timer {
            let slot = timer.slot;
            timer.pending[slot] = true;
            let sender = timer.ready_sender.clone();
            timer.staging[slot].slice(..).map_async(
                wgpu::MapMode::Read,
                move |result| {
                    if result.is_ok() {
                        let _ = sender.send(slot);
                    }
                });
            timer.slot = 1 - slot;
        }
        self.current = target;
    }

    /// Latest measured decay→beam GPU span in milliseconds (None until
    /// the first readback lands, or without TIMESTAMP_QUERY).
    pub fn gpu_frame_ms(&self) -> Option<f32> {
        self.timer.as_ref().and_then(|timer| timer.last_ms)
    }

    fn composite_data(&self, origin: (f32, f32)) -> [f32; 28] {
        let theme = self.theme;
        [
            theme.beam_color[0], theme.beam_color[1],
            theme.beam_color[2], 0.0,
            theme.flash_color[0], theme.flash_color[1],
            theme.flash_color[2], 0.0,
            theme.grid_color[0], theme.grid_color[1],
            theme.grid_color[2], 0.0,
            theme.background_color[0], theme.background_color[1],
            theme.background_color[2], 0.0,
            self.width as f32, self.height as f32,
            self.grid_spacing_fraction
                * self.width.min(self.height) as f32,
            if self.grid_enabled { 1.0 } else { 0.0 },
            // the WGSL field is i32; smuggle the bit pattern through
            f32::from_bits(self.supersample),
            self.scope_alpha, origin.0, origin.1,
            self.output_transfer,
            self.grid_angle, self.float_look, self.float_opacity,
        ]
    }

    /// Uniforms + bind group for a composite pass. `origin` is the
    /// scope viewport's top-left in framebuffer pixels, zero offscreen.
    fn prepare_composite(&mut self, origin: (f32, f32)) -> wgpu::BindGroup {
        let composite_data = self.composite_data(origin);
        self.queue.write_buffer(&self.composite_uniforms, 0,
                                float_bytes(&composite_data));

        self.device.create_bind_group(
            &wgpu::BindGroupDescriptor {
                label: Some("composite"),
                layout: &self.composite_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &self.energy_views[self.current]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.composite_uniforms
                            .as_entire_binding(),
                    },
                ],
            })
    }

    /// Record the composite pass into a fresh encoder (shared by the
    /// readback path and the bench's submit-only path).
    fn encode_composite(&mut self) -> wgpu::CommandEncoder {
        let bind_group = self.prepare_composite((0.0, 0.0));
        let mut encoder = self.device.create_command_encoder(
            &Default::default());
        {
            let mut pass = encoder.begin_render_pass(
                &wgpu::RenderPassDescriptor {
                    label: Some("composite"),
                    color_attachments: &[Some(
                        wgpu::RenderPassColorAttachment {
                            view: &self.output_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(
                                    wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                    ..Default::default()
                });
            pass.set_pipeline(&self.composite_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder
    }

    /// The live path: composite THIS frame's glow into a window
    /// surface view, inside `viewport` (x, y, w, h in framebuffer
    /// pixels). `clear` paints the whole attachment first (the scope
    /// is the app's background; pass None to draw over existing
    /// content). The energy buffer must be sized to the viewport —
    /// call [`GpuRenderer::resize`] when the scope rect changes.
    pub fn composite_into(&mut self, encoder: &mut wgpu::CommandEncoder,
                          view: &wgpu::TextureView,
                          viewport: (f32, f32, f32, f32),
                          clear: Option<wgpu::Color>) {
        self.composite_pass(encoder, view, viewport, clear,
                            self.output_format);
    }

    /// `composite_into` for a surface whose format is not the window's.
    /// The float asks for eight bits of alpha where the window may hold
    /// two (Rgb10a2), and two bits turn a soft edge into bands.
    pub fn composite_into_format(&mut self,
                                 encoder: &mut wgpu::CommandEncoder,
                                 view: &wgpu::TextureView,
                                 viewport: (f32, f32, f32, f32),
                                 clear: Option<wgpu::Color>,
                                 format: wgpu::TextureFormat) {
        self.composite_pass(encoder, view, viewport, clear, format);
    }

    fn composite_pass(&mut self, encoder: &mut wgpu::CommandEncoder,
                      view: &wgpu::TextureView,
                      viewport: (f32, f32, f32, f32),
                      clear: Option<wgpu::Color>,
                      format: wgpu::TextureFormat) {
        let foreign = format != self.output_format;
        if foreign
            && self.float_pipeline.as_ref().map(|held| held.0)
                != Some(format)
        {
            self.float_pipeline = Some((format, composite_pipeline_for(
                &self.device, &self.shader, &self.composite_layout,
                format)));
        }
        // the gamma step follows the surface being drawn, not the window
        let window_transfer = self.output_transfer;
        self.output_transfer = transfer_for(format);
        let bind_group = self.prepare_composite((viewport.0, viewport.1));
        self.output_transfer = window_transfer;
        let mut pass = encoder.begin_render_pass(
            &wgpu::RenderPassDescriptor {
                label: Some("composite live"),
                color_attachments: &[Some(
                    wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: match clear {
                                Some(color) => wgpu::LoadOp::Clear(color),
                                None => wgpu::LoadOp::Load,
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                ..Default::default()
            });
        let pipeline = match self.float_pipeline.as_ref() {
            Some(held) if foreign => &held.1,
            _ => &self.composite_pipeline,
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.set_viewport(viewport.0, viewport.1, viewport.2, viewport.3,
                          0.0, 1.0);
        pass.set_scissor_rect(viewport.0 as u32, viewport.1 as u32,
                              (viewport.2 as u32).max(1),
                              (viewport.3 as u32).max(1));
        pass.draw(0..3, 0..1);
    }

    /// Retire live emission without reallocating textures or touching retained frames.
    /// Queue ordering places this clear after prior work and before the next advance.
    pub fn clear_energy(&mut self) {
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("phosphor source energy reset"),
        });
        for view in &self.energy_views {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear live phosphor energy"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        self.queue.submit([encoder.finish()]);
        self.current = 0;
    }

    /// Resize the energy buffers (scope rect changed). Keeps the shed
    /// law: allocation failure drops supersampling before failing.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        if width == self.width && height == self.height {
            return Ok(());
        }
        let width = width.max(1);
        let height = height.max(1);
        let energy_textures = match create_energy_pair(
            &self.device, self.energy_format,
            width * self.supersample, height * self.supersample) {
            Ok(pair) => pair,
            Err(first_error) => {
                if self.supersample > 1 {
                    self.supersample = 1;
                    self.shed_supersample = true;
                    create_energy_pair(&self.device, self.energy_format,
                                       width, height)
                        .map_err(|error| format!(
                            "{first_error}; and after shedding: {error}"))?
                } else {
                    return Err(first_error);
                }
            }
        };
        self.energy_views = [
            energy_textures[0].create_view(&Default::default()),
            energy_textures[1].create_view(&Default::default()),
        ];
        self._energy_textures = energy_textures;
        self.current = 0;
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Composite to the offscreen target and submit WITHOUT readback —
    /// the bench's throughput path (read back once at the end for a
    /// checksum, never per frame).
    pub fn composite_submit(&mut self) {
        let encoder = self.encode_composite();
        self.queue.submit([encoder.finish()]);
    }

    /// Block until all submitted work completes (bench pacing: bounded
    /// pipelining so throughput numbers measure the GPU, not a queue).
    pub fn wait_idle(&self) {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
    }

    pub fn composite_and_read(&mut self) -> Vec<u8> {
        let encoder = self.encode_composite();
        self.finish_and_read_texture(encoder, None, self.width,
                                     self.height)
    }

    /// Composite into a caller-shaped stand-in surface through the
    /// LIVE path (`composite_into`: viewport + scissor + origin
    /// uniform) and read the whole surface back. This is how tests pin
    /// live-path geometry — the offline path can't catch a viewport
    /// bug by construction (buffer size == output size there).
    pub fn composite_into_read(&mut self, surface_width: u32,
                               surface_height: u32,
                               viewport: (f32, f32, f32, f32))
                               -> Vec<u8> {
        let texture = self.device.create_texture(
            &wgpu::TextureDescriptor {
                label: Some("live-path stand-in surface"),
                size: wgpu::Extent3d {
                    width: surface_width,
                    height: surface_height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
        let view = texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(
            &Default::default());
        self.composite_into(&mut encoder, &view, viewport,
                            Some(wgpu::Color::BLACK));
        self.finish_and_read_texture(encoder, Some(&texture),
                                     surface_width, surface_height)
    }

    /// Copy `texture` (default: the offline output) into a mapped
    /// buffer and return tight RGBA rows.
    fn finish_and_read_texture(&self, mut encoder: wgpu::CommandEncoder,
                               texture: Option<&wgpu::Texture>,
                               width: u32, height: u32) -> Vec<u8> {
        let bytes_per_row = (width * 4).next_multiple_of(256);
        let readback = self.device.create_buffer(
            &wgpu::BufferDescriptor {
                label: Some("readback"),
                size: bytes_per_row as u64 * height as u64,
                usage: wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: texture.unwrap_or(&self.output_texture),
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            });
        self.queue.submit([encoder.finish()]);

        let slice = readback.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        receiver.recv().expect("map channel").expect("map failed");
        let mapped = slice.get_mapped_range();
        let mut pixels =
            Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * bytes_per_row) as usize;
            pixels.extend_from_slice(
                &mapped[start..start + (width * 4) as usize]);
        }
        drop(mapped);
        readback.unmap();
        pixels
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

/// f32 slice → bytes without a bytemuck dependency.
fn float_bytes(values: &[f32]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(values.as_ptr().cast::<u8>(),
                                   std::mem::size_of_val(values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_angle_shader_uniform_layout() {
        let shader = include_str!("shaders.wgsl");
        let body = shader.split_once("struct CompositeUniforms {")
            .unwrap().1.split_once('}').unwrap().0;
        let fields: Vec<&str> = body.lines()
            .map(|line| line.split("//").next().unwrap().trim())
            .filter(|line| !line.is_empty()).collect();
        // WGSL alignment: four vec4s, one vec2, four scalars, one
        // vec2, four scalars. Angle replaces byte 100 of 112.
        assert_eq!(fields, [
            "beam_color: vec4f,", "flash_color: vec4f,",
            "grid_color: vec4f,", "background_color: vec4f,",
            "viewport: vec2f,", "grid_spacing: f32,",
            "grid_enabled: f32,", "supersample: i32,",
            "scope_alpha: f32,", "origin: vec2f,", "hw_encode: f32,",
            "grid_angle: f32,", "float_look: f32,", "float_opacity: f32,",
        ]);
    }

    #[test]
    fn grid_angle_uniform_upload_uses_spare_float() {
        let mut gpu = GpuRenderer::new_offscreen(8, 6, 2)
            .expect("grid-angle uniform gate requires an offscreen GPU");
        assert_eq!(gpu.grid_angle.to_bits(), 0.0f32.to_bits());
        assert_eq!(gpu.supersample(), 2);
        gpu.theme = Theme {
            beam_color: [0.1, 0.2, 0.3],
            flash_color: [0.4, 0.5, 0.6],
            grid_color: [0.7, 0.8, 0.9],
            background_color: [0.01, 0.02, 0.03],
        };
        gpu.grid_spacing_fraction = 0.25;
        gpu.grid_enabled = false;
        gpu.scope_alpha = 0.4;
        gpu.hardware_encodes = true;
        gpu.output_transfer = 1.0;
        let before = gpu.composite_data((137.0, 41.0));
        let expected: [f32; 28] = [
            0.1, 0.2, 0.3, 0.0, 0.4, 0.5, 0.6, 0.0,
            0.7, 0.8, 0.9, 0.0, 0.01, 0.02, 0.03, 0.0,
            8.0, 6.0, 1.5, 0.0, f32::from_bits(2), 0.4,
            137.0, 41.0, 1.0, 0.0, 0.0, 1.0,
        ];
        assert_eq!(before.map(f32::to_bits), expected.map(f32::to_bits));
        gpu.grid_angle = std::f32::consts::FRAC_PI_4;
        let after = gpu.composite_data((137.0, 41.0));
        assert_eq!(&after[..25], &before[..25]);
        assert_eq!(after[25].to_bits(), gpu.grid_angle.to_bits());
        assert_eq!(&after[26..], &before[26..]);
        assert_eq!(float_bytes(&after).len(), 112);
        assert_eq!(gpu.composite_uniforms.size(), 112);
    }

    #[test]
    fn the_trace_backing_darkens_only_near_the_trace() {
        let mut gpu = GpuRenderer::new_offscreen(200, 200, 1)
            .expect("the float's shadow needs an offscreen GPU");
        gpu.theme = Theme {
            beam_color: [0.42, 1.0, 0.55],
            flash_color: [0.8, 1.0, 0.85],
            grid_color: [0.35, 1.0, 0.45],
            background_color: [0.0, 0.0, 0.0],
        };
        gpu.grid_enabled = false;
        gpu.advance(&[[40.0, 100.0, 160.0, 100.0, 0.8]]);
        gpu.scope_alpha = 0.8;
        gpu.float_opacity = 1.0;
        let alpha = |bytes: &[u8], x: usize, y: usize| bytes[(y * 200 + x) * 4 + 3];
        gpu.float_look = 4.0;
        let shadow = gpu.composite_and_read();
        gpu.float_look = 2.0;
        let vignette = gpu.composite_and_read();
        // on the trace: the light itself
        assert!(alpha(&shadow, 100, 100) > 200, "on {}", alpha(&shadow, 100, 100));
        // beside it, inside the shadow's reach (9 px): dark, thinning out
        let (near, beside) = (alpha(&shadow, 100, 104), alpha(&shadow, 100, 107));
        assert!(near > beside && beside > 10, "near {near} beside {beside}");
        // far from it: nothing at all, where the vignette dims
        assert_eq!(alpha(&shadow, 100, 40), 0);
        assert_eq!(alpha(&shadow, 100, 160), 0);
        assert!(alpha(&vignette, 100, 40) > 150, "vignette {}", alpha(&vignette, 100, 40));
        // past the line's end the dark ends too
        assert_eq!(alpha(&shadow, 185, 100), 0);
    }
}
