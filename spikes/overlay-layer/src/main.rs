//! overlay-layer: the smallest proof of Route A from docs/dev/DESKTOP-PASS-2026-12.md.
//!
//! Connects to Wayland itself (no winit), maps a zwlr_layer_surface_v1 on the OVERLAY
//! layer, anchored top-right at 320x320, with an EMPTY input region and keyboard
//! interactivity none, then draws a moving premultiplied-alpha dot with wgpu through a
//! surface made from the raw wl_display / wl_surface pointers.
//!
//!   overlay-layer [--seconds N]                 standalone: its own wgpu instance + device
//!   overlay-layer --beside-winit [--seconds N]  a winit 0.30 window owns the instance,
//!       adapter and device (made compatible with ITS surface, the way phosphor does);
//!       the overlay runs on its own thread with its own wl connection and the SHARED
//!       device/queue: the in-process shape phosphor would need.
//!
//! Every line on stdout is prefixed with the side that wrote it (host/overlay).

use std::{
    ptr::NonNull,
    sync::Arc,
    time::{Duration, Instant},
};

use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler,
            LayerSurface, LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_surface},
    Connection, Proxy, QueueHandle,
};

const SIZE: u32 = 320;

const SHADER: &str = r#"
struct U { t: f32, w: f32, h: f32, pad: f32 };
@group(0) @binding(0) var<uniform> u: U;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = p.xy / vec2<f32>(u.w, u.h);
    let r = length(uv - vec2<f32>(0.5, 0.5));
    // a faint glass disc: 22 % alpha, so what is under it shows through
    var a = select(0.0, 0.22, r < 0.47);
    var rgb = vec3<f32>(0.02, 0.06, 0.03);
    let ring = smoothstep(0.012, 0.0, abs(r - 0.47));
    rgb = mix(rgb, vec3<f32>(0.25, 1.0, 0.45), ring);
    a = max(a, ring * 0.9);
    // a Lissajous dot (3:2) with a fading trail: the moving thing
    for (var k = 0; k < 32; k = k + 1) {
        let tt = u.t - f32(k) * 0.010;
        let d = vec2<f32>(0.5 + 0.36 * sin(3.0 * tt), 0.5 + 0.36 * sin(2.0 * tt + 0.7));
        let q = uv - d;
        let g = exp(-dot(q, q) / 0.0005) * (1.0 - f32(k) / 32.0);
        rgb = mix(rgb, vec3<f32>(0.45, 1.0, 0.6), clamp(g, 0.0, 1.0));
        a = max(a, g);
    }
    a = clamp(a, 0.0, 1.0);
    return vec4<f32>(rgb * a, a); // premultiplied
}
"#;

