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
//! Placing (Ben, 2026-12-08: "resize mode, mouse can grab it and move it
//! anywhere, no snapping, free form"): a second layer surface, the sheet, one
//! clear pixel stretched over the whole output, goes up above the float. It
//! takes the keyboard, so a game that holds the pointer lets it go (the way his
//! desk drawer frees the mouse over Arc Raiders), and it takes every click, so
//! none lands in the game. The float itself never takes input. Pointer
//! positions on the sheet are output coordinates, which is why the float, like
//! the sheet, ignores other surfaces' exclusive zones: both measure from the
//! output's edges.
//!
//! Never Fifo: two surfaces presenting with Fifo on one queue stalled each
//! other in the spike. Mailbox, else Immediate, else float is refused.

use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::protocols::wp::{
        cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
        viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{
            BTN_LEFT, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler,
            cursor_shape::CursorShapeManager,
        },
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, raw::RawPool},
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    backend::ObjectId,
    delegate_noop,
    globals::registry_queue_init,
    protocol::{wl_buffer, wl_callback, wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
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

    /// The square this place puts on an output of `output` (width, height).
    pub(crate) fn square(self, output: (f64, f64)) -> Square {
        let side = f64::from(self.size);
        let (x, y) = (f64::from(self.inset_x), f64::from(self.inset_y));
        let left = matches!(self.corner, Corner::TopLeft | Corner::BottomLeft);
        let top = matches!(self.corner, Corner::TopLeft | Corner::TopRight);
        Square {
            x: if left { x } else { output.0 - x - side },
            y: if top { y } else { output.1 - y - side },
            side,
        }
    }

    /// The place that puts `square` where it is, measured from `corner`.
    pub(crate) fn at(square: Square, corner: Corner, output: (f64, f64)) -> Place {
        let left = matches!(corner, Corner::TopLeft | Corner::BottomLeft);
        let top = matches!(corner, Corner::TopLeft | Corner::TopRight);
        let inset_x = if left { square.x } else { output.0 - square.x - square.side };
        let inset_y = if top { square.y } else { output.1 - square.y - square.side };
        Place {
            corner,
            inset_x: inset_x.round().max(0.0) as u32,
            inset_y: inset_y.round().max(0.0) as u32,
            size: square.side.round().max(1.0) as u32,
        }
    }
}

/// The float's square on its output: top-left and side, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Square {
    pub x: f64,
    pub y: f64,
    pub side: f64,
}

/// Which edges of the float the hand holds. None held is a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grip {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl Grip {
    pub(crate) const fn moves(self) -> bool {
        !(self.left || self.right || self.top || self.bottom)
    }
}

/// What the hand did on the sheet, in output-logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hand {
    Press { x: f64, y: f64 },
    Motion { x: f64, y: f64 },
    Release,
    /// wheel notches; up (negative) makes the float bigger
    Wheel { notches: f64 },
    /// Esc, Enter, a right click, or the sheet taken away: placing ends
    Done,
}

/// The smallest and largest side a hand can give the float, the same range
/// `ctl float size` takes.
pub(crate) const MIN_SIDE: f64 = 140.0;
pub(crate) const MAX_SIDE: f64 = 1000.0;
/// How far inside the float's edge a press takes the edge, and how far
/// outside it still does.
const EDGE_BAND: f64 = 14.0;
const EDGE_REACH: f64 = 6.0;
/// Pixels of side per wheel notch.
const WHEEL_STEP: f64 = 20.0;
/// Keys that end placing: Esc, Enter, keypad Enter (evdev codes).
const DONE_KEYS: [u32; 3] = [1, 28, 96];
/// The frame shows this long after the float first goes up, then fades.
const FRAME_FIRST: Duration = Duration::from_millis(1200);
const FRAME_FADE_SECONDS: f32 = 0.45;
/// The side stays written on the frame this long after the last resize.
const SIZE_SHOWN: Duration = Duration::from_millis(900);

/// What a press at (x, y) takes hold of: an edge or two near the float's
/// border, the float itself inside, nothing beside it.
pub(crate) fn grip_at(square: Square, x: f64, y: f64) -> Option<Grip> {
    let (left, top) = (square.x, square.y);
    let (right, bottom) = (left + square.side, top + square.side);
    if x < left - EDGE_REACH || x > right + EDGE_REACH
        || y < top - EDGE_REACH || y > bottom + EDGE_REACH
    {
        return None;
    }
    Some(Grip {
        left: x < left + EDGE_BAND,
        right: x > right - EDGE_BAND,
        top: y < top + EDGE_BAND,
        bottom: y > bottom - EDGE_BAND,
    })
}

