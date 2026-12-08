// SPDX-License-Identifier: GPL-3.0-or-later
//! Float: the scope on a `wlr-layer-shell` OVERLAY surface.
//!
//! Sway draws a fullscreen window above every floating one, and a Wayland app
//! cannot raise itself. Only a layer surface on the OVERLAY layer sits above a
//! fullscreen game. This module owns that surface.
//!
//! Shape (proven in `spikes/overlay-layer`):
//! - its OWN `wl_display` connection, so winit's connection is never touched;
//! - one thread that only dispatches that connection's events (configure,
//!   closed) and wakes the shell;
//! - the wgpu surface is made from the raw Wayland handles on the SHARED
//!   instance, and the shell's own thread draws and presents to it;
//! - the input region is empty and keyboard interactivity is none: the surface
//!   never takes a click or a key, the game keeps both.
//!
//! Never Fifo: two surfaces presenting with Fifo on one queue stalled each
//! other in the spike. Mailbox, else Immediate, else float is refused.

use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_callback, wl_output, wl_surface},
};
use winit::raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub(crate) fn parse(name: &str) -> Option<Corner> {
        match name {
            "tl" => Some(Corner::TopLeft),
            "tr" => Some(Corner::TopRight),
            "bl" => Some(Corner::BottomLeft),
            "br" => Some(Corner::BottomRight),
            _ => None,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Corner::TopLeft => "tl",
            Corner::TopRight => "tr",
            Corner::BottomLeft => "bl",
            Corner::BottomRight => "br",
        }
    }
}

/// Where the float sits: a corner, an inset from each of that corner's two
/// edges, and the side of the square. Logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub corner: Corner,
    pub inset_x: u32,
    pub inset_y: u32,
    pub size: u32,
}

impl Default for Place {
    /// Top-right, 24 in from the side and 96 down: clear of the top bar in the
    /// Arc Raiders lobby at 1440p (a lobby measurement, not an in-raid one).
    fn default() -> Self {
        Place { corner: Corner::TopRight, inset_x: 24, inset_y: 96, size: 280 }
    }
}

impl Place {
    /// Layer-shell margins as (top, right, bottom, left).
    pub(crate) const fn margins(self) -> (i32, i32, i32, i32) {
        let (x, y) = (self.inset_x as i32, self.inset_y as i32);
        match self.corner {
            Corner::TopLeft => (y, 0, 0, x),
            Corner::TopRight => (y, x, 0, 0),
            Corner::BottomLeft => (0, 0, y, x),
            Corner::BottomRight => (0, x, y, 0),
        }
    }

    fn anchor(self) -> Anchor {
        match self.corner {
            Corner::TopLeft => Anchor::TOP | Anchor::LEFT,
            Corner::TopRight => Anchor::TOP | Anchor::RIGHT,
            Corner::BottomLeft => Anchor::BOTTOM | Anchor::LEFT,
            Corner::BottomRight => Anchor::BOTTOM | Anchor::RIGHT,
        }
    }
}

/// What the dispatch thread tells the shell.
#[derive(Default)]
struct Signals {
    configured: AtomicBool,
    width: AtomicU32,
    height: AtomicU32,
    closed: AtomicBool,
    quit: AtomicBool,
    /// refresh of the output the surface is on, in mHz; 0 until it enters one
    refresh_mhz: AtomicU32,
    /// buffer scale the compositor wants for the surface; 0 until it says
    scale: AtomicU32,
}

/// The dispatch thread's state: it answers the protocol and raises signals.
struct Wire {
    registry_state: RegistryState,
    output_state: OutputState,
    signals: Arc<Signals>,
    wake: Box<dyn Fn() + Send>,
    /// the output the surface last entered
    entered: Option<wl_output::WlOutput>,
}

impl Wire {
    fn note_refresh(&self) {
        let mode = self.entered.as_ref()
            .and_then(|output| self.output_state.info(output))
            .and_then(|info| info.modes.into_iter().find(|mode| mode.current));
        if let Some(mode) = mode {
            self.signals.refresh_mhz
                .store(mode.refresh_rate.max(0) as u32, Ordering::Release);
        }
    }
}

/// User data of the `wl_display.sync` that unblocks the thread at teardown.
struct Wake;

pub(crate) struct Overlay {
    // field order is not the teardown order: Drop spells that out
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    applied: (u32, u32),
    /// the buffer scale the surface has been told; a new one rides the first
    /// frame that is already the new size
    scale_sent: u32,
    /// the buffer changed size since the shell last asked
    resized: bool,
    layer: Option<LayerSurface>,
    connection: Connection,
    queue_handle: QueueHandle<Wire>,
    signals: Arc<Signals>,
    thread: Option<std::thread::JoinHandle<()>>,
    place: Place,
    /// the surface needs a frame even if the beam is asleep (first map, a new
    /// size, a move)
    pub dirty: bool,
}