/// What the overlay borrows from the host when it runs beside winit.
#[derive(Clone)]
struct Shared {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

struct Draw {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

struct Overlay {
    registry_state: RegistryState,
    output_state: OutputState,
    layer: LayerSurface,
    draw: Draw,
    configured: bool,
    start: Instant,
    deadline: Option<Instant>,
    frames: u32,
    last_report: Instant,
    exit: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seconds = args
        .iter()
        .position(|a| a == "--seconds")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<f64>().ok());
    if args.iter().any(|a| a == "--beside-winit") {
        beside_winit(seconds);
    } else {
        run_overlay(None, seconds);
    }
}

fn run_overlay(shared: Option<Shared>, seconds: Option<f64>) {
    let tag = if shared.is_some() { "overlay[thread]" } else { "overlay" };
    // its OWN wl connection, whatever else the process holds
    let conn = Connection::connect_to_env().expect("wayland connect");
    let (globals, mut queue) = registry_queue_init(&conn).expect("registry");
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("zwlr_layer_shell_v1 not offered");

    let wl_surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(
        &qh,
        wl_surface,
        Layer::Overlay,
        Some("phosphor-overlay-spike"),
        None,
    );
    layer.set_anchor(Anchor::TOP | Anchor::RIGHT);
    layer.set_margin(40, 40, 0, 0);
    layer.set_size(SIZE, SIZE);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    // an EMPTY input region: every pointer event falls through to what is below
    let region = Region::new(&compositor).expect("region");
    layer.wl_surface().set_input_region(Some(region.wl_region()));
    drop(region); // the region is copied into pending state at the request
    layer.commit();
    println!("{tag}: layer surface on OVERLAY, anchor top|right, {SIZE}x{SIZE}, input region empty, keyboard none");

    let raw_display_handle = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
        NonNull::new(conn.backend().display_ptr() as *mut _).expect("display ptr"),
    ));
    let raw_window_handle = RawWindowHandle::Wayland(WaylandWindowHandle::new(
        NonNull::new(layer.wl_surface().id().as_ptr() as *mut _).expect("surface ptr"),
    ));

    let (instance, adapter, device, wqueue) = match shared {
        Some(s) => (s.instance, Some(s.adapter), Some(s.device), Some(s.queue)),
        None => (wgpu::Instance::default(), None, None, None),
    };
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle,
            raw_window_handle,
        })
    }
    .expect("wgpu surface from raw wayland handles");

    let adapter = match adapter {
        Some(a) => a,
        None => pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("adapter"),
    };
    println!(
        "{tag}: adapter {:?} backend {:?}; is_surface_supported = {}",
        adapter.get_info().name,
        adapter.get_info().backend,
        adapter.is_surface_supported(&surface)
    );
    let (device, wqueue) = match (device, wqueue) {
        (Some(d), Some(q)) => (d, q),
        _ => pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("overlay"),
            ..Default::default()
        }))
        .expect("device"),
    };

    let caps = surface.get_capabilities(&adapter);
    println!("{tag}: alpha_modes {:?}", caps.alpha_modes);
    println!("{tag}: present_modes {:?}", caps.present_modes);
    println!("{tag}: formats {:?}", caps.formats);
    let alpha_mode = [
        wgpu::CompositeAlphaMode::PreMultiplied,
        wgpu::CompositeAlphaMode::PostMultiplied,
        wgpu::CompositeAlphaMode::Inherit,
    ]
    .into_iter()
    .find(|m| caps.alpha_modes.contains(m))
    .unwrap_or(caps.alpha_modes[0]);
    // only formats a default device can render to: the surface also offers
    // Rgba16Unorm, which needs TEXTURE_FORMAT_16BIT_NORM (the BUGLOG #25 trap; a
    // shared device carries only the features the host asked for)
    let format = [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgb10a2Unorm,
    ]
    .into_iter()
    .find(|f| caps.formats.contains(f))
    .unwrap_or(caps.formats[0]);
    let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::Fifo
    };
    println!("{tag}: chose alpha {alpha_mode:?}, format {format:?}, present {present_mode:?}");

    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: SIZE,
        height: SIZE,
        present_mode,
        alpha_mode,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };

    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("overlay"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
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
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay uniform"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("overlay"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });

    let now = Instant::now();
    let mut state = Overlay {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        layer,
        draw: Draw { surface, device, queue: wqueue, config, pipeline, uniform, bind },
        configured: false,
        start: now,
        deadline: seconds.map(|s| now + Duration::from_secs_f64(s)),
        frames: 0,
        last_report: now,
        exit: false,
    };
    while !state.exit {
        queue.blocking_dispatch(&mut state).expect("dispatch");
    }
    println!("{tag}: exit after {:.1} s", state.start.elapsed().as_secs_f64());
    // the wgpu surface must go before the wl_surface it was made from
    let Overlay { draw, layer, .. } = state;
    drop(draw);
    drop(layer);
}