/// The square after the hand moved (dx, dy) from where it took hold. A move
/// goes anywhere on the output, nothing snaps; a held edge resizes against
/// the edges it did not take, and the square always stays whole on screen.
pub(crate) fn dragged(from: Square, grip: Grip, dx: f64, dy: f64, output: (f64, f64)) -> Square {
    let (width, height) = output;
    let keep_on = |square: Square| Square {
        x: square.x.clamp(0.0, (width - square.side).max(0.0)),
        y: square.y.clamp(0.0, (height - square.side).max(0.0)),
        side: square.side,
    };
    if grip.moves() {
        return keep_on(Square { x: from.x + dx, y: from.y + dy, side: from.side });
    }
    let (left, top) = (from.x, from.y);
    let (right, bottom) = (left + from.side, top + from.side);
    let across = if grip.right {
        Some(from.side + dx)
    } else if grip.left {
        Some(from.side - dx)
    } else {
        None
    };
    let down = if grip.bottom {
        Some(from.side + dy)
    } else if grip.top {
        Some(from.side - dy)
    } else {
        None
    };
    let asked = match (across, down) {
        (Some(a), Some(b)) => a.max(b),
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => from.side,
    };
    // room from the edges that stay to the screen's edges
    let room_x = if grip.left { right } else { width - left };
    let room_y = if grip.top { bottom } else { height - top };
    let side = asked.clamp(MIN_SIDE, MAX_SIDE.min(room_x).min(room_y).max(MIN_SIDE));
    keep_on(Square {
        x: if grip.left { right - side } else { left },
        y: if grip.top { bottom - side } else { top },
        side,
    })
}

/// The square after `notches` of the wheel over it: bigger or smaller
/// about its centre, whole on screen.
pub(crate) fn wheeled(from: Square, notches: f64, output: (f64, f64)) -> Square {
    let (width, height) = output;
    let side = (from.side - notches * WHEEL_STEP)
        .clamp(MIN_SIDE, MAX_SIDE.min(width).min(height).max(MIN_SIDE));
    let (centre_x, centre_y) = (from.x + from.side / 2.0, from.y + from.side / 2.0);
    Square {
        x: (centre_x - side / 2.0).clamp(0.0, (width - side).max(0.0)),
        y: (centre_y - side / 2.0).clamp(0.0, (height - side).max(0.0)),
        side,
    }
}

/// The corner a set float is measured from: the one nearest its centre, so
/// it keeps its place in that corner when the output changes size.
pub(crate) fn nearest_corner(square: Square, output: (f64, f64)) -> Corner {
    let left = square.x + square.side / 2.0 < output.0 / 2.0;
    let top = square.y + square.side / 2.0 < output.1 / 2.0;
    match (left, top) {
        (true, true) => Corner::TopLeft,
        (false, true) => Corner::TopRight,
        (true, false) => Corner::BottomLeft,
        (false, false) => Corner::BottomRight,
    }
}

/// The cursor for what the pointer is over: a hand on the float (a closed
/// one while it is held), a resize arrow on its edges, the arrow beside it.
fn shape_of(grip: Option<Grip>, held: bool) -> Shape {
    let Some(grip) = grip else { return Shape::Default };
    if grip.moves() {
        return if held { Shape::Grabbing } else { Shape::Grab };
    }
    match (grip.left || grip.right, grip.top || grip.bottom) {
        (true, true) if (grip.left && grip.top) || (grip.right && grip.bottom) => Shape::NwseResize,
        (true, true) => Shape::NeswResize,
        (true, false) => Shape::EwResize,
        _ => Shape::NsResize,
    }
}

/// A lock that a panicked holder left poisoned is still the data.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What one look at the hand's events came to.
#[derive(Default, Debug)]
pub(crate) struct Pumped {
    /// the float moved or changed size
    pub moved: bool,
    /// a gesture ended: the place is worth keeping
    pub settled: bool,
    /// placing should end
    pub done: bool,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    grip: Grip,
    from: (f64, f64),
    square: Square,
}

