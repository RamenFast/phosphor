// SPDX-License-Identifier: GPL-3.0-or-later
//! The live shell — v3's GTK window replaced by winit + wgpu + egui in
//! one surface. The scope is the app's background: the same render-gpu
//! passes composite straight into the surface view (per-frame readback
//! stays offline-only), egui chrome draws on top in the same encoder.
//!
//! The quiet law lives HERE, not in the engine (v3 law, constants
//! verbatim from phosphor.py):
//! - peak < 1e-4 counts a quiet frame; > 120 quiet frames stop
//!   advancing the phosphor (the picture freezes, the loop idles).
//! - capture off → 90 fade-out frames of empty advance, then the
//!   render loop truly stops (zero CPU, zero GPU).
//! - real signal resumes rendering on the very next poll — no wake
//!   event, the same loop simply starts drawing again.
//! - max_fps cap: skip the frame if it arrived more than 0.5 ms early
//!   (v3's `1/max_fps - 5e-4` slack, verbatim).

use std::sync::mpsc;
use std::time::{Duration, Instant};

use phosphor_audio::{AudioEngine, AudioEvent};
use phosphor_proto::settings::{default_path, LoadStatus, Settings};
use phosphor_render_gpu::GpuRenderer;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::render::{build_computer, build_theme, build_theme_phase,
                    beam_cycle_animating, cycle_beam_color_phase};

const QUIET_PEAK_THRESHOLD: f32 = 1e-4;
const QUIET_FRAMES_BEFORE_SLEEP: u32 = 120;
const FADE_OUT_FRAMES: u32 = 90;

fn filter_global_space(events: &mut Vec<egui::Event>, editing: bool) {
    // BUGLOG #26: the window handles Space unless a text widget owns it.
    if !editing {
        events.retain(|event| !matches!(event,
            egui::Event::Key { key: egui::Key::Space, .. }));
    }
}

/// How long a control wake waits for the window's own redraw before the
/// loop ticks itself (three frames at 60 Hz).
const COVERED_WAKE: Duration = Duration::from_millis(50);

/// What a `ctl target` id asks for.
#[derive(Debug, PartialEq, Eq)]
enum TargetAsk {
    One,
    /// "mix:app:a+app:b": several app streams, summed
    Mix(Vec<String>),
}

/// Check a `ctl target` id before anything is started. `resolves` answers
/// for one combo id: None = nothing by that id now, Some(is_app_stream).
fn target_ask(id: &str, resolves: impl Fn(&str) -> Option<bool>)
    -> Result<TargetAsk, String>
{
    let Some(list) = id.strip_prefix("mix:") else {
        return match resolves(id) {
            Some(_) => Ok(TargetAsk::One),
            None if id.is_empty() => Err("no target id given".into()),
            None => Err(format!("no capture target with id '{id}' right now")),
        };
    };
    let members: Vec<String> = list.split('+')
        .filter(|member| !member.is_empty())
        .map(str::to_string)
        .collect();
    if members.is_empty() {
        return Err("a mix needs at least one app id".into());
    }
    for member in &members {
        match resolves(member) {
            Some(true) => {}
            Some(false) => return Err(format!(
                "'{member}' is a device; a mix is made of app streams")),
            None => return Err(format!(
                "no app stream with id '{member}' right now")),
        }
    }
    Ok(TargetAsk::Mix(members))
}

/// The float's cadence: the refresh of the output it is on (else the main
/// window's monitor, else 60), held under the user's cap. Never uncapped and
/// never above its own output: every float frame is taken from a game.
fn float_cadence(max_fps: i64, own_hz: Option<f64>, monitor_hz: f64) -> f64 {
    let panel = own_hz.filter(|hz| *hz > 0.0)
        .or((monitor_hz > 0.0).then_some(monitor_hz));
    match (max_fps > 0, panel) {
        (true, Some(panel)) => (max_fps as f64).min(panel),
        (true, None) => max_fps as f64,
        (false, Some(panel)) => panel,
        (false, None) => 60.0,
    }
}

/// A float request the float cannot carry out: the plain reason, and what
/// the float needs.
fn float_refusal(why: &str) -> serde_json::Value {
    serde_json::json!({
        "status": "error", "verb": "float",
        "error": why,
        "fix": "float needs a Wayland compositor with layer-shell (sway, Hyprland, KDE) and the Vulkan renderer; `phosphor ctl float` reads its state",
    })
}

/// The float's own egui: a context, and a renderer for the overlay's
/// format. It draws the track line and the stats over the beam.
struct FloatUi {
    ctx: egui::Context,
    renderer: egui_wgpu::Renderer,
    format: wgpu::TextureFormat,
    /// the track art: the main window's texture id, and the id the same
    /// GPU texture is registered under in this renderer
    art: Option<(egui::TextureId, egui::TextureId)>,
}

/// The mini's recall: a file Phosphor plays itself wins; else the linked
/// player's track, unless that player says Stopped or names no title.
/// `external` is (status, title, artist), asked only when no file plays.
fn recall_pick(
    file: Option<(String, Option<String>)>,
    external: impl FnOnce() -> Option<(String, Option<String>, Option<String>)>,
) -> Option<(String, Option<String>)> {
    file.or_else(|| {
        let (status, title, artist) = external()?;
        if status == "Stopped" {
            return None;
        }
        let title = title.filter(|title| !title.is_empty())?;
        Some((title, artist.filter(|artist| !artist.is_empty())))
    })
}

/// A compositor that remembers floating geometry per app (ours does:
/// swayfx-nexus `floating-memory.tsv`) hands a relaunch the LAST
/// window's size. Quit from the mini, and the full window came back as
/// a mini-sized square with its chrome crammed in. The full window
/// never wants exactly the mini's square unless it was saved that way,
/// so: within the launch burst, a square of `mini_size` that is not
/// the saved window size gets one request for the saved size.
fn launch_size_fix(got: (u32, u32), mini_size: i64, wanted: (u32, u32),
                   since_launch: Option<Duration>) -> Option<(u32, u32)> {
    let fresh = since_launch
        .is_some_and(|since| since < Duration::from_millis(1500));
    let mini = mini_size.clamp(140, 1000) as u32;
    (fresh && got.0 == got.1 && got.0 == mini && got != wanted)
        .then_some(wanted)
}

/// The window's pacing in Hz; 0.0 is "no deadline". This is how often the
/// loop asks to draw, not how often a frame is shown: on Wayland the
/// compositor hands a window one frame per refresh of its output, so a cap
/// above the monitor, or none, shows the monitor's rate (stage, 2026-12-08,
/// a live signal on a headless output: cap 480 and uncapped both 162.7 fps
/// at 165 Hz, the same build 61.8 at 60 Hz; Ben: "I set max fps to 480 and
/// it seems fixed and 165").
fn frame_cap(max_fps: i64, monitor_hz: f64) -> f64 {
    if max_fps < 0 { 0.0 }
    else if max_fps > 0 { max_fps as f64 }
    else if monitor_hz > 0.0 { monitor_hz }
    else { 60.0 }
}

fn owns_navigation(key: &winit::keyboard::Key, focused: Option<egui::Id>,
                   scope: Option<egui::Id>, popup: bool) -> bool {
    use winit::keyboard::{Key, NamedKey};
    matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight
        | NamedKey::ArrowUp | NamedKey::ArrowDown))
        && (popup || (focused.is_some() && focused != scope))
}

fn geometry_settled(since: &mut Option<Instant>, matches: bool, now: Instant) -> bool {
    if !matches { *since = None; return false; }
    now.duration_since(*since.get_or_insert(now)) >= Duration::from_millis(240)
}

/// PHOSPHOR_GEOM_LOG=1 — trace every window-geometry decision to
/// stderr. WM races are invisible to Xvfb receipts and one-shot
/// timing guesses always lose (BUGLOG #9/#10 era law): when a
/// geometry bug survives to a real desktop, this log IS the receipt.
/// Env-gated, zero cost off; ships in release builds on purpose.
fn geom_log_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("PHOSPHOR_GEOM_LOG").is_some())
}

fn geom_log_t0() -> Instant {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *T0.get_or_init(Instant::now)
}

/// After a move or a resize of the mini its frame stays at rest this long,
/// then fades.
const MINI_SET_GLOW: Duration = Duration::from_millis(400);
/// A hold whose end never reached us (the pointer came to rest outside the
/// mini) lets the frame go after this long.
const MINI_HELD_AT_MOST: Duration = Duration::from_secs(10);

macro_rules! geom_log {
    ($($arg:tt)*) => {
        if geom_log_enabled() {
            eprintln!("[geom {:>8.3}] {}",
                      geom_log_t0().elapsed().as_secs_f64(),
                      format_args!($($arg)*));
        }
    };
}

pub struct ShellArgs {
    pub fps_log: bool,
    pub exit_after: Option<f64>,
    pub visitor: bool,
    pub mini: bool,
    /// `phosphor song.flac` — open like a file manager would.
    pub play_path: Option<std::path::PathBuf>,
}

pub fn parse_args(arguments: &[String]) -> ShellArgs {
    let mut args = ShellArgs {
        fps_log: false,
        exit_after: None,
        visitor: false,
        mini: false,
        play_path: None,
    };
    let mut iterator = arguments.iter();
    while let Some(argument) = iterator.next() {
        match argument.as_str() {
            "--fps-log" => args.fps_log = true,
            "--exit-after" => {
                args.exit_after = iterator.next().and_then(|s| s.parse().ok());
            }
            "--visitor" => args.visitor = true,
            "--mini" => args.mini = true,
            other if !other.starts_with("--") => {
                let path = std::path::PathBuf::from(other);
                if crate::player::is_audio_path(&path) {
                    args.play_path = Some(path);
                }
            }
            _ => {}
        }
    }
    args
}

pub(crate) fn select_surface_format(
    formats: &[wgpu::TextureFormat],
    device_features: wgpu::Features,
) -> wgpu::TextureFormat {
    let renderable = |format: &wgpu::TextureFormat| {
        device_features.contains(format.required_features())
    };
    formats
        .iter()
        .copied()
        .find(|format| !format.is_srgb() && renderable(format))
        .or_else(|| formats.iter().copied().find(renderable))
        .unwrap_or(formats[0])
}

struct Graphics {
    window: std::sync::Arc<Window>,
    surface: wgpu::Surface<'static>,
    /// kept so the menu popup can open a surface on the same device
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    scope_gpu: Option<GpuRenderer>,
    scope_cpu: Option<CpuScope>,
    presented_size: Option<winit::dpi::PhysicalSize<u32>>,
}

impl Graphics {
    fn apply_surface_size(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 { return; }
        self.presented_size = None;
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.window.request_redraw();
    }

    fn request_size(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        // Wayland can apply synchronously without emitting Resized (BUGLOG #29).
        if let Some(applied) = self.window.request_inner_size(size) {
            self.apply_surface_size(applied);
        }
    }
}

/// Everything that styles a CPU raster frame WITHOUT new signal:
/// (theme, glass alpha, grid on, grid spacing, beam focus,
/// persistence, display scale, trace w, trace h). When any of it
/// changes while the scope idles, the worker gets a restyle-only job
/// (re-composite, no decay) — theme/glass/grid changes used to sit
/// invisible on the CPU path until new signal arrived.
type RasterStyle =
    (phosphor_beam::Theme, f32, bool, f32, f32, f32, f32, usize, usize);

/// Where a mode switch WANTS the window: re-applied until the WM
/// actually delivers it (see Shell::geometry_goal).
struct GeometryGoal {
    size: winit::dpi::PhysicalSize<u32>,
    position: Option<winit::dpi::PhysicalPosition<i32>>,
    deadline: Instant,
    response_deadline: Option<Instant>,
    last_apply: Instant,
    settled_since: Option<Instant>,
}

impl GeometryGoal {
    fn observe_resize(&mut self, size: winit::dpi::PhysicalSize<u32>, now: Instant) {
        if size != self.size {
            self.settled_since = None;
            // A delayed first configure must leave time for a corrective request.
            self.response_deadline.get_or_insert(
                (now + Duration::from_millis(1200)).min(self.deadline));
        }
    }

    fn expired(&self, now: Instant) -> bool {
        now >= self.response_deadline.unwrap_or(self.deadline)
    }
}

/// The shared font stack (IBM Plex + JetBrains Mono + the icon
/// font) — one definition for the main window AND the menu popup.
pub(crate) fn phosphor_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "plex-sans".into(),
        egui::FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexSans-Regular.ttf")).into());
    fonts.font_data.insert(
        "plex-sans-medium".into(),
        egui::FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexSans-Medium.ttf")).into());
    fonts.font_data.insert(
        "jetbrains-mono".into(),
        egui::FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Regular.ttf")).into());
    if let Some(family) = fonts.families
        .get_mut(&egui::FontFamily::Proportional)
    {
        family.insert(0, "plex-sans".into());
    }
    if let Some(family) = fonts.families
        .get_mut(&egui::FontFamily::Monospace)
    {
        family.insert(0, "jetbrains-mono".into());
    }
    fonts.families.insert(
        egui::FontFamily::Name("plex-medium".into()),
        vec!["plex-sans-medium".into(), "plex-sans".into()]);
    egui_phosphor::add_to_fonts(
        &mut fonts, egui_phosphor::Variant::Regular);
    // the icon face behind mono too: a mono label with a glyph in it
    // ("⏻ LIVE") otherwise falls through to egui's fallback faces
    if let Some(family) = fonts.families
        .get_mut(&egui::FontFamily::Monospace)
    {
        family.push("phosphor".into());
    }
    fonts
}

struct CpuScope {
    /// the raster thread (issue #5): chrome never blocks on a raster
    worker: crate::raster_worker::RasterWorker,
    texture: Option<egui::TextureHandle>,
    /// size of the newest published frame (0,0 until one lands)
    frame_size: (usize, usize),
    /// worker-measured advance+composite cost (HUD)
    raster_ms: Option<f32>,
}

impl CpuScope {
    fn fresh() -> CpuScope {
        CpuScope {
            worker: crate::raster_worker::RasterWorker::spawn(),
            texture: None,
            frame_size: (0, 0),
            raster_ms: None,
        }
    }
}

enum RendererChoice {
    Gpu,
    Cpu,
}

/// Deferred UI intents: chrome pushes, frame() drains with graphics
/// in hand (renderer rebuilds need the device).
pub(crate) enum UiAction {
    CaptureOn,
    CaptureOff,
    /// The strip's LIVE lamp: scope the live signal, whatever is loaded.
    ScopeLive,
    TargetPicked(String),
    /// fold several app streams into one beam (issue #6 — the light
    /// streams panel; the engine has been ready since wave 2)
    StartMix(Vec<String>),
    RefreshTargets,
    ModeChanged,
    SignalTuning,
    RenderTuning,
    RendererChanged,
    ScopeRateChanged,
    SaveSettings,
    SaveSnapshot,
    SaveClip,
    OpenFile,
    PlayPath(std::path::PathBuf),
    PlayerPrevious,
    PlayerNext,
    PlayerTogglePause,
    PlayerVacuumToggled,
    GaplessRequeue,
    ComposeToggle,
    /// context menu while composing: the 10 s shareable WAV
    ExportDrawing,
    MiniToggle,
    PinToggle,
    FullscreenToggle,
    MiniSizePreset(i64),
    /// The drawer changed the float's look; `moved`: its place too.
    FloatTuning { moved: bool },
    /// Route/release the CAPTURED app through the vacuum (the second,
    /// ephemeral ⌀ — never saved; distinct from the file-vacuum).
    VacuumApp(bool),
    KitChanged,
    OpenKitEditor,
    OpenPostcard,
    Quit,
}

/// The single source of truth for what feeds the beam. Transitions
/// re-derive it via `sync_beam_source`; the target combo renders from it
/// and probe reports it — so display state can never drift from the
/// engine again (the "Spotify still selected → black screen" root).
/// A `Player` source means the player session owns the beam, playing OR
/// paused — capture outranks it while on.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) enum BeamSource {
    Capture { combo_id: String },
    /// several app streams folded (engine-ready; UI in the ensemble wave)
    Mix { combo_ids: Vec<String> },
    Player { path: std::path::PathBuf },
    #[default]
    Silent,
}

impl BeamSource {
    /// What the collapsed source chip shows (the chip carries the kind
    /// icon): `File` while a file plays (the rail names the track).
    /// `resolve` maps a combo id to its human label.
    pub(crate) fn combo_label(
        &self, resolve: impl Fn(&str) -> Option<String>) -> String
    {
        match self {
            BeamSource::Capture { combo_id } =>
                resolve(combo_id).unwrap_or_else(|| combo_id.clone()),
            BeamSource::Mix { combo_ids } =>
                format!("APP mix ({})", combo_ids.len()),
            BeamSource::Player { .. } => "File".into(),
            BeamSource::Silent => "— pick a source —".into(),
        }
    }

    pub(crate) fn status(&self) -> crate::control::SourceStatus {
        let (kind, detail) = match self {
            BeamSource::Capture { combo_id } =>
                ("capture", Some(combo_id.clone())),
            BeamSource::Mix { combo_ids } =>
                ("mix", Some(combo_ids.join("+"))),
            BeamSource::Player { path } =>
                ("player", Some(path.to_string_lossy().to_string())),
            BeamSource::Silent => ("silent", None),
        };
        crate::control::SourceStatus { kind: kind.into(), detail }
    }
}

/// One undoable snapshot of the Custom appearance (see
/// `appearance_state`); PartialEq so no-op gestures never bank.
#[derive(Clone, PartialEq)]
pub(crate) struct AppearanceState {
    pub beam: [f32; 3],
    pub beam_2: [f32; 3],
    pub beam_3: [f32; 3],
    pub grid: [f32; 3],
    pub count: i64,
    pub seconds: f64,
    pub mode: String,
}

impl AppearanceState {
    pub(crate) fn of(settings: &Settings) -> AppearanceState {
        AppearanceState {
            beam: settings.custom_beam_color,
            beam_2: settings.custom_beam_color_2,
            beam_3: settings.custom_beam_color_3,
            grid: settings.custom_grid_color,
            count: settings.beam_cycle_count,
            seconds: settings.beam_cycle_seconds,
            mode: settings.beam_cycle_mode.clone(),
        }
    }
}

pub struct Shell {
    pub(crate) args: ShellArgs,
    pub(crate) settings: Settings,
    pub(crate) engine: AudioEngine,
    audio_events: mpsc::Receiver<AudioEvent>,
    pub(crate) computer: phosphor_dsp::Computer,
    renderer_choice: RendererChoice,

    graphics: Option<Graphics>,
    /// what this session's window system lets the app do; decided when
    /// the main window is created (caps.rs)
    pub(crate) caps: crate::caps::Caps,
    /// the scope on a layer-shell OVERLAY surface, over a fullscreen game
    pub(crate) float: Option<crate::overlay::Overlay>,
    /// wakes this loop from the float's dispatch thread, and from an
    /// export thread when its file lands
    float_wake: Option<winit::event_loop::EventLoopProxy<()>>,
    /// When the float last ticked: the floor under every early deadline.
    float_last_tick: Option<Instant>,
    /// the float's own egui, made when it first has text to show
    float_ui: Option<FloatUi>,
    /// A control or MPRIS wake that no RedrawRequested has answered yet.
    /// A main window under a fullscreen game gets no frame callback, so
    /// winit holds the redraw and the request would wait for the game to
    /// close: past this deadline the loop ticks itself.
    covered_wake: Option<Instant>,
    pub(crate) scope_rect: egui::Rect,
    pub(crate) actions: Vec<UiAction>,
    pub(crate) target_cache: Vec<phosphor_audio::CaptureTarget>,
    /// when the first window was made; armed for one launch-size
    /// correction (see `launch_size_fix`), then cleared
    launch_at: Option<Instant>,
    pub(crate) settings_panel_open: bool,
    /// the Manual (book icon, left of the gear): it holds the right
    /// drawer instead of the settings while open (item 33)
    pub(crate) manual_open: bool,
    /// the light-streams panel (mix several apps into one beam)
    pub(crate) mix_panel_open: bool,
    /// which drawers (playlist, settings) were open last frame: when
    /// both no longer fit, the one opened last stays (item 31)
    pub(crate) drawers_were: (bool, bool),
    /// the right drawer held the manual last, not the settings; it
    /// keeps showing it while it slides out (item 33)
    pub(crate) right_shows_manual: bool,
    /// the keys card (`?`, `H`, F1) is over the scope (item 32)
    pub(crate) keys_card_open: bool,
    /// apps ticked in the light-streams panel (combo ids)
    pub(crate) mix_selection: std::collections::HashSet<String>,
    pub(crate) active_palette: crate::theme::Palette,
    /// short-lived on-scope toast (snapshot saved, vacuum notes…)
    pub(crate) toast: Option<(String, Instant)>,
    /// the kit editor window (None = closed)
    pub(crate) kit_editor: Option<crate::chrome::KitEditorState>,
    /// the postcard-export dialog (None = closed)
    pub(crate) postcard_dialog: Option<crate::chrome::PostcardState>,
    /// decoded cover-art texture for the playing track + its source path
    pub(crate) cover_texture: Option<(std::path::PathBuf, egui::TextureHandle)>,
    /// art for the corner now-playing overlay (left of the title —
    /// Ben's last-polish ask); set at flash time from the embedded
    /// cover (own tracks) or the client's cached fetch (external)
    pub(crate) overlay_art: Option<egui::TextureHandle>,
    /// the scoped player's cover in the rail, keyed by its bus and the
    /// file its client fetched (None inside: that file did not decode)
    pub(crate) rail_art: Option<((String, std::path::PathBuf), Option<egui::TextureHandle>)>,
    pub(crate) player: crate::player::PlayerState,
    /// paths picked in the threaded native dialog
    file_dialog: Option<mpsc::Receiver<Option<std::path::PathBuf>>>,