impl Overlay {
    fn render(&mut self, qh: &QueueHandle<Self>) {
        if let Some(deadline) = self.deadline
            && Instant::now() >= deadline
        {
            self.exit = true;
            return;
        }
        let d = &self.draw;
        let t = self.start.elapsed().as_secs_f32();
        let mut bytes = Vec::with_capacity(16);
        for v in [t, d.config.width as f32, d.config.height as f32, 0.0] {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        d.queue.write_buffer(&d.uniform, 0, &bytes);
        let frame = match d.surface.get_current_texture() {
            Ok(f) => f,
            Err(e) => {
                println!("overlay: get_current_texture: {e:?}; reconfigure");
                d.surface.configure(&d.device, &d.config);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut enc = d.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&d.pipeline);
            pass.set_bind_group(0, &d.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        d.queue.submit([enc.finish()]);
        // paced by the compositor: ask for the next frame callback, then present
        // (the WSI's commit carries the request)
        let wl = self.layer.wl_surface();
        wl.frame(qh, wl.clone());
        frame.present();
        self.frames += 1;
        if self.last_report.elapsed() >= Duration::from_secs(1) {
            println!(
                "overlay: t={:.1} fps={:.1}",
                self.start.elapsed().as_secs_f64(),
                self.frames as f64 / self.last_report.elapsed().as_secs_f64()
            );
            self.frames = 0;
            self.last_report = Instant::now();
        }
    }
}

impl CompositorHandler for Overlay {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.render(qh);
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Overlay {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for Overlay {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        println!("overlay: closed by compositor");
        self.exit = true;
    }
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        serial: u32,
    ) {
        let (w, h) = configure.new_size;
        let (w, h) = (if w == 0 { SIZE } else { w }, if h == 0 { SIZE } else { h });
        println!("overlay: configure serial {serial} size {w}x{h}");
        self.draw.config.width = w;
        self.draw.config.height = h;
        self.draw.surface.configure(&self.draw.device, &self.draw.config);
        if !self.configured {
            self.configured = true;
            self.render(qh);
        }
    }
}

delegate_compositor!(Overlay);
delegate_output!(Overlay);
delegate_layer!(Overlay);
delegate_registry!(Overlay);

impl ProvidesRegistryState for Overlay {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

// --------------------------------------------------------------------------
// --beside-winit: the in-process shape
// --------------------------------------------------------------------------

struct Host {
    seconds: Option<f64>,
    start: Instant,
    window: Option<Arc<winit::window::Window>>,
    surface: Option<wgpu::Surface<'static>>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    config: Option<wgpu::SurfaceConfiguration>,
    overlay: Option<std::thread::JoinHandle<()>>,
    frames: u32,
    last_report: Instant,
    next_due: Option<Instant>,
}

fn beside_winit(seconds: Option<f64>) {
    let event_loop = winit::event_loop::EventLoop::new().expect("winit event loop");
    let mut host = Host {
        seconds,
        start: Instant::now(),
        window: None,
        surface: None,
        gpu: None,
        config: None,
        overlay: None,
        frames: 0,
        last_report: Instant::now(),
        next_due: None,
    };
    event_loop.run_app(&mut host).expect("run_app");
    if let Some(handle) = host.overlay.take() {
        let joined = handle.join();
        println!("host: overlay thread joined: {}", if joined.is_ok() { "ok" } else { "PANICKED" });
    }
    println!("host: exit");
}

impl winit::application::ApplicationHandler for Host {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        use winit::platform::wayland::{ActiveEventLoopExtWayland, WindowAttributesExtWayland};
        println!("host: winit on wayland = {}", event_loop.is_wayland());
        let attrs = winit::window::Window::default_attributes()
            .with_title("overlay-spike-host")
            .with_name("overlay-spike-host", "overlay-spike-host")
            .with_inner_size(winit::dpi::PhysicalSize::new(640u32, 400u32));
        let window = Arc::new(event_loop.create_window(attrs).expect("window"));
        // exactly phosphor's order (shell.rs ~830): instance, the window's surface,
        // an adapter compatible with THAT surface, then the device
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).expect("surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("host"),
            ..Default::default()
        }))
        .expect("device");
        let caps = surface.get_capabilities(&adapter);
        let size = window.inner_size();
        // SPIKE_HOST_PRESENT=mailbox mirrors phosphor's main surface (Mailbox-first);
        // the default Fifo is what an egui/winit app gets out of the box
        let want_mailbox = std::env::var("SPIKE_HOST_PRESENT").is_ok_and(|v| v == "mailbox");
        let present_mode = if want_mailbox && caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };
        println!("host: present {present_mode:?}");
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: caps.formats[0],
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let shared = Shared {
            instance: instance.clone(),
            adapter: adapter.clone(),
            device: device.clone(),
            queue: queue.clone(),
        };
        let seconds = self.seconds;
        self.overlay = Some(
            std::thread::Builder::new()
                .name("overlay".into())
                .spawn(move || run_overlay(Some(shared), seconds))
                .expect("spawn overlay thread"),
        );
        println!("host: window + device up; overlay thread spawned with the shared device");
        window.request_redraw();
        self.window = Some(window);
        self.surface = Some(surface);
        self.gpu = Some((device, queue));
        self.config = Some(config);
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        use winit::event::WindowEvent;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let (Some(s), Some((d, _)), Some(c)) = (&self.surface, &self.gpu, &mut self.config)
                    && size.width > 0
                    && size.height > 0
                {
                    c.width = size.width;
                    c.height = size.height;
                    s.configure(d, c);
                }
            }
            WindowEvent::Focused(f) => println!("host: focused {f}"),
            WindowEvent::KeyboardInput { event, .. } => {
                println!("host: key {:?} {:?}", event.logical_key, event.state)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                println!("host: mouse {button:?} {state:?}")
            }
            WindowEvent::RedrawRequested => {
                let (Some(s), Some((d, q))) = (&self.surface, &self.gpu) else { return };
                let Ok(frame) = s.get_current_texture() else { return };
                let view = frame.texture.create_view(&Default::default());
                let t = self.start.elapsed().as_secs_f64();
                let mut enc = d.create_command_encoder(&Default::default());
                enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.15 + 0.1 * (t * 0.7).sin(),
                                g: 0.05,
                                b: 0.25,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                q.submit([enc.finish()]);
                frame.present();
                self.frames += 1;
                if self.last_report.elapsed() >= Duration::from_secs(1) {
                    println!(
                        "host: t={:.1} fps={:.1}",
                        t,
                        self.frames as f64 / self.last_report.elapsed().as_secs_f64()
                    );
                    self.frames = 0;
                    self.last_report = Instant::now();
                }
                // paced like phosphor (a deadline, not the present, sets the rate):
                // Mailbox never blocks, so an unpaced loop spins thousands of fps
                self.next_due = Some(Instant::now() + Duration::from_micros(16_667));
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if let Some(s) = self.seconds
            && self.start.elapsed().as_secs_f64() >= s + 0.5
        {
            event_loop.exit();
            return;
        }
        if let Some(due) = self.next_due {
            if Instant::now() >= due {
                self.next_due = None;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            } else {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(due));
            }
        }
    }
}