/// The sheet: a clear layer over the whole output while the float is placed.
struct Sheet {
    layer: LayerSurface,
    viewport: WpViewport,
    /// the size its pixel is stretched to; (0, 0) until its first configure
    shown: (u32, u32),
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
    /// the shell has the sheet up and wants the hand's events
    placing: AtomicBool,
    /// what the hand did on the sheet since the shell last looked
    hands: Mutex<Vec<Hand>>,
    /// the sheet's surface, to tell its configure and its pointer from the float's
    sheet_surface: Mutex<Option<ObjectId>>,
    sheet_width: AtomicU32,
    sheet_height: AtomicU32,
    sheet_configured: AtomicBool,
    /// the float's square while placing, for the cursor's shape
    square: Mutex<Option<Square>>,
    /// the left button is down on the float
    held: AtomicBool,
    /// the pointer is over the float, or holds it
    hover: AtomicBool,
    /// the output the float last entered: the sheet goes up on the same one
    output: Mutex<Option<wl_output::WlOutput>>,
}

/// The dispatch thread's state: it answers the protocol and raises signals.
struct Wire {
    registry_state: RegistryState,
    output_state: OutputState,
    signals: Arc<Signals>,
    wake: Box<dyn Fn() + Send>,
    /// the output the surface last entered
    entered: Option<wl_output::WlOutput>,
    /// the float's surface, to tell its events from the sheet's
    float_surface: ObjectId,
    seat_state: SeatState,
    shm: Shm,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    shapes: Option<CursorShapeManager>,
    shape_device: Option<WpCursorShapeDeviceV1>,
    /// the serial of the pointer's last enter on the sheet: a shape needs it
    enter_serial: Option<u32>,
    /// the shape last set; while the float is held it stays the one the
    /// press chose
    shape: Option<Shape>,
}

impl Wire {
    /// The cursor for where the pointer is, and whether it is over the float.
    fn point_at(&mut self, x: f64, y: f64) {
        let held = self.signals.held.load(Ordering::Acquire);
        let grip = (*lock(&self.signals.square)).and_then(|square| grip_at(square, x, y));
        self.signals.hover.store(held || grip.is_some(), Ordering::Release);
        if !held {
            self.set_shape(shape_of(grip, false));
        }
    }

    fn set_shape(&mut self, shape: Shape) {
        if self.shape != Some(shape)
            && let (Some(device), Some(serial)) = (&self.shape_device, self.enter_serial)
        {
            device.set_shape(serial, shape);
            self.shape = Some(shape);
        }
    }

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
    compositor: CompositorState,
    layer_shell: LayerShell,
    /// holds the clear pixel's memory
    _pool: RawPool,
    clear_pixel: wl_buffer::WlBuffer,
    viewporter: Option<WpViewporter>,
    sheet: Option<Sheet>,
    drag: Option<Drag>,
    /// where the pointer last was on the sheet
    pointer_at: Option<(f64, f64)>,
    /// the frame stays lit until then, and fades after it
    lit_until: Option<Instant>,
    /// when the hand last changed the float's size
    sized_at: Option<Instant>,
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
        // measured from the output's edges, like the sheet's pointer: no
        // bar's exclusive zone moves it
        layer.set_exclusive_zone(-1);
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