    // pass iii state
    pub(crate) konami_progress: usize,
    pub(crate) camera_yaw: f64,
    pub(crate) camera_pitch: f64,
    pub(crate) camera_dolly: f64,
    pub(crate) orbit_last_interaction: Instant,
    pub(crate) composing: bool,
    /// pointer currently down, stroke in progress (compose mode)
    pub(crate) compose_drawing: bool,
    /// the in-progress stroke, egui logical coords (absolute)
    pub(crate) compose_stroke: Vec<egui::Pos2>,
    /// finished shape in signal space — what the loop replays
    pub(crate) compose_loop_points: Option<Vec<(f64, f64)>>,
    /// scroll-retune debounce deadline (300 ms, v3 law)
    pub(crate) compose_retune_due: Option<Instant>,
    /// AGC: the gain actually driving the computer (v3 _effective_gain
    /// — equals settings.gain unless auto-gain is gliding it)
    pub(crate) effective_gain: f32,
    /// AGC peak tracker: instant attack, slow release (v3 law)
    auto_gain_peak: f32,
    /// gain the graticule was last derived at (re-derive on >2% moves
    /// only, so auto-gain's tiny per-frame glides stay free — v3 law)
    grid_gain: f32,
    pub(crate) is_mini: bool,
    pub(crate) is_fullscreen: bool,
    /// (size, position) to restore when leaving mini
    normal_geometry: Option<(winit::dpi::PhysicalSize<u32>,
                             Option<winit::dpi::PhysicalPosition<i32>>)>,
    /// mini magnetism: the 180 ms settle timer after the last move
    mini_settle: Option<Instant>,
    /// stable key of the app currently routed through the vacuum
    pub(crate) app_vacuum: Option<String>,
    ctrl_down: bool,
    quit_requested: bool,
    /// ids of genuinely text-capable widgets that held focus this
    /// frame — the ONLY focus that may eat keyboard shortcuts
    pub(crate) text_focus_ids: std::collections::HashSet<egui::Id>,
    /// pending square-enforcement side after a mini corner resize
    mini_resquare: Option<i64>,
    /// which edge/corner the current mini WM-resize grabbed — the
    /// re-square honors the axis the USER dragged (edge-shrinks used
    /// to snap back because max(w,h) always kept the larger side)
    mini_resize_axis: Option<winit::window::ResizeDirection>,
    /// mode-switch geometry CONVERGES instead of racing: every
    /// ~120 ms the goal re-applies until the window actually matches
    /// it (or 1.2 s passes). One-shot deferred asserts (140/160 ms
    /// guesses) lost to Muffin under load — the wander, the stuck
    /// tiny window, and the double-M were all the same lost race.
    geometry_goal: Option<GeometryGoal>,
    /// fullscreen→mini is STAGED: un-fullscreen first, then enter the
    /// mini once the WM has landed the restore (a same-tick
    /// request_inner_size lost to Muffin's async un-fullscreen — Ben
    /// needed TWO M presses). One keypress, two sequenced steps.
    mini_pending: Option<Instant>,
    /// style params the last CPU RasterJob carried — a change while
    /// the scope idles triggers a restyle-only job (see RasterStyle)
    raster_style_stamp: Option<RasterStyle>,
    /// a restyle job is in flight: keep the redraw loop ticking until
    /// its frame publishes (the idle early-out would otherwise strand
    /// the freshly composited frame in the worker's mailbox)
    raster_restyle_pending: Option<u64>,
    raster_generation: u64,
    scope_focus_id: Option<egui::Id>,
    /// the open context menu (menu.rs): a card in the full window, a
    /// sheet over the mini. None = closed. While it is open the mini
    /// settle never re-squares or snaps: the window moving under an
    /// open menu was Ben's "right click glitches out a ton".
    pub(crate) menu: Option<crate::menu::MenuState>,
    /// what egui decided a mini press was; acted on after the frame,
    /// where the window is in reach
    mini_gesture: Option<crate::menu::PressOwner>,
    /// cached _NET_WORKAREA (x, y, w, h) + when it was queried — the
    /// settle path reads this instead of shelling out to xprop every
    /// tick (a moved panel is rare; 30 s staleness is fine)
    workarea_cache: Option<((i32, i32, i32, i32), Instant)>,
    /// a WM move/resize drag of the mini is live — while set, defer the
    /// square-enforcing request_inner_size so it can't fight the drag
    mini_drag_active: bool,
    /// Sway's border on the mini, taken off while it is the mini (started
    /// on the first visit; None away from Sway)
    sway_border: Option<crate::sway_border::SwayBorder>,
    /// the mini's frame is lit until then and fades after (entering the
    /// mini, the end of a move or a resize)
    mini_lit_until: Option<Instant>,
    /// a move or a resize of the mini began then. Sway takes the pointer
    /// away for the length of it (a leave at its start) and gives it back
    /// at its end (an enter), so the frame stays full until that enter
    mini_held: Option<Instant>,
    /// set when set_mini_mode enters mini; a 400 ms grace during which
    /// the Resized burst we caused ourselves must NOT be read as a
    /// user corner-drag skew (would schedule a spurious re-square)
    mini_entering: Option<Instant>,
    /// external now-playing signature (title|artist of the linked
    /// player) — flashes the corner overlay on change (v3 watcher law)
    last_external_signature: Option<String>,
    last_external_transport_bus: Option<String>,
    /// the external player the rail last drew (status, title, art): a
    /// change repaints the chrome while the scope sleeps
    last_rail_player: Option<crate::mpris_client::ExternalPlayer>,
    cursor_position: (f64, f64),
    /// pointer over the scope widget last frame (egui occlusion-aware:
    /// false under chrome, panels, or floating dialogs) — the wheel
    /// gate. `wants_pointer_input()` was WRONG here: the CentralPanel
    /// counts as an egui area, so it was true over the bare scope and
    /// silently killed every scope-wheel behavior (found live by the
    /// compose-retune receipt; gain/dolly/mini-resize wheels rode the
    /// same dead branch).
    scope_hovered: bool,
    /// the resize-hint cursor WE forced (bypasses egui_winit's cache,
    /// which therefore can't restore it — we must). None = egui owns
    /// the cursor. BUGLOG #19.
    forced_cursor: Option<winit::window::CursorIcon>,
    /// the Konami visitor swim (verbatim v3 turtle)
    visitor_started: Option<Instant>,
    pub(crate) exporting: bool,
    pub(crate) export_results:
        Option<mpsc::Receiver<Result<std::path::PathBuf, String>>>,
    mpris: Option<crate::mpris::MprisHandle>,
    /// the MPRIS *client*: other players, watched and driven
    pub(crate) mpris_client:
        Option<crate::mpris_client::MprisClientHandle>,
    /// last own-track desktop-notification id (replaced, not stacked)
    notification_id: u32,
    /// the control socket (None headless / when the bind failed)
    control: Option<crate::control::ControlHandle>,
    /// a deferred snapshot/clip reply: the export runs on a thread, so
    /// the control reply is held until its result lands. (kind, sender)
    control_export_reply:
        Option<(&'static str, mpsc::Sender<serde_json::Value>)>,

    // quiet law state
    quiet_frame_count: u32,
    /// The scope's size at the last frame, in physical pixels: a
    /// sleeping scope is woken when it changes.
    last_scope_px: (u32, u32),
    fade_out_frames_remaining: u32,
    render_loop_active: bool,

    // pacing + receipts
    monitor_hz: f64,
    next_frame_due: Option<Instant>,
    next_frame_anchor: Option<Instant>,
    pub(crate) chrome_dirty: bool,
    last_frame_time: Option<Instant>,
    pub(crate) started: Instant,
    /// a sub-1 s transition was requested and awaits the
    /// photosensitivity prompt (holds the value the user asked for;
    /// the applied setting stays pinned at 1.0 s meanwhile)
    pub(crate) epilepsy_prompt: Option<f64>,
    /// appearance undo/redo (Ben: "remembers last 5 choices") — each
    /// entry is the Custom-appearance state BEFORE a gesture; drags
    /// coalesce via `appearance_last_push`
    pub(crate) appearance_undo: Vec<AppearanceState>,
    pub(crate) appearance_redo: Vec<AppearanceState>,
    pub(crate) appearance_last_push: Option<Instant>,
    /// track-mode cycle: which color slot the beam is resting on
    pub(crate) cycle_song_index: usize,
    /// a song-change crossfade is in flight since this instant (the
    /// sweep from the previous slot takes beam_cycle_seconds)
    pub(crate) cycle_song_fade: Option<Instant>,
    fps_frames: u32,
    fps_window_start: Instant,
    pub last_fps: f64,
    /// rolling frame-work times (ms) while advancing — p99 source
    work_ms_ring: [f32; 240],
    work_ms_count: usize,
    last_work_ms: f32,
    /// redraw gaps > 1.5× the pacing period while actively rendering
    dropped_frames: u32,
    last_segment_count: usize,
    /// segments accumulated over the current fps window → seg/s (the
    /// per-frame count is misleading: 384 kHz reconstruction arrives
    /// in ~8k bursts every ~21 ms with zeros between — measured)
    segments_window: usize,
    segments_per_second: f64,
    pub(crate) capture_on: bool,
    pub(crate) beam_source: BeamSource,
    /// a signal moves the beam: capture or a playing file, not asleep
    /// (the chrome hides only then, design 3.2)
    pub(crate) signal_live: bool,
    /// when the pointer last moved inside the window
    pub(crate) chrome_motion: Instant,
    /// the strip's and the rail's opacity, and when it was last stepped
    pub(crate) chrome_opacity: f32,
    pub(crate) chrome_tick: Option<Instant>,
    /// the pointer is hidden with the chrome (design 3.2)
    cursor_hidden: bool,
}

impl Shell {
    pub fn new(args: ShellArgs) -> Result<Shell, String> {
        let (settings, load_status) =
            Settings::load_with_status(&default_path());
        // A malformed settings file is moved aside, never clobbered —
        // tell the user instead of silently resetting to defaults.
        let initial_status = match &load_status {
            LoadStatus::Malformed { backup: Some(backup) } => {
                let line = format!(
                    "settings unreadable — defaults loaded, old file kept at {}",
                    backup.display());
                eprintln!("phosphor: {line}");
                line
            }
            LoadStatus::Malformed { backup: None } => {
                let line = "settings unreadable — defaults loaded"
                    .to_string();
                eprintln!("phosphor: {line}");
                line
            }
            _ => String::new(),
        };

        let (event_sender, audio_events) = mpsc::channel();
        let engine = AudioEngine::spawn(settings.scope_sample_rate,
                                        event_sender)?;
        // Every launch sweeps stale vacuum artifacts — atexit does not
        // survive kill -9 (v3 law).
        let swept = engine.sweep_stale_vacuum();
        if swept > 0 {
            eprintln!("phosphor: swept {swept} stale vacuum sink(s)");
        }

        let computer = build_computer(&settings, settings.scope_sample_rate)
            .map_err(|(_, message)| message)?;
        let initial_gain = settings.gain;
        let track_notifications = settings.track_notifications;
        let renderer_choice = if settings.renderer == "cairo" {
            RendererChoice::Cpu
        } else {
            RendererChoice::Gpu
        };

        Ok(Shell {
            args,
            settings,
            engine,
            audio_events,
            computer,
            renderer_choice,
            graphics: None,
            caps: crate::caps::Caps::NONE,
            float: None,
            float_wake: None,
            float_last_tick: None,
            float_ui: None,
            covered_wake: None,
            scope_rect: egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0), egui::vec2(980.0, 640.0)),
            actions: Vec::new(),
            target_cache: Vec::new(),
            launch_at: None,
            settings_panel_open: false,
            manual_open: false,
            mix_panel_open: false,
            drawers_were: (false, false),
            right_shows_manual: false,
            keys_card_open: false,
            mix_selection: Default::default(),
            active_palette: crate::theme::palette("blossom"),
            // a startup note (the unreadable-settings warning) holds at
            // full strength for its first 3 s, so it is still there
            // when the window maps, then fades like any toast
            toast: (!initial_status.is_empty()).then(|| (
                initial_status,
                Instant::now() + std::time::Duration::from_secs(3))),
            kit_editor: None,
            postcard_dialog: None,
            cover_texture: None,
            overlay_art: None,
            rail_art: None,
            player: Default::default(),
            file_dialog: None,
            konami_progress: 0,
            camera_yaw: 0.0,
            camera_pitch: 0.0,
            camera_dolly: 3.2,
            orbit_last_interaction: Instant::now(),
            composing: false,
            compose_drawing: false,
            compose_stroke: Vec::new(),
            compose_loop_points: None,
            compose_retune_due: None,
            effective_gain: initial_gain,
            auto_gain_peak: 0.0,
            grid_gain: initial_gain,
            is_mini: false,
            is_fullscreen: false,
            normal_geometry: None,
            mini_settle: None,
            app_vacuum: None,
            ctrl_down: false,
            quit_requested: false,
            text_focus_ids: std::collections::HashSet::new(),
            mini_resquare: None,
            mini_resize_axis: None,
            geometry_goal: None,
            mini_pending: None,
            raster_style_stamp: None,
            raster_restyle_pending: None,
            raster_generation: 0,
            scope_focus_id: None,
            menu: None,
            mini_gesture: None,
            workarea_cache: None,
            mini_drag_active: false,
            sway_border: None,
            mini_lit_until: None,
            mini_held: None,
            mini_entering: None,
            last_external_signature: None,
            last_external_transport_bus: None,
            last_rail_player: None,
            cursor_position: (0.0, 0.0),
            scope_hovered: false,
            forced_cursor: None,
            visitor_started: None,
            exporting: false,
            export_results: None,
            mpris: crate::mpris::spawn(),
            mpris_client: crate::mpris_client::spawn(track_notifications),
            notification_id: 0,
            // the control socket is bound in run() once the event loop
            // (and its wake proxy) exist
            control: None,
            control_export_reply: None,
            quiet_frame_count: 0,
            last_scope_px: (0, 0),
            fade_out_frames_remaining: FADE_OUT_FRAMES,
            render_loop_active: true,
            monitor_hz: 0.0,
            next_frame_due: None,
            next_frame_anchor: None,
            chrome_dirty: true,
            last_frame_time: None,
            started: Instant::now(),
            epilepsy_prompt: None,
            appearance_undo: Vec::new(),
            appearance_redo: Vec::new(),
            appearance_last_push: None,
            cycle_song_index: 0,
            cycle_song_fade: None,
            fps_frames: 0,
            fps_window_start: Instant::now(),
            last_fps: 0.0,
            work_ms_ring: [0.0; 240],
            work_ms_count: 0,
            last_work_ms: 0.0,
            dropped_frames: 0,
            last_segment_count: 0,
            segments_window: 0,
            segments_per_second: 0.0,
            capture_on: false,
            beam_source: BeamSource::Silent,
            signal_live: false,
            chrome_motion: Instant::now(),
            chrome_opacity: 1.0,
            chrome_tick: None,
            cursor_hidden: false,
        })
    }

    fn init_graphics(&mut self, event_loop: &ActiveEventLoop) {
        #[allow(unused_imports)]
        use winit::platform::x11::WindowAttributesExtX11;
        let mut attributes = Window::default_attributes()
            .with_title("Phosphor")
            // WM_CLASS "phosphor" — the .desktop StartupWMClass match
            // (v3 did this via GLib.set_prgname)
            .with_name("phosphor", "phosphor")
            .with_transparent(true)
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.settings.window_width.max(320) as f64,
                self.settings.window_height.max(240) as f64,
            ));
        // the 4-panel scope icon (embedded, decoded once)
        if let Some(icon) = load_window_icon() {
            attributes = attributes.with_window_icon(Some(icon));
        }
        // restore the remembered window position (v3 law)
        if let (Some(x), Some(y)) =
            (self.settings.window_x, self.settings.window_y)
        {
            attributes = attributes.with_position(
                winit::dpi::PhysicalPosition::new(x as i32, y as i32));
        }
        geom_log!("launch: want pos {:?},{:?} size {}x{}",
                  self.settings.window_x, self.settings.window_y,
                  self.settings.window_width.max(320),
                  self.settings.window_height.max(240));
        let window = std::sync::Arc::new(
            event_loop.create_window(attributes).expect("window"));
        geom_log!("launch: created at outer {:?} inner {:?}",
                  window.outer_position().ok(), window.inner_size());
        self.launch_at = Some(Instant::now());
        self.caps = crate::caps::Caps::detect(&window);
        geom_log!("launch: {:?}", self.caps);
        // the launch restore obeys the convergence law too: a one-shot
        // with_position loses to a WM placing windows under load. The
        // goal is position-only — size rides the create request (and
        // goal sizes are PHYSICAL; the attribute was logical, so on
        // HiDPI a size goal here would fight the scale factor).
        // Only where the app can place its window: a position goal can
        // never settle on Wayland, it would re-apply for its whole 5 s.
        if self.caps.can_position
            && let (Some(x), Some(y)) =
                (self.settings.window_x, self.settings.window_y)
        {
            self.geometry_goal = Some(GeometryGoal {
                size: window.inner_size(),
                position: Some(winit::dpi::PhysicalPosition::new(
                    x as i32, y as i32)),
                deadline: Instant::now() + Duration::from_secs(5),
                response_deadline: None,
                last_apply: Instant::now(),
                settled_since: None,
            });
        }

        // Vulkan alone first. A GL backend in the same instance rebinds
        // its EGL display to the wl_display of every surface made, and
        // tears the previous binding down at the next one: after a float
        // closed its own connection, the next create_surface locked a
        // freed display and hung the app (stage, 12-07). Every backend
        // only when Vulkan has no adapter for this window.
        let pick = |instance: &wgpu::Instance| {
            let surface = instance.create_surface(window.clone()).ok()?;
            let adapter = pollster::block_on(instance.request_adapter(
                &wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: Some(&surface),
                    ..Default::default()
                })).ok()?;
            Some((surface, adapter))
        };
        let vulkan = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let (instance, surface, adapter) = match pick(&vulkan) {
            Some((surface, adapter)) => (vulkan, surface, adapter),
            None => {
                drop(vulkan);
                let any = wgpu::Instance::default();
                let (surface, adapter) = pick(&any).expect("adapter");
                (any, surface, adapter)
            }
        };
        // GPU timestamps for the nerd HUD, when the adapter has them
        // (RADV does) — a missing feature just means gpu_ms reads None.
        let timestamp_features = adapter.features()
            & wgpu::Features::TIMESTAMP_QUERY;
        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("phosphor live"),
                required_features: timestamp_features,
                ..Default::default()
            }))
            .expect("device");

        let capabilities = surface.get_capabilities(&adapter);
        // Mailbox-first (the spike's ~1000 fps receipt), then whatever
        // the surface offers. PreMultiplied-first for glass.
        let present_mode = if capabilities.present_modes
            .contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if capabilities.present_modes
            .contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::Fifo
        };
        let alpha_mode = [wgpu::CompositeAlphaMode::PreMultiplied,
                          wgpu::CompositeAlphaMode::PostMultiplied,
                          wgpu::CompositeAlphaMode::Inherit]
            .into_iter()
            .find(|mode| capabilities.alpha_modes.contains(mode))
            .unwrap_or(wgpu::CompositeAlphaMode::Opaque);

        let size = window.inner_size();
        // Prefer a NON-sRGB surface: the composite shader encodes its
        // own gamma; formats[0] on RADV is typically Bgra8UnormSrgb
        // and double-encoding washed the live beam (wave-2.5 root #3).
        // It must also be a format this device can render. Sway's
        // Wayland surface offers
        // Rgba16Unorm first on RADV; taking it made egui build its
        // pipeline against a 16-bit-norm target, which needs the
        // TEXTURE_FORMAT_16BIT_NORM device feature we never request —
        // so create_render_pipeline panicked and the window vanished
        // mid-session (Ben's "disappears for no reason", BUGLOG #21).
        // Greenhouse had been papering over it by forcing an X11
        // bridge, whose winit xkb path then double-freed the keymap.
        // Filter to formats this device can actually render, and only
        // widen if we ask for the matching feature.
        let surface_format = select_surface_format(&capabilities.formats, device.features());
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let egui_ctx = egui::Context::default();
        // The type system (regalia wave): IBM Plex Sans for prose —
        // egui's default Ubuntu-Light was the "text hard to read"
        // culprit (a thin face at small sizes) — JetBrains Mono for
        // DATA (the skill's mono rule), a Medium family for headings,
        // and the Phosphor icon font for glyphs (no raw-unicode tofu).
        egui_ctx.set_fonts(phosphor_fonts());
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(), egui::ViewportId::ROOT, &window, None,
            None, None);
        let egui_renderer = egui_wgpu::Renderer::new(
            &device, config.format,
            egui_wgpu::RendererOptions::default());

        let scope_gpu = match self.renderer_choice {
            RendererChoice::Gpu => Some(
                GpuRenderer::new_for_surface(
                    &adapter, device.clone(), queue.clone(),
                    config.width, config.height,
                    self.settings.gl_supersample, config.format)
                    .expect("scope renderer")),
            RendererChoice::Cpu => None,
        };
        let scope_cpu = match self.renderer_choice {
            RendererChoice::Cpu => Some(CpuScope::fresh()),
            RendererChoice::Gpu => None,
        };

        let mut graphics = Graphics {
            window, surface, instance, adapter, device, queue, config,
            egui_ctx, egui_state, egui_renderer, scope_gpu, scope_cpu,
            presented_size: None,
        };
        self.apply_render_settings(&mut graphics);
        self.graphics = Some(graphics);

        // v3 starts scoping on launch: saved target, else the default
        // monitor. A file argument opens like the file dialog would.
        self.refresh_target_cache();
        if let Some(path) = self.args.play_path.take() {
            self.play_file(&path, true);
        } else {
            self.start_capture_from_settings();
        }
        if self.args.visitor {
            self.begin_visitor(); // you know why
        }
        if self.args.mini || self.settings.start_in_mini {
            self.actions.push(UiAction::MiniToggle);
        }
    }

    /// Drain chrome intents (frame() calls this with graphics free).
    fn drain_actions(&mut self, graphics: &mut Graphics) {
        let actions = std::mem::take(&mut self.actions);
        // menu rows mirror live state (FPS squares, pause label,
        // capture label) — any processed action repaints an open
        // popup (damage pacing, BUGLOG #18)
        for action in actions {
            match action {
                UiAction::CaptureOn => {
                    if self.player.playing.is_some() {
                        // v3 law (phosphor.py capture-toggle): while a
                        // track is loaded the toggle is PLAY/PAUSE —
                        // Space muscle memory. Starting device capture
                        // over the playing track double-feeds the ring
                        // (found live: the Attack Vector receipt drew
                        // both streams at once).
                        let paused = !self.player.paused;
                        if !paused && self.capture_on {
                            // resuming the track takes the beam back:
                            // capture stops first, or both would feed
                            // the ring at once (the double-feed law,
                            // now symmetric with target-pick)
                            self.engine.stop_capture();
                            self.capture_on = false;
                        }
                        self.engine.set_playback_paused(paused);
                        self.player.paused = paused;
                        self.set_mpris_status(
                            if paused { "Paused" } else { "Playing" });
                        self.sync_beam_source(None);
                        self.wake_render_loop();
                        continue;
                    }
                    // starting capture leaves compose; the new stream
                    // replaces the loop, no explicit stop (v3 law)
                    self.exit_compose(false);
                    self.start_capture_from_settings();
                }
                UiAction::ScopeLive => {
                    // The LIVE lamp means the live signal. With a
                    // track loaded it pauses the track and scopes the
                    // saved target, the way a source pick does; play
                    // on the rail takes the beam back. Space keeps
                    // the v3 play/pause law (CaptureOn above). Before
                    // this the lamp ran CaptureOn, so with a track
                    // loaded a click on LIVE played the track and the
                    // lamp stayed dark (seen on the stage).
                    if self.engine.is_playing_file() && !self.player.paused
                    {
                        self.engine.set_playback_paused(true);
                        self.player.paused = true;
                        self.set_mpris_status("Paused");
                    }
                    self.exit_compose(false);
                    self.start_capture_from_settings();
                    self.wake_render_loop();
                }
                UiAction::CaptureOff => {
                    self.engine.stop_capture();
                    self.capture_on = false;
                    self.sync_beam_source(None);
                    self.wake_render_loop();
                }
                UiAction::TargetPicked(combo_id) => {
                    // every pick is remembered here, whoever made it:
                    // `ctl target` used to start the capture without
                    // recording it, so the next LIVE press went back to
                    // the old source (seen on the stage: picked a
                    // monitor by ctl, opened a track, pressed LIVE, and
                    // the chip read the default output again)
                    self.settings.target_id = Some(combo_id.clone());
                    // switching away restores the sound (v3 law)
                    self.engine.vacuum_release();
                    if self.composing {
                        // picking a target while composing only
                        // records it — the loop keeps playing (v3)
                        continue;
                    }
                    // A pick is an explicit "scope this": the playing
                    // track PAUSES (not stops — Space brings it back)
                    // and capture starts even from idle. The old guard
                    // read is_playing_file() AFTER stopping playback,
                    // so it was always false → nothing started, the
                    // fade completed, and the scope froze black with
                    // the combo still claiming the old source.
                    if self.engine.is_playing_file() && !self.player.paused
                    {
                        self.engine.set_playback_paused(true);
                        self.player.paused = true;
                        self.set_mpris_status("Paused");
                    }
                    if self.engine.start_capture(&combo_id) {
                        self.capture_on = true;
                        self.sync_beam_source(Some(combo_id));
                    } else {
                        self.capture_on = false;
                        self.toast_now(format!(
                            "couldn't scope {combo_id} — see terminal"));
                        self.sync_beam_source(None);
                    }
                    // ALWAYS wake: even a failed start must repaint so
                    // the scope shows its labeled state, never a
                    // frozen stale frame
                    self.wake_render_loop();
                }
                UiAction::StartMix(combo_ids) => {
                    self.engine.vacuum_release();
                    if self.composing {
                        continue;
                    }
                    if self.engine.is_playing_file()
                        && !self.player.paused
                    {
                        self.engine.set_playback_paused(true);
                        self.player.paused = true;
                        self.set_mpris_status("Paused");
                    }
                    let connected =
                        self.engine.start_capture_mix(&combo_ids);
                    if connected > 0 {
                        self.capture_on = true;
                        self.beam_source = BeamSource::Mix {
                            combo_ids: combo_ids.clone(),
                        };
                        self.toast_now(format!(
                            "mixing {connected} light streams"));
                    } else {
                        self.capture_on = false;
                        self.sync_beam_source(None);
                        self.toast_now(String::from(
                            "no running app streams matched — are \
                             they playing right now?"));
                    }
                    self.wake_render_loop();
                }
                UiAction::RefreshTargets => {
                    self.refresh_target_cache();
                }
                UiAction::KitChanged => {
                    // rebuild the computer so the kit chain re-applies
                    // (state zeroed on configure — the kit parity law)
                    let rate = self.settings.scope_sample_rate;
                    if let Ok(computer) =
                        crate::render::build_computer(&self.settings, rate)
                    {
                        self.computer = computer;
                        self.push_camera();
                    }
                    // a broken kit renders plain, never silently: the
                    // user just picked it — say so (audit: the CLI
                    // path warns on stderr, the GUI needs a toast)
                    if self.settings.kit_enabled
                        && let Some(path) = &self.settings.kit_path
                        && let Err(error) = phosphor_proto::phoskit::load(
                            std::path::Path::new(path))
                    {
                        self.toast_now(format!("kit ignored: {error}"));
                    }
                    self.settings.save(&default_path()).ok();
                }
                UiAction::ModeChanged => {
                    if let Ok(mode) = self.settings.display_mode
                        .parse::<phosphor_dsp::Mode>()
                    {
                        self.computer.mode = mode;
                    }
                    self.settings.save(&default_path()).ok();
                }
                UiAction::SignalTuning => {
                    self.computer.beam_energy = self.settings.beam_energy;
                    if self.settings.auto_gain {
                        // re-measure from the next sound (v3 law);
                        // the glide picks up from wherever it was
                        self.auto_gain_peak = 0.0;
                    } else {
                        self.effective_gain = self.settings.gain;
                        self.computer.gain = self.settings.gain;
                    }
                }
                UiAction::RenderTuning => {
                    self.apply_render_settings(graphics);
                }
                UiAction::RendererChanged => {
                    self.rebuild_scope_renderers(graphics);
                }
                UiAction::ScopeRateChanged => {
                    let rate = self.settings.scope_sample_rate;
                    self.engine.configure_sample_rate(rate);
                    self.computer.set_sample_rate(rate, 1);
                    if self.capture_on {
                        // v3: rate takes effect by restarting the stream
                        self.start_capture_from_settings();
                    }
                }
                UiAction::SaveSettings => {
                    self.settings.save(&default_path()).ok();
                }
                action @ (UiAction::SaveSnapshot | UiAction::SaveClip) => {
                    if self.exporting {
                        self.toast_now("export already running");
                        continue;
                    }
                    let snapshot = matches!(action, UiAction::SaveSnapshot);
                    let seconds = if snapshot { 1.5 } else { 10.0 };
                    let history = self.engine.copy_history(seconds);
                    let mut settings = self.settings.clone();
                    let rate = self.settings.scope_sample_rate;
                    // cycle origin so exports are WYSIWYG: the clip
                    // re-lives the last N seconds of color, the
                    // snapshot lands on the color on screen right now.
                    // Track mode: the color rests between songs — the
                    // export FREEZES on the current interpolated color
                    // (collapse the clone to a one-color cycle).
                    if settings.beam_cycle_mode == "track"
                        && beam_cycle_animating(&settings)
                    {
                        settings.custom_beam_color =
                            cycle_beam_color_phase(
                                &settings, self.beam_cycle_phase());
                        settings.beam_cycle_count = 1;
                    }
                    let cycle_t0 = self.started.elapsed().as_secs_f64()
                        - if snapshot { 0.0 } else { seconds as f64 };
                    let (sender, receiver) = mpsc::channel();
                    self.export_results = Some(receiver);
                    self.exporting = true;
                    self.toast_now(if snapshot {
                        "rendering snapshot…"
                    } else {
                        "rendering clip…"
                    });
                    let wake = self.float_wake.clone();
                    std::thread::spawn(move || {
                        let result = if snapshot {
                            crate::exports::save_snapshot(
                                history, settings, rate, cycle_t0)
                        } else {
                            crate::exports::save_clip(
                                history, settings, rate, cycle_t0)
                        };
                        let _ = sender.send(result);
                        // The loop sleeps when nothing is playing.
                        // Without a wake the file landed and nobody
                        // collected it: no `saved …` toast, and `ctl
                        // snapshot` timed out with the PNG on disk
                        // (seen on the stage, REPRO second look).
                        if let Some(wake) = wake {
                            let _ = wake.send_event(());
                        }
                    });
                }
                UiAction::OpenFile => {
                    if self.file_dialog.is_none() {
                        let (sender, receiver) = mpsc::channel();
                        self.file_dialog = Some(receiver);
                        std::thread::spawn(move || {
                            let picked = rfd::FileDialog::new()
                                .set_title("Play audio file")
                                .add_filter(
                                    "Audio files",
                                    &["mp3", "flac", "ogg", "oga",
                                      "opus", "wav", "m4a", "aac",
                                      "wma", "aif", "aiff", "mka",
                                      "phos"])
                                .add_filter("All files", &["*"])
                                .pick_file();
                            let _ = sender.send(picked);
                        });
                    }
                }
                UiAction::PlayPath(path) => {
                    self.play_file(&path, false);
                }
                UiAction::PlayerPrevious => self.step_playlist(-1),
                UiAction::PlayerNext => self.step_playlist(1),
                UiAction::PlayerTogglePause => {
                    let paused = !self.player.paused;
                    if !paused && self.capture_on {
                        // resume takes the beam back from capture
                        // (double-feed law, same as the LIVE toggle)
                        self.engine.stop_capture();
                        self.capture_on = false;
                        self.sync_beam_source(None);
                    }
                    self.engine.set_playback_paused(paused);
                    self.player.paused = paused;
                    self.set_mpris_status(
                        if paused { "Paused" } else { "Playing" });
                    if !paused {
                        self.wake_render_loop();
                    }
                }
                UiAction::PlayerVacuumToggled => {
                    // reopen the pipeline seek-style at the current
                    // position, with/without the audible leg (v3 ⌀)
                    if let Some(path) = self.player.playing.clone() {
                        let position =
                            self.engine.playback_position_seconds();
                        let was_paused = self.player.paused;
                        self.engine.start_file(
                            &path, position, false,
                            self.settings.vacuum_enabled);
                        if was_paused {
                            self.engine.set_playback_paused(true);
                        }
                        self.queue_gapless_next();
                    }
                }
                UiAction::GaplessRequeue => self.queue_gapless_next(),
                UiAction::ComposeToggle => {
                    if self.composing {
                        self.exit_compose(true);
                    } else {
                        self.enter_compose();
                    }
                }
                UiAction::ExportDrawing => {
                    self.export_compose_drawing();
                }
                UiAction::MiniToggle => {
                    geom_log!("drain MiniToggle (is_mini={})", self.is_mini);
                    // a menu left open across the switch would wear the
                    // old mode's geometry — ask it to close first
                    self.menu = None;
                    // fullscreen → mini is ONE gesture, STAGED: leave
                    // fullscreen now, enter the mini once the WM has
                    // landed the restore (a same-tick shrink lost to
                    // the async un-fullscreen — Ben needed two M
                    // presses on Muffin). about_to_wait finishes it.
                    if !self.is_mini && self.is_fullscreen {
                        geom_log!("MiniToggle: staged un-fullscreen, \
                                   mini in 140ms");
                        self.is_fullscreen = false;
                        graphics.window.set_fullscreen(None);
                        self.mini_pending = Some(
                            Instant::now() + Duration::from_millis(140));
                    } else {
                        let enable = !self.is_mini;
                        self.set_mini_mode(enable, graphics);
                    }
                }
                UiAction::PinToggle => {
                    use crate::caps::Pin;
                    match self.caps.pin() {
                        Pin::Float => {
                            let on = self.float.is_none();
                            match self.set_float(on, graphics) {
                                // short: the window's own placard already
                                // says how to bring it back
                                Ok(true) => self.toast_now("Floating over games."),
                                Ok(false) => self.toast_now("Float off."),
                                Err(why) => self.toast_now(why),
                            }
                        }
                        Pin::Refused(why) => self.toast_now(why),
                        Pin::Stack => {
                            self.settings.pinned = !self.settings.pinned;
                            self.apply_window_level(graphics);
                        }
                    }
                }
                UiAction::FullscreenToggle => {
                    // same courtesy as MiniToggle: no menu survives a
                    // mode switch with stale geometry
                    self.menu = None;
                    self.is_fullscreen = !self.is_fullscreen;
                    if self.is_fullscreen {
                        // design 3.2: entering says how to leave, once
                        self.toast_now("Esc leaves");
                        // bank the real normal geometry NOW — if M
                        // enters mini from fullscreen, this (not the
                        // fullscreen dims) is what mini-leave restores
                        if !self.is_mini {
                            self.normal_geometry = Some((
                                graphics.window.inner_size(),
                                graphics.window.outer_position().ok(),
                            ));
                            geom_log!("fullscreen-in: banked {:?}",
                                      self.normal_geometry);
                        }
                    } else {
                        // plain F11 out: the WM restores geometry
                        // itself — a stale bank would fight it later
                        geom_log!("fullscreen-out: bank dropped");
                        self.normal_geometry = None;
                    }
                    graphics.window.set_fullscreen(
                        if self.is_fullscreen {
                            Some(winit::window::Fullscreen::Borderless(None))
                        } else {
                            None
                        });
                    // a stale mini resize-hint cursor must not ride
                    // into the new mode (BUGLOG #19)
                    graphics.window.set_cursor(
                        winit::window::CursorIcon::Default);
                    self.forced_cursor = None;
                }
                UiAction::MiniSizePreset(size) => {
                    self.settings.mini_size = size.clamp(140, 1000);
                    if self.is_mini {
                        self.chrome_dirty = true;
                        graphics.request_size(
                            winit::dpi::PhysicalSize::new(
                                self.settings.mini_size as u32,
                                self.settings.mini_size as u32));
                    }
                }
                UiAction::FloatTuning { moved } => {
                    let place = self.float_place();
                    if let Some(float) = self.float.as_mut() {
                        if moved {
                            float.set_place(place);
                        }
                        float.dirty = true;
                        self.next_frame_due = Some(Instant::now());
                    }
                }
                UiAction::OpenKitEditor => {
                    // seed from the current kit if one is loaded, else
                    // a single rotate stage
                    let stages = self.settings.kit_path.as_deref()
                        .and_then(|p| phosphor_proto::phoskit::load(
                            std::path::Path::new(p)).ok())
                        .map(|kit| (kit.name, kit.author, kit.stages))
                        .unwrap_or_else(|| (
                            "my kit".into(),
                            self.settings.postcard_credit.clone(),
                            vec![("rotate".into(),
                                  phosphor_proto::phoskit::default_params(
                                      "rotate"))]));
                    self.kit_editor = Some(crate::chrome::KitEditorState {
                        name: stages.0, author: stages.1, stages: stages.2,
                    });
                }
                UiAction::OpenPostcard => {
                    if let Some(path) = self.player.playing.clone() {
                        self.postcard_dialog =
                            Some(crate::chrome::PostcardState {
                                title: path.file_stem()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_default(),
                                credit: self.settings.postcard_credit.clone(),
                                source: path,
                            });
                    }
                }
                UiAction::Quit => {
                    self.quit_requested = true;
                }
                UiAction::VacuumApp(enable) => {
                    if enable {
                        let key = self.settings.target_id.clone()
                            .and_then(|id| id.strip_prefix("app:")
                                      .map(str::to_string));
                        if let Some(key) = key {
                            match self.engine.vacuum_route_app(&key) {
                                Ok(monitor_id) => {
                                    self.engine.start_capture(&monitor_id);
                                    self.capture_on = true;
                                    self.app_vacuum = Some(key.clone());
                                    self.sync_beam_source(
                                        Some(monitor_id));
                                    self.wake_render_loop();
                                    // say what the light state IS —
                                    // the ⌀ mystery, spelled out
                                    self.toast_now(format!(
                                        "{key} → vacuum: light only, \
                                         sound returns when released"));
                                }
                                Err(error) => {
                                    self.toast_now(
                                        format!("vacuum: {error}"));
                                }
                            }
                        }
                    } else if self.app_vacuum.take().is_some() {
                        // restore is sacred: stream home, then back to
                        // scoping the app itself
                        self.engine.vacuum_release();
                        if let Some(id) = self.settings.target_id.clone()
                            && self.engine.start_capture(&id)
                        {
                            self.capture_on = true;
                            self.sync_beam_source(Some(id));
                        } else {
                            self.sync_beam_source(None);
                        }
                        self.toast_now("vacuum released — sound restored");
                    }
                }
            }
        }

        // threaded file-dialog result
        if let Some(receiver) = &self.file_dialog
            && let Ok(result) = receiver.try_recv()
        {
            self.file_dialog = None;
            if let Some(path) = result {
                self.play_file(&path, true);
            }
        }
        self.service_seek_debounce();
    }

    /// Drain MPRIS commands and keep the shared state fresh.
    fn service_mpris(&mut self) {
        let Some(mpris) = &self.mpris else { return };
        // live position + step capability
        mpris.shared.position_micros.store(
            (self.engine.playback_position_seconds() * 1e6) as i64,
            std::sync::atomic::Ordering::Relaxed);
        mpris.shared.can_step.store(
            self.player.playlist.len() > 1,
            std::sync::atomic::Ordering::Relaxed);
        let mut commands = Vec::new();
        while let Ok(command) = mpris.commands.try_recv() {
            commands.push(command);
        }
        for command in commands {
            self.apply_external_command(command);
        }
    }

    /// The one code path every external controller (MPRIS media keys AND
    /// the control socket's transport verbs) funnels through — reuse,
    /// not fork.
    pub(crate) fn apply_external_command(
        &mut self, command: crate::mpris::MprisCommand) {
        use crate::mpris::MprisCommand;
        // Transport verbs follow THE BEAM — but only on an empty deck.
        // A loaded local track (playing OR paused) owns the transport:
        // v4.6.2 routed media keys to the scoped player even with a
        // track paused underneath, which made that track unreachable —
        // "no sound on local playback" (BUGLOG #17).
        if matches!(command,
                    MprisCommand::Next | MprisCommand::Previous
                    | MprisCommand::PlayPause | MprisCommand::Play
                    | MprisCommand::Pause)
            && let Some(external) = self.transport_external_player()
            && let Some(client) = &self.mpris_client
        {
            use crate::mpris_client::ClientCommand;
            let bus = external.bus_name;
            let _ = client.commands.send(match command {
                MprisCommand::Next => ClientCommand::Next(bus),
                MprisCommand::Previous => ClientCommand::Previous(bus),
                MprisCommand::Play => ClientCommand::Play(bus),
                MprisCommand::Pause => ClientCommand::Pause(bus),
                _ => ClientCommand::PlayPause(bus),
            });
            return;
        }
        let playing = self.player.playing.is_some();
        match command {
            MprisCommand::Next => {
                if playing { self.actions.push(UiAction::PlayerNext); }
            }
            MprisCommand::Previous => {
                if playing {
                    self.actions.push(UiAction::PlayerPrevious);
                }
            }
            MprisCommand::PlayPause => {
                if playing {
                    self.actions.push(UiAction::PlayerTogglePause);
                }
            }
            MprisCommand::Play => {
                if playing && self.player.paused {
                    self.actions.push(UiAction::PlayerTogglePause);
                }
            }
            MprisCommand::Pause => {
                if playing && !self.player.paused {
                    self.actions.push(UiAction::PlayerTogglePause);
                }
            }
            MprisCommand::Stop => {
                // v4 fix: Stop actually stops (v3 aliased Pause)
                self.engine.stop_playback();
                self.player.playing = None;
                self.player.duration = None;
                self.set_mpris_status("Stopped");
                self.sync_beam_source(None);
            }
            MprisCommand::SeekRelative(offset_micros) => {
                let target = (self.engine.playback_position_seconds()
                              + offset_micros as f64 / 1e6).max(0.0);
                self.player.seek_debounce =
                    Some((target, Instant::now()
                          - Duration::from_millis(250)));
            }
            MprisCommand::SetPosition(position_micros) => {
                let target = (position_micros as f64 / 1e6).max(0.0);
                self.player.seek_debounce =
                    Some((target, Instant::now()
                          - Duration::from_millis(250)));
            }
            MprisCommand::OpenUri(uri) => {
                let path = uri.strip_prefix("file://")
                    .unwrap_or(&uri).to_string();
                let path = std::path::PathBuf::from(path);
                if crate::player::is_audio_path(&path) && path.exists() {
                    self.actions.push(UiAction::PlayPath(path));
                }
            }
            MprisCommand::Raise => {
                if let Some(graphics) = &self.graphics {
                    graphics.window.focus_window();
                }
            }
            MprisCommand::SetVolume(volume) => {
                self.settings.playback_volume = volume as f32;
                self.engine.set_volume(
                    crate::player::cubic_volume(volume as f32));
            }
        }
    }

    /// Drain control-socket requests: apply each verb and reply. Sits
    /// beside service_mpris in the tick (woken by the proxy). Every
    /// error reply names its fix (station convention).
    fn service_control(&mut self) {
        use serde_json::json;
        let Some(control) = &self.control else { return };
        let mut requests = Vec::new();
        while let Ok(request) = control.requests.try_recv() {
            requests.push(request);
        }
        for request in requests {
            use crate::control::ControlVerb;
            let reply: serde_json::Value = match request.verb {
                ControlVerb::Transport(command) => {
                    self.apply_external_command(command);
                    json!({"status": "ok", "verb": "transport"})
                }
                ControlVerb::Mode(name) => {
                    match name.parse::<phosphor_dsp::Mode>() {
                        Ok(_) => {
                            self.settings.display_mode = name.clone();
                            self.actions.push(UiAction::ModeChanged);
                            json!({"status": "ok", "verb": "mode",
                                   "result": {"mode": name}})
                        }
                        Err(message) => json!({
                            "status": "error", "error": message,
                            "fix": format!("one of: {}",
                                phosphor_dsp::Mode::ALL
                                    .map(phosphor_dsp::Mode::name)
                                    .join(", ")),
                        }),
                    }
                }
                ControlVerb::Theme(name) => {
                    if crate::chrome::THEME_NAMES.contains(&name.as_str()) {
                        self.settings.theme_name = name.clone();
                        self.actions.push(UiAction::SaveSettings);
                        self.chrome_dirty = true;
                        json!({"status": "ok", "verb": "theme",
                               "result": {"theme": name}})
                    } else {
                        json!({
                            "status": "error",
                            "error": format!("unknown theme '{name}'"),
                            "fix": format!("one of: {}",
                                crate::chrome::THEME_NAMES.join(", ")),
                        })
                    }
                }
                ControlVerb::Gain { value, auto } => {
                    if auto {
                        self.settings.auto_gain = true;
                        self.auto_gain_peak = 0.0;
                    } else if let Some(value) = value {
                        let gain = (value as f32).clamp(crate::protocol::GAIN_MIN as f32, crate::protocol::GAIN_MAX as f32);
                        self.settings.gain = gain;
                        self.settings.auto_gain = false;
                        self.effective_gain = gain;
                        self.computer.gain = gain;
                    }
                    self.actions.push(UiAction::SaveSettings);
                    self.chrome_dirty = true;
                    json!({"status": "ok", "verb": "gain",
                           "result": {"setting": self.settings.gain,
                                      "effective": self.effective_gain,
                                      "auto": self.settings.auto_gain}})
                }
                ControlVerb::UiStyle(name) => {
                    if crate::theme::PALETTES.iter()
                        .any(|p| p.id == name)
                    {
                        self.settings.ui_style = name.clone();
                        self.actions.push(UiAction::SaveSettings);
                        self.chrome_dirty = true;
                        json!({"status": "ok", "verb": "ui",
                               "result": {"ui_style": name}})
                    } else {
                        let ids: Vec<&str> = crate::theme::PALETTES
                            .iter().map(|p| p.id).collect();
                        json!({
                            "status": "error",
                            "error": format!("unknown ui style '{name}'"),
                            "fix": format!("one of: {}", ids.join(", ")),
                        })
                    }
                }
                ControlVerb::Capture(on) => {
                    self.actions.push(if on {
                        UiAction::CaptureOn
                    } else {
                        UiAction::CaptureOff
                    });
                    json!({"status": "ok", "verb": "capture",
                           "result": {"on": on}})
                }
                ControlVerb::Target(id) => {
                    // checked against the graph as it is now: an id that
                    // names nothing used to answer ok and start nothing
                    match target_ask(&id, |one| self.engine.resolves(one)) {
                        Ok(TargetAsk::Mix(members)) => {
                            self.actions.push(UiAction::StartMix(members));
                            json!({"status": "ok", "verb": "target",
                                   "result": {"id": id}})
                        }
                        Ok(TargetAsk::One) => {
                            self.actions.push(
                                UiAction::TargetPicked(id.clone()));
                            json!({"status": "ok", "verb": "target",
                                   "result": {"id": id}})
                        }
                        Err(why) => {
                            let ids: Vec<String> = self.engine.targets()
                                .iter().map(|target| target.combo_id())
                                .collect();
                            json!({"status": "error", "verb": "target",
                                   "error": why,
                                   "fix": format!("one of: {}", ids.join(", "))})
                        }
                    }
                }
                ControlVerb::Raise => {
                    if let Some(graphics) = &self.graphics {
                        graphics.window.set_minimized(false);
                        graphics.window.focus_window();
                        // status stays ok: a second launch forwards
                        // here and must not start another instance.
                        // The result says what really happened.
                        if self.caps.can_focus {
                            json!({"status": "ok", "verb": "raise",
                                   "result": {"raised": true}})
                        } else {
                            json!({"status": "ok", "verb": "raise",
                                   "result": {
                                       "raised": false,
                                       "reason": "this window system does not let an app raise or focus its own window",
                                       "fix": "focus it from the compositor, for sway: swaymsg '[app_id=phosphor] focus'",
                                   }})
                        }
                    } else {
                        json!({
                            "status": "error",
                            "error": "no window to raise yet",
                            "fix": "retry once the GUI has mapped",
                        })
                    }
                }
                ControlVerb::Open(path) => {
                    let path = std::path::PathBuf::from(
                        path.strip_prefix("file://").unwrap_or(&path));
                    if crate::player::is_audio_path(&path) && path.exists()
                    {
                        self.actions.push(UiAction::PlayPath(path.clone()));
                        if let Some(graphics) = &self.graphics {
                            graphics.window.set_minimized(false);
                            graphics.window.focus_window();
                        }
                        json!({"status": "ok", "verb": "open",
                               "result": {"path": path.to_string_lossy()}})
                    } else {
                        json!({
                            "status": "error",
                            "error": format!(
                                "not a playable audio file: {}",
                                path.display()),
                            "fix": "give an existing wav/flac/mp3/ogg/\
                                    m4a/opus/phos path",
                        })
                    }
                }
                verb @ (ControlVerb::Snapshot | ControlVerb::Clip) => {
                    let (kind, action) =
                        if matches!(verb, ControlVerb::Snapshot) {
                            ("snapshot", UiAction::SaveSnapshot)
                        } else {
                            ("clip", UiAction::SaveClip)
                        };
                    if self.exporting {
                        json!({
                            "status": "error",
                            "error": "export already running",
                            "fix": "wait for the current export",
                        })
                    } else {
                        self.actions.push(action);
                        // reply is deferred until the export thread lands
                        self.control_export_reply =
                            Some((kind, request.reply));
                        continue;
                    }
                }
                ControlVerb::Float(op) => self.control_float(op),
                ControlVerb::Quit => {
                    // reply first, THEN ask to quit
                    let _ = request.reply.send(
                        json!({"status": "ok", "verb": "quit"}));
                    self.actions.push(UiAction::Quit);
                    continue;
                }
            };
            let _ = request.reply.send(reply);
            // keep the served status consistent with the ack we just
            // sent: a follow-up `status` on a fresh connection must not
            // race the end-of-tick refresh and read the stale frame.
            self.update_control_snapshot();
        }
    }

    /// Refresh the status snapshot the control socket serves (cheap;
    /// once per tick). `status` replies read this instantly, no wake.
    fn update_control_snapshot(&self) {
        // keep the client's notification gate current (atomic, cheap)
        if let Some(client) = &self.mpris_client {
            client.notify_enabled.store(
                self.settings.track_notifications,
                std::sync::atomic::Ordering::Relaxed);
        }
        let Some(control) = &self.control else { return };
        let metadata = self.engine.current_track_metadata()
            .unwrap_or_default();
        let snapshot = crate::control::StatusSnapshot {
            running: true,
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            mode: self.settings.display_mode.clone(),
            theme: self.settings.theme_name.clone(),
            ui_style: self.settings.ui_style.clone(),
            capture: crate::control::CaptureStatus {
                on: self.capture_on,
                target_id: self.settings.target_id.clone(),
            },
            source: self.beam_source.status(),
            player: crate::control::PlayerStatus {
                track: self.player.playing.as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                title: metadata.title,
                artist: metadata.artist,
                position_seconds: self.engine.playback_position_seconds(),
                duration_seconds: self.player.duration,
                paused: self.player.paused,
            },
            volume: self.settings.playback_volume,
            gain: crate::control::GainStatus {
                setting: self.settings.gain,
                effective: self.effective_gain,
                auto: self.settings.auto_gain,
            },
            camera: crate::control::CameraStatus {
                yaw: self.camera_yaw,
                pitch: self.camera_pitch,
                dolly: self.camera_dolly,
            },
            kit: crate::control::KitStatus {
                enabled: self.settings.kit_enabled,
                path: self.settings.kit_path.clone(),
            },
            window: crate::control::WindowStatus {
                mini: self.is_mini,
                fullscreen: self.is_fullscreen,
                sway_border_off: self.sway_border.as_ref()
                    .is_some_and(crate::sway_border::SwayBorder::hidden),
            },
            vacuum: crate::control::VacuumStatus {
                file: self.settings.vacuum_enabled,
                app: self.app_vacuum.clone(),
            },
            quiet: crate::control::QuietStatus {
                render_active: self.render_loop_active,
            },
            fps: self.last_fps,
            beam_cycle: beam_cycle_animating(&self.settings)
                .then(|| crate::control::BeamCycleStatus {
                    colors: self.settings.beam_cycle_count,
                    seconds: self.settings.beam_cycle_seconds,
                    mode: self.settings.beam_cycle_mode.clone(),
                    current: cycle_beam_color_phase(
                        &self.settings, self.beam_cycle_phase()),
                }),
        };
        *control.shared.status.lock().unwrap() = snapshot;
    }

    pub(crate) fn set_mpris_status(&self, status: &'static str) {
        if let Some(mpris) = &self.mpris {
            *mpris.shared.status.lock().unwrap() = status;
            let _ = mpris.notify.send(
                crate::mpris::MprisNotify::StatusChanged);
        }
    }

    pub(crate) fn mpris_track_changed(&self) {
        let Some(mpris) = &self.mpris else { return };
        let metadata = self.engine.current_track_metadata()
            .unwrap_or_default();
        *mpris.shared.track.lock().unwrap() = crate::mpris::MprisTrack {
            path: self.player.playing.clone(),
            title: metadata.title,
            artist: metadata.artist,
            album: metadata.album,
            duration_micros: metadata.duration.map(|d| (d * 1e6) as i64),
        };
        *mpris.shared.status.lock().unwrap() =
            if self.player.playing.is_some() { "Playing" } else { "Stopped" };
        let _ = mpris.notify.send(crate::mpris::MprisNotify::TrackChanged);
    }

    pub(crate) fn mpris_seeked(&self, seconds: f64) {
        if let Some(mpris) = &self.mpris {
            let _ = mpris.notify.send(
                crate::mpris::MprisNotify::Seeked((seconds * 1e6) as i64));
        }
    }

    /// Decode the engine's extracted cover art into an egui texture
    /// (png/jpeg only, thumbnailed) — the transport shows it framed.
    fn load_cover_art(&mut self, path: &std::path::Path) {
        self.cover_texture = None;
        let Some(art) = self.engine.current_cover_art() else { return };
        let Some(graphics) = &self.graphics else { return };
        let Ok(decoded) = image::load_from_memory(&art.data) else { return };
        let thumb = decoded.thumbnail(96, 96).to_rgba8();
        let size = [thumb.width() as usize, thumb.height() as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(
            size, thumb.as_raw());
        let texture = graphics.egui_ctx.load_texture(
            "cover", image, egui::TextureOptions::LINEAR);
        self.cover_texture = Some((path.to_path_buf(), texture));
    }

    /// Show a transient on-scope toast now.
    pub(crate) fn toast_now(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), Instant::now()));
        self.chrome_dirty = true;
    }

    /// The pointer hides with the chrome (design 3.2): hidden while the
    /// strip and the rail are wholly gone and the pointer is inside the
    /// window, shown again with them. The mini keeps its pointer.
    /// Applied on change only, straight on the window: this loop does
    /// not hand egui's cursor to winit.
    fn hide_cursor_with_chrome(&mut self, graphics: &Graphics,
                               hide_chrome: bool) {
        let inside = graphics.egui_ctx.input(|input| input.pointer.has_pointer());
        let hidden = !hide_chrome && self.float.is_none()
            && self.chrome_opacity <= 0.0 && inside;
        if hidden != self.cursor_hidden {
            graphics.window.set_cursor_visible(!hidden);
            self.cursor_hidden = hidden;
        }
    }

    /// Export the playing file as a .phos postcard on a worker thread.
    pub(crate) fn export_postcard(&mut self,
                                  dialog: &crate::chrome::PostcardState) {
        // credit persists (v3: the "Trace by" field writes the setting)
        self.settings.postcard_credit = dialog.credit.clone();
        self.actions.push(UiAction::SaveSettings);
        let source = dialog.source.clone();
        let title = dialog.title.clone();
        let credit = dialog.credit.clone();
        let (sender, receiver) = mpsc::channel();
        self.export_results = Some(receiver);
        self.exporting = true;
        self.toast_now("exporting postcard…");
        let wake = self.float_wake.clone();
        std::thread::spawn(move || {
            let _ = sender.send(crate::exports::export_postcard(
                &source, &title, &credit));
            // same wake as the snapshot's thread, for the same reason
            if let Some(wake) = wake {
                let _ = wake.send_event(());
            }
        });
    }

    pub(crate) fn begin_visitor(&mut self) {
        // you know the code
        self.visitor_started = Some(Instant::now());
        self.fade_out_frames_remaining = self.fade_out_frames_remaining
            .max((crate::exports::VISITOR_SWIM_SECONDS * 240.0) as u32);
        self.wake_render_loop();
    }

    pub(crate) fn push_camera(&mut self) {
        self.computer.set_camera(Some(self.camera_yaw),
                                 Some(self.camera_pitch),
                                 Some(self.camera_dolly));
    }

    pub(crate) fn mark_orbit_interaction(&mut self) {
        self.orbit_last_interaction = Instant::now();
    }

    fn apply_window_level(&self, graphics: &Graphics) {
        use winit::window::WindowLevel;
        let level = if self.settings.pinned || self.is_mini {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        graphics.window.set_window_level(level);
    }

    /// v3 set_mini_mode: square, undecorated, kept above; leaving
    /// restores geometry + decorations (§6.3).
    /// A move or a resize of the mini is over: its frame rests a moment,
    /// then fades.
    fn end_mini_hold(&mut self) {
        if self.mini_held.take().is_some() {
            self.mini_lit_until = Some(Instant::now() + MINI_SET_GLOW);
        }
    }

    fn set_mini_mode(&mut self, enable: bool, graphics: &mut Graphics) {
        if enable == self.is_mini {
            return;
        }
        self.is_mini = enable;
        let window = graphics.window.clone();
        // our direct set_cursor calls (mini resize hints) bypass
        // egui_winit's cursor cache — a stale NwResize survived every
        // mode switch ("the cursor gets very messed up", BUGLOG #19)
        window.set_cursor(winit::window::CursorIcon::Default);
        self.forced_cursor = None;
        geom_log!("set_mini_mode({enable}): outer {:?} inner {:?} \
                   banked {:?}",
                  window.outer_position().ok(), window.inner_size(),
                  self.normal_geometry);
        if enable {
            // entering from fullscreen (M in fullscreen): the live
            // window still wears fullscreen geometry — the TRUE
            // normal geometry was banked by FullscreenToggle on the
            // way in; never clobber it with 2560×1440@0,0 (that was
            // half of "the window moves around on its own")
            if self.normal_geometry.is_none() {
                self.normal_geometry = Some((
                    window.inner_size(),
                    window.outer_position().ok(),
                ));
            }
            // order to minimise the Resized/Moved thrash: decorations
            // off first, then position, then ONE request_inner_size.
            // The grace stamps NOW so the burst these calls provoke is
            // read as ours, not a user corner-drag skew.
            self.mini_entering = Some(Instant::now());
            window.set_decorations(false);
            // the frame Sway draws comes off; the mini lights its own for a
            // moment so the new square can be seen and lined up
            if self.sway_border.is_none() {
                self.sway_border = crate::sway_border::SwayBorder::start();
            }
            if let Some(border) = &self.sway_border {
                border.hide();
            }
            self.mini_lit_until = Some(Instant::now() + crate::on_picture::FRAME_FIRST);
            if let (Some(x), Some(y)) =
                (self.settings.mini_x, self.settings.mini_y)
            {
                window.set_outer_position(
                    winit::dpi::PhysicalPosition::new(x as i32, y as i32));
            }
            let size = self.settings.mini_size.clamp(140, 1000) as u32;
            let goal_size = winit::dpi::PhysicalSize::new(size, size);
            graphics.request_size(goal_size);
            self.geometry_goal = Some(GeometryGoal {
                size: goal_size,
                position: match (self.caps.can_position,
                                 self.settings.mini_x,
                                 self.settings.mini_y) {
                    (true, Some(x), Some(y)) => Some(
                        winit::dpi::PhysicalPosition::new(
                            x as i32, y as i32)),
                    _ => None,
                },
                deadline: Instant::now() + Duration::from_secs(5),
                response_deadline: None,
                last_apply: Instant::now(),
                settled_since: None,
            });
            // print the goal's own position (None where the desk places
            // windows), not the saved one the goal may not carry
            geom_log!("mini-enter goal: {size}x{size} at {:?}",
                      self.geometry_goal.as_ref().and_then(|g| g.position));
        } else {
            // remember where the mini lived (v3 persists on leave)
            if let Ok(position) = window.outer_position() {
                self.settings.mini_x = Some(position.x as i64);
                self.settings.mini_y = Some(position.y as i64);
            }
            // the settle/re-square/snap machinery is MINI-ONLY: a
            // pending settle surviving the leave fired ~180 ms later
            // on the RESTORED window — snapping the normal window to
            // an edge and stamping ITS position into mini_x/y (the
            // mini then "switched location" on the next M). The
            // double-click restore gesture armed this every time:
            // click one's release arms the settle, click two leaves
            // mini (BUGLOG #11).
            self.mini_settle = None;
            self.mini_resquare = None;
            self.mini_resize_axis = None;
            self.mini_drag_active = false;
            self.mini_lit_until = None;
            self.mini_held = None;
            if let Some(border) = &self.sway_border {
                border.restore();
            }
            window.set_decorations(true);
            let restored = self.normal_geometry.take()
                // started life in mini (start_in_mini/crash): no
                // banked geometry — fall back to the settings size
                // at the mini's spot instead of staying 280 px with
                // decorations bolted on
                .unwrap_or_else(|| (
                    winit::dpi::PhysicalSize::new(
                        self.settings.window_width.max(320) as u32,
                        self.settings.window_height.max(240) as u32),
                    None,
                ));
            let (size, position) = restored;
            graphics.request_size(size);
            if let Some(position) = position {
                window.set_outer_position(position);
            }
            // converge: the WM re-adds decorations ASYNC and resize/
            // position requests get lost under load — keep re-applying
            // until the window MATCHES ("sometimes stays tiny", the
            // per-round-trip drift)
            self.geometry_goal = Some(GeometryGoal {
                size,
                position,
                deadline: Instant::now() + Duration::from_secs(5),
                response_deadline: None,
                last_apply: Instant::now(),
                settled_since: None,
            });
            geom_log!("mini-leave goal: {}x{} at {position:?} \
                       (mini spot persisted {:?},{:?})",
                      size.width, size.height,
                      self.settings.mini_x, self.settings.mini_y);
        }
        self.apply_window_level(graphics);
        self.chrome_dirty = true;
    }

    /// The monitor's work area (panels excluded) via _NET_WORKAREA —
    /// v3 used GTK's; a one-shot xprop at snap time is the X11-native
    /// equivalent without a new dependency.
    fn workarea() -> Option<(i32, i32, i32, i32)> {
        let output = std::process::Command::new("xprop")
            .args(["-root", "_NET_WORKAREA"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let numbers: Vec<i32> = text
            .split('=')
            .nth(1)?
            .split(',')
            .filter_map(|part| part.trim().parse().ok())
            .collect();
        if numbers.len() >= 4 {
            Some((numbers[0], numbers[1], numbers[2], numbers[3]))
        } else {
            None
        }
    }

    /// The work area, served from the 30 s cache — shells out to xprop
    /// only when the cache is empty or stale. Called on the event-loop
    /// thread at every settle, so the subprocess must NOT run per tick.
    fn workarea_cached(&mut self) -> Option<(i32, i32, i32, i32)> {
        let fresh = self.workarea_cache
            .is_some_and(|(_, at)| workarea_cache_fresh(at.elapsed()));
        if !fresh
            && let Some(area) = Self::workarea()
        {
            self.workarea_cache = Some((area, Instant::now()));
        }
        self.workarea_cache.map(|(area, _)| area)
    }

    /// v3 _snap_mini_to_edges: within 32 px of a work-area edge →
    /// flush to it; position persisted.
    fn snap_mini_to_edges(&mut self, graphics: &Graphics) {
        const SNAP: i32 = 32;
        if !self.caps.has_workarea || !self.caps.can_position {
            return;
        }
        let Some((area_x, area_y, area_w, area_h)) = self.workarea_cached()
        else { return };
        let window = &graphics.window;
        let Ok(position) = window.outer_position() else { return };
        let size = window.outer_size();
        let (mut x, mut y) = (position.x, position.y);
        if (x - area_x).abs() <= SNAP {
            x = area_x;
        } else if ((area_x + area_w) - (x + size.width as i32)).abs() <= SNAP {
            x = area_x + area_w - size.width as i32;
        }
        if (y - area_y).abs() <= SNAP {
            y = area_y;
        } else if ((area_y + area_h) - (y + size.height as i32)).abs() <= SNAP {
            y = area_y + area_h - size.height as i32;
        }
        // the square must LIVE inside the work area: a re-square near
        // the bottom/right grew the window past the edge ("bottom
        // extends out a bit" — the other half of the resize glitch).
        // Pull back inside; never past the top-left origin.
        x = x.min(area_x + area_w - size.width as i32).max(area_x);
        y = y.min(area_y + area_h - size.height as i32).max(area_y);
        if (x, y) != (position.x, position.y) {
            geom_log!("snap: {},{} -> {x},{y}", position.x, position.y);
            window.set_outer_position(
                winit::dpi::PhysicalPosition::new(x, y));
        }
        self.settings.mini_x = Some(x as i64);
        self.settings.mini_y = Some(y as i64);
    }

    /// Renderer or quality changed: rebuild the scope sinks in place.
    fn rebuild_scope_renderers(&mut self, graphics: &mut Graphics) {
        self.renderer_choice = if self.settings.renderer == "cairo" {
            RendererChoice::Cpu
        } else {
            RendererChoice::Gpu
        };
        let (width, height) = graphics
            .scope_gpu
            .as_ref()
            .map(|g| g.size())
            .or_else(|| graphics.scope_cpu.as_ref().map(|c| {
                (c.frame_size.0 as u32, c.frame_size.1 as u32)
            }))
            .filter(|(w, h)| *w > 0 && *h > 0)
            .unwrap_or((graphics.config.width, graphics.config.height));
        graphics.scope_gpu = None;
        graphics.scope_cpu = None;
        self.raster_style_stamp = None;
        self.raster_restyle_pending = None;
        match self.renderer_choice {
            RendererChoice::Gpu => {
                // Reuse the surface's own adapter: the device/queue
                // already come from it, and a fresh request_adapter here
                // could pick a DIFFERENT physical GPU on multi-GPU boxes
                // (the adapter feeds format probing, so mismatch = wrong
                // energy format). Also keeps blocking work off the event
                // loop.
                match GpuRenderer::new_for_surface(
                    &graphics.adapter,
                    graphics.device.clone(),
                    graphics.queue.clone(),
                    width,
                    height,
                    self.settings.gl_supersample,
                    graphics.config.format,
                ) {
                    Ok(renderer) => graphics.scope_gpu = Some(renderer),
                    Err(error) => eprintln!("phosphor: gpu renderer: {error}"),
                }
            }
            RendererChoice::Cpu => {
                graphics.scope_cpu = Some(CpuScope::fresh());
            }
        }
        self.apply_render_settings(graphics);
    }

    /// The track playing now, for the mini's recall on hover: title and
    /// artist of the file Phosphor plays, else of the linked player.
    fn recall_names(&self) -> Option<(String, Option<String>)> {
        let file = self.player.track_names().map(|(title, subtitle)| {
            let artist = subtitle.as_deref()
                .and_then(crate::on_picture::artist_of)
                .map(str::to_string);
            (title, artist)
        });
        recall_pick(file, || {
            self.linked_external_player()
                .map(|player| (player.status, player.title, player.artist))
        })
    }

    /// The mini's sheet is in front: the picture's own words (track
    /// line, stats) step back so no text sits under the sheet's text.
    fn mini_sheet_open(&self) -> bool {
        self.menu.as_ref().is_some_and(
            |menu| menu.kind == crate::menu::MenuKind::Mini)
    }

    pub(crate) fn close_menu(&mut self) {
        if self.menu.take().is_some() {
            self.chrome_dirty = true;
            if let Some(graphics) = &self.graphics {
                graphics.window.request_redraw();
            }
        }
    }

    /// Do what egui decided a mini press was. A move or a resize hands
    /// the pointer to the compositor, which keeps the button: egui is
    /// told it came up, or it would hold a drag that never ends.
    fn act_on_mini_gesture(&mut self, owner: crate::menu::PressOwner) {
        use crate::menu::PressOwner;
        geom_log!("mini gesture: {owner:?}");
        match owner {
            PressOwner::Egui => {}
            PressOwner::Restore => {
                self.actions.push(UiAction::MiniToggle);
                self.chrome_dirty = true;
                if let Some(graphics) = &self.graphics {
                    graphics.window.request_redraw();
                }
            }
            PressOwner::WmMove | PressOwner::WmResize(_) => {
                // a user grab owns the geometry from here: the
                // convergence goal must never fight a live drag
                self.geometry_goal = None;
                let Some(graphics) = self.graphics.as_mut() else { return };
                if let PressOwner::WmResize(direction) = owner {
                    // the re-square follows the side that was dragged
                    self.mini_resize_axis = Some(direction);
                    let _ = graphics.window.drag_resize_window(direction);
                } else {
                    self.mini_resize_axis = None;
                    let _ = graphics.window.drag_window();
                }
                // defer the square-enforcing re-square until it ends
                self.mini_drag_active = true;
                self.mini_held = Some(Instant::now());
                let scale = graphics.egui_ctx.pixels_per_point();
                let (x, y) = self.cursor_position;
                graphics.egui_state.egui_input_mut().events.push(
                    egui::Event::PointerButton {
                        pos: egui::pos2(x as f32 / scale, y as f32 / scale),
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    });
            }
        }
    }

    /// Snapshot + restore the undoable Custom-appearance state (the
    /// beam slots, the grid, the cycle shape). Undo/redo apply these.
    pub(crate) fn appearance_state(&self) -> AppearanceState {
        AppearanceState::of(&self.settings)
    }

    pub(crate) fn apply_appearance_state(&mut self,
                                         state: AppearanceState) {
        self.settings.custom_beam_color = state.beam;
        self.settings.custom_beam_color_2 = state.beam_2;
        self.settings.custom_beam_color_3 = state.beam_3;
        self.settings.custom_grid_color = state.grid;
        self.settings.beam_cycle_count = state.count;
        self.settings.beam_cycle_seconds = state.seconds;
        self.settings.beam_cycle_mode = state.mode;
        self.actions.push(UiAction::RenderTuning);
        self.actions.push(UiAction::SaveSettings);
    }

    /// A gesture changed the appearance: bank the BEFORE state.
    /// Changes within a second coalesce (a color-picker drag emits
    /// per-frame changed() — one gesture, one undo step). 5 deep.
    pub(crate) fn push_appearance_undo(&mut self,
                                       before: AppearanceState) {
        let coalescing = self.appearance_last_push
            .is_some_and(|t| t.elapsed().as_secs_f64() < 1.0);
        self.appearance_last_push = Some(Instant::now());
        if coalescing {
            return;
        }
        self.appearance_redo.clear();
        self.appearance_undo.push(before);
        if self.appearance_undo.len() > 5 {
            self.appearance_undo.remove(0);
        }
    }

    /// The beam-cycle ring phase right now (see
    /// `cycle_beam_color_phase`): timer mode reads the wall clock;
    /// track mode rests on a slot and sweeps one unit per song change.
    pub(crate) fn beam_cycle_phase(&self) -> f64 {
        let leg = self.settings.beam_cycle_seconds.clamp(0.1, 60.0);
        if self.settings.beam_cycle_mode == "track" {
            let count =
                self.settings.beam_cycle_count.clamp(1, 3) as f64;
            let index = self.cycle_song_index as f64;
            match self.cycle_song_fade {
                Some(started) => {
                    let fraction =
                        (started.elapsed().as_secs_f64() / leg).min(1.0);
                    (index - 1.0).rem_euclid(count) + fraction
                }
                None => index,
            }
        } else {
            self.started.elapsed().as_secs_f64() / leg
        }
    }

    /// The theme this frame — THE one resolution every live consumer
    /// shares (surface clear, GPU renderer, raster jobs, chrome
    /// accents, probe).
    pub(crate) fn current_theme(&self) -> phosphor_beam::Theme {
        if beam_cycle_animating(&self.settings) {
            build_theme_phase(&self.settings, self.beam_cycle_phase())
        } else {
            build_theme(&self.settings)
        }
    }

    /// The live pane opacity: 1 = opaque scope; with glass on, the
    /// per-style tint (glass_tints keyed by ui_style, falling back to
    /// the shared glass_tint). One law for the surface clear, the GPU
    /// compositor, AND the raster jobs — the CPU scope reads the same
    /// pane the GPU scope does.
    pub(crate) fn live_glass_alpha(&self) -> f32 {
        if self.settings.scope_glass {
            *self.settings.glass_tints.get(&self.settings.ui_style)
                .unwrap_or(&self.settings.glass_tint)
        } else {
            1.0
        }
    }

    /// Does the cycle need frames RIGHT NOW? Timer mode always (the
    /// color never stops moving); track mode only while a song-change
    /// crossfade is in flight — between songs the color rests and the
    /// quiet law applies unmodified.
    pub(crate) fn beam_cycle_needs_frames(&self) -> bool {
        if !beam_cycle_animating(&self.settings) {
            return false;
        }
        if self.settings.beam_cycle_mode == "track" {
            let leg = self.settings.beam_cycle_seconds.clamp(0.1, 60.0);
            return self.cycle_song_fade
                .is_some_and(|started| {
                    started.elapsed().as_secs_f64() < leg
                });
        }
        true
    }

    /// A new song began (own player track start, or the scoped
    /// external player changed track): in track mode, advance the
    /// ring one slot and start the crossfade.
    pub(crate) fn beam_cycle_song_changed(&mut self) {
        if self.settings.beam_cycle_mode != "track"
            || !beam_cycle_animating(&self.settings)
        {
            return;
        }
        let count = self.settings.beam_cycle_count.clamp(1, 3) as usize;
        self.cycle_song_index = (self.cycle_song_index + 1) % count;
        self.cycle_song_fade = Some(Instant::now());
        self.wake_render_loop();
    }

    fn apply_render_settings(&self, graphics: &mut Graphics) {
        let theme = build_theme(&self.settings);
        let grid_fraction =
            phosphor_beam::grid_spacing_fraction(self.settings.gain);
        // σ display-scale law: on-screen beam width = beam_focus
        // logical px at any DPI (v3 parity — v4 traces physical px)
        let scale = graphics.window.scale_factor() as f32;
        if let Some(gpu) = graphics.scope_gpu.as_mut() {
            gpu.beam_focus = self.settings.beam_focus;
            gpu.persistence = self.settings.persistence;
            gpu.theme = theme;
            gpu.grid_enabled = self.settings.grid_enabled;
            gpu.grid_spacing_fraction = grid_fraction;
            gpu.display_scale = scale;
        }
        // CPU path: nothing to push — every RasterJob carries the full
        // settings snapshot, so the worker is always current.
    }

    /// Autosize: scale the trace to fill the screen (v3
    /// _update_auto_gain, constants verbatim). The tracked peak
    /// attacks instantly (nothing clips off-screen) and releases
    /// slowly, and the applied gain glides so the picture breathes
    /// rather than jumping between loud and quiet passages.
    fn update_auto_gain(&mut self, peak: f32) {
        if !self.settings.auto_gain {
            return;
        }
        self.auto_gain_peak = peak.max(self.auto_gain_peak * 0.999);
        let target = (0.92 / self.auto_gain_peak.max(0.01))
            .clamp(0.1, 6.0);
        self.effective_gain +=
            (target - self.effective_gain) * 0.05;
        self.computer.gain = self.effective_gain;
    }

    fn start_capture_from_settings(&mut self) {
        let target = self
            .settings
            .target_id
            .clone()
            .or_else(|| self.engine.default_monitor_target_id());
        if let Some(combo_id) = target
            && self.engine.start_capture(&combo_id)
        {
            self.capture_on = true;
            self.wake_render_loop();
            self.sync_beam_source(Some(combo_id));
        } else {
            self.toast_now("no capture target");
            self.sync_beam_source(None);
        }
    }

    /// The external player the beam is scoping right now, if any —
    /// app capture matches by key; whole-output capture takes whoever
    /// is Playing (v3's watcher law, now with hands).
    /// The player the beam is scoping (now-playing overlay, song-change
    /// cycle). For who owns the transport BUTTONS, use
    /// `transport_external_player` — they differ when a local track is
    /// loaded (BUGLOG #17).
    pub(crate) fn linked_external_player(
        &self) -> Option<crate::mpris_client::ExternalPlayer>
    {
        let client = self.mpris_client.as_ref()?;
        let players = client.players.lock().unwrap();
        let app_key = self.beam_app_key()?;
        crate::mpris_client::linked_player(&players, app_key)
    }

    /// The player the TRANSPORT drives: the loaded local track always
    /// wins; the beam's player gets the controls only on an empty deck
    /// (BUGLOG #17 — the paused local file was unreachable behind a
    /// scoped Spotify, "no sound on local playback").
    pub(crate) fn transport_external_player(
        &self) -> Option<crate::mpris_client::ExternalPlayer>
    {
        let client = self.mpris_client.as_ref()?;
        let players = client.players.lock().unwrap();
        let app_key = self.beam_app_key()?;
        crate::mpris_client::transport_player(
            &players, app_key, self.player.playing.is_some(),
            self.last_external_transport_bus.as_deref())
    }

    /// The beam's MPRIS lookup key. Outer None = the beam scopes no
    /// external audio at all; inner None = whole-output/mix capture
    /// (match by Playing status instead of name).
    fn beam_app_key(&self) -> Option<Option<&str>> {
        match &self.beam_source {
            BeamSource::Capture { combo_id } =>
                Some(combo_id.strip_prefix("app:")),
            BeamSource::Mix { .. } => Some(None),
            // the built-in player owns everything; silent scopes
            // nothing
            BeamSource::Player { .. } | BeamSource::Silent => None,
        }
    }

    /// Re-derive `beam_source` from live session state: capture (with
    /// its combo id) outranks the player session; a loaded track counts
    /// as `Player` playing OR paused; else silent. Call after ANY
    /// transition that touched `capture_on` or `player.playing`.
    pub(crate) fn sync_beam_source(&mut self, fresh_capture_id: Option<String>) {
        self.beam_source = if self.capture_on {
            let combo_id = fresh_capture_id.or_else(|| {
                match &self.beam_source {
                    BeamSource::Capture { combo_id } =>
                        Some(combo_id.clone()),
                    BeamSource::Mix { .. } => None, // mix keeps itself
                    _ => self.settings.target_id.clone(),
                }
            });
            match (combo_id, &self.beam_source) {
                (_, BeamSource::Mix { combo_ids }) =>
                    BeamSource::Mix { combo_ids: combo_ids.clone() },
                (Some(combo_id), _) => BeamSource::Capture { combo_id },
                (None, _) => BeamSource::Silent,
            }
        } else if let Some(path) = self.player.playing.clone() {
            BeamSource::Player { path }
        } else {
            BeamSource::Silent
        };
    }

    /// p99 of the recorded frame-work times (0 until enough frames).
    fn work_p99_ms(&self) -> f32 {
        let filled = self.work_ms_count.min(self.work_ms_ring.len());
        if filled < 8 {
            return 0.0;
        }
        let mut window: Vec<f32> =
            self.work_ms_ring[..filled].to_vec();
        window.sort_by(|a, b| a.total_cmp(b));
        window[((filled as f32 * 0.99) as usize).min(filled - 1)]
    }

    /// This tick's beam segments for a `trace_w` x `trace_h` picture, with
    /// everything that rides on them (graticule gain, counters, the tap).
    fn scope_segments(&mut self, graphics: &mut Graphics, samples: &[f32],
                      trace_w: u32, trace_h: u32) -> Vec<[f32; 5]> {
        // the graticule zooms with gain (a division is one amplitude);
        // re-derive it only
        // on real movement so auto-gain's per-frame glides and the
        // wheel's small steps stay free (v3: 2% threshold)
        let live_gain = if self.settings.auto_gain {
            self.effective_gain
        } else {
            self.settings.gain
        };
        if (live_gain - self.grid_gain).abs()
            > self.grid_gain.abs() * 0.02
        {
            self.grid_gain = live_gain;
            let fraction =
                phosphor_beam::grid_spacing_fraction(live_gain);
            if let Some(gpu) = graphics.scope_gpu.as_mut() {
                gpu.grid_spacing_fraction = fraction;
            }
            // CPU path: the next RasterJob carries it (grid_gain)
        }
        let mut segments: Vec<[f32; 5]> = if self.compose_drawing {
            // the stroke in progress previews directly as
            // segments (the audio was already drained this tick)
            self.compose_preview_segments(
                trace_w as f32, trace_h as f32)
        } else {
            self.computer.compute(
                samples, trace_w as f32, trace_h as f32)
                .to_vec()
        };
        // the visitor swims OVER whatever the audio draws
        if let Some(started) = self.visitor_started {
            segments.extend(crate::exports::visitor_segments(
                started.elapsed().as_secs_f64(),
                trace_w as f32, trace_h as f32));
        }
        self.last_segment_count = segments.len();
        self.segments_window += segments.len();
        // ---- tap: broadcast a cheap frame observation to any
        // `phosphor tap` subscribers (skip everything when none) ----
        if let Some(control) = &self.control {
            let mut taps = control.shared.taps.lock().unwrap();
            if !taps.is_empty() {
                let peak = samples
                    .iter()
                    .fold(0.0f32, |peak, s| peak.max(s.abs()));
                let ts_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let event = crate::control::build_frame_event(
                    &segments, self.computer.mode.name(), peak,
                    trace_w as f32, trace_h as f32, ts_ms);
                // prune subscribers whose pipe has closed
                taps.retain(|sender| sender
                    .send(crate::control::TapEvent::Frame(event.clone()))
                    .is_ok());
            }
        }
        segments
    }

    /// Where the settings put the float. A corner name nobody knows is the
    /// default corner; sizes are held to what a screen can carry.
    fn float_place(&self) -> crate::overlay::Place {
        let fallback = crate::overlay::Place::default();
        crate::overlay::Place {
            corner: crate::overlay::Corner::parse(
                &self.settings.float_corner).unwrap_or(fallback.corner),
            inset_x: self.settings.float_inset_x.clamp(0, 4096) as u32,
            inset_y: self.settings.float_inset_y.clamp(0, 4096) as u32,
            size: self.settings.float_size.clamp(140, 1000) as u32,
        }
    }

    /// `ctl float`: one change (or none), then the float's whole state.
    /// What it sets is saved, so the float comes back the way it was left.
    fn control_float(&mut self, op: crate::protocol::FloatOp)
                     -> serde_json::Value {
        use crate::protocol::FloatOp;
        use serde_json::json;
        let mut moved = false;
        let mut changed = true;
        match op {
            FloatOp::Status => changed = false,
            FloatOp::On | FloatOp::Off | FloatOp::Toggle => {
                changed = false;
                let on = match op {
                    FloatOp::On => true,
                    FloatOp::Off => false,
                    _ => self.float.is_none(),
                };
                if let Err(why) = self.float_power(on) {
                    return float_refusal(&why);
                }
            }
            FloatOp::Place(set) => {
                changed = false;
                let on = match set.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => !self.float.as_ref().is_some_and(|float| float.placing()),
                };
                // placing a float that is off floats it first
                if on && self.float.is_none()
                    && let Err(why) = self.float_power(true)
                {
                    return float_refusal(&why);
                }
                if let Some(float) = self.float.as_mut() {
                    if let Err(why) = float.set_placing(on) {
                        return float_refusal(&why);
                    }
                    geom_log!("float: placing {}, {:?}", if on { "on" } else { "off" }, float.place());
                }
                if !on {
                    self.keep_float_place();
                }
            }
            FloatOp::Corner(name) => {
                self.settings.float_corner = name;
                moved = true;
            }
            FloatOp::Size(side) => {
                self.settings.float_size = side;
                moved = true;
            }
            FloatOp::Inset(x, y) => {
                self.settings.float_inset_x = x;
                self.settings.float_inset_y = y;
                moved = true;
            }
            FloatOp::Opacity(value) => {
                self.settings.float_opacity = value as f32;
            }
            FloatOp::Backing(name) => self.settings.float_backing = name,
            FloatOp::Strength(value) => {
                self.settings.float_backing_strength = value as f32;
            }
        }
        if changed {
            self.settings.save(&default_path()).ok();
        }
        let place = self.float_place();
        if let Some(float) = self.float.as_mut() {
            if moved {
                float.set_place(place);
                geom_log!("float: moved, {place:?}");
            }
            float.dirty = true;
            self.next_frame_due = Some(Instant::now());
        }
        // an f32 widened to f64 prints its noise (0.8500000238418579)
        let tidy = |value: f32| (f64::from(value) * 1000.0).round() / 1000.0;
        json!({"status": "ok", "verb": "float", "result": {
            "on": self.float.is_some(),
            "placing": self.float.as_ref().is_some_and(|float| float.placing()),
            "corner": place.corner.name(),
            "inset": [place.inset_x, place.inset_y],
            "size": place.size,
            "opacity": tidy(self.settings.float_opacity),
            "backing": self.settings.float_backing,
            "strength": tidy(self.settings.float_backing_strength),
        }})
    }

    /// Float on or off from a request, with the graphics in hand.
    fn float_power(&mut self, on: bool) -> Result<bool, String> {
        match self.graphics.take() {
            Some(mut graphics) => {
                let outcome = self.set_float(on, &mut graphics);
                self.graphics = Some(graphics);
                outcome
            }
            None => Err("Float is not ready yet: the window has not opened.".to_string()),
        }
    }

    /// The float's place as the hand left it, into the settings and saved,
    /// so the float comes back where it was put.
    fn keep_float_place(&mut self) {
        let Some(place) = self.float.as_ref().map(|float| float.place()) else { return };
        self.settings.float_corner = place.corner.name().to_string();
        self.settings.float_inset_x = i64::from(place.inset_x);
        self.settings.float_inset_y = i64::from(place.inset_y);
        self.settings.float_size = i64::from(place.size);
        self.settings.save(&default_path()).ok();
    }

    /// Float on or off. Ok(is it on now), or the plain reason it cannot be.
    fn set_float(&mut self, on: bool, graphics: &mut Graphics)
                 -> Result<bool, String> {
        if !on {
            if self.float.take().is_some() {
                geom_log!("float: off");
            }
            // the beam comes back to the main window: a few live frames
            // put the energy buffer back at its size
            self.quiet_frame_count = 0;
            self.render_loop_active = true;
            self.chrome_dirty = true;
            graphics.window.request_redraw();
            return Ok(false);
        }
        if self.float.is_some() {
            return Ok(true);
        }
        if graphics.scope_gpu.is_none() {
            return Err("Float needs the GPU renderer, and this session \
                        is drawing on the CPU.".into());
        }
        let Some(proxy) = self.float_wake.clone() else {
            return Err("Float is not ready yet: the event loop has not \
                        started.".into());
        };
        let overlay = crate::overlay::Overlay::open(
            &graphics.instance, &graphics.adapter,
            graphics.device.features(), graphics.config.present_mode,
            self.float_place(),
            Box::new(move || { let _ = proxy.send_event(()); }))?;
        geom_log!("float: on, {:?}, format {:?}, present {:?}",
                  overlay.place(), overlay.format(), overlay.present_mode());
        self.float = Some(overlay);
        self.chrome_dirty = true;
        self.render_loop_active = true;
        self.next_frame_due = Some(Instant::now());
        Ok(true)
    }

    /// Draw the beam on the float. The same renderer as the main window,
    /// sized to the float; nothing but the beam is drawn yet.
    fn float_frame(&mut self, graphics: &mut Graphics, samples: &[f32],
                   advancing: bool) {
        let Some(mut float) = self.float.take() else { return };
        let float_scale = float.scale() as f32;
        // a track line fading in or out needs frames in silence too
        let line = self.player.overlay_visible();
        // and so does the frame while it is lit
        let now = Instant::now();
        let light = float.frame_light(now);
        if light > 0.0 {
            float.dirty = true;
        }
        if (advancing || float.dirty || line.is_some())
            && let Some((frame, width, height)) =
                float.acquire(&graphics.device)
        {
            float.dirty = false;
            if float.take_resized() {
                geom_log!("float: buffer {width}x{height} at scale {float_scale}");
            }
            let segments = if advancing {
                self.scope_segments(graphics, samples, width, height)
            } else {
                Vec::new()
            };
            let theme = self.current_theme();
            let view = frame.texture.create_view(&Default::default());
            let mut encoder = graphics.device.create_command_encoder(
                &Default::default());
            if let Some(gpu) = graphics.scope_gpu.as_mut() {
                if let Err(error) = gpu.resize(width, height) {
                    eprintln!("phosphor: float resize: {error}");
                }
                // beam width is logical px on the float's own output
                let window_scale = gpu.display_scale;
                gpu.display_scale = float_scale;
                if advancing {
                    gpu.advance(&segments);
                }
                gpu.display_scale = window_scale;
                // the float's look rides on the renderer for this one
                // composite; the window's own values come back after
                let window_alpha = gpu.scope_alpha;
                let (look, strength) = crate::overlay::look_of(
                    &self.settings.float_backing,
                    self.settings.float_backing_strength);
                gpu.float_look = look;
                gpu.scope_alpha = strength;
                gpu.float_opacity =
                    self.settings.float_opacity.clamp(0.1, 1.0);
                gpu.theme = theme;
                gpu.composite_into_format(
                    &mut encoder, &view,
                    (0.0, 0.0, width as f32, height as f32),
                    Some(wgpu::Color::TRANSPARENT), float.format());
                gpu.float_look = 0.0;
                gpu.scope_alpha = window_alpha;
            }
            let mode = crate::on_picture::stats_mode(
                self.settings.show_fps, self.settings.show_fps_detail);
            let place_frame = (light > 0.0).then(|| crate::on_picture::PlaceFrame {
                light,
                side: float.sizing(now),
                hint: float.placing(),
            });
            if line.is_some() || mode.is_some() || place_frame.is_some() {
                self.float_text(
                    graphics, &mut encoder, &view, (width, height),
                    float_scale, float.format(), line.as_ref(), mode,
                    place_frame.as_ref());
            }
            graphics.queue.submit([encoder.finish()]);
            frame.present();
        }
        self.float = Some(float);
    }

    /// The track line and the stats, drawn over the float's beam by the
    /// float's own egui. Called only while one of them is showing, so a
    /// bare float pays nothing for it.
    #[allow(clippy::too_many_arguments)]
    fn float_text(&mut self, graphics: &mut Graphics,
                  encoder: &mut wgpu::CommandEncoder,
                  view: &wgpu::TextureView, size: (u32, u32), scale: f32,
                  format: wgpu::TextureFormat,
                  line: Option<&(String, Option<String>, f32)>,
                  mode: Option<crate::on_picture::StatsMode>,
                  frame: Option<&crate::on_picture::PlaceFrame>) {
        let opacity = self.settings.float_opacity.clamp(0.1, 1.0);
        let stats = crate::on_picture::Stats {
            fps: self.last_fps,
            cpu_ms: self.last_work_ms,
            cpu_p99_ms: self.work_p99_ms(),
            gpu_ms: graphics.scope_gpu.as_ref()
                .and_then(|gpu| gpu.gpu_frame_ms()),
            raster_ms: None,
            segments_per_second: self.segments_per_second,
            sample_rate: self.settings.scope_sample_rate,
            width: size.0,
            height: size.1,
            drops: self.dropped_frames,
        };
        let wanted_art = self.overlay_art.as_ref().map(|art| art.id());
        let time = self.started.elapsed().as_secs_f64();
        if self.float_ui.as_ref().is_some_and(|ui| ui.format != format) {
            self.float_ui = None;
        }
        let ui = self.float_ui.get_or_insert_with(|| {
            let ctx = egui::Context::default();
            ctx.set_fonts(phosphor_fonts());
            FloatUi {
                ctx,
                renderer: egui_wgpu::Renderer::new(
                    &graphics.device, format,
                    egui_wgpu::RendererOptions::default()),
                format,
                art: None,
            }
        });
        // The art is the main window's texture, registered here under a
        // second id: no second upload. The main renderer uploads it one
        // frame after the track changes, so a miss is tried again.
        if ui.art.map(|(main, _)| main) != wanted_art {
            if let Some((_, old)) = ui.art.take() {
                ui.renderer.free_texture(&old);
            }
            if let Some(main) = wanted_art
                && let Some(texture) = graphics.egui_renderer.texture(&main)
                    .and_then(|entry| entry.texture.as_ref())
            {
                let art_view = texture.create_view(&Default::default());
                let id = ui.renderer.register_native_texture(
                    &graphics.device, &art_view, wgpu::FilterMode::Linear);
                ui.art = Some((main, id));
            }
        }
        let square = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size.0 as f32 / scale, size.1 as f32 / scale));
        let mut raw = egui::RawInput {
            screen_rect: Some(square),
            time: Some(time),
            ..Default::default()
        };
        if let Some(viewport) =
            raw.viewports.get_mut(&egui::ViewportId::ROOT)
        {
            viewport.native_pixels_per_point = Some(scale);
        }
        let art = ui.art.map(|(_, id)| id);
        let output = ui.ctx.run(raw, |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            if let Some((title, subtitle, fade)) = line {
                crate::on_picture::track_line(
                    &painter, square,
                    &crate::on_picture::TrackLine {
                        title,
                        artist: subtitle.as_deref()
                            .and_then(crate::on_picture::artist_of),
                        art,
                        opacity: fade * opacity,
                    });
            }
            // while the float is placed its top middle says how: the
            // stats come back when it is set
            if let Some(mode) = mode
                && !frame.is_some_and(|frame| frame.hint)
            {
                crate::on_picture::stats(
                    &painter, square, mode, &stats, opacity, None);
            }
            if let Some(frame) = frame {
                crate::on_picture::place_frame(&painter, square, frame);
            }
        });
        let clipped = ui.ctx.tessellate(
            output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [size.0, size.1],
            pixels_per_point: output.pixels_per_point,
        };
        for (id, delta) in &output.textures_delta.set {
            ui.renderer.update_texture(
                &graphics.device, &graphics.queue, *id, delta);
        }
        ui.renderer.update_buffers(
            &graphics.device, &graphics.queue, encoder, &clipped, &screen);
        {
            let pass = encoder.begin_render_pass(
                &wgpu::RenderPassDescriptor {
                    label: Some("float text"),
                    color_attachments: &[Some(
                        wgpu::RenderPassColorAttachment {
                            view,
                            resolve_target: None,
                            depth_slice: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                    ..Default::default()
                });
            let mut pass = pass.forget_lifetime();
            ui.renderer.render(&mut pass, &clipped, &screen);
        }
        for id in &output.textures_delta.free {
            ui.renderer.free_texture(id);
        }
    }

    /// One tick driven by the deadline itself. A main window covered by a
    /// fullscreen game gets no frame callbacks, and winit holds
    /// RedrawRequested until one comes: the float cannot wait on that.
    fn float_tick(&mut self) {
        self.float_last_tick = Some(Instant::now());
        let keep_going = self.redraw();
        // a lit frame (placing, first moments, the fade) paces on in silence
        let lit = self.float.as_ref()
            .is_some_and(|float| float.frame_light(Instant::now()) > 0.0);
        if lit {
            self.render_loop_active = true;
        }
        if (keep_going || lit) && self.render_loop_active {
            let period = Duration::from_secs_f64(1.0 / self.float_hz());
            let now = Instant::now();
            let due = match self.next_frame_anchor {
                Some(anchor) if anchor + period > now => anchor + period,
                _ => now, // fell behind: re-anchor
            };
            self.next_frame_anchor = Some(due);
            self.next_frame_due = Some(due);
        }
    }

    /// Whether the pin control shows as on: the float where the float is
    /// the pin, the saved window level where the WM stacks.
    pub(crate) fn pin_is_on(&self) -> bool {
        match self.caps.pin() {
            crate::caps::Pin::Stack => self.settings.pinned,
            crate::caps::Pin::Float => self.float.is_some(),
            crate::caps::Pin::Refused(_) => false,
        }
    }

    /// The float's cadence: the user's cap, else the monitor's refresh,
    /// else 60. Never uncapped: every float frame is taken from a game.
    fn float_hz(&self) -> f64 {
        let own = self.float.as_ref().and_then(|float| float.refresh_hz());
        float_cadence(self.settings.max_fps, own, self.monitor_hz)
    }

    /// The earliest the float may tick again. The deadline path has no
    /// compositor frame callback under it, so an "as soon as possible"
    /// repaint (egui's hover and toast fades ask for one every frame)
    /// would otherwise run unpaced: 1,200 fps on the stage, 12-07.
    fn float_floor(&self) -> Option<Instant> {
        let last = self.float_last_tick?;
        Some(last + Duration::from_secs_f64(0.9 / self.float_hz()))
    }

    pub(crate) fn wake_render_loop(&mut self) {
        self.quiet_frame_count = 0;
        self.fade_out_frames_remaining = FADE_OUT_FRAMES;
        // float is paced by the deadline alone (a covered main window gets
        // no RedrawRequested), so the deadline has to exist
        self.next_frame_due = self.float.as_ref().map(|_| Instant::now());
        if !self.render_loop_active {
            self.render_loop_active = true;
        }
        if let Some(graphics) = &self.graphics {
            graphics.window.request_redraw();
        }
    }

    /// The frame cadence: -1 = genuinely uncapped (new in v4), 0 =
    /// the monitor's refresh (v3's meaning), else the user's cap.
    /// Returns 0.0 for "no deadline pacing".
    fn cap_hz(&self) -> f64 {
        frame_cap(self.settings.max_fps, self.monitor_hz)
    }

    /// One tick of the loop (the v3 tick callback's shape: drain,
    /// quiet-check, maybe render). Returns whether to keep ticking.
    fn redraw(&mut self) -> bool {
        let now = Instant::now();
        // dropped-frame receipt: a gap past 1.5× the pacing period
        // while the loop was actively rendering is a missed frame
        if self.render_loop_active
            && let Some(previous) = self.last_frame_time
        {
            let period_hz = self.cap_hz();
            if period_hz > 0.0 {
                let gap = now.duration_since(previous).as_secs_f64();
                if gap > 1.5 / period_hz {
                    self.dropped_frames =
                        self.dropped_frames.saturating_add(1);
                }
            }
        }
        self.last_frame_time = Some(now);

        // v3's "0 = uncapped/monitor": pace at the panel's refresh.
        // current_monitor() answers only once the window is mapped,
        // so probe lazily here (Mailbox shows the newest frame; we
        // just don't cook 3,400 of them for a 165 Hz panel —
        // measured before this cap).
        if self.monitor_hz == 0.0
            && let Some(graphics) = &self.graphics
        {
            let refresh = graphics.window.current_monitor()
                .or_else(|| graphics.window.primary_monitor())
                .and_then(|monitor| monitor.refresh_rate_millihertz());
            if let Some(millihertz) = refresh.filter(|hz| *hz > 0) {
                self.monitor_hz = millihertz as f64 / 1000.0;
                eprintln!("phosphor: pacing at {:.1} Hz (monitor)",
                          self.monitor_hz);
            }
        }

        // ---- audio events ----
        let mut targets_dirty = false;
        while let Ok(event) = self.audio_events.try_recv() {
            match event {
                AudioEvent::StreamEnded => {
                    self.capture_on = false;
                    self.toast_now("stream ended");
                    self.sync_beam_source(None);
                    self.chrome_dirty = true;
                }
                AudioEvent::TargetsChanged
                | AudioEvent::DefaultSinkChanged => {
                    targets_dirty = true;
                }
                AudioEvent::PlaybackEnded => {
                    if self.composing {
                        // the drawn loop repeats forever; if its
                        // decoder dies it was killed externally —
                        // just invite another stroke (v3 law)
                        self.toast_now(
                            "✏ loop stopped — draw to start again");
                        self.chrome_dirty = true;
                        continue;
                    }
                    self.handle_track_finished();
                }
                AudioEvent::TrackStarted { path } => {
                    if self.composing {
                        // the compose loop is not a track: no player
                        // bookkeeping, no overlay, no MPRIS
                        self.chrome_dirty = true;
                        continue;
                    }
                    // gapless splice moved us forward: sync the index
                    if let Some(index) = self.player.playlist
                        .iter().position(|p| p == &path)
                    {
                        self.player.playlist_index = index;
                    }
                    self.player.playing = Some(path.clone());
                    let metadata = self.engine.current_track_metadata()
                        .unwrap_or_default();
                    self.player.duration = metadata.duration;
                    if let Some(title) = metadata.title.as_ref()
                        .filter(|title| !title.is_empty())
                    {
                        self.player.known_titles.insert(path.clone(),
                                                        title.clone());
                    }
                    self.player.track_tags = Some(crate::player::TrackTags {
                        path: path.clone(),
                        title: metadata.title.clone(),
                        artist: metadata.artist.clone(),
                    });
                    let basename = path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if self.settings.show_now_playing {
                        let title = metadata.title.clone()
                            .unwrap_or_else(|| basename.clone());
                        // .phos: subtitle is "trace by <credit>" —
                        // the postcard credit fade (v3 law). Certain
                        // artists get a nod (undocumented, v3 table).
                        // Art + track + artist — album (Ben's card).
                        let mut subtitle = match (&metadata.artist,
                                                  &metadata.album) {
                            (Some(artist), Some(album))
                                if !album.is_empty() =>
                                Some(format!("{artist} — {album}")),
                            (artist, _) => artist.clone(),
                        };
                        let nod = match metadata.artist.as_deref()
                            .map(|a| a.trim().to_lowercase())
                            .as_deref()
                        {
                            Some("jerobeam fenderson") =>
                                Some("🍄 the real deal"),
                            Some("brakence") =>
                                Some("🫧 there are hidden pictures in here"),
                            _ => None,
                        };
                        if let Some(nod) = nod {
                            subtitle = Some(match subtitle {
                                Some(s) => format!("{s}  ·  {nod}"),
                                None => nod.to_string(),
                            });
                        }
                        self.player.flash_now_playing(
                            &title, subtitle.as_deref());
                    }
                    // change-color-on-song: every real track start
                    // counts (manual, next/prev, gapless splice) —
                    // compose loops bailed out above
                    self.beam_cycle_song_changed();
                    self.queue_gapless_next();
                    self.mpris_track_changed();
                    self.load_cover_art(&path);
                    // the overlay wears the cover too (left of the
                    // title) — None when the track carries no art so
                    // the previous track's art never lingers
                    self.overlay_art = self.cover_texture.as_ref()
                        .filter(|(source, _)| *source == path)
                        .map(|(_, texture)| texture.clone());
                    // the systemwide toast with the album art (Ben's
                    // ask) — embedded cover written to the runtime
                    // dir for the image-path hint
                    if self.settings.track_notifications {
                        let art_path = self.engine.current_cover_art()
                            .and_then(|art| {
                                let path =
                                    crate::notify::own_art_path();
                                std::fs::create_dir_all(
                                    path.parent()?).ok()?;
                                std::fs::write(&path, &art.data)
                                    .ok()?;
                                Some(path)
                            });
                        let title = metadata.title.clone()
                            .unwrap_or_else(|| basename.clone());
                        self.notification_id =
                            crate::notify::notify_track_with_file(
                                &title,
                                metadata.artist.as_deref()
                                    .unwrap_or(""),
                                "Phosphor",
                                art_path.as_deref(),
                                self.notification_id);
                    }
                    self.chrome_dirty = true;
                }
            }
        }
        if targets_dirty {
            self.refresh_target_cache();
            self.chrome_dirty = true;
        }

        // ---- external now-playing: the corner overlay follows the
        // linked player's track changes (the v3 watcher law — Ben:
        // "name of song didn't show when the spotify song changed") ----
        if let Some(external) = self.linked_external_player() {
            self.last_external_transport_bus = Some(external.bus_name);
            let signature = external.title.as_deref().map(|title| {
                format!("{title}|{}",
                        external.artist.as_deref().unwrap_or(""))
            });
            if signature.is_some()
                && signature != self.last_external_signature
            {
                let was_first = self.last_external_signature.is_none();
                self.last_external_signature = signature;
                if !was_first {
                    // the scoped player moved to a new song — the
                    // color advances even when the overlay card is
                    // disabled (the cycle is not a notification)
                    self.beam_cycle_song_changed();
                }
                // announce CHANGES while listening, not the state we
                // walked in on (mirrors the notification law)
                if !was_first && self.settings.show_now_playing
                    && let Some(title) = &external.title
                {
                    // art + track + artist — album · via player
                    // (Ben's spec for the corner card)
                    let mut parts: Vec<String> = Vec::new();
                    if let Some(artist) = &external.artist {
                        parts.push(artist.clone());
                    }
                    if let Some(album) = &external.album
                        && !album.is_empty()
                    {
                        parts.push(album.clone());
                    }
                    let mut line = parts.join(" — ");
                    if line.is_empty() {
                        line = format!("via {}", external.identity);
                    } else {
                        line.push_str(&format!(
                            "  ·  via {}", external.identity));
                    }
                    let subtitle = Some(line);
                    // the cached art (fetched on the client thread)
                    // becomes the overlay thumbnail — decode is a
                    // few ms once per track change
                    self.overlay_art = external.art_local.as_deref()
                        .and_then(|art_path| {
                            let graphics = self.graphics.as_ref()?;
                            let bytes = std::fs::read(art_path).ok()?;
                            let decoded =
                                image::load_from_memory(&bytes).ok()?;
                            let thumb =
                                decoded.thumbnail(96, 96).to_rgba8();
                            let size = [thumb.width() as usize,
                                        thumb.height() as usize];
                            Some(graphics.egui_ctx.load_texture(
                                "overlay-art",
                                egui::ColorImage::from_rgba_unmultiplied(
                                    size, &thumb),
                                Default::default()))
                        });
                    self.player.flash_now_playing(
                        title, subtitle.as_deref());
                    self.chrome_dirty = true;
                    // a change can land while the scope sleeps (paused
                    // player, quiet capture) — without a wake the
                    // flash would never paint in ANY view, and mini/
                    // fullscreen live in exactly those quiet corners
                    self.wake_render_loop();
                }
            }
        } else {
            self.last_external_signature = None;
        }

        // ---- the rail draws the transport player's status, title and
        // cover: any change there repaints the chrome, asleep or not.
        // Seen on the stage 12-08 (4.12.1): a scoped player paused on
        // its own, the capture went quiet, and the rail kept its pause
        // bars until the pointer came by ----
        let rail_player = self.transport_external_player();
        if rail_player != self.last_rail_player {
            self.last_rail_player = rail_player;
            self.chrome_dirty = true;
            if !self.render_loop_active {
                self.wake_render_loop();
            }
        }

        // ---- MPRIS: media keys arrive as Player method calls ----
        self.service_mpris();
        // ---- control socket: CLI status/ctl/tap over the Unix socket ----
        self.service_control();

        // ---- export results ----
        if let Some(receiver) = &self.export_results
            && let Ok(result) = receiver.try_recv()
        {
            self.export_results = None;
            self.exporting = false;
            // answer a deferred control snapshot/clip request, if any
            if let Some((kind, reply)) = self.control_export_reply.take() {
                let value = match &result {
                    Ok(path) => serde_json::json!({
                        "status": "ok", "verb": kind,
                        "result": {"path": path.to_string_lossy()},
                    }),
                    Err(error) => serde_json::json!({
                        "status": "error", "error": error,
                        "fix": "check ~/Pictures/Phosphor is writable",
                    }),
                };
                let _ = reply.send(value);
            }
            let message = match result {
                Ok(path) => {
                    let name = path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    format!("saved {name}")
                }
                Err(error) => error,
            };
            self.toast = Some((message, Instant::now()));
            self.chrome_dirty = true;
        }

        // ---- 3D idle drift (§8: 6 s hands-off, 0.05 rad/s yaw) ----
        let is_3d = matches!(self.settings.display_mode.as_str(),
                             "xyz_takens" | "helix");
        if is_3d
            && self.orbit_last_interaction.elapsed().as_secs_f64() > 6.0
        {
            self.camera_yaw += 0.05 / self.cap_hz().max(30.0);
            self.push_camera();
        }

        // ---- compose: debounced scroll-retune regenerates the loop ----
        self.service_compose_retune();

        // ---- samples + quiet law (visitor overrides the sleep; a
        // stroke in progress previews as segments and drains any
        // still-playing loop audio so it can't burst in later) ----
        let samples = self.engine.take_stereo_samples();
        let visitor_active = self
            .visitor_started
            .map(|t| t.elapsed().as_secs_f64()
                 <= crate::exports::VISITOR_SWIM_SECONDS)
            .unwrap_or(false);
        if !visitor_active {
            self.visitor_started = None;
        }
        let advancing = if self.capture_on || self.engine.is_playing_file() {
            let peak = samples
                .iter()
                .fold(0.0f32, |peak, s| peak.max(s.abs()));
            self.update_auto_gain(peak);
            let is_quiet = peak < QUIET_PEAK_THRESHOLD;
            let was_asleep =
                self.quiet_frame_count > QUIET_FRAMES_BEFORE_SLEEP;
            self.quiet_frame_count =
                if is_quiet { self.quiet_frame_count + 1 } else { 0 };
            let asleep =
                self.quiet_frame_count > QUIET_FRAMES_BEFORE_SLEEP;
            // falling asleep and waking both change what is written on
            // the picture ("no signal", the resting dot): repaint the
            // chrome at that moment. Without this the mini kept an
            // unlabeled dark scope until the pointer came by (seen on
            // the stage: no line after 25 s, there once hovered).
            if asleep != was_asleep {
                self.chrome_dirty = true;
            }
            self.signal_live = !asleep;
            !asleep
        } else if self.fade_out_frames_remaining > 0 {
            // capture off: fade the glow, then truly stop (zero CPU)
            self.signal_live = false;
            self.fade_out_frames_remaining -= 1;
            true
        } else {
            self.signal_live = false;
            self.render_loop_active = false;
            false
        } || visitor_active || self.compose_drawing
            // an animating beam cycle is an animation: the clear
            // color, grid tint, and beam hue move even in silence, so
            // the loop keeps pacing (the user opted in by adding
            // colors; frames stay capped and near-empty when quiet).
            // Track mode only needs frames DURING a song-change fade.
            || self.beam_cycle_needs_frames();

        let Some(mut graphics) = self.graphics.take() else {
            return false;
        };
        let work_started = Instant::now();
        let floating = self.float.is_some();
        if floating {
            self.float_frame(&mut graphics, &samples, advancing);
        }
        // while floating the beam is drawn on the overlay; the main window
        // only repaints its chrome
        let keep_going = self.frame(
            &mut graphics, &samples, advancing && !floating);
        if advancing {
            let work_ms = work_started.elapsed().as_secs_f32() * 1e3;
            self.last_work_ms = work_ms;
            self.work_ms_ring[self.work_ms_count
                              % self.work_ms_ring.len()] = work_ms;
            self.work_ms_count += 1;
            // dip log: a frame past 2× the pacing period, named
            let period_hz = self.cap_hz();
            if self.args.fps_log && period_hz > 0.0
                && work_ms as f64 > 2000.0 / period_hz
            {
                eprintln!(
                    "{}",
                    serde_json::json!({
                        "dip": true,
                        "t": (self.started.elapsed().as_secs_f64()
                              * 10.0).round() / 10.0,
                        "work_ms": (work_ms * 100.0).round() / 100.0,
                        "gpu_ms": graphics.scope_gpu.as_ref()
                            .and_then(|g| g.gpu_frame_ms()),
                        "segments": self.last_segment_count,
                    })
                );
            }
        }
        // actions drain at TICK level: while quiet-asleep the frame
        // early-outs, but MPRIS media keys must still act (found live:
        // Next while paused sat queued forever)
        self.drain_actions(&mut graphics);
        self.graphics = Some(graphics);

        // ---- fps receipt (per TICK, like v3's counter: it keeps
        // counting while quiet — §2.3 semantics) ----
        self.fps_frames += 1;
        let window_elapsed = self.fps_window_start.elapsed();
        if window_elapsed.as_secs_f64() >= 1.0 {
            self.last_fps =
                self.fps_frames as f64 / window_elapsed.as_secs_f64();
            if self.args.fps_log {
                eprintln!(
                    "{}",
                    serde_json::json!({
                        "t": (self.started.elapsed().as_secs_f64()
                              * 10.0).round() / 10.0,
                        "fps": (self.last_fps * 10.0).round() / 10.0,
                        "quiet": self.quiet_frame_count
                            > QUIET_FRAMES_BEFORE_SLEEP,
                        "active": self.render_loop_active,
                        "work_ms": (self.last_work_ms * 100.0)
                            .round() / 100.0,
                        "p99_ms": (self.work_p99_ms() * 100.0)
                            .round() / 100.0,
                        "gpu_ms": self.graphics.as_ref()
                            .and_then(|g| g.scope_gpu.as_ref())
                            .and_then(|g| g.gpu_frame_ms()),
                        "drops": self.dropped_frames,
                    })
                );
            }
            self.segments_per_second =
                self.segments_window as f64 / window_elapsed.as_secs_f64();
            self.segments_window = 0;
            self.fps_frames = 0;
            self.fps_window_start = Instant::now();
        }

        // ---- control socket: refresh the status the CLI reads ----
        self.update_control_snapshot();
        keep_going
    }

    fn frame(&mut self, graphics: &mut Graphics, samples: &[f32],
             advancing: bool) -> bool {
        // Asleep and nothing changed on screen: zero GPU (the picture
        // stays frozen at its last-drawn state — v3's quiet law).
        if !advancing && !self.chrome_dirty {
            return true;
        }
        self.chrome_dirty = false;
        let frame = match graphics.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(_) => {
                graphics.surface.configure(&graphics.device,
                                           &graphics.config);
                return true;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let pixels_per_point = graphics.window.scale_factor() as f32;

        // ---- scope advance (physical pixels of last frame's rect) ----
        let scope_physical = egui::Rect::from_min_max(
            self.scope_rect.min * pixels_per_point,
            self.scope_rect.max * pixels_per_point,
        );
        let scope_width = scope_physical.width().max(1.0) as u32;
        let scope_height = scope_physical.height().max(1.0) as u32;
        if self.last_scope_px != (scope_width, scope_height) {
            // a sleeping scope keeps its last picture at its last
            // size (the beam is resized only while it advances): a
            // new size wakes it long enough to draw at that size
            self.last_scope_px = (scope_width, scope_height);
            self.quiet_frame_count = 0;
            graphics.window.request_redraw();
        }

        // CPU path traces at its reduced resolution (v3 law); GPU at full.
        let (trace_w, trace_h) = if graphics.scope_cpu.is_some() {
            let fraction = self.settings.cairo_resolution.clamp(0.25, 1.0);
            (((scope_width as f32 * fraction) as u32).max(64),
             ((scope_height as f32 * fraction) as u32).max(64))
        } else {
            (scope_width, scope_height)
        };
        if advancing {
            let segments = self.scope_segments(
                graphics, samples, trace_w, trace_h);
            let segments = &segments[..];
            if let Some(gpu) = graphics.scope_gpu.as_mut() {
                if let Err(error) = gpu.resize(scope_width, scope_height) {
                    eprintln!("phosphor: scope resize: {error}");
                }
                gpu.advance(segments);
            }
            if let Some(cpu) = graphics.scope_cpu.as_mut() {
                // v3's CPU resolution law lives in trace_w/h (scope ×
                // fraction). The job snapshot makes the worker current
                // without any cross-thread settings plumbing.
                let fraction =
                    self.settings.cairo_resolution.clamp(0.25, 1.0);
                self.raster_generation = self.raster_generation.wrapping_add(1);
                cpu.worker.submit(crate::raster_worker::RasterJob {
                    generation: self.raster_generation,
                    segments: segments.to_vec(),
                    width: trace_w as usize,
                    height: trace_h as usize,
                    beam_focus: self.settings.beam_focus,
                    persistence: self.settings.persistence,
                    theme: self.current_theme(),
                    grid_enabled: self.settings.grid_enabled,
                    grid_spacing_fraction:
                        phosphor_beam::grid_spacing_fraction(
                            self.grid_gain),
                    display_scale: pixels_per_point * fraction,
                    scope_alpha: self.live_glass_alpha(),
                    advance: true,
                });
            }
        }
        // CPU restyle: theme/glass/grid changes must land on an IDLE
        // scope too. The GPU path re-reads them per frame; the CPU
        // frame only changed when new segments forced a job — so a
        // paused scope kept its stale look forever (glass toggled on
        // showed an opaque pane "stuck in AMOLED"). When the style
        // stamp changes without an advancing frame, submit a
        // restyle-only job: same planes, new composite.
        if graphics.scope_cpu.is_some() {
            let fraction =
                self.settings.cairo_resolution.clamp(0.25, 1.0);
            let style: RasterStyle = (
                self.current_theme(),
                self.live_glass_alpha(),
                self.settings.grid_enabled,
                phosphor_beam::grid_spacing_fraction(self.grid_gain),
                self.settings.beam_focus,
                self.settings.persistence,
                pixels_per_point * fraction,
                trace_w as usize,
                trace_h as usize,
            );
            if advancing {
                // the job above carried exactly this style
                self.raster_style_stamp = Some(style);
            } else if self.raster_style_stamp != Some(style) {
                self.raster_style_stamp = Some(style);
                self.raster_generation = self.raster_generation.wrapping_add(1);
                self.raster_restyle_pending = Some(self.raster_generation);
                if let Some(cpu) = graphics.scope_cpu.as_mut() {
                    cpu.worker.submit(crate::raster_worker::RasterJob {
                        generation: self.raster_generation,
                        segments: Vec::new(),
                        width: trace_w as usize,
                        height: trace_h as usize,
                        beam_focus: self.settings.beam_focus,
                        persistence: self.settings.persistence,
                        theme: style.0,
                        grid_enabled: self.settings.grid_enabled,
                        grid_spacing_fraction: style.3,
                        display_scale: style.6,
                        scope_alpha: style.1,
                        advance: false,
                    });
                }
            }
        }

        // CPU path: upload the newest PUBLISHED frame (the worker owns
        // the raster; a slow raster no longer drags the chrome — #5)
        if let Some(cpu) = graphics.scope_cpu.as_mut()
            && let Some(frame) = cpu.worker.take_frame()
        {
            // pending clears on the restyle's OWN frame (or on any
            // advancing frame — its job carried the fresh style); a
            // stale pre-restyle frame must not end the loop early
            if (frame.restyle && self.raster_restyle_pending == Some(frame.generation)) || advancing {
                self.raster_restyle_pending = None;
            }
            cpu.frame_size = (frame.width, frame.height);
            cpu.raster_ms = Some(frame.raster_ms);
            // the worker emits gamma-premultiplied RGBA (the GPU glass
            // shader's exact output form) — from_rgba_unmultiplied here
            // would premultiply a second time and dim the glass pane
            let image = egui::ColorImage::from_rgba_premultiplied(
                [frame.width, frame.height], &frame.pixels);
            match cpu.texture.as_mut() {
                Some(texture) => texture.set(image, Default::default()),
                None => {
                    cpu.texture = Some(graphics.egui_ctx.load_texture(
                        "scope-cpu", image, Default::default()));
                }
            }
        }

        // ---- egui chrome ----
        let mut raw_input = graphics.egui_state
            .take_egui_input(&graphics.window);
        let editing = graphics.egui_ctx.memory(|m| m.focused())
            .is_some_and(|id| self.text_focus_ids.contains(&id));
        filter_global_space(&mut raw_input.events, editing);
        let cpu_texture_id =
            graphics.scope_cpu.as_ref()
                .and_then(|c| c.texture.as_ref().map(|t| t.id()));
        // HUD numbers snapshot (the egui closure can't reach graphics)
        let graphics_scope_gpu_ms = graphics.scope_gpu.as_ref()
            .and_then(|g| g.gpu_frame_ms());
        let cpu_raster_ms = graphics.scope_cpu.as_ref()
            .and_then(|c| c.raster_ms);
        let mut scope_rect_out = self.scope_rect;
        let egui_ctx = graphics.egui_ctx.clone();
        self.player.tick_overlay();
        self.text_focus_ids.clear(); // chrome re-registers each frame
        // the mini has no strip or rail; fullscreen has them, revealed
        // on motion (design 3.2, item 28)
        let hide_chrome = self.is_mini;
        // client-area origin in GLOBAL coords — the menu popup spawns
        // at cursor + this (captured by the closure below)
        let full_output = egui_ctx.run(raw_input, |ctx| {
            self.apply_ui_style(ctx);
            if !hide_chrome {
                // the drawers lie over the scope and take no room from
                // it (item 31); the mini's playlist is a page of its
                // sheet instead
                self.ui_drawers(ctx);
            }
            // dialogs float above chrome; fullscreen shows them too now
            // that its strip can open them (item 28)
            self.ui_kit_editor(ctx);
            self.ui_postcard_dialog(ctx);
            self.ui_mix_panel(ctx);
            // the keys card lies over the drawers and the dialogs, on
            // its wash (item 32); the mini shows none
            if !hide_chrome {
                self.ui_keys_card(ctx);
            }
            // the photosensitivity prompt outranks the fullscreen
            // hide: a safety question is never deferred
            self.ui_epilepsy_prompt(ctx);
            // (the bottom status bar is gone — track state lives in the
            //  rail, fps is a scope overlay, transient notes
            //  are on-scope toasts; consolidation per the design pass)
            // The scope is the whole window; the strip, the rail and
            // the drawers lie over it (design 3.1, items 26 and 31)
            // and the strip and rail leave it while the pointer rests
            // (3.2)
            let scope_area = ctx.available_rect();
            let rail_shown = !hide_chrome && self.rail_shown();
            let chrome = if hide_chrome {
                // the mini has no chrome; back in the window it starts
                // shown and leaves by the usual rule
                self.chrome_opacity = 1.0;
                self.chrome_motion = Instant::now();
                0.0
            } else {
                self.chrome_fade(ctx, scope_area, editing)
            };
            // what is written on the picture sits where the chrome
            // leaves it bare: under the strip, and under or beside the
            // deck card in its top-left corner
            let picture = crate::controls::uncovered(scope_area, chrome);
            let deck = rail_shown.then(|| self.deck_kind(scope_area));
            let deck_shadow = deck.map(|(class, local)|
                crate::controls::deck_shadow(scope_area, chrome, class, local));
            let under_deck = egui::Rect::from_min_max(
                egui::pos2(picture.left(),
                           deck_shadow.map_or(picture.top(), |card| card.bottom())),
                picture.max);
            let central = egui::CentralPanel::default()
                .frame(egui::Frame::NONE);
            central.show(ctx, |ui| {
                scope_rect_out = ui.max_rect();
                if self.float.is_some() {
                    ui.painter().text(
                        scope_rect_out.center(),
                        egui::Align2::CENTER_CENTER,
                        "Floating over games  ·  P brings it back",
                        egui::FontId::proportional(14.0),
                        ui.visuals().weak_text_color());
                }
                let scope_response = ui.interact(
                    scope_rect_out, ui.id().with("scope"),
                    egui::Sense::click_and_drag());
                self.scope_focus_id = Some(scope_response.id);
                self.scope_hovered = scope_response.hovered();
                // right-click opens the menu inside the window: a card
                // here, a sheet over the mini (menu.rs). A second
                // right-click closes it there.
                if scope_response.secondary_clicked() && self.menu.is_none() {
                    let at = scope_response.interact_pointer_pos()
                        .unwrap_or(scope_rect_out.center());
                    self.menu = Some(
                        crate::menu::MenuState::open(self.is_mini, at));
                }
                // the mini's picture is its handle: egui decides what
                // a press was, the window acts on it after the frame
                if self.is_mini {
                    use crate::menu::Gesture;
                    let gesture = if scope_response.double_clicked() {
                        Some(Gesture::DoubleClick)
                    } else if scope_response
                        .drag_started_by(egui::PointerButton::Primary)
                    {
                        Some(Gesture::DragStart)
                    } else {
                        None
                    };
                    if let Some(gesture) = gesture {
                        // the zone is where the press began, not where
                        // the pointer has got to
                        let scale = ui.ctx().pixels_per_point() as f64;
                        let screen = ui.ctx().content_rect();
                        let zone = ui.input(|i| i.pointer.press_origin())
                            .and_then(|origin| mini_resize_zone(
                                origin.x as f64 * scale,
                                origin.y as f64 * scale,
                                screen.width() as f64 * scale,
                                screen.height() as f64 * scale));
                        self.mini_gesture = Some(crate::menu::route_mini(
                            self.menu.is_some(), true, gesture, zone));
                    }
                }
                // double-click-in-mini restore is owned by the winit
                // press handler ALONE (it must run before the WM move
                // grab). An egui double_clicked() here fired a SECOND
                // MiniToggle for the same physical gesture — the mini
                // left and re-entered in one drain, reading as
                // "double-click does nothing / flashes" (BUGLOG #11;
                // latent since #1 stopped eating mini presses).
                // compose: the pointer draws (desktop only, like v3);
                // compose forces XY so orbit-drag can't collide
                if self.composing && !self.is_mini {
                    self.compose_pointer(ui, &scope_response);
                }
                // drag-to-orbit (3D, desktop only — mini blocks drag,
                // the v3 asymmetry; wheel-dolly still works in mini)
                let is_3d = matches!(
                    self.settings.display_mode.as_str(),
                    "xyz_takens" | "helix");
                if is_3d && !self.is_mini && scope_response.dragged() {
                    let delta = scope_response.drag_delta();
                    self.camera_yaw += delta.x as f64 * 0.008;
                    self.camera_pitch = (self.camera_pitch
                        + delta.y as f64 * 0.008).clamp(-1.45, 1.45);
                    self.push_camera();
                    self.mark_orbit_interaction();
                }
                if let Some(texture_id) = cpu_texture_id {
                    ui.painter().image(
                        texture_id, scope_rect_out,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0),
                                                 egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE);
                }
                // now-playing overlay: top-left, 12 px margins (v3 §9)
                // — with the album art left of the title (the last
                // missing polish), fading on the same curve
                if self.mini_sheet_open() {
                    // the sheet is in front and its header names the
                    // track: no second line under it
                } else if self.is_mini {
                    // the mini wears the picture's own line (bottom-left,
                    // on a scrim), the same one the float draws. A track
                    // change fades it in and out; the pointer inside the
                    // mini recalls it for as long as it stays
                    let recall = ui.ctx().animate_bool_with_time(
                        egui::Id::new("mini-recall"),
                        ui.ctx().input(|input| input.pointer.has_pointer()),
                        0.12);
                    let fade = self.player.overlay_visible();
                    let fading = fade.is_some();
                    let fade_opacity =
                        fade.as_ref().map_or(0.0, |(_, _, opacity)| *opacity);
                    let names = match fade {
                        Some((title, subtitle, _)) => {
                            let artist = subtitle.as_deref()
                                .and_then(crate::on_picture::artist_of)
                                .map(str::to_string);
                            Some((title, artist))
                        }
                        None if recall > 0.0 => self.recall_names(),
                        None => None,
                    };
                    if let Some((title, artist)) = names {
                        // the art on hand belongs to the last title flashed
                        let art = self.overlay_art.as_ref()
                            .filter(|_| self.player.flashed_title() == title)
                            .map(|art| art.id());
                        crate::on_picture::track_line(
                            ui.painter(), scope_rect_out,
                            &crate::on_picture::TrackLine {
                                title: &title,
                                artist: artist.as_deref(),
                                art,
                                opacity: fade_opacity.max(recall),
                            });
                    }
                    if fading {
                        ui.ctx().request_repaint();
                    }
                } else if let Some((title, subtitle, opacity)) =
                    self.player.overlay_visible()
                {
                    // the full window's card: art, title and the line
                    // under it on the picture's scrim, top-left. While
                    // the deck card is up it says the same thing in the
                    // same corner, so this one shows as that one leaves.
                    let opacity = if deck.is_some() {
                        opacity * (1.0 - chrome.clamp(0.0, 1.0))
                    } else {
                        opacity
                    };
                    crate::on_picture::track_card(
                        ui.painter(), under_deck,
                        &crate::on_picture::TrackCard {
                            title: &title,
                            subtitle: subtitle.as_deref(),
                            art: self.overlay_art.as_ref()
                                .map(|art| art.id()),
                            opacity,
                        });
                    ui.ctx().request_repaint();
                }
                // no-signal hint: capture is live but the target has
                // been silent past the sleep window — a dark scope is
                // now a LABELED state, never a mystery black screen
                if matches!(self.beam_source,
                            BeamSource::Capture { .. }
                            | BeamSource::Mix { .. })
                    && self.quiet_frame_count > QUIET_FRAMES_BEFORE_SLEEP
                {
                    let label = self.beam_source.combo_label(|id| {
                        self.target_cache.iter()
                            .find(|t| t.combo_id() == id)
                            .map(|t| t.label.clone())
                    });
                    crate::on_picture::quiet_line(
                        ui.painter(), picture,
                        &format!("no signal · {label}"));
                    // the resting beam: a real CRT never shows
                    // nothing — with no deflection the electron beam
                    // sits at dead center as a small dot. Painted
                    // chrome-side (the engine is asleep; this costs
                    // zero frames), it settles in over ~a second via
                    // egui's one-shot animation and then holds still.
                    let settle = ui.ctx().animate_bool_with_time(
                        egui::Id::new("resting-beam"), true, 1.1);
                    let beam = self.current_theme().beam_color;
                    let center = scope_rect_out.center();
                    let paint_dot = |radius: f32, alpha: f32| {
                        ui.painter().circle_filled(
                            center, radius,
                            egui::Color32::from_rgba_unmultiplied(
                                (beam[0] * 255.0) as u8,
                                (beam[1] * 255.0) as u8,
                                (beam[2] * 255.0) as u8,
                                (alpha * settle) as u8));
                    };
                    paint_dot(9.0, 14.0);  // far halo
                    paint_dot(5.0, 46.0);  // glow
                    paint_dot(2.4, 210.0); // the beam itself
                } else {
                    // re-arm the settle so the dot fades in fresh the
                    // next time the scope goes quiet
                    ui.ctx().animate_bool_with_time(
                        egui::Id::new("resting-beam"), false, 0.2);
                }
                // the mini at rest is the beam and nothing else. Its frame
                // (the float's, 2 px of the picture's ink) is lit while it
                // is new, held for a move or a resize, a faint glow under
                // the pointer, and fades once it is set: Sway's own border
                // is off while it is the mini (Ben, 2026-12-08: "after I've
                // set it in place it's kinda ugly/unnecessary"; of the
                // dotted edge before: "so you can see where the borders
                // are")
                if self.is_mini {
                    let hover = ui.ctx().animate_bool_with_time(
                        egui::Id::new("mini-edge"),
                        ui.ctx().input(|input| input.pointer.has_pointer()),
                        0.12);
                    let now = Instant::now();
                    let lit = crate::on_picture::afterglow(self.mini_lit_until, now);
                    let held = self.mini_held
                        .is_some_and(|since| now.duration_since(since) < MINI_HELD_AT_MOST);
                    let light = if held {
                        1.0
                    } else {
                        lit.max(hover * crate::on_picture::MINI_GLOW)
                    };
                    if light > 0.0 {
                        crate::on_picture::place_frame(
                            ui.painter(), ui.ctx().content_rect(),
                            &crate::on_picture::PlaceFrame {
                                light, side: None, hint: false,
                            });
                    }
                    if lit > 0.0 || held {
                        ui.ctx().request_repaint();
                    }
                }
                // stats: on the picture's scrim at the top of the scope,
                // every mode (F cycles fps → all → off)
                if !self.mini_sheet_open()
                    && let Some(mode) = crate::on_picture::stats_mode(
                        self.settings.show_fps, self.settings.show_fps_detail)
                {
                    let stats = crate::on_picture::Stats {
                        fps: self.last_fps,
                        cpu_ms: self.last_work_ms,
                        cpu_p99_ms: self.work_p99_ms(),
                        gpu_ms: graphics_scope_gpu_ms,
                        raster_ms: cpu_raster_ms,
                        segments_per_second: self.segments_per_second,
                        sample_rate: self.settings.scope_sample_rate,
                        width: trace_w,
                        height: trace_h,
                        drops: self.dropped_frames,
                    };
                    crate::on_picture::stats(
                        ui.painter(), picture, mode, &stats, 1.0, deck_shadow);
                }
                // compose: the instruction sits at the centre of the
                // empty scope in the data style and fades on the first
                // stroke (design item 22; it was a line in the chrome)
                let compose_hint = ui.ctx().animate_bool_with_time(
                    ui.id().with("compose-hint"),
                    self.composing && !self.is_mini && self.float.is_none()
                        && !self.compose_drawing
                        && self.compose_loop_points.is_none(),
                    0.25);
                if compose_hint > 0.0 {
                    ui.painter().text(
                        scope_rect_out.center(),
                        egui::Align2::CENTER_CENTER,
                        crate::compose::HINT,
                        egui::FontId::monospace(12.5),
                        self.active_palette.ink_2.gamma_multiply(compose_hint));
                }
                // transient toast: bottom-center, sharp hairline frame,
                // fades over ~2.5 s (snapshot saved, vacuum notes…)
                if let Some((message, shown)) = self.toast.clone() {
                    let age = shown.elapsed().as_secs_f32();
                    if age < 2.5 {
                        let opacity =
                            (1.0 - (age - 1.8).max(0.0) / 0.7).clamp(0.0, 1.0);
                        let painter = ui.painter();
                        let galley = painter.layout_no_wrap(
                            message.clone(), egui::FontId::monospace(12.0),
                            self.active_palette.ink);
                        // one row above the quiet line, both above the
                        // rail while it shows
                        let box_rect = crate::on_picture::toast_rect(
                            picture, galley.size());
                        let center = box_rect.center();
                        let alpha = (opacity * 255.0) as u8;
                        painter.rect_filled(box_rect, 0.0, with_toast_alpha(
                            self.active_palette.surface, alpha));
                        painter.rect_stroke(box_rect, 0.0,
                            egui::Stroke::new(1.0, with_toast_alpha(
                                self.active_palette.line_strong, alpha)),
                            egui::StrokeKind::Inside);
                        painter.text(center, egui::Align2::CENTER_CENTER,
                            message, egui::FontId::monospace(12.0),
                            with_toast_alpha(self.active_palette.ink, alpha));
                        ui.ctx().request_repaint();
                    } else {
                        self.toast = None;
                    }
                }
            });
            // the strip and the deck card over the scope (items 25, 23, 26)
            if chrome > 0.0 {
                let fill = crate::controls::chrome_fill(
                    self.active_palette.surface,
                    self.settings.scope_glass.then(|| self.live_glass_alpha()));
                crate::controls::chrome_area(
                    ctx, "strip", crate::controls::strip_bar(scope_area),
                    fill, chrome, |ui| self.ui_strip(ui));
                if let Some((class, local)) = deck {
                    crate::controls::chrome_area(
                        ctx, "rail",
                        crate::controls::deck_card(scope_area, class, local),
                        fill, chrome, |ui| self.ui_rail(ui));
                }
            }
            self.menu_ui(ctx);
        });
        self.hide_cursor_with_chrome(graphics, hide_chrome);
        self.scope_rect = scope_rect_out;

        // BUGLOG #26: retain button focus for Tab/Enter navigation.
        // The text-only shortcut gate already keeps global hotkeys available.
        // Honor egui's requested follow-up paints (press/release
        // visuals, hover fades) — without this, chrome only repainted
        // on new input while the scope was quiet-asleep ("laggy").
        let repaint_delay = full_output
            .viewport_output
            .values()
            .map(|viewport| viewport.repaint_delay)
            .min()
            .unwrap_or(Duration::MAX);
        if repaint_delay < Duration::from_secs(1) {
            self.chrome_dirty = true;
            let due = Instant::now() + repaint_delay;
            self.next_frame_due =
                Some(self.next_frame_due.map_or(due, |d| d.min(due)));
        }

        let clipped = graphics.egui_ctx.tessellate(
            full_output.shapes, full_output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [graphics.config.width,
                             graphics.config.height],
            pixels_per_point: full_output.pixels_per_point,
        };

        let mut encoder = graphics.device.create_command_encoder(
            &Default::default());

        // Scope first: clears the whole surface with the theme's
        // background, deposits the glow inside the scope rect.
        // Glass: the pane's opacity is the per-style tint; the clear
        // is premultiplied so the compositor sees the desktop through.
        // The theme resolves PER FRAME here: the beam color cycle
        // (v4.1) animates the Custom beam — timer mode on the wall
        // clock, track mode per song (v4.2) — so the clear color, the
        // GPU renderer, and the raster jobs all read the same instant.
        let theme = self.current_theme();
        let glass_alpha = self.live_glass_alpha() as f64;
        let background = wgpu::Color {
            r: (theme.background_color[0] as f64).powf(2.2) * glass_alpha,
            g: (theme.background_color[1] as f64).powf(2.2) * glass_alpha,
            b: (theme.background_color[2] as f64).powf(2.2) * glass_alpha,
            a: glass_alpha,
        };
        if self.float.is_none()
            && let Some(gpu) = graphics.scope_gpu.as_mut()
        {
            gpu.scope_alpha = glass_alpha as f32;
            gpu.theme = theme; // the cycle's per-frame color (v4.1)
            // clamp to the ACQUIRED surface: on a shrink (mini) the
            // egui rect is one frame stale and a scissor outside the
            // render target is a validation error
            let surface_w = graphics.config.width as f32;
            let surface_h = graphics.config.height as f32;
            let x = scope_physical.min.x.clamp(0.0, surface_w - 1.0);
            let y = scope_physical.min.y.clamp(0.0, surface_h - 1.0);
            let w = scope_physical.width().max(1.0).min(surface_w - x);
            let h = scope_physical.height().max(1.0).min(surface_h - y);
            gpu.composite_into(&mut encoder, &view, (x, y, w, h),
                               Some(background));
        }

        // egui on top (Load — never clear over the scope)
        for (id, delta) in &full_output.textures_delta.set {
            graphics.egui_renderer.update_texture(
                &graphics.device, &graphics.queue, *id, delta);
        }
        graphics.egui_renderer.update_buffers(
            &graphics.device, &graphics.queue, &mut encoder,
            &clipped, &screen);
        {
            let load = if graphics.scope_gpu.is_some()
                && self.float.is_none()
            {
                wgpu::LoadOp::Load
            } else if glass_alpha < 1.0 && cpu_texture_id.is_some() {
                // CPU glass: the frame texture carries the pane's
                // alpha and covers the whole central panel — a tinted
                // clear UNDER it would stack a second pane (alpha
                // T + T(1-T), not T) and halve the desktop bleed.
                // Transparent beneath, the egui blend lands exactly
                // where the GPU compositor does.
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                wgpu::LoadOp::Clear(background)
            };
            let pass = encoder.begin_render_pass(
                &wgpu::RenderPassDescriptor {
                    label: Some("chrome"),
                    color_attachments: &[Some(
                        wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                    ..Default::default()
                });
            let mut pass = pass.forget_lifetime();
            graphics.egui_renderer.render(&mut pass, &clipped, &screen);
        }
        for id in &full_output.textures_delta.free {
            graphics.egui_renderer.free_texture(id);
        }
        graphics.queue.submit([encoder.finish()]);
        graphics.window.pre_present_notify();
        frame.present();
        graphics.presented_size = Some(winit::dpi::PhysicalSize::new(
            graphics.config.width, graphics.config.height));
        // a restyle frame is still baking in the worker: keep the
        // redraw loop alive past the idle early-out until it lands
        // (bounded by one raster's duration)
        if self.raster_restyle_pending.is_some() {
            self.chrome_dirty = true;
            // BUGLOG #27: poll the worker without an uncapped GPU redraw loop.
            let due = Instant::now() + Duration::from_millis(16);
            self.next_frame_due = Some(self.next_frame_due.map_or(due, |d| d.min(due)));
        }
        true
    }
}

impl ApplicationHandler<()> for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_none() {
            self.init_graphics(event_loop);
        }
    }

    /// The control socket's wake: a queued request is waiting. Request a
    /// redraw so the next tick drains it (mirrors wake_render_loop's
    /// window poke, without disturbing the quiet-law counters).
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {
        if self.float.as_ref().is_some_and(|float| float.closed()) {
            geom_log!("float: closed by the compositor");
            self.float = None;
            self.chrome_dirty = true;
        }
        // the hand on the placing sheet: move the float, and keep where a
        // gesture left it
        let pumped = self.float.as_mut().map(|float| {
            let pumped = float.pump();
            if pumped.done {
                let _ = float.set_placing(false);
                geom_log!("float: placed, {:?}", float.place());
            }
            pumped
        });
        if pumped.is_some_and(|pumped| pumped.settled || pumped.done) {
            self.keep_float_place();
        }
        if let Some(float) = self.float.as_mut() {
            // a configure, or a ctl request: answer on the deadline path,
            // which does not wait for the main window's frame callback
            float.dirty = true;
            self.chrome_dirty = true;
            self.next_frame_due = Some(Instant::now());
        } else {
            // no float: a visible window answers within a frame; a
            // covered one never does, so about_to_wait ticks after this
            self.covered_wake.get_or_insert(Instant::now() + COVERED_WAKE);
        }
        if let Some(graphics) = &self.graphics {
            graphics.window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop,
                    id: WindowId, event: WindowEvent) {
        // An overlay or a destroyed window can still have queued events. They are not main-window events.
        if self.graphics.as_ref().is_none_or(|g| g.window.id() != id) { return; }
        if let Some(graphics) = self.graphics.as_mut() {
            let response = graphics.egui_state
                .on_window_event(&graphics.window, &event);
            // RedrawRequested answers repaint=true by definition —
            // honoring it would busy-loop past the frame pacing.
            if response.repaint
                && !matches!(event, WindowEvent::RedrawRequested)
            {
                self.chrome_dirty = true;
                graphics.window.request_redraw();
            }
        }
        // the card closes when the window loses focus; the mini's sheet
        // closes on pointer-leave instead (menu.rs)
        if matches!(event, WindowEvent::Focused(false))
            && self.menu.as_ref().is_some_and(
                |menu| menu.kind == crate::menu::MenuKind::Full)
        {
            self.close_menu();
        }
        match event {
            WindowEvent::CloseRequested => {
                // clean shutdown: the catch-all save (v3 §18 law —
                // most keys only reach disk here)
                self.settings.save(&default_path()).ok();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0
                    && let Some(goal) = self.geometry_goal.as_mut()
                {
                    goal.observe_resize(size, Instant::now());
                }
                if let Some(graphics) = self.graphics.as_mut() {
                    graphics.apply_surface_size(size);
                    // chrome MUST repaint even while quiet-asleep, or
                    // freshly exposed regions present as black bands
                    self.chrome_dirty = true;
                    graphics.window.request_redraw();
                }
                geom_log!("Resized({}x{}) window={id:?} mini={} entering={} goal={}",
                          size.width, size.height, self.is_mini,
                          self.mini_entering.is_some_and(|t| {
                              t.elapsed() < Duration::from_millis(400)
                          }),
                          self.geometry_goal.is_some());
                // mini stays square: a WM corner-resize can skew it —
                // re-square once the drag settles (shares the
                // magnetism settle timer)
                if self.is_mini {
                    let entering = self.mini_entering.is_some_and(|t| {
                        t.elapsed() < Duration::from_millis(400)
                    });
                    // the square side follows the axis the USER
                    // dragged: east/west = width, north/south =
                    // height, corners = the larger. max() alone
                    // meant an edge drag could never SHRINK the mini
                    // (the untouched axis always won) — half of
                    // "resizing is a bit glitchy"
                    use winit::window::ResizeDirection as Dir;
                    let side = match self.mini_resize_axis {
                        Some(Dir::East | Dir::West) => size.width,
                        Some(Dir::North | Dir::South) => size.height,
                        _ => size.width.max(size.height),
                    }.clamp(140, 1000) as i64;
                    // a skew only counts as a user corner-drag when it
                    // is NOT part of the set_mini_mode entry burst —
                    // otherwise our own request_inner_size loops. A
                    // rectangle mid-goal is the WM's transient, not a
                    // drag (user presses kill the goal): never arm
                    // a re-square against a converging switch.
                    if size.width != size.height && !entering
                        && self.geometry_goal.is_none()
                    {
                        self.mini_resquare = Some(side);
                    }
                    // persist ONLY settled squares: a mid-flight WM
                    // restore (fullscreen exit, mode switch) arrives
                    // rectangular and was clobbering mini_size
                    if size.width == size.height {
                        self.settings.mini_size = side;
                    }
                    self.mini_settle = Some(
                        Instant::now() + Duration::from_millis(180));
                } else if !self.is_fullscreen
                    && self.geometry_goal.is_none()
                    && self.mini_pending.is_none()
                {
                    // persist the normal-window SIZE — it was read at
                    // launch but never written back: any resize was
                    // forgotten on quit ("not remembering last
                    // location", the size half). Same guards as the
                    // position: no transients, no maximized dims.
                    let maximized = self.graphics.as_ref()
                        .is_some_and(|g| g.window.is_maximized());
                    let wanted = (
                        self.settings.window_width.max(320) as u32,
                        self.settings.window_height.max(240) as u32);
                    let back = if maximized { None } else {
                        launch_size_fix(
                            (size.width, size.height),
                            self.settings.mini_size, wanted,
                            self.launch_at.map(|at| at.elapsed()))
                    };
                    if let Some((width, height)) = back {
                        // one shot: whatever comes next is the user's
                        self.launch_at = None;
                        geom_log!("launch: handed the mini's {}x{}, \
                                   asking for {width}x{height}",
                                  size.width, size.height);
                        if let Some(graphics) = self.graphics.as_mut() {
                            graphics.request_size(
                                winit::dpi::PhysicalSize::new(width, height));
                        }
                    } else if !maximized && size.width >= 320
                        && size.height >= 240
                    {
                        self.settings.window_width = size.width as i64;
                        self.settings.window_height = size.height as i64;
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_position = (position.x, position.y);
                // hover hint: advertise the mini resize zones so the
                // edges/corners are discoverable. Only over the BARE
                // scope (occlusion-aware) — over a dialog/pane egui
                // owns the cursor; and only on CHANGE, restoring
                // Default ourselves when we stop (egui_winit's cursor
                // cache never saw our set_cursor, so it won't —
                // BUGLOG #19, "the cursor gets very messed up").
                if self.is_mini
                    && let Some(graphics) = &self.graphics
                {
                    let size = graphics.window.inner_size();
                    let desired = if self.scope_hovered {
                        mini_resize_zone(
                            position.x, position.y,
                            size.width as f64, size.height as f64,
                        )
                        .map(resize_cursor)
                    } else {
                        None
                    };
                    if desired != self.forced_cursor {
                        graphics.window.set_cursor(desired.unwrap_or(
                            winit::window::CursorIcon::Default));
                        self.forced_cursor = desired;
                    }
                }
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left, ..
            } if self.composing && !self.is_mini => {
                // the render loop may be asleep between strokes; a
                // press must wake it or egui never sees the drag
                // start (v3: press itself started the render loop)
                self.wake_render_loop();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left, ..
            } if self.is_mini => {
                // claim keyboard focus on every mini press (BUGLOG #5).
                // Nothing else happens here: egui sees the press first,
                // and a move, a resize or a restore starts from its
                // verdict after the frame (menu::route_mini), so this
                // arm can no longer eat a release egui needed.
                if let Some(graphics) = &self.graphics {
                    graphics.window.focus_window();
                }
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Released,
                button: winit::event::MouseButton::Left, ..
            } if self.is_mini => {
                // the WM drag grab ends on button-up (winit gives no
                // dedicated drag-end event); clear the defer flag and
                // re-arm the settle so ONE re-square + ONE snap lands
                if self.mini_drag_active {
                    self.mini_drag_active = false;
                    self.mini_settle = Some(
                        Instant::now() + Duration::from_millis(180));
                }
                self.end_mini_hold();
            }
            WindowEvent::CursorEntered { .. } if self.is_mini => {
                // the pointer is back: a move or a resize Sway was running
                // is over (Sway sends this enter when its grab ends)
                self.end_mini_hold();
            }
            WindowEvent::CursorLeft { .. } if self.is_mini => {
                // pointer left the window: any WM drag is over, and the
                // resize hint no longer applies
                self.mini_drag_active = false;
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                geom_log!("key {:?} state={:?} synthetic={} repeat={}",
                          event.logical_key, event.state, is_synthetic,
                          event.repeat);
                // v3 law: the window handles keys unless a text entry
                // is being edited. egui grabs widget focus liberally
                // (buttons included), so gate ONLY on an egui widget
                // holding focus AND expecting text — otherwise our
                // table wins first, like GTK's window-level handler.
                // The gate is OUR text registry: egui 0.33's
                // wants_keyboard_input() is literally
                // focused().is_some(), and clicked buttons KEEP focus
                // — gating on it killed every shortcut after the
                // first click (Ben's "Show FPS doesn't work at all").
                let editing = self.graphics.as_ref()
                    .and_then(|g| g.egui_ctx.memory(|m| m.focused()))
                    .is_some_and(|id| self.text_focus_ids.contains(&id));
                // Escape with ANY popup open (combo dropdown, our
                // context menu) belongs to the popup — egui closes it
                // with this same press; the leave-cascade waits for a
                // clean Escape. Without this, closing a dropdown with
                // Escape QUIT THE APP from a normal window (bit our
                // own receipt rig before it bit a user).
                let escape_owned_by_popup =
                    event.logical_key
                        == winit::keyboard::Key::Named(
                            winit::keyboard::NamedKey::Escape)
                    && (self.menu.is_some()
                        || self.graphics.as_ref().is_some_and(
                            |g| egui::Popup::is_any_open(
                                &g.egui_ctx)));
                if escape_owned_by_popup
                    && event.state
                        == winit::event::ElementState::Pressed
                    && self.menu.is_some()
                {
                    // Esc steps back out of a page first, then closes
                    self.menu_escape();
                }
                // X11 SYNTHESIZES key events around focus changes (the
                // WM re-decorating on a mode switch is a focus dance)
                // and winit forwards them flagged is_synthetic. They
                // are state-sync noise, not user keystrokes: a
                // synthetic M-Pressed re-delivered during leave-mini
                // re-toggled the mini 7 ms after the real press —
                // "pressing M does nothing / the window flashes"
                // (BUGLOG #11; receipted live on nested Muffin).
                let widget_navigation = self.graphics.as_ref().is_some_and(|g| {
                    let focused = g.egui_ctx.memory(|m| m.focused());
                    owns_navigation(&event.logical_key, focused,
                        self.scope_focus_id, egui::Popup::is_any_open(&g.egui_ctx))
                });
                if !editing && !widget_navigation && !escape_owned_by_popup && !is_synthetic
                    && event.state == winit::event::ElementState::Pressed
                {
                    match self.handle_key(&event.logical_key) {
                        crate::keyboard::KeyOutcome::CloseRequested => {
                            self.settings.save(&default_path()).ok();
                            event_loop.exit();
                        }
                        _ => {
                            self.chrome_dirty = true;
                            if let Some(graphics) = &self.graphics {
                                graphics.window.request_redraw();
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // scope-wheel gate: the scope widget's own hover state
                // (occlusion-aware, from the last egui pass). NOT
                // wants_pointer_input() — the CentralPanel is an egui
                // area, so that was true over the bare scope and every
                // scope-wheel behavior silently died.
                if self.scope_hovered {
                    let notches = match delta {
                        winit::event::MouseScrollDelta::LineDelta(_, y) =>
                            y as f64,
                        winit::event::MouseScrollDelta::PixelDelta(p) =>
                            p.y / 40.0,
                    };
                    let is_3d = matches!(
                        self.settings.display_mode.as_str(),
                        "xyz_takens" | "helix");
                    if self.is_mini && self.ctrl_down {
                        // Ctrl+scroll resizes the mini view (v3 §6.4)
                        let size = (self.settings.mini_size as f64
                                    + notches * 20.0)
                            .clamp(140.0, 1000.0) as i64;
                        self.actions.push(UiAction::MiniSizePreset(size));
                    } else if is_3d && !self.composing {
                        // wheel-dolly (§8.2: 0.92 in / 1.09 out,
                        // clamp 1.6..8.0 — works in mini too)
                        let factor = if notches > 0.0 { 0.92 } else { 1.09 };
                        self.camera_dolly =
                            (self.camera_dolly * factor).clamp(1.6, 8.0);
                        self.push_camera();
                        self.mark_orbit_interaction();
                    } else if self.composing && !self.is_mini {
                        // scroll while composing = pitch (v3: ×1.06
                        // per notch, 20–400 Hz, regenerate debounced)
                        self.retune_compose(notches);
                    } else {
                        // wheel on the scope = gain — MULTIPLICATIVE
                        // so steps feel even across 0.1..6.0 (linear
                        // +0.15 was mushy low and jumpy high — Ben's
                        // "inconsistent zoom" feedback)
                        let factor = 1.08f32.powf(notches as f32);
                        self.settings.gain =
                            (self.settings.gain * factor).clamp(crate::protocol::GAIN_MIN as f32, crate::protocol::GAIN_MAX as f32);
                        self.actions.push(UiAction::SignalTuning);
                    }
                    self.chrome_dirty = true;
                    if let Some(graphics) = &self.graphics {
                        graphics.window.request_redraw();
                    }
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.ctrl_down = modifiers.state().control_key();
            }
            WindowEvent::Moved(position) => {
                geom_log!("Moved({},{}) mini={} fs={} goal={} pending={}",
                          position.x, position.y, self.is_mini,
                          self.is_fullscreen, self.geometry_goal.is_some(),
                          self.mini_pending.is_some());
                // a mode switch in flight emits TRANSIENT positions
                // (the WM re-decorating, the goal re-asserting) —
                // recording those poisoned the remembered location
                let converging = self.geometry_goal.is_some()
                    || self.mini_pending.is_some();
                if self.is_mini {
                    // magnetism: settle 180 ms after the LAST move
                    self.mini_settle = Some(
                        Instant::now() + Duration::from_millis(180));
                    // the mini's spot follows its drags directly —
                    // waiting for the settle's snap lost the position
                    // when a quit or M beat the 180 ms timer
                    if !converging {
                        self.settings.mini_x = Some(position.x as i64);
                        self.settings.mini_y = Some(position.y as i64);
                    }
                } else if !self.is_fullscreen && !converging {
                    // persist the normal-window position (v3 law: not
                    // while tiled/maximized/mini) — restored at launch
                    let maximized = self.graphics.as_ref()
                        .is_some_and(|g| g.window.is_maximized());
                    if !maximized {
                        self.settings.window_x = Some(position.x as i64);
                        self.settings.window_y = Some(position.y as i64);
                    }
                }
            }
            WindowEvent::DroppedFile(path) => {
                // whole-window drop target (v3 §1.5): .phoskit files
                // validate → install → activate; audio files become
                // the playlist verbatim and the first one plays
                let lower = path.to_string_lossy().to_lowercase();
                if lower.ends_with(".phoskit") {
                    self.import_kit_file(&path);
                } else if crate::player::is_audio_path(&path)
                    && path.exists()
                {
                    self.player.playlist = vec![path.clone()];
                    self.player.playlist_index = 0;
                    self.play_file(&path, false);
                }
                self.chrome_dirty = true;
            }
            WindowEvent::RedrawRequested => {
                self.covered_wake = None;
                let keep_going = self.redraw();
                if keep_going && self.render_loop_active {
                    // paced by a ROLLING deadline (about_to_wait fires
                    // it): period anchors to the previous due, not to
                    // "now + period" — the absolute form loses the
                    // frame's own work time and lands ~152 on a 165 Hz
                    // panel (measured; ≥157 is the wave-2 law).
                    let cap = self.cap_hz();
                    if cap > 0.0 {
                        let period = Duration::from_secs_f64(1.0 / cap);
                        let now = Instant::now();
                        let due = match self.next_frame_anchor {
                            Some(anchor) if anchor + period > now =>
                                anchor + period,
                            _ => now, // fell behind: re-anchor
                        };
                        self.next_frame_anchor = Some(due);
                        self.next_frame_due = Some(due);
                    } else if let Some(graphics) = &self.graphics {
                        graphics.window.request_redraw();
                    }
                }
                // what egui decided a mini press was (menu::route_mini)
                if let Some(owner) = self.mini_gesture.take() {
                    self.act_on_mini_gesture(owner);
                }
                if self.quit_requested {
                    self.settings.save(&default_path()).ok();
                    event_loop.exit();
                }
                if let Some(limit) = self.args.exit_after
                    && self.started.elapsed().as_secs_f64() >= limit
                {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    /// The last callback, and the last moment the Wayland connection is
    /// alive: `run_app` drops the event loop (and disconnects the display)
    /// before the Shell goes. Whatever holds proxies on winit's connection
    /// has to go HERE. egui-winit's clipboard is the one that bit: its
    /// worker thread destroys its selection proxies when the Clipboard
    /// drops, and after the disconnect that is a use-after-free inside
    /// `wl_proxy_destroy` (SIGSEGV on every quit, 4.7.4 and before).
    /// The float goes first: its surface was made on this device.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.float = None;
        self.graphics = None;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // geometry convergence: re-apply the mode-switch goal until
        // the WM actually delivers it (positions within 8 px — frame
        // insets shift outer coords; sizes exact)
        if let Some(goal) = self.geometry_goal.as_mut()
            && let Some(graphics) = &mut self.graphics
        {
            let now = Instant::now();
            let size_ok = {
                let size = graphics.window.inner_size();
                size == goal.size && graphics.config.width == size.width
                    && graphics.config.height == size.height
            };
            let position_ok = goal.position.is_none_or(|want| {
                graphics.window.outer_position().is_ok_and(|have| {
                    (have.x - want.x).abs() <= 8
                        && (have.y - want.y).abs() <= 8
                })
            });
            let settled = geometry_settled(&mut goal.settled_since,
                size_ok && position_ok && graphics.presented_size == Some(goal.size), now);
            if settled || goal.expired(now) {
                geom_log!("goal ended: size_ok={size_ok} pos_ok={} \
                           expired={} outer {:?} inner {:?}",
                          position_ok, goal.expired(now),
                          graphics.window.outer_position().ok(),
                          graphics.window.inner_size());
                self.geometry_goal = None;
            } else if now.duration_since(goal.last_apply)
                >= Duration::from_millis(120)
            {
                goal.last_apply = now;
                geom_log!("goal re-apply: size_ok={size_ok} \
                           pos_ok={position_ok} want {}x{} at {:?} \
                           have outer {:?} inner {:?}",
                          goal.size.width, goal.size.height,
                          goal.position,
                          graphics.window.outer_position().ok(),
                          graphics.window.inner_size());
                if !size_ok {
                    graphics.request_size(goal.size);
                    self.chrome_dirty = true;
                }
                if !position_ok && let Some(position) = goal.position {
                    graphics.window.set_outer_position(position);
                }
            }
        }
        // staged fullscreen→mini, step two: the un-fullscreen has
        // landed — NOW the mini geometry sticks (one M press total)
        if let Some(due) = self.mini_pending
            && Instant::now() >= due
        {
            self.mini_pending = None;
            if !self.is_mini && !self.is_fullscreen
                && let Some(mut graphics) = self.graphics.take()
            {
                self.set_mini_mode(true, &mut graphics);
                self.graphics = Some(graphics);
            }
        }
        // the mini's sheet closes by itself once the pointer has been
        // outside the square for 400 ms
        if self.menu.as_ref().and_then(|menu| menu.leave_due())
            .is_some_and(|due| Instant::now() >= due)
        {
            self.close_menu();
        }
        // mini magnetism settle (fires even while the loop idles)
        if let Some(due) = self.mini_settle
            && Instant::now() >= due
        {
            if !self.is_mini {
                // belt to set_mini_mode's braces: a settle must never
                // act on a non-mini window (BUGLOG #11)
                self.mini_settle = None;
                self.mini_resquare = None;
            } else if self.menu.is_some() {
                // never re-square/snap under an OPEN menu — the window
                // sliding out from beneath it was the mini right-click
                // glitch. Defer until the menu closes.
                self.mini_settle = Some(
                    Instant::now() + Duration::from_millis(180));
            } else if self.mini_drag_active {
                // A WM drag is still marked live and no button-release
                // or cursor-leave cleared it (winit gives no drag-end
                // event, and some WMs swallow the release). Re-squaring
                // now would fight the WM's active grab, so DON'T — clear
                // the flag (belt-and-braces) and defer the single
                // re-square to the next quiet settle.
                self.mini_drag_active = false;
                self.mini_settle = Some(
                    Instant::now() + Duration::from_millis(180));
            } else {
                self.mini_settle = None;
                if let Some(mut graphics) = self.graphics.take() {
                    // square first (a corner/edge drag may have skewed
                    // it), then snap to the work-area edges — ONE of
                    // each, now that the drag has truly ended
                    if let Some(side) = self.mini_resquare.take() {
                        geom_log!("settle re-square to {side}");
                        self.chrome_dirty = true;
                        graphics.request_size(
                            winit::dpi::PhysicalSize::new(
                                side as u32, side as u32));
                    }
                    self.mini_resize_axis = None;
                    // never snap while a mode-switch goal is still
                    // converging — two authorities moved the window
                    // in opposite directions ("moving on its own")
                    if self.geometry_goal.is_none() {
                        self.snap_mini_to_edges(&graphics);
                    }
                    self.graphics = Some(graphics);
                }
            }
        }
        let mut wake_at = self.mini_settle;
        if self.geometry_goal.is_some() {
            let due = Instant::now() + Duration::from_millis(120);
            wake_at = Some(wake_at.map_or(due, |w| w.min(due)));
        }
        if let Some(due) = self.mini_pending {
            wake_at = Some(wake_at.map_or(due, |w| w.min(due)));
        }
        if let Some(due) = self.menu.as_ref().and_then(|menu| menu.leave_due()) {
            wake_at = Some(wake_at.map_or(due, |w| w.min(due)));
        }
        if (self.render_loop_active || self.chrome_dirty)
            && let Some(due) = self.next_frame_due
        {
            let due = match self.float_floor() {
                Some(floor) if self.float.is_some() => due.max(floor),
                _ => due,
            };
            if Instant::now() >= due {
                self.next_frame_due = None;
                if self.float.is_some() {
                    self.float_tick();
                    if self.quit_requested {
                        self.settings.save(&default_path()).ok();
                        self.float = None;
                        event_loop.exit();
                    }
                } else if let Some(graphics) = &self.graphics {
                    graphics.window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::Poll);
                return;
            }
            wake_at = Some(wake_at.map_or(due, |w| w.min(due)));
        }
        if let Some(due) = self.covered_wake {
            if Instant::now() < due {
                wake_at = Some(wake_at.map_or(due, |w| w.min(due)));
            } else {
                self.covered_wake = None;
                // Fifo would block this thread on the frame callback the
                // covered window is not getting: there the request waits
                let blocking = self.graphics.as_ref().is_none_or(|graphics|
                    graphics.config.present_mode == wgpu::PresentMode::Fifo);
                if !blocking {
                    geom_log!("covered wake: ticking without a redraw event");
                    if self.float.is_some() {
                        self.float_tick();
                    } else {
                        self.redraw();
                    }
                    if self.quit_requested {
                        self.settings.save(&default_path()).ok();
                        self.float = None;
                        event_loop.exit();
                    }
                    event_loop.set_control_flow(ControlFlow::Poll);
                    return;
                }
            }
        }
        match wake_at {
            Some(due) => event_loop
                .set_control_flow(ControlFlow::WaitUntil(due)),
            // faded out: pure event-driven idle (zero CPU) — capture
            // or playback start calls wake_render_loop
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

/// Decode the embedded 4-panel scope icon for the window title bar /
/// taskbar. None on any decode error (an icon is never load-bearing).
fn load_window_icon() -> Option<winit::window::Icon> {
    let bytes = include_bytes!("../assets/icon-64.png");
    let decoder = png::Decoder::new(std::io::Cursor::new(&bytes[..]));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    // The asset is RGBA8, but a re-export once flattened it to RGB and
    // the icon silently vanished from the window list — accept both.
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => buffer
            .chunks_exact(3)
            .flat_map(|px| [px[0], px[1], px[2], 255])
            .collect(),
        _ => return None,
    };
    winit::window::Icon::from_rgba(rgba, info.width, info.height).ok()
}

/// Mini resize hit-test (PURE). Corners win a 26 px box at each corner;
/// edges take an 8 px margin; the interior is a move zone → None.
/// Corners take precedence over edges (a corner box overlaps two edge
/// margins). Coordinates are physical pixels inside the mini window.
fn mini_resize_zone(x: f64, y: f64, width: f64, height: f64)
    -> Option<winit::window::ResizeDirection> {
    use winit::window::ResizeDirection;
    const CORNER: f64 = 26.0;
    const EDGE: f64 = 8.0;
    let left = x <= CORNER;
    let right = x >= width - CORNER;
    let top = y <= CORNER;
    let bottom = y >= height - CORNER;
    // corners first (they overlap the edge margins)
    if top && left {
        return Some(ResizeDirection::NorthWest);
    }
    if top && right {
        return Some(ResizeDirection::NorthEast);
    }
    if bottom && left {
        return Some(ResizeDirection::SouthWest);
    }
    if bottom && right {
        return Some(ResizeDirection::SouthEast);
    }
    // then edges
    if x <= EDGE {
        return Some(ResizeDirection::West);
    }
    if x >= width - EDGE {
        return Some(ResizeDirection::East);
    }
    if y <= EDGE {
        return Some(ResizeDirection::North);
    }
    if y >= height - EDGE {
        return Some(ResizeDirection::South);
    }
    None
}

/// The winit cursor icon that advertises a resize zone (hover hint).
fn resize_cursor(dir: winit::window::ResizeDirection)
    -> winit::window::CursorIcon {
    use winit::window::{CursorIcon, ResizeDirection};
    match dir {
        ResizeDirection::North => CursorIcon::NResize,
        ResizeDirection::South => CursorIcon::SResize,
        ResizeDirection::East => CursorIcon::EResize,
        ResizeDirection::West => CursorIcon::WResize,
        ResizeDirection::NorthEast => CursorIcon::NeResize,
        ResizeDirection::NorthWest => CursorIcon::NwResize,
        ResizeDirection::SouthEast => CursorIcon::SeResize,
        ResizeDirection::SouthWest => CursorIcon::SwResize,
    }
}

/// Work-area cache TTL decision (PURE): true → the cached value is
/// still usable, false → re-query xprop. 30 s: a panel rarely moves.
fn workarea_cache_fresh(age: Duration) -> bool {
    age < Duration::from_secs(30)
}

/// Scale a chrome color's alpha for the fading toast.
fn with_toast_alpha(color: egui::Color32, alpha: u8) -> egui::Color32 {
    // Color32 holds premultiplied bytes: fading it is one multiply on
    // all four. (Rebuilding from r/g/b as if straight darkened every
    // translucent token a second time.)
    color.gamma_multiply_u8(alpha)
}

pub fn run(arguments: &[String]) -> i32 {
    let args = parse_args(arguments);
    let mut shell = match Shell::new(args) {
        Ok(shell) => shell,
        Err(message) => {
            eprintln!("phosphor: {message}");
            return 4;
        }
    };
    // with_user_event: the control socket's server thread pokes an
    // EventLoopProxy to wake the (otherwise ControlFlow::Wait) loop so
    // it drains and answers a queued command.
    let event_loop = match EventLoop::<()>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("phosphor: event loop: {error}");
            return 4;
        }
    };
    shell.control = crate::control::spawn(event_loop.create_proxy());
    shell.float_wake = Some(event_loop.create_proxy());
    let code = match event_loop.run_app(&mut shell) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("phosphor: {error}");
            4
        }
    };
    // `exiting` already dropped the float and the graphics while the
    // display was alive; this covers a run_app that failed before it
    shell.float = None;
    code
}

#[cfg(test)]
mod tests {
    use super::{float_cadence, mini_resize_zone, select_surface_format, workarea_cache_fresh};

    #[test]
    fn recall_names_the_track_that_plays_now() {
        use super::recall_pick;
        let some = |text: &str| Some(text.to_string());
        let linked = |status: &str, title: Option<String>, artist: Option<String>| {
            let status = status.to_string();
            move || Some((status, title, artist))
        };
        // Phosphor's own file wins, and the linked player is not asked
        assert_eq!(
            recall_pick(Some(("galore".into(), some("Oklou"))),
                        || panic!("asked the linked player")),
            Some(("galore".into(), some("Oklou"))));
        // a linked player that plays or is paused is named
        assert_eq!(recall_pick(None, linked("Playing", some("ict"), some("Oklou"))),
                   Some(("ict".into(), some("Oklou"))));
        assert_eq!(recall_pick(None, linked("Paused", some("ict"), some(""))),
                   Some(("ict".into(), None)));
        // stopped, untitled or absent: nothing to recall
        assert_eq!(recall_pick(None, linked("Stopped", some("ict"), None)), None);
        assert_eq!(recall_pick(None, linked("Playing", some(""), None)), None);
        assert_eq!(recall_pick(None, linked("Playing", None, None)), None);
        assert_eq!(recall_pick(None, || None), None);
    }
    use super::{TargetAsk, target_ask};

    #[test]
    fn ctl_target_refuses_what_is_not_there() {
        let graph = |id: &str| match id {
            "device:sink.monitor" => Some(false),
            "app:mpv" | "app:game" => Some(true),
            _ => None,
        };
        assert_eq!(target_ask("device:sink.monitor", graph), Ok(TargetAsk::One));
        assert_eq!(target_ask("app:mpv", graph), Ok(TargetAsk::One));
        assert_eq!(target_ask("mix:app:mpv+app:game", graph),
                   Ok(TargetAsk::Mix(vec!["app:mpv".into(), "app:game".into()])));
        // the two that answered ok and started nothing
        assert!(target_ask("", graph).is_err());
        assert!(target_ask("87", graph).unwrap_err().contains("'87'"));
        // a mix is whole or it is refused
        assert!(target_ask("mix:", graph).is_err());
        assert!(target_ask("mix:app:mpv+app:gone", graph)
            .unwrap_err().contains("app:gone"));
        assert!(target_ask("mix:app:mpv+device:sink.monitor", graph)
            .unwrap_err().contains("device"));
    }

    #[test]
    fn float_cadence_follows_its_own_output_under_the_cap() {
        // monitor setting (0) and uncapped (-1): the float's output decides
        assert_eq!(float_cadence(0, Some(165.0), 60.0), 165.0);
        assert_eq!(float_cadence(-1, Some(165.0), 0.0), 165.0);
        // launched under a fullscreen window: the main window never said
        assert_eq!(float_cadence(0, Some(165.0), 0.0), 165.0);
        // before the float has entered an output: the main window's monitor
        assert_eq!(float_cadence(0, None, 144.0), 144.0);
        assert_eq!(float_cadence(0, None, 0.0), 60.0);
        // a cap holds, and never lifts the float above its own panel
        assert_eq!(float_cadence(60, Some(165.0), 165.0), 60.0);
        assert_eq!(float_cadence(165, Some(60.0), 165.0), 60.0);
        assert_eq!(float_cadence(165, None, 0.0), 165.0);
    }
    use std::time::Duration;
    use winit::window::ResizeDirection as R;

    #[test]
    fn unknown_monitor_refresh_does_not_mean_unlimited_work() {
        assert_eq!(super::frame_cap(0, 0.0), 60.0);
        assert_eq!(super::frame_cap(0, 144.0), 144.0);
        assert_eq!(super::frame_cap(30, 144.0), 30.0);
        assert_eq!(super::frame_cap(-1, 144.0), 0.0);
    }

    #[test]
    fn global_space_does_not_also_activate_a_focused_button() {
        let key = |key| egui::Event::Key {
            key, physical_key: None, pressed: true, repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let original = vec![key(egui::Key::Space), key(egui::Key::Enter), key(egui::Key::Tab)];
        let mut events = original.clone();
        super::filter_global_space(&mut events, false);
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], egui::Event::Key { key: egui::Key::Enter, .. }));
        let mut editing = original;
        super::filter_global_space(&mut editing, true);
        assert_eq!(editing.len(), 3);
    }

    // A representative mini window; the corners are 26 px boxes and the
    // edges an 8 px margin.
    const W: f64 = 400.0;
    const H: f64 = 400.0;

    #[test]
    fn each_corner() {
        assert_eq!(mini_resize_zone(1.0, 1.0, W, H), Some(R::NorthWest));
        assert_eq!(mini_resize_zone(399.0, 1.0, W, H), Some(R::NorthEast));
        assert_eq!(mini_resize_zone(1.0, 399.0, W, H), Some(R::SouthWest));
        assert_eq!(mini_resize_zone(399.0, 399.0, W, H), Some(R::SouthEast));
        // exactly on the 26 px corner boundary still counts as corner
        assert_eq!(mini_resize_zone(26.0, 26.0, W, H), Some(R::NorthWest));
    }

    #[test]
    fn geometry_completion_waits_through_late_configure_corrections() {
        let now = std::time::Instant::now();
        let mut since = None;
        assert!(!super::geometry_settled(&mut since, true, now));
        assert!(!super::geometry_settled(&mut since, false, now + Duration::from_millis(80)));
        assert!(!super::geometry_settled(&mut since, true, now + Duration::from_millis(120)));
        assert!(!super::geometry_settled(&mut since, true, now + Duration::from_millis(300)));
        assert!(super::geometry_settled(&mut since, true, now + Duration::from_millis(360)));
    }

    #[test]
    fn delayed_first_resize_gets_one_bounded_correction_window() {
        let now = std::time::Instant::now();
        let target = winit::dpi::PhysicalSize::new(480, 640);
        let wrong = winit::dpi::PhysicalSize::new(276, 276);
        let mut goal = super::GeometryGoal {
            size: target, position: None,
            deadline: now + Duration::from_secs(5),
            response_deadline: None, last_apply: now,
            settled_since: Some(now),
        };
        let delayed = now + Duration::from_millis(2136);
        goal.observe_resize(wrong, delayed);
        assert!(!goal.expired(delayed));
        assert!(goal.settled_since.is_none());
        let deadline = goal.response_deadline;
        goal.observe_resize(wrong, delayed + Duration::from_millis(1000));
        assert_eq!(goal.response_deadline, deadline);
        assert!(goal.expired(delayed + Duration::from_millis(1200)));
        goal.response_deadline = None;
        goal.observe_resize(wrong, now + Duration::from_millis(4900));
        assert_eq!(goal.response_deadline, Some(goal.deadline));
        assert!(goal.expired(now + Duration::from_secs(5)));
        goal.response_deadline = None;
        goal.observe_resize(target, delayed);
        assert!(goal.response_deadline.is_none());
        assert!(goal.expired(now + Duration::from_secs(5)));
    }

    #[test]
    fn focused_controls_own_arrows_but_not_global_shortcuts() {
        use winit::keyboard::{Key, NamedKey};
        let scope = Some(egui::Id::new("scope"));
        let slider = Some(egui::Id::new("gain"));
        let arrow = Key::Named(NamedKey::ArrowRight);
        assert!(super::owns_navigation(&arrow, slider, scope, false));
        assert!(super::owns_navigation(&arrow, None, scope, true));
        assert!(!super::owns_navigation(&arrow, scope, scope, false));
        assert!(!super::owns_navigation(&arrow, None, scope, false));
        assert!(!super::owns_navigation(&Key::Character("m".into()), slider, scope, false));
        assert!(!super::owns_navigation(&Key::Named(NamedKey::Space), slider, scope, false));
    }

    #[test]
    fn each_edge() {
        // mid-span of each edge, inside the 8 px margin but clear of the
        // 26 px corner boxes
        assert_eq!(mini_resize_zone(200.0, 2.0, W, H), Some(R::North));
        assert_eq!(mini_resize_zone(200.0, 398.0, W, H), Some(R::South));
        assert_eq!(mini_resize_zone(398.0, 200.0, W, H), Some(R::East));
        assert_eq!(mini_resize_zone(2.0, 200.0, W, H), Some(R::West));
    }

    #[test]
    fn interior_is_move() {
        assert_eq!(mini_resize_zone(200.0, 200.0, W, H), None);
        assert_eq!(mini_resize_zone(50.0, 50.0, W, H), None);
        // just inside every margin
        assert_eq!(mini_resize_zone(9.0, 200.0, W, H), None);
        assert_eq!(mini_resize_zone(200.0, 9.0, W, H), None);
    }

    #[test]
    fn corner_beats_edge() {
        // (25,25): within both the North and West edge margins? No — it
        // is >8 from either edge, but it IS inside the 26 px corner box,
        // so it must resolve to the NW corner, never an edge.
        assert_eq!(mini_resize_zone(25.0, 25.0, W, H), Some(R::NorthWest));
        // a point hard on the left edge but far down the side is West,
        // not a corner (task's x=3,y=300 case)
        assert_eq!(mini_resize_zone(3.0, 300.0, W, H), Some(R::West));
    }

    #[test]
    fn workarea_cache_ttl() {
        assert!(workarea_cache_fresh(Duration::from_secs(0)));
        assert!(workarea_cache_fresh(Duration::from_secs(29)));
        assert!(!workarea_cache_fresh(Duration::from_secs(30)));
        assert!(!workarea_cache_fresh(Duration::from_secs(120)));
    }

    #[test]
    fn surface_format_skips_unsupported_radv_rgba16() {
        use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba16Unorm};

        let formats = [Rgba16Unorm, Bgra8UnormSrgb, Bgra8Unorm];
        assert_eq!(
            select_surface_format(&formats, wgpu::Features::empty()),
            Bgra8Unorm
        );
    }

    #[test]
    fn surface_format_falls_back_to_renderable_srgb() {
        use wgpu::TextureFormat::{Bgra8UnormSrgb, Rgba16Unorm};

        let formats = [Rgba16Unorm, Bgra8UnormSrgb];
        assert_eq!(
            select_surface_format(&formats, wgpu::Features::empty()),
            Bgra8UnormSrgb
        );
    }

    #[test]
    fn launch_size_fix_only_undoes_the_minis_square_at_launch() {
        use super::launch_size_fix;
        use std::time::Duration;
        let soon = Some(Duration::from_millis(33));
        let wanted = (1096, 696);
        // the case seen: mini 314 handed to the full window
        assert_eq!(launch_size_fix((314, 314), 314, wanted, soon),
                   Some(wanted));
        // the saved size itself, a tiled rectangle, another square
        assert_eq!(launch_size_fix((1096, 696), 314, wanted, soon), None);
        assert_eq!(launch_size_fix((1278, 1400), 314, wanted, soon), None);
        assert_eq!(launch_size_fix((400, 400), 314, wanted, soon), None);
        // a full window saved AS that square stays
        assert_eq!(launch_size_fix((500, 500), 500, (500, 500), soon), None);
        // later, or never armed: the user's own resize
        assert_eq!(launch_size_fix((314, 314), 314, wanted,
                                   Some(Duration::from_secs(5))), None);
        assert_eq!(launch_size_fix((314, 314), 314, wanted, None), None);
    }
}