impl Overlay {
    /// Map the float. Every refusal is a sentence a person can act on.
    /// `wake` is called from the dispatch thread when the shell should look.
    pub(crate) fn open(
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device_features: wgpu::Features,
        main_present_mode: wgpu::PresentMode,
        place: Place,
        wake: Box<dyn Fn() + Send>,
    ) -> Result<Overlay, String> {
        if main_present_mode == wgpu::PresentMode::Fifo {
            return Err("Float is off here: the main window can only present with Fifo, \
                        and two surfaces on one queue would stall each other."
                .into());
        }
        let backend = adapter.get_info().backend;
        if backend != wgpu::Backend::Vulkan {
            // the all-backends instance carries GL, whose EGL display
            // would be rebound to this float's connection and outlive it
            return Err(format!(
                "Float needs the Vulkan renderer, and this session is on {backend}."));
        }
        let connection = Connection::connect_to_env()
            .map_err(|_| "Float needs a Wayland session.".to_string())?;
        let (globals, mut queue) = registry_queue_init::<Wire>(&connection)
            .map_err(|error| format!("Float could not read the compositor's globals: {error}"))?;
        let queue_handle = queue.handle();
        let compositor = CompositorState::bind(&globals, &queue_handle)
            .map_err(|error| format!("Float could not bind wl_compositor: {error}"))?;
        let layer_shell = LayerShell::bind(&globals, &queue_handle).map_err(|_| {
            "This compositor does not offer wlr-layer-shell, so nothing of ours can sit \
             over a fullscreen window here."
                .to_string()
        })?;

        let wl_surface = compositor.create_surface(&queue_handle);
        let layer = layer_shell.create_layer_surface(
            &queue_handle,
            wl_surface,
            Layer::Overlay,
            Some("phosphor-float"),
            None,
        );
        apply_place(&layer, place);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        // an EMPTY input region: every pointer event falls through to the game
        let region = Region::new(&compositor)
            .map_err(|error| format!("Float could not make its input region: {error}"))?;
        layer.wl_surface().set_input_region(Some(region.wl_region()));
        drop(region); // copied into pending state by the request
        layer.commit();

        let display = NonNull::new(connection.backend().display_ptr() as *mut std::ffi::c_void)
            .ok_or("Float: the Wayland display pointer is null.")?;
        let window = NonNull::new(layer.wl_surface().id().as_ptr() as *mut std::ffi::c_void)
            .ok_or("Float: the Wayland surface pointer is null.")?;
        // SAFETY: both pointers stay valid for as long as the wgpu surface
        // lives. `connection` and `layer` are owned by the same Overlay, and
        // Drop releases the wgpu surface before either of them.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)),
                raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(window)),
            })
        }
        .map_err(|error| format!("Float could not make its GPU surface: {error}"))?;
        if !adapter.is_surface_supported(&surface) {
            return Err("Float is off here: this GPU adapter cannot present to the overlay \
                        surface."
                .into());
        }
        let capabilities = surface.get_capabilities(adapter);
        let present_mode = [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Immediate]
            .into_iter()
            .find(|mode| capabilities.present_modes.contains(mode))
            .ok_or(
                "Float is off here: the overlay surface offers only Fifo, which would \
                 stall the main window's frames.",
            )?;
        if !capabilities.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            return Err("Float is off here: the overlay surface has no premultiplied alpha, \
                        so it would be an opaque square over the game."
                .into());
        }
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: float_format(&capabilities.formats, device_features),
            width: place.size.max(1),
            height: place.size.max(1),
            present_mode,
            alpha_mode: wgpu::CompositeAlphaMode::PreMultiplied,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };

        let signals = Arc::new(Signals::default());
        let mut wire = Wire {
            registry_state: RegistryState::new(&globals),
            output_state: OutputState::new(&globals, &queue_handle),
            signals: signals.clone(),
            wake,
            entered: None,
        };
        let thread = std::thread::Builder::new()
            .name("phosphor-float".into())
            .spawn(move || {
                while !wire.signals.quit.load(Ordering::Acquire) {
                    if queue.blocking_dispatch(&mut wire).is_err() {
                        // the connection died under us: same as closed
                        wire.signals.closed.store(true, Ordering::Release);
                        (wire.wake)();
                        break;
                    }
                }
            })
            .map_err(|error| format!("Float could not start its thread: {error}"))?;

        Ok(Overlay {
            surface: Some(surface),
            config,
            applied: (0, 0),
            scale_sent: 1,
            resized: false,
            layer: Some(layer),
            connection,
            queue_handle,
            signals,
            thread: Some(thread),
            place,
            dirty: true,
        })
    }

    /// The compositor took the surface away (output gone, session ending).
    pub(crate) fn closed(&self) -> bool {
        self.signals.closed.load(Ordering::Acquire)
    }

    pub(crate) fn place(&self) -> Place {
        self.place
    }

    /// Refresh of the output the float is on, once the compositor has said.
    pub(crate) fn refresh_hz(&self) -> Option<f64> {
        match self.signals.refresh_mhz.load(Ordering::Acquire) {
            0 => None,
            millihertz => Some(f64::from(millihertz) / 1000.0),
        }
    }

    /// Buffer pixels per logical pixel on the output the float is on.
    pub(crate) fn scale(&self) -> u32 {
        self.signals.scale.load(Ordering::Acquire).max(1)
    }

    /// True once per change of the buffer's size, for the log.
    pub(crate) fn take_resized(&mut self) -> bool {
        std::mem::take(&mut self.resized)
    }

    pub(crate) fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub(crate) fn present_mode(&self) -> wgpu::PresentMode {
        self.config.present_mode
    }

    pub(crate) fn set_place(&mut self, place: Place) {
        self.place = place;
        if let Some(layer) = &self.layer {
            apply_place(layer, place);
            layer.commit();
            let _ = self.connection.flush();
        }
        self.dirty = true;
    }

    /// The next frame to draw into, with its size in pixels. None until the
    /// compositor has configured the surface, or when a frame is not to be had
    /// right now (the surface is then reconfigured for the next try).
    pub(crate) fn acquire(&mut self, device: &wgpu::Device) -> Option<(wgpu::SurfaceTexture, u32, u32)> {
        if !self.signals.configured.load(Ordering::Acquire) {
            return None;
        }
        let scale = self.scale();
        let size = buffer_size(
            (self.signals.width.load(Ordering::Acquire), self.signals.height.load(Ordering::Acquire)),
            self.place.size,
            scale,
        );
        let surface = self.surface.as_ref()?;
        if size != self.applied {
            self.config.width = size.0;
            self.config.height = size.1;
            surface.configure(device, &self.config);
            self.applied = size;
            self.resized = true;
        }
        match surface.get_current_texture() {
            Ok(frame) => {
                // only now, with a frame of the new size in hand: a scale
                // that met an old-size buffer at a commit would be an error
                if scale != self.scale_sent
                    && let Some(layer) = &self.layer
                {
                    layer.wl_surface().set_buffer_scale(scale as i32);
                    self.scale_sent = scale;
                }
                Some((frame, size.0, size.1))
            }
            Err(_) => {
                surface.configure(device, &self.config);
                None
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // 1. the wgpu surface, before the wl_surface it was made from
        drop(self.surface.take());
        // 2. the layer surface: unmaps the float
        drop(self.layer.take());
        // 3. the thread: raise quit, then make the compositor send one event
        //    so its blocking dispatch returns and sees the flag
        self.signals.quit.store(true, Ordering::Release);
        let _ = self.connection.display().sync(&self.queue_handle, Wake);
        let _ = self.connection.flush();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The float needs real alpha. A 10-bit colour format carries two bits of
/// it, four steps, and a soft edge becomes bands: eight-bit, not sRGB,
/// first; the window's own choice only when neither is offered.
fn float_format(formats: &[wgpu::TextureFormat], device_features: wgpu::Features) -> wgpu::TextureFormat {
    [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm]
        .into_iter()
        .find(|wanted| formats.contains(wanted))
        .unwrap_or_else(|| crate::shell::select_surface_format(formats, device_features))
}

/// The shader's look number and backing strength for a backing name.
/// A name nobody knows is the default, vignette.
pub(crate) fn look_of(backing: &str, strength: f32) -> (f32, f32) {
    match backing {
        "off" => (1.0, 0.0),
        "solid" => (3.0, strength.clamp(0.0, 1.0)),
        _ => (2.0, strength.clamp(0.0, 1.0)),
    }
}

/// The float's buffer in pixels: the size the compositor configured (0 means
/// "your choice", the size we asked for), times the output's buffer scale.
fn buffer_size(configured: (u32, u32), asked: u32, scale: u32) -> (u32, u32) {
    let pick = |given: u32| if given == 0 { asked.max(1) } else { given };
    let scale = scale.max(1);
    (pick(configured.0) * scale, pick(configured.1) * scale)
}

fn apply_place(layer: &LayerSurface, place: Place) {
    let (top, right, bottom, left) = place.margins();
    layer.set_anchor(place.anchor());
    layer.set_margin(top, right, bottom, left);
    layer.set_size(place.size.max(1), place.size.max(1));
}

impl Dispatch<wl_callback::WlCallback, Wake> for Wire {
    fn event(
        _: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &Wake,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl CompositorHandler for Wire {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, factor: i32) {
        self.signals.scale.store(factor.max(1) as u32, Ordering::Release);
        (self.wake)();
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, output: &wl_output::WlOutput) {
        self.entered = Some(output.clone());
        self.note_refresh();
    }
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Wire {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if self.entered.as_ref() == Some(&output) {
            self.note_refresh();
        }
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for Wire {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.signals.closed.store(true, Ordering::Release);
        (self.wake)();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // sctk has already acked; the shell's next present carries the commit
        self.signals.width.store(configure.new_size.0, Ordering::Release);
        self.signals.height.store(configure.new_size.1, Ordering::Release);
        self.signals.configured.store(true, Ordering::Release);
        (self.wake)();
    }
}

delegate_compositor!(Wire);
delegate_output!(Wire);
delegate_layer!(Wire);
delegate_registry!(Wire);

impl ProvidesRegistryState for Wire {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_float_takes_eight_bits_of_alpha_over_ten_of_colour() {
        use wgpu::TextureFormat as F;
        let none = wgpu::Features::empty();
        assert_eq!(float_format(&[F::Rgb10a2Unorm, F::Bgra8UnormSrgb, F::Bgra8Unorm], none), F::Bgra8Unorm);
        assert_eq!(float_format(&[F::Rgb10a2Unorm, F::Rgba8Unorm], none), F::Rgba8Unorm);
        // nothing eight-bit offered: what the window would take
        assert_eq!(float_format(&[F::Rgb10a2Unorm], none), F::Rgb10a2Unorm);
    }

    #[test]
    fn the_buffer_is_the_configured_size_times_the_output_scale() {
        assert_eq!(buffer_size((280, 280), 280, 1), (280, 280));
        assert_eq!(buffer_size((280, 280), 280, 2), (560, 560));
        // a configure of 0 is "your choice"
        assert_eq!(buffer_size((0, 0), 280, 2), (560, 560));
        // a scale never told reads as 1, never as a zero-sized buffer
        assert_eq!(buffer_size((280, 200), 280, 0), (280, 200));
    }

    #[test]
    fn a_backing_name_becomes_a_look() {
        assert_eq!(look_of("off", 0.45), (1.0, 0.0));
        assert_eq!(look_of("vignette", 0.45), (2.0, 0.45));
        assert_eq!(look_of("solid", 7.0), (3.0, 1.0));
        assert_eq!(look_of("fog", 0.3), (2.0, 0.3));
    }

    #[test]
    fn the_protocol_and_the_overlay_name_the_same_corners() {
        for name in crate::protocol::FLOAT_CORNERS {
            assert_eq!(Corner::parse(name).map(Corner::name), Some(name));
        }
        for name in crate::protocol::FLOAT_BACKINGS {
            // a known name is never the fallback by accident
            assert_eq!(look_of(name, 0.5).0, match name { "off" => 1.0, "solid" => 3.0, _ => 2.0 });
        }
    }

    #[test]
    fn corner_names_round_trip() {
        for corner in [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight] {
            assert_eq!(Corner::parse(corner.name()), Some(corner));
        }
        assert_eq!(Corner::parse("middle"), None);
    }

    #[test]
    fn margins_push_away_from_the_anchored_edges_only() {
        let place = |corner| Place { corner, inset_x: 24, inset_y: 96, size: 280 };
        // (top, right, bottom, left)
        assert_eq!(place(Corner::TopRight).margins(), (96, 24, 0, 0));
        assert_eq!(place(Corner::TopLeft).margins(), (96, 0, 0, 24));
        assert_eq!(place(Corner::BottomRight).margins(), (0, 24, 96, 0));
        assert_eq!(place(Corner::BottomLeft).margins(), (0, 0, 96, 24));
    }

    #[test]
    fn the_default_place_is_the_design_default() {
        assert_eq!(
            Place::default(),
            Place { corner: Corner::TopRight, inset_x: 24, inset_y: 96, size: 280 }
        );
    }
}