        // placing: the seat for the hand, the shapes for its cursor, and one
        // clear pixel the viewporter stretches over the output as the sheet
        let seat_state = SeatState::new(&globals, &queue_handle);
        let shapes = CursorShapeManager::bind(&globals, &queue_handle).ok();
        let viewporter = globals.bind::<WpViewporter, _, _>(&queue_handle, 1..=1, ()).ok();
        let shm = Shm::bind(&globals, &queue_handle)
            .map_err(|error| format!("Float could not bind wl_shm: {error}"))?;
        let mut pool = RawPool::new(4, &shm)
            .map_err(|error| format!("Float could not make its clear pixel: {error}"))?;
        let clear_pixel = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Argb8888, (), &queue_handle);

        let signals = Arc::new(Signals::default());
        let mut wire = Wire {
            registry_state: RegistryState::new(&globals),
            output_state: OutputState::new(&globals, &queue_handle),
            signals: signals.clone(),
            wake,
            entered: None,
            float_surface: layer.wl_surface().id(),
            seat_state,
            shm,
            pointer: None,
            keyboard: None,
            shapes,
            shape_device: None,
            enter_serial: None,
            shape: None,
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
            compositor,
            layer_shell,
            _pool: pool,
            clear_pixel,
            viewporter,
            sheet: None,
            drag: None,
            pointer_at: None,
            lit_until: Some(Instant::now() + FRAME_FIRST),
            sized_at: None,
        })
    }

    /// Whether the float is being placed.
    pub(crate) fn placing(&self) -> bool {
        self.sheet.is_some()
    }

    /// Placing on or off. On puts up the sheet: it takes the keyboard (a game
    /// lets the pointer go) and every click, and `pump` reads what the hand
    /// does. Off takes it down, and the keyboard goes back to whoever had it.
    pub(crate) fn set_placing(&mut self, on: bool) -> Result<(), String> {
        if on == self.sheet.is_some() {
            return Ok(());
        }
        if !on {
            self.signals.placing.store(false, Ordering::Release);
            self.signals.held.store(false, Ordering::Release);
            self.signals.hover.store(false, Ordering::Release);
            self.signals.sheet_configured.store(false, Ordering::Release);
            *lock(&self.signals.sheet_surface) = None;
            *lock(&self.signals.square) = None;
            self.drag = None;
            self.pointer_at = None;
            if let Some(sheet) = self.sheet.take() {
                sheet.viewport.destroy();
                drop(sheet.layer);
            }
            let _ = self.connection.flush();
            self.lit_until = Some(Instant::now());
            self.dirty = true;
            return Ok(());
        }
        let viewporter = self.viewporter.as_ref().ok_or(
            "Placing needs wp_viewporter, and this compositor does not offer it.")?;
        let output = lock(&self.signals.output).clone();
        let surface = self.compositor.create_surface(&self.queue_handle);
        let layer = self.layer_shell.create_layer_surface(
            &self.queue_handle,
            surface,
            Layer::Overlay,
            Some("phosphor-place"),
            output.as_ref(),
        );
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.set_size(0, 0);
        let viewport = viewporter.get_viewport(layer.wl_surface(), &self.queue_handle, ());
        self.signals.sheet_configured.store(false, Ordering::Release);
        *lock(&self.signals.sheet_surface) = Some(layer.wl_surface().id());
        lock(&self.signals.hands).clear();
        self.signals.placing.store(true, Ordering::Release);
        layer.commit();
        let _ = self.connection.flush();
        self.sheet = Some(Sheet { layer, viewport, shown: (0, 0) });
        self.lit_until = None;
        self.dirty = true;
        Ok(())
    }

    /// The output's size, once the sheet has been told it.
    fn output_size(&self) -> Option<(f64, f64)> {
        let shown = self.sheet.as_ref()?.shown;
        (shown.0 > 0 && shown.1 > 0).then(|| (f64::from(shown.0), f64::from(shown.1)))
    }

    /// Tell the dispatch thread where the float is, for the cursor.
    fn publish_square(&self) {
        *lock(&self.signals.square) = self.output_size().map(|output| self.place.square(output));
    }

    /// Read what the hand did since the last look and move the float to it.
    pub(crate) fn pump(&mut self) -> Pumped {
        let mut pumped = Pumped::default();
        let configured = (
            self.signals.sheet_width.load(Ordering::Acquire),
            self.signals.sheet_height.load(Ordering::Acquire),
        );
        if let Some(sheet) = self.sheet.as_mut()
            && self.signals.sheet_configured.load(Ordering::Acquire)
            && configured.0 > 0
            && configured.1 > 0
            && sheet.shown != configured
        {
            // the sheet's first configure: its pixel, stretched over it
            let surface = sheet.layer.wl_surface();
            surface.attach(Some(&self.clear_pixel), 0, 0);
            surface.damage_buffer(0, 0, 1, 1);
            sheet.viewport.set_destination(configured.0 as i32, configured.1 as i32);
            sheet.layer.commit();
            let _ = self.connection.flush();
            sheet.shown = configured;
            self.publish_square();
        }
        let hands = std::mem::take(&mut *lock(&self.signals.hands));
        let Some(output) = self.output_size() else {
            pumped.done = hands.contains(&Hand::Done);
            return pumped;
        };
        for hand in hands {
            match hand {
                Hand::Press { x, y } => match grip_at(self.place.square(output), x, y) {
                    Some(grip) => {
                        self.drag = Some(Drag { grip, from: (x, y), square: self.place.square(output) });
                    }
                    // a click beside the float: it is set
                    None => pumped.done = true,
                },
                Hand::Motion { x, y } => {
                    self.pointer_at = Some((x, y));
                    if let Some(drag) = self.drag {
                        let square = dragged(drag.square, drag.grip, x - drag.from.0, y - drag.from.1, output);
                        let place = Place::at(square, self.place.corner, output);
                        if place != self.place {
                            self.set_place(place);
                            pumped.moved = true;
                        }
                        if !drag.grip.moves() {
                            self.sized_at = Some(Instant::now());
                        }
                    }
                }
                Hand::Release => {
                    if self.drag.take().is_some() {
                        self.settle(output);
                        pumped.settled = true;
                    }
                }
                Hand::Wheel { notches } => {
                    let over = self.pointer_at
                        .is_some_and(|(x, y)| grip_at(self.place.square(output), x, y).is_some());
                    if self.drag.is_none() && over {
                        let square = wheeled(self.place.square(output), notches, output);
                        let place = Place::at(square, self.place.corner, output);
                        if place != self.place {
                            self.set_place(place);
                            pumped.moved = true;
                        }
                        self.settle(output);
                        self.sized_at = Some(Instant::now());
                        pumped.settled = true;
                    }
                }
                Hand::Done => pumped.done = true,
            }
        }
        if pumped.moved || pumped.settled {
            self.dirty = true;
        }
        pumped
    }

    /// Measure a set float from the corner nearest it. The square stays put.
    fn settle(&mut self, output: (f64, f64)) {
        let square = self.place.square(output);
        let place = Place::at(square, nearest_corner(square, output), output);
        if place != self.place {
            self.set_place(place);
        }
    }

    /// How lit the float's frame is, 0 to 1: while placing 0.6, 0.85 under
    /// the pointer, 1 held; for a moment after the float first goes up and
    /// after placing ends it is 0.6, then it fades out.
    pub(crate) fn frame_light(&self, now: Instant) -> f32 {
        if self.sheet.is_some() {
            return if self.signals.held.load(Ordering::Acquire) {
                1.0
            } else if self.signals.hover.load(Ordering::Acquire) {
                0.85
            } else {
                0.6
            };
        }
        match self.lit_until {
            Some(until) if now < until => 0.6,
            Some(until) => {
                let faded = now.duration_since(until).as_secs_f32() / FRAME_FADE_SECONDS;
                (0.6 * (1.0 - faded)).max(0.0)
            }
            None => 0.0,
        }
    }

    /// The float's side while the hand is sizing it, and a moment after.
    pub(crate) fn sizing(&self, now: Instant) -> Option<u32> {
        let held = self.drag.is_some_and(|drag| !drag.grip.moves());
        let recent = self.sized_at.is_some_and(|at| now.duration_since(at) < SIZE_SHOWN);
        (held || recent).then_some(self.place.size)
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
        self.publish_square();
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
        // 0. the sheet, if the float goes while it is being placed
        let _ = self.set_placing(false);
        self.clear_pixel.destroy();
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
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, output: &wl_output::WlOutput) {
        if surface.id() != self.float_surface {
            return;
        }
        self.entered = Some(output.clone());
        *lock(&self.signals.output) = Some(output.clone());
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
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if layer.wl_surface().id() == self.float_surface {
            self.signals.closed.store(true, Ordering::Release);
        } else {
            // the sheet taken away: placing is over
            lock(&self.signals.hands).push(Hand::Done);
        }
        (self.wake)();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        if layer.wl_surface().id() != self.float_surface {
            // the sheet: the output's size; the shell gives it its pixel
            self.signals.sheet_width.store(configure.new_size.0, Ordering::Release);
            self.signals.sheet_height.store(configure.new_size.1, Ordering::Release);
            self.signals.sheet_configured.store(true, Ordering::Release);
            (self.wake)();
            return;
        }
        // sctk has already acked; the shell's next present carries the commit
        self.signals.width.store(configure.new_size.0, Ordering::Release);
        self.signals.height.store(configure.new_size.1, Ordering::Release);
        self.signals.configured.store(true, Ordering::Release);
        (self.wake)();
    }
}

