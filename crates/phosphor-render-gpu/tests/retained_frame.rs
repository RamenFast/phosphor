// SPDX-License-Identifier: GPL-3.0-or-later
//! Offscreen synthetic pixels only. These checks do not establish Android presentation.
use phosphor_beam::Theme;
use phosphor_render_gpu::{GpuRenderer, Inspection, RetainedFrame};
use std::time::Duration;

const W: u32 = 64;
const H: u32 = 48;

struct Fixture {
    device: wgpu::Device,
    queue: wgpu::Queue,
    gpu: GpuRenderer,
}

impl Fixture {
    fn new() -> Self {
        let instance = wgpu::Instance::default();
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .expect("retained-frame gate requires an offscreen adapter");
        eprintln!("retained-frame adapter: {:?}", adapter.get_info());
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("retained-frame device");
        let mut gpu = GpuRenderer::new_for_surface(
            &adapter,
            device.clone(),
            queue.clone(),
            W,
            H,
            2,
            wgpu::TextureFormat::Rgba8Unorm,
        )
        .expect("retained-frame renderer");
        gpu.theme = Theme {
            beam_color: [0.1, 0.8, 0.3],
            flash_color: [0.8, 0.9, 0.4],
            grid_color: [0.2, 0.3, 0.6],
            background_color: [0.0; 3],
        };
        gpu.grid_enabled = true;
        gpu.grid_angle = 0.37;
        gpu.grid_spacing_fraction = 0.21;
        gpu.advance(&[[9.0, 12.0, 53.0, 34.0, 1.0]]);
        Self { device, queue, gpu }
    }

    fn retain(&self) -> RetainedFrame {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let frame = self.gpu.retain_frame(&mut encoder, None).expect("snapshot");
        self.queue.submit([encoder.finish()]);
        frame
    }

    fn held(&self, frame: &RetainedFrame, alpha: f32, inspection: Inspection) -> Vec<u8> {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("synthetic retained-frame target"),
            size: wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let row = (W * 4).next_multiple_of(256);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("synthetic test readback"),
            size: u64::from(row * H),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let presenter = self.gpu.retained_presenter(format);
        self.gpu.present_retained(
            &presenter,
            frame,
            &mut encoder,
            &texture.create_view(&Default::default()),
            [W, H],
            alpha,
            inspection,
        );
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        let submission = self.queue.submit([encoder.finish()]);
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = send.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(5)),
            })
            .expect("bounded offscreen completion");
        receive
            .recv_timeout(Duration::from_secs(5))
            .expect("map callback")
            .expect("map");
        let mapped = readback.slice(..).get_mapped_range();
        let pixels = mapped
            .chunks_exact(row as usize)
            .flat_map(|line| line[..(W * 4) as usize].iter().copied())
            .collect();
        drop(mapped);
        readback.unmap();
        pixels
    }
}

#[test]
fn retained_pixels_survive_live_mutation_and_destructive_resize() {
    let mut f = Fixture::new();
    let live = f
        .gpu
        .composite_into_read(W, H, (0.0, 0.0, W as f32, H as f32));
    assert!(
        live.chunks_exact(4).any(|p| p[1] > 40),
        "fixture has visible signal"
    );
    let held = f.retain();
    assert_eq!(held.extent(), [W, H]);
    assert_eq!(f.held(&held, 1.0, Inspection::default()), live);
    f.gpu.theme.beam_color = [1.0, 0.0, 0.0];
    f.gpu.theme.background_color = [0.5, 0.1, 0.2];
    f.gpu.grid_enabled = false;
    f.gpu.grid_angle = -1.1;
    f.gpu.resize(96, 36).expect("live resize");
    f.gpu.advance(&[[1.0, 1.0, 80.0, 2.0, 2.0]]);
    assert_eq!(
        f.held(&held, 1.0, Inspection::default()),
        live,
        "held energy, appearance and source extent remain frozen"
    );
    assert_ne!(
        f.held(
            &held,
            1.0,
            Inspection {
                zoom: 2.0,
                pan: [0.15, -0.1]
            }
        ),
        live
    );
    assert_eq!(
        f.held(&held, 1.0, Inspection::default()),
        live,
        "inspection reset recovers the exact held image"
    );
}

#[test]
fn destination_opacity_recomposes_emission_not_an_opaque_rectangle() {
    let mut f = Fixture::new();
    f.gpu.grid_enabled = false;
    f.gpu.scope_alpha = 0.0;
    let transparent_live = f
        .gpu
        .composite_into_read(W, H, (0.0, 0.0, W as f32, H as f32));
    let held = f.retain();
    let transparent = f.held(&held, 0.0, Inspection::default());
    assert_eq!(transparent, transparent_live);
    assert!(
        transparent.chunks_exact(4).any(|p| p[3] == 0),
        "background is transparent"
    );
    assert!(
        transparent.chunks_exact(4).any(|p| p[3] > 0 && p[1] > 0),
        "beam remains visible"
    );
    assert!(
        transparent
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|c| *c <= p[3])),
        "output is premultiplied"
    );
    let solid = f.held(&held, 1.0, Inspection::default());
    assert!(solid.chunks_exact(4).all(|p| p[3] == 255));
    assert_eq!(
        f.held(&held, 0.0, Inspection::default()),
        transparent,
        "destination changes never overwrite retained appearance"
    );
}

#[test]
fn source_reset_clears_both_live_sides_without_mutating_retained_pixels() {
    let mut f = Fixture::new();
    f.gpu.grid_enabled = false;
    let held = f.retain();
    let pixels = f.held(&held, 1.0, Inspection::default());
    assert!(pixels.chunks_exact(4).any(|p| p[1] > 40));
    // Empty input alone is not a source retirement: persistence keeps old emission.
    f.gpu.advance(&[]);
    let decayed = f
        .gpu
        .composite_into_read(W, H, (0.0, 0.0, W as f32, H as f32));
    assert!(decayed.chunks_exact(4).any(|p| p[..3] != [0, 0, 0]));
    f.gpu.clear_energy();
    for _ in 0..3 {
        let live = f
            .gpu
            .composite_into_read(W, H, (0.0, 0.0, W as f32, H as f32));
        assert!(
            live.chunks_exact(4).all(|p| p == [0, 0, 0, 255]),
            "neither ping-pong texture may revive retired emission"
        );
        assert_eq!(f.held(&held, 1.0, Inspection::default()), pixels);
        f.gpu.advance(&[]);
    }
}