impl SeatHandler for Wire {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        match capability {
            Capability::Pointer if self.pointer.is_none() => {
                if let Ok(pointer) = self.seat_state.get_pointer(qh, &seat) {
                    self.shape_device = self.shapes.as_ref()
                        .map(|shapes| shapes.get_shape_device(&pointer, qh));
                    self.pointer = Some(pointer);
                }
            }
            Capability::Keyboard if self.keyboard.is_none() => {
                self.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            _ => {}
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        match capability {
            Capability::Pointer => {
                if let Some(device) = self.shape_device.take() {
                    device.destroy();
                }
                if let Some(pointer) = self.pointer.take() {
                    pointer.release();
                }
            }
            Capability::Keyboard => {
                if let Some(keyboard) = self.keyboard.take() {
                    keyboard.release();
                }
            }
            _ => {}
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Wire {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        if !self.signals.placing.load(Ordering::Acquire) {
            return;
        }
        let sheet = lock(&self.signals.sheet_surface).clone();
        let mut hands = Vec::new();
        let mut changed = false;
        for event in events {
            if sheet.as_ref() != Some(&event.surface.id()) {
                continue;
            }
            let (x, y) = event.position;
            match &event.kind {
                PointerEventKind::Enter { serial } => {
                    self.enter_serial = Some(*serial);
                    self.shape = None;
                    hands.push(Hand::Motion { x, y });
                    self.point_at(x, y);
                }
                PointerEventKind::Leave { .. } => {
                    self.enter_serial = None;
                    self.signals.hover.store(false, Ordering::Release);
                    changed = true;
                }
                PointerEventKind::Motion { .. } => {
                    hands.push(Hand::Motion { x, y });
                    self.point_at(x, y);
                }
                PointerEventKind::Press { button, .. } if *button == BTN_LEFT => {
                    hands.push(Hand::Press { x, y });
                    let grip = (*lock(&self.signals.square)).and_then(|square| grip_at(square, x, y));
                    if grip.is_some() {
                        self.signals.held.store(true, Ordering::Release);
                        self.signals.hover.store(true, Ordering::Release);
                        self.set_shape(shape_of(grip, true));
                    }
                }
                PointerEventKind::Press { button, .. } if *button == BTN_RIGHT => hands.push(Hand::Done),
                PointerEventKind::Release { button, .. } if *button == BTN_LEFT => {
                    hands.push(Hand::Release);
                    self.signals.held.store(false, Ordering::Release);
                    self.point_at(x, y);
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let notches = if vertical.discrete != 0 {
                        f64::from(vertical.discrete)
                    } else {
                        vertical.absolute / 15.0
                    };
                    if notches != 0.0 {
                        hands.push(Hand::Wheel { notches });
                    }
                }
                _ => {}
            }
        }
        if !hands.is_empty() {
            lock(&self.signals.hands).extend(hands);
            changed = true;
        }
        if changed {
            (self.wake)();
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Wire {
    fn event(
        wire: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // keys reach this connection only while the sheet holds the keyboard
        if let wl_keyboard::Event::Key { key, state: WEnum::Value(wl_keyboard::KeyState::Pressed), .. } = event
            && DONE_KEYS.contains(&key)
            && wire.signals.placing.load(Ordering::Acquire)
        {
            lock(&wire.signals.hands).push(Hand::Done);
            (wire.wake)();
        }
    }
}

impl ShmHandler for Wire {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_compositor!(Wire);
delegate_output!(Wire);
delegate_layer!(Wire);
delegate_registry!(Wire);
delegate_seat!(Wire);
delegate_pointer!(Wire);
delegate_shm!(Wire);
delegate_noop!(Wire: ignore wl_buffer::WlBuffer);
delegate_noop!(Wire: WpViewporter);
delegate_noop!(Wire: WpViewport);

impl ProvidesRegistryState for Wire {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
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

    const OUTPUT: (f64, f64) = (2560.0, 1440.0);

    #[test]
    fn a_place_and_its_square_are_one_thing_from_every_corner() {
        let place = Place { corner: Corner::TopRight, inset_x: 24, inset_y: 96, size: 280 };
        let square = place.square(OUTPUT);
        assert_eq!(square, Square { x: 2256.0, y: 96.0, side: 280.0 });
        for corner in [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight] {
            assert_eq!(Place::at(square, corner, OUTPUT).square(OUTPUT), square, "{corner:?}");
        }
        assert_eq!(Place::at(square, Corner::BottomLeft, OUTPUT),
                   Place { corner: Corner::BottomLeft, inset_x: 2256, inset_y: 1064, size: 280 });
    }

    #[test]
    fn a_press_takes_the_float_an_edge_or_nothing() {
        let square = Square { x: 100.0, y: 100.0, side: 280.0 };
        let grip = |x, y| grip_at(square, x, y);
        assert!(grip(240.0, 240.0).is_some_and(Grip::moves));
        assert_eq!(grip(103.0, 240.0), Some(Grip { left: true, right: false, top: false, bottom: false }));
        // a little outside the edge still takes it
        assert_eq!(grip(384.0, 384.0), Some(Grip { left: false, right: true, top: false, bottom: true }));
        assert_eq!(grip(90.0, 240.0), None);
        assert_eq!(grip(240.0, 500.0), None);
    }

    #[test]
    fn a_move_goes_anywhere_on_screen_and_never_snaps() {
        let from = Square { x: 2256.0, y: 96.0, side: 280.0 };
        let held = Grip { left: false, right: false, top: false, bottom: false };
        assert_eq!(dragged(from, held, -1000.5, 333.25, OUTPUT), Square { x: 1255.5, y: 429.25, side: 280.0 });
        // past the edge it stops at the edge, whole
        assert_eq!(dragged(from, held, 500.0, -500.0, OUTPUT), Square { x: 2280.0, y: 0.0, side: 280.0 });
    }

    #[test]
    fn an_edge_resizes_against_the_edges_it_did_not_take() {
        let from = Square { x: 1000.0, y: 500.0, side: 280.0 };
        let edge = |left, right, top, bottom| Grip { left, right, top, bottom };
        // the right edge 40 out: the left and the top stay
        assert_eq!(dragged(from, edge(false, true, false, false), 40.0, 0.0, OUTPUT),
                   Square { x: 1000.0, y: 500.0, side: 320.0 });
        // the top-left corner up and in: the bottom-right stays
        assert_eq!(dragged(from, edge(true, false, true, false), -20.0, -60.0, OUTPUT),
                   Square { x: 940.0, y: 440.0, side: 340.0 });
        // never under the floor, never over the ceiling or the screen
        assert_eq!(dragged(from, edge(false, true, false, false), -500.0, 0.0, OUTPUT).side, MIN_SIDE);
        assert_eq!(dragged(from, edge(false, true, false, true), 900.0, 900.0, OUTPUT).side, 940.0);
    }

    #[test]
    fn the_wheel_sizes_about_the_centre() {
        let from = Square { x: 1000.0, y: 500.0, side: 280.0 };
        assert_eq!(wheeled(from, -2.0, OUTPUT), Square { x: 980.0, y: 480.0, side: 320.0 });
        assert_eq!(wheeled(from, 100.0, OUTPUT).side, MIN_SIDE);
    }

    #[test]
    fn a_set_float_is_measured_from_its_nearest_corner() {
        let at = |x, y| nearest_corner(Square { x, y, side: 280.0 }, OUTPUT);
        assert_eq!(at(2256.0, 96.0), Corner::TopRight);
        assert_eq!(at(40.0, 1100.0), Corner::BottomLeft);
        assert_eq!(at(1000.0, 1000.0), Corner::BottomLeft);
        assert_eq!(at(1200.0, 100.0), Corner::TopRight);
    }

    #[test]
    fn the_cursor_says_what_a_press_would_take() {
        let edge = |left, right, top, bottom| Some(Grip { left, right, top, bottom });
        assert_eq!(shape_of(None, false), Shape::Default);
        assert_eq!(shape_of(edge(false, false, false, false), false), Shape::Grab);
        assert_eq!(shape_of(edge(false, false, false, false), true), Shape::Grabbing);
        assert_eq!(shape_of(edge(true, false, true, false), false), Shape::NwseResize);
        assert_eq!(shape_of(edge(false, true, true, false), false), Shape::NeswResize);
        assert_eq!(shape_of(edge(false, true, false, false), false), Shape::EwResize);
        assert_eq!(shape_of(edge(false, false, false, true), false), Shape::NsResize);
    }

    #[test]
    fn the_default_place_is_the_design_default() {
        assert_eq!(
            Place::default(),
            Place { corner: Corner::TopRight, inset_x: 24, inset_y: 96, size: 280 }
        );
    }
}
