// SPDX-License-Identifier: GPL-3.0-or-later
//! Chrome pass i — transport row, sliders, settings panel (UI-SPEC
//! §4.3–4.5, labels and semantics verbatim; egui owns the look, that
//! is a feature). The save-immediately table from §3.2 is law: keys
//! marked "yes" call save() at the moment they change, everything
//! else waits for the clean-shutdown catch-all.

use crate::shell::{Shell, UiAction};
use egui_phosphor::regular as icon;

/// Theme-switch crossfade state (thread-local — egui runs the chrome on
/// one thread). When `ui_style` changes we lerp EVERY palette token from
/// the palette on screen toward the new one over ~180 ms (smoothstep),
/// glass panel-alpha included. Kept here (not on the Shell) so the whole
/// animation lives in the chrome layer.
struct ThemeXfade {
    last_id: Option<String>,
    from: Option<crate::theme::Palette>,
    from_alpha: u8,
    last_alpha: u8,
    started: Option<std::time::Instant>,
}

thread_local! {
    static THEME_XFADE: std::cell::RefCell<ThemeXfade> =
        const { std::cell::RefCell::new(ThemeXfade {
            last_id: None, from: None,
            from_alpha: 255, last_alpha: 255, started: None,
        }) };
}

/// Duration of the theme-switch crossfade.
const THEME_XFADE_SECS: f32 = 0.18;

/// v3 DISPLAY_MODES, id → label, exact order.
pub const DISPLAY_MODES: [(&str, &str); 11] = [
    ("xy", "XY (scope art)"),
    ("xy45", "XY · goniometer"),
    ("xy_swirl", "XY · swirl"),
    ("xy_dots", "XY · dots"),
    ("xyz_takens", "3D · attractor"),
    ("helix", "3D · time helix"),
    ("waveform", "Waveform"),
    ("ring", "Ring · oscillogram"),
    ("spectrum", "Spectrum"),
    ("spectrum_radial", "Spectrum · radial"),
    ("tunnel", "Spectrum · tunnel"),
];

pub const THEME_NAMES: [&str; 10] = [
    "P7 Green", "Amber", "Ice Blue", "White", "Vaporwave",
    "Red Phosphor", "Ultraviolet", "Solar Gold", "Cyan Tube", "Custom",
];

pub const MINI_SIZE_PRESETS: [(&str, i64); 4] = [
    ("Small", 200), ("Medium", 280), ("Large", 380), ("Extra large", 520),
];

/// Live-editable kit — the editor window's working copy. Rows are
/// generated from `phosphor_proto::phoskit::OPERATIONS` ("extend
/// tables, not UIs"); every edit re-applies through KitChanged.
pub struct KitEditorState {
    pub name: String,
    pub author: String,
    pub stages: Vec<phosphor_proto::phoskit::Stage>,
}

/// The "Export signal postcard…" dialog's working fields.
pub struct PostcardState {
    pub title: String,
    pub credit: String,
    pub source: std::path::PathBuf,
}

impl Shell {
    /// The strip (design 3.1, item 25): one 36 px row in place of the
    /// toolbar and the slider row. Drawn by `controls::strip`; this
    /// builds its model and applies what it hands back.
    pub(crate) fn ui_strip(&mut self, ui: &mut egui::Ui) {
        use crate::controls::{Readouts, StripEvent, StripModel};
        use crate::shell::BeamSource;
        let palette = self.active_palette;
        let source_glyph = match &self.beam_source {
            BeamSource::Player { .. } => icon::FILE_AUDIO,
            BeamSource::Mix { .. } => icon::STACK,
            BeamSource::Capture { combo_id } if combo_id.starts_with("app:") =>
                icon::MUSIC_NOTE,
            BeamSource::Capture { combo_id } if combo_id.ends_with(".monitor") =>
                icon::SPEAKER_HIGH,
            BeamSource::Capture { .. } => icon::MICROPHONE,
            BeamSource::Silent => icon::SPEAKER_X,
        };
        let source = self.beam_source.combo_label(|id| {
            self.target_cache.iter()
                .find(|t| t.combo_id() == id)
                .map(|t| t.label.clone())
        });
        let source_hover = match &self.beam_source {
            BeamSource::Player { path } => path.display().to_string(),
            _ => format!("{source}\nAPP: one application. OUT: whole \
                          output. IN: microphone."),
        };
        let targets: Vec<(String, String)> = self.target_cache.iter()
            .map(|target| (target.combo_id(), target.label.clone()))
            .collect();
        let float_hover = format!("Float (P): {}", self.caps.pin().hint());
        let mut text_ids = std::mem::take(&mut self.text_focus_ids);
        let events = crate::controls::strip(ui, &palette, &StripModel {
            capture_on: self.capture_on,
            beam: crate::theme::beam_ink(self.current_theme().beam_color),
            source_glyph,
            source: &source,
            source_hover: &source_hover,
            targets: &targets,
            scoping: match &self.beam_source {
                BeamSource::Capture { combo_id } => Some(combo_id.as_str()),
                _ => None,
            },
            mixing: matches!(&self.beam_source, BeamSource::Mix { .. }),
            mode: &self.settings.display_mode,
            readouts: Readouts {
                gain: if self.settings.auto_gain { self.effective_gain }
                      else { self.settings.gain },
                auto_gain: self.settings.auto_gain,
                glow: self.settings.persistence,
                beam: self.settings.beam_energy,
            },
            // design 3.10: the float button is always in the strip
            float: Some((self.pin_is_on(), float_hover.as_str())),
            manual_open: self.manual_open,
            settings_open: self.settings_panel_open,
        }, &mut text_ids);
        self.text_focus_ids = text_ids;
        for event in events {
            match event {
                StripEvent::Live => self.actions.push(if self.capture_on {
                    UiAction::CaptureOff
                } else {
                    UiAction::ScopeLive
                }),
                StripEvent::Target(id) => {
                    self.actions.push(UiAction::TargetPicked(id));
                }
                StripEvent::Mix => self.mix_panel_open = true,
                StripEvent::Rescan => self.actions.push(UiAction::RefreshTargets),
                StripEvent::Mode(id) => {
                    self.settings.display_mode = id.to_string();
                    self.actions.push(UiAction::ModeChanged);
                }
                StripEvent::Readout(event) => self.apply_readout_event(event),
                StripEvent::Snapshot => self.actions.push(UiAction::SaveSnapshot),
                StripEvent::Clip => self.actions.push(UiAction::SaveClip),
                // the same actions the P and M keys run
                StripEvent::Float => self.actions.push(UiAction::PinToggle),
                StripEvent::Mini => self.actions.push(UiAction::MiniToggle),
                StripEvent::Help => self.manual_open = !self.manual_open,
                StripEvent::Settings =>
                    self.settings_panel_open = !self.settings_panel_open,
            }
        }
    }

    /// What a readout chip did, applied as the old slider row did.
    pub(crate) fn apply_readout_event(
        &mut self, event: crate::controls::ReadoutEvent)
    {
        use crate::controls::ReadoutEvent;
        match event {
            ReadoutEvent::Gain(gain) => {
                self.settings.gain = gain;
                self.actions.push(UiAction::SignalTuning);
            }
            ReadoutEvent::AutoGainOff => {
                // hand control back at the gain the trace is at now, so
                // the picture does not jump
                self.settings.auto_gain = false;
                self.settings.gain = self.effective_gain.clamp(
                    crate::protocol::GAIN_MIN as f32,
                    crate::protocol::GAIN_MAX as f32);
                self.actions.push(UiAction::SignalTuning);
            }
            ReadoutEvent::Glow(glow) => {
                self.settings.persistence = glow;
                self.actions.push(UiAction::RenderTuning);
            }
            ReadoutEvent::Beam(beam) => {
                self.settings.beam_energy = beam;
                self.actions.push(UiAction::SignalTuning);
            }
        }
    }

    /// The strip's and the rail's opacity this frame (design 3.2, item
    /// 26), stepped on from the last frame's. `scope` is the rect they
    /// lie over; `editing` says a text field holds the keyboard.
    pub(crate) fn chrome_fade(&mut self, ctx: &egui::Context, scope: egui::Rect,
                              editing: bool) -> f32 {
        use crate::controls::{chrome_opacity, rail_bar, strip_bar, ChromeHold};
        let now = std::time::Instant::now();
        let moved = ctx.input(|input| input.events.iter()
            .any(|event| matches!(event, egui::Event::PointerMoved(_))));
        if moved {
            self.chrome_motion = now;
        }
        let rail = self.rail_shown();
        let over_chrome = ctx.input(|input| input.pointer.hover_pos())
            .is_some_and(|at| strip_bar(scope).contains(at)
                || (rail && rail_bar(scope).contains(at)));
        let hold = ChromeHold {
            autohide: self.settings.controls_autohide,
            // while floating the picture is on the overlay: the main
            // window has nothing to watch
            signal_live: self.signal_live && self.float.is_none(),
            over_chrome,
            popup_open: self.chrome_popup_open(ctx),
            text_focus: editing,
            fullscreen: self.is_fullscreen,
        };
        // a loop that slept hands back one long gap: the step is capped
        // so the fade still plays over frames
        let dt = self.chrome_tick
            .map_or(0.0, |last| now.duration_since(last).as_secs_f32())
            .min(0.25);
        self.chrome_tick = Some(now);
        let since = now.duration_since(self.chrome_motion).as_secs_f32();
        self.chrome_opacity = chrome_opacity(self.chrome_opacity, since, &hold, dt);
        if self.chrome_opacity > 0.0 && self.chrome_opacity < 1.0 {
            ctx.request_repaint();
        }
        self.chrome_opacity
    }

    /// A drawer, the menu, a popup or a dialog is open: the chrome
    /// stays (design 3.2).
    fn chrome_popup_open(&self, ctx: &egui::Context) -> bool {
        self.menu.is_some()
            || egui::Popup::is_any_open(ctx)
            || self.settings_panel_open
            || self.player.panel_open
            || self.manual_open
            || self.mix_panel_open
            || self.kit_editor.is_some()
            || self.postcard_dialog.is_some()
            || self.epilepsy_prompt.is_some()
    }

    /// The drawers over the scope (item 31): settings on the right,
    /// the playlist on the left, each sliding in from its side in
    /// 150 ms between the strip and the rail. They take no room from
    /// the scope, so the picture under them never moves. When the
    /// window is too narrow for both, the one opened last stays.
    pub(crate) fn ui_drawers(&mut self, ctx: &egui::Context) {
        use crate::drawer::{drawer_rect, drawers_that_fit, Sheet, Side,
                            DRAWER_WIDTH, PLAYLIST_WIDTH};
        let window = ctx.content_rect();
        let open = (self.player.panel_open, self.settings_panel_open);
        let (left, right) = drawers_that_fit(window.width(), open,
                                             self.drawers_were);
        if open.0 && !left {
            self.player.panel_open = false;
            self.settings.playlist_panel_open = false;
        }
        if open.1 && !right {
            self.settings_panel_open = false;
        }
        self.drawers_were = (left, right);
        let rail = self.rail_shown();
        let fill = crate::controls::chrome_fill(
            self.active_palette.surface,
            self.settings.scope_glass.then(|| self.live_glass_alpha()));
        let sheet = |id: &str, side: Side, width: f32, open: bool| {
            let slide = ctx.animate_bool_with_time(
                egui::Id::new(id), open, Self::PANE_SLIDE_SECONDS);
            (slide > 0.0).then(|| Sheet {
                rect: drawer_rect(window, side, width, rail, slide), side, fill,
            })
        };
        if let Some(sheet) = sheet("settings-slide", Side::Right, DRAWER_WIDTH, right) {
            self.ui_settings_panel(ctx, sheet);
        }
        if let Some(sheet) = sheet("playlist-slide", Side::Left, PLAYLIST_WIDTH, left) {
            self.ui_playlist_drawer(ctx, sheet);
        }
    }

    /// The settings drawer (design 3.10): its rows are drawn by
    /// `drawer::SettingsView`; this hands it the settings and applies
    /// what it hands back.
    pub(crate) fn ui_settings_panel(&mut self, ctx: &egui::Context,
                                    sheet: crate::drawer::Sheet) {
        let kits = crate::drawer::kit_files();
        let mut text_ids = std::mem::take(&mut self.text_focus_ids);
        let mut view = crate::drawer::SettingsView {
            settings: &mut self.settings,
            palette: self.active_palette,
            actions: Vec::new(),
            text_ids: &mut text_ids,
            epilepsy_prompt: &mut self.epilepsy_prompt,
            can_undo: !self.appearance_undo.is_empty(),
            can_redo: !self.appearance_redo.is_empty(),
            kits: &kits,
            effective_gain: self.effective_gain,
            float_available: self.caps.has_layer_shell,
            out: Default::default(),
        };
        crate::drawer::settings_drawer(ctx, &mut view, sheet);
        let crate::drawer::SettingsView { actions, out, .. } = view;
        self.text_focus_ids = text_ids;
        self.actions.extend(actions);
        if out.undo && let Some(previous) = self.appearance_undo.pop() {
            self.appearance_redo.push(self.appearance_state());
            self.apply_appearance_state(previous);
        }
        if out.redo && let Some(next) = self.appearance_redo.pop() {
            self.appearance_undo.push(self.appearance_state());
            self.apply_appearance_state(next);
        }
        // bank the gesture for undo — only real changes (undo and redo
        // themselves never bank)
        if let Some(before) = out.appearance_before
            && self.appearance_state() != before
        {
            self.push_appearance_undo(before);
        }
        if out.closed {
            self.settings_panel_open = false;
        }
    }

    /// Apply the UI style's egui visuals (data table above). Aero and
    /// glass make the chrome slightly translucent over the desktop.
    pub(crate) fn apply_ui_style(&mut self, ctx: &egui::Context) {
        // afterglow / blossom_dark chrome samples the live beam color;
        // every theme reads its tokens from the palette table (theme.rs).
        // current_theme: when the color cycle runs (timer or per-song),
        // chrome accents that follow the beam ride the same animated
        // color (free win)
        let beam = self.current_theme().beam_color;
        let target = crate::theme::palette(&self.settings.ui_style)
            .with_beam(beam);
        // glass floats the chrome over the desktop → dim the panels
        let target_alpha = if self.settings.scope_glass { 210 } else { 255 };
        let cur_id = self.settings.ui_style.clone();
        let shown_before = self.active_palette;

        // Crossfade on a theme switch: lerp every token from what is on
        // screen toward the new palette over THEME_XFADE_SECS (smoothstep).
        let (shown, alpha) = THEME_XFADE.with(|cell| {
            let mut st = cell.borrow_mut();
            if st.last_id.as_deref() != Some(cur_id.as_str()) {
                if st.last_id.is_some() {
                    // begin the fade from whatever is currently painted
                    st.from = Some(shown_before);
                    st.from_alpha = st.last_alpha;
                    st.started = Some(std::time::Instant::now());
                }
                st.last_id = Some(cur_id.clone());
            }
            let (shown, alpha) = match (st.from, st.started) {
                (Some(from), Some(started)) => {
                    let raw = (started.elapsed().as_secs_f32()
                               / THEME_XFADE_SECS).clamp(0.0, 1.0);
                    if raw >= 1.0 {
                        st.from = None;
                        st.started = None;
                        (target, target_alpha)
                    } else {
                        ctx.request_repaint();
                        let t = crate::theme::smoothstep(raw);
                        let a = (st.from_alpha as f32
                                 + (target_alpha as f32 - st.from_alpha as f32)
                                   * t) as u8;
                        (from.lerp_to(&target, t), a)
                    }
                }
                _ => (target, target_alpha),
            };
            st.last_alpha = alpha;
            (shown, alpha)
        });

        shown.apply(ctx, alpha);
        self.active_palette = shown;
    }

    /// The STANDARD button tier (Ben: "buttons don't have 3d depth"):
    /// a real two-stroke bevel — catch-light top/left, shadow
    /// bottom/right — that inverts and nudges the glyph 1 px when
    /// pressed. One tier below the carved primaries (those keep the
    /// accent rim privilege); combos and menu rows stay flat. Depth
    /// now encodes THREE levels of importance.
    pub(crate) fn bevel_button(&self, ui: &mut egui::Ui, label: &str,
                               tooltip: &str) -> egui::Response {
        let (rect, response, galley) = self.bevel_base(ui, label, false);
        self.bevel_paint(ui, rect, &response, galley, 0.0);
        response.on_hover_text(tooltip)
    }

    fn bevel_base(&self, ui: &mut egui::Ui, label: &str, wide: bool)
        -> (egui::Rect, egui::Response, std::sync::Arc<egui::Galley>)
    {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(
            label.to_string(), font, self.active_palette.ink);
        let pad_x = if wide { 18.0 } else { 13.0 };
        let desired = egui::vec2(galley.size().x + pad_x,
                                 galley.size().y + 8.0);
        let (rect, response) =
            ui.allocate_exact_size(desired, egui::Sense::click());
        (rect, response, galley)
    }

    fn bevel_paint(&self, ui: &egui::Ui, rect: egui::Rect,
                   response: &egui::Response,
                   galley: std::sync::Arc<egui::Galley>, active_mix: f32) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let palette = &self.active_palette;
        let pressed = response.is_pointer_button_down_on();
        let hover_mix = ui.ctx().animate_bool(
            response.id.with("hover"), response.hovered()) * 0.10;
        let face = crate::theme::lerp_ink(
            palette.stone, palette.accent,
            (hover_mix + active_mix).min(0.32));
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, face);
        let hi = egui::Stroke::new(1.0, palette.stone_hi);
        let lo = egui::Stroke::new(1.0, palette.stone_lo);
        let (top_left, bottom_right) =
            if pressed { (lo, hi) } else { (hi, lo) };
        painter.line_segment([rect.left_top(), rect.right_top()],
                             top_left);
        painter.line_segment([rect.left_top(), rect.left_bottom()],
                             top_left);
        painter.line_segment([rect.left_bottom(), rect.right_bottom()],
                             bottom_right);
        painter.line_segment([rect.right_top(), rect.right_bottom()],
                             bottom_right);
        let nudge = if pressed {
            egui::vec2(1.0, 1.0)
        } else {
            egui::Vec2::ZERO
        };
        let text_pos = rect.center() - galley.size() / 2.0 + nudge;
        painter.galley(text_pos, galley, palette.ink);
        if response.has_focus() {
            painter.rect_stroke(rect.shrink(2.0), 0.0,
                egui::Stroke::new(1.0, palette.accent), egui::StrokeKind::Inside);
        }
    }

    /// The light-streams panel (issue #6): tick several running apps,
    /// fold them into ONE beam. The engine's mixer has been ready
    /// since wave 2 — this is its first surface.
    pub(crate) fn ui_mix_panel(&mut self, ctx: &egui::Context) {
        if !self.mix_panel_open {
            return;
        }
        let mut open = self.mix_panel_open;
        let mut start: Option<Vec<String>> = None;
        let mut stop = false;
        egui::Window::new("Light streams")
            .collapsible(false)
            .resizable(false)
            .default_width(300.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(
                    "Fold several apps into one beam — every ticked \
                     stream lands in the same light.");
                ui.add_space(4.0);
                let apps: Vec<(String, String)> = self.target_cache
                    .iter()
                    .filter(|t| t.combo_id().starts_with("app:"))
                    .map(|t| (t.combo_id(), t.label.clone()))
                    .collect();
                if apps.is_empty() {
                    ui.label(egui::RichText::new(
                        "no apps are playing right now — start some \
                         sound, then Re-scan (the source chip's list)")
                        .color(self.active_palette.ink_2));
                }
                for (id, label) in &apps {
                    let mut ticked = self.mix_selection.contains(id);
                    if ui.checkbox(&mut ticked, label).clicked() {
                        if ticked {
                            self.mix_selection.insert(id.clone());
                        } else {
                            self.mix_selection.remove(id);
                        }
                    }
                }
                // drop stale selections (apps that stopped playing)
                self.mix_selection
                    .retain(|id| apps.iter().any(|(a, _)| a == id));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let n = self.mix_selection.len();
                    ui.add_enabled_ui(n >= 1, |ui| {
                        if self.bevel_button(
                                ui, &format!("Scope the mix ({n})"),
                                "Start capturing every ticked app \
                                 into one beam")
                            .clicked()
                        {
                            let mut members: Vec<String> = self
                                .mix_selection.iter().cloned().collect();
                            members.sort();
                            start = Some(members);
                        }
                    });
                    if matches!(&self.beam_source,
                                crate::shell::BeamSource::Mix { .. })
                        && self.bevel_button(ui, "Stop mix",
                                             "Back to a single source")
                            .clicked()
                    {
                        stop = true;
                    }
                });
                ui.add_space(2.0);
                ui.label(egui::RichText::new(
                    "agents: phosphor ctl target \
                     mix:app:one+app:two")
                    .monospace().size(10.5)
                    .color(self.active_palette.ink_2));
            });
        if let Some(members) = start {
            self.actions.push(UiAction::StartMix(members));
        }
        if stop {
            self.actions.push(UiAction::CaptureOff);
        }
        self.mix_panel_open = open;
    }

    /// The in-app Manual (book icon, left of the gear): the essentials
    /// in the app's own voice — sections, a keys table, and a pointer
    /// to the full MANUAL.md. Click-to-dismiss (it persists until the
    /// ✕ / book toggle — the popout law).
    pub(crate) fn ui_manual_window(&mut self, ctx: &egui::Context) {
        if !self.manual_open {
            return;
        }
        let mut open = self.manual_open;
        let quiet = self.active_palette.ink_2;
        egui::Window::new("Manual")
            .collapsible(false)
            .resizable(true)
            .default_width(430.0)
            .default_height(480.0)
            .open(&mut open)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let head = |ui: &mut egui::Ui, text: &str| {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(text)
                            .monospace().size(12.0).color(quiet));
                        ui.separator();
                    };
                    head(ui, "THE SCOPE");
                    ui.label(
                        "In XY mode the left channel moves the beam \
                         horizontally, the right vertically — stereo \
                         music draws itself. The beam behaves like a \
                         real CRT: brightness falls as it moves \
                         faster, and the phosphor decays in two \
                         layers. Pick a display mode from the toolbar \
                         (or press M) — the goniometer, waveform, \
                         spectrum family, and two true-3D views you \
                         can orbit with the mouse.");
                    head(ui, "SOURCES & THE LIGHT");
                    ui.label(format!(
                        "The right-hand combo picks what to scope: \
                         OUT = everything on an output, APP = one \
                         application, IN = a microphone. Picking a \
                         source starts scoping it; opening a file \
                         pauses scoping and plays instead — the combo \
                         always shows what actually feeds the beam. \
                         VACUUM (the {} controls) plays sound as light \
                         only: the track or app pours into a silent \
                         sink and nothing reaches the speakers. Sound \
                         is always restored — even after a crash.",
                        icon::PROHIBIT));
                    head(ui, "PLAYER");
                    ui.label(
                        "Open a file (O) and the folder becomes a \
                         playlist: gapless, shuffle, repeat, seek, \
                         cover art. Space is play/pause. Media keys \
                         work — and when you're scoping another \
                         player, the transport drives that player \
                         instead.");
                    head(ui, "KITS & POSTCARDS");
                    ui.label(
                        "A .phoskit is a chain of signal transforms \
                         (rotate, widen, ring-mod, delay…) that bends \
                         whatever plays — drop one on the window to \
                         wear it. The kit editor composes chains \
                         against the live beam. A .phos postcard is a \
                         recorded trace a friend can drop on their \
                         Phosphor; it plays with your credit fading \
                         in.");
                    head(ui, "COMPOSE");
                    ui.label(
                        "Press D and draw on the scope — the shape \
                         becomes audio, looping until you leave. \
                         Scroll retunes the pitch. Export the drawing \
                         as a WAV from the right-click menu and play \
                         it on any oscilloscope on earth.");
                    head(ui, "MINI & GLASS");
                    ui.label(
                        "M shrinks Phosphor to a square always-on-top \
                         mini scope — drag it anywhere, edges snap, \
                         corners resize, double-click restores. Glass \
                         makes the pane translucent so the beam \
                         floats over your desktop. F11 is fullscreen: \
                         nothing but light.");
                    head(ui, "KEYS");
                    egui::Grid::new("manual-keys")
                        .num_columns(2)
                        .spacing([18.0, 3.0])
                        .show(ui, |ui| {
                            for (key, what) in [
                                ("Space", "play/pause · capture toggle"),
                                ("O", "open audio file"),
                                ("M", "mini view"),
                                ("F11", "fullscreen scope"),
                                ("D", "compose — draw a shape"),
                                ("S / C", "snapshot / 10 s clip"),
                                ("G", "graticule"),
                                ("F", "fps → nerd HUD → off"),
                                ("L", "playlist panel"),
                                ("P", "pin above"),
                                ("←/→", "seek · playlist"),
                                ("Esc", "leave compose/fullscreen/mini"),
                                ("Q", "quit"),
                            ] {
                                ui.label(egui::RichText::new(key)
                                    .monospace());
                                ui.label(what);
                                ui.end_row();
                            }
                        });
                    head(ui, "AGENTS & THE FULL STORY");
                    ui.label(
                        "Phosphor is drivable without pixels: \
                         `phosphor probe`, `ctl`, `tap` — see \
                         `phosphor schema` or docs/AGENTS.md. The \
                         full manual with every setting explained:");
                    // xdg-open via subprocess — egui's own OpenUrl
                    // output goes nowhere on this stack (Ben clicked,
                    // nothing happened; the subprocess law never lies)
                    let link = egui::RichText::new("MANUAL.md on GitHub")
                        .color(self.active_palette.accent)
                        .underline();
                    if ui.add(egui::Label::new(link)
                            .sense(egui::Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        let _ = std::process::Command::new("xdg-open")
                            .arg("https://github.com/RamenFast/phosphor\
                                  /blob/master/docs/MANUAL.md")
                            .spawn();
                    }
                    ui.add_space(8.0);
                });
            });
        self.manual_open = open;
    }

    /// The kit editor window: rows generated from the OPERATIONS table.
    /// Every param edit re-applies live; Save writes a .phoskit and
    /// keeps v3's quirk (a non-blank author overwrites postcard_credit).
    pub(crate) fn ui_kit_editor(&mut self, ctx: &egui::Context) {
        use phosphor_proto::phoskit;
        let Some(mut editor) = self.kit_editor.take() else { return };
        let mut text_ids = std::mem::take(&mut self.text_focus_ids);
        let mut open = true;
        let mut changed = false;
        let mut save = false;
        egui::Window::new("Kit editor")
            .collapsible(false)
            .resizable(true)
            .default_width(360.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    let response = ui.text_edit_singleline(&mut editor.name);
                    if response.has_focus() {
                        text_ids.insert(response.id);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("By");
                    let response =
                        ui.text_edit_singleline(&mut editor.author);
                    if response.has_focus() {
                        text_ids.insert(response.id);
                    }
                });
                ui.separator();

                let mut remove: Option<usize> = None;
                for index in 0..editor.stages.len() {
                    ui.push_id(index, |ui| {
                        let current_op = editor.stages[index].0.clone();
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("op")
                                .selected_text(&current_op)
                                .show_ui(ui, |ui| {
                                    for (name, _) in phoskit::OPERATIONS {
                                        if ui.selectable_label(
                                            current_op == name, name)
                                            .clicked()
                                            && current_op != name
                                        {
                                            editor.stages[index] = (
                                                name.to_string(),
                                                phoskit::default_params(name));
                                            changed = true;
                                        }
                                    }
                                });
                            if ui.button(icon::TRASH).clicked() {
                                remove = Some(index);
                            }
                        });
                        // one labeled drag per real param of this op
                        let op = editor.stages[index].0.clone();
                        if let Some((_, table)) = phoskit::OPERATIONS.iter()
                            .find(|(name, _)| *name == op)
                        {
                            ui.label(egui::RichText::new(
                                phoskit::op_description(&op))
                                .small().color(self.active_palette.ink_2));
                            for (slot, (key, _, low, high)) in
                                table.iter().enumerate()
                            {
                                let value =
                                    &mut editor.stages[index].1[slot];
                                // same slider language as the main
                                // row: accent-filled track, mono value
                                if crate::rail::rail_row(
                                    ui, &self.active_palette, key, value,
                                    crate::rail::Rail::new(*low, *high),
                                    |v| format!("{v:.2}"),
                                    |s| s.trim().parse().ok())
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        }
                        ui.separator();
                    });
                }
                if let Some(index) = remove {
                    editor.stages.remove(index);
                    changed = true;
                }

                ui.horizontal(|ui| {
                    if self.bevel_button(
                            ui, &format!("{} add stage", icon::PLUS),
                            "Append a transform to the chain")
                        .clicked()
                        && editor.stages.len() < 16
                    {
                        editor.stages.push((
                            "rotate".into(),
                            phoskit::default_params("rotate")));
                        changed = true;
                    }
                    if self.bevel_button(
                            ui, &format!("{} save", icon::FLOPPY_DISK),
                            "Write the chain as a .phoskit postcard")
                        .clicked()
                        && !editor.stages.is_empty()
                    {
                        save = true;
                    }
                });
            });

        self.text_focus_ids.extend(text_ids);
        if changed {
            // live apply: write a working kit + point settings at it
            self.apply_editor_kit(&editor);
        }
        if save {
            self.save_editor_kit(&editor);
            open = false;
        }
        if open {
            self.kit_editor = Some(editor);
        }
    }

    /// Drag-dropped .phoskit: validate, install into the user kit
    /// directory, activate, and light the switch (v3
    /// phosphor_kit.install — a broken kit never lands).
    pub(crate) fn import_kit_file(&mut self, source: &std::path::Path) {
        let basename = source.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| source.to_string_lossy().to_string());
        if let Err(error) = phosphor_proto::phoskit::load(source) {
            self.toast_now(format!(
                "kit import failed: {basename} — {error}"));
            return;
        }
        let home = std::env::var_os("HOME").unwrap_or_default();
        let directory = std::path::PathBuf::from(home)
            .join(".local/share/phosphor/kits");
        let destination = directory.join(&basename);
        let result = std::fs::create_dir_all(&directory)
            .and_then(|()| {
                if source.canonicalize().ok()
                    != destination.canonicalize().ok()
                {
                    std::fs::copy(source, &destination)?;
                }
                Ok(())
            });
        if let Err(error) = result {
            self.toast_now(format!(
                "kit import failed: {basename} — {error}"));
            return;
        }
        self.settings.kit_path =
            Some(destination.to_string_lossy().to_string());
        self.settings.kit_enabled = true;
        self.actions.push(UiAction::KitChanged);
        self.actions.push(UiAction::SaveSettings);
        self.toast_now(format!("kit installed: {basename}"));
    }

    fn editor_working_path() -> std::path::PathBuf {
        let home = std::env::var_os("HOME").unwrap_or_default();
        std::path::PathBuf::from(home)
            .join(".local/share/phosphor/kits/_editor.phoskit")
    }

    fn apply_editor_kit(&mut self, editor: &KitEditorState) {
        let path = Self::editor_working_path();
        if phosphor_proto::phoskit::save(
            &path, &editor.name, &editor.author, &editor.stages).is_ok()
        {
            self.settings.kit_path = Some(path.to_string_lossy().to_string());
            self.settings.kit_enabled = true;
            self.actions.push(UiAction::KitChanged);
        }
    }

    fn save_editor_kit(&mut self, editor: &KitEditorState) {
        let home = std::env::var_os("HOME").unwrap_or_default();
        let file = format!("{}.phoskit",
            editor.name.trim().replace(['/', ' '], "-").to_lowercase());
        let path = std::path::PathBuf::from(home)
            .join(".local/share/phosphor/kits").join(file);
        match phosphor_proto::phoskit::save(
            &path, &editor.name, &editor.author, &editor.stages)
        {
            Ok(()) => {
                // v3 quirk KEPT: a non-blank author overwrites the
                // global postcard credit.
                if !editor.author.trim().is_empty() {
                    self.settings.postcard_credit = editor.author.clone();
                }
                self.settings.kit_path =
                    Some(path.to_string_lossy().to_string());
                self.settings.kit_enabled = true;
                self.actions.push(UiAction::KitChanged);
                self.actions.push(UiAction::SaveSettings);
                let name = path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy()
                        .to_string());
                self.toast_now(format!("saved {name}"));
            }
            Err(error) => self.toast_now(error),
        }
    }

    /// The "Export signal postcard…" dialog (§5.1 item 9b): title +
    /// credit, then decode the playing file → .phos with a fit-trimmed
    /// header (proto's pack_header, golden-tested).
    pub(crate) fn ui_postcard_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.postcard_dialog.take() else { return };
        let mut text_ids = std::mem::take(&mut self.text_focus_ids);
        let mut open = true;
        let mut export = false;
        egui::Window::new("Export signal postcard")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new(
                    dialog.source.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default())
                    .small().color(self.active_palette.ink_2));
                ui.horizontal(|ui| {
                    ui.label("Title");
                    let response = ui.text_edit_singleline(&mut dialog.title);
                    if response.has_focus() {
                        text_ids.insert(response.id);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Trace by");
                    let response =
                        ui.text_edit_singleline(&mut dialog.credit);
                    if response.has_focus() {
                        text_ids.insert(response.id);
                    }
                });
                ui.separator();
                if ui.button(format!("{} export .phos", icon::EXPORT))
                    .clicked()
                {
                    export = true;
                }
            });
        self.text_focus_ids.extend(text_ids);
        if export {
            self.export_postcard(&dialog);
            open = false;
        }
        if open {
            self.postcard_dialog = Some(dialog);
        }
    }

    /// Photosensitivity confirmation: a sub-1 s beam-color transition
    /// was requested. The setting stays pinned at 1.0 s until the user
    /// explicitly keeps the faster value; accepting persists FOREVER
    /// (settings.epilepsy_acknowledged survives launches and version
    /// upgrades — Ben's ruling; users who never accept keep the guard).
    pub(crate) fn ui_epilepsy_prompt(&mut self, ctx: &egui::Context) {
        let Some(requested) = self.epilepsy_prompt else { return };
        let mut open = true;
        let mut decided = false;
        // plain-text title: icon::WARNING isn't in the loaded font
        // subset and rendered tofu (the v3.3 box-glyph lesson again)
        egui::Window::new("Photosensitivity warning")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_max_width(340.0);
                ui.label(format!(
                    "A {requested:.2} s transition flashes the whole \
                     scope between colors faster than once per second."));
                ui.label(
                    "Rapid color flashing can trigger seizures in \
                     people with photosensitive epilepsy. The timer is \
                     held at 1.00 s unless you choose the faster one.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Keep 1.00 s — safe").clicked() {
                        // the setting is already pinned at 1.0
                        decided = true;
                    }
                    if ui.button(format!("Use {requested:.2} s — I \
                                          understand the risk"))
                        .clicked()
                    {
                        self.settings.beam_cycle_seconds =
                            requested.clamp(0.1, 60.0);
                        self.settings.epilepsy_acknowledged = true;
                        self.actions.push(UiAction::RenderTuning);
                        decided = true;
                    }
                });
            });
        if decided || !open {
            // closing the window without choosing = the safe default
            self.epilepsy_prompt = None;
            self.actions.push(UiAction::SaveSettings);
        }
    }

    /// Refresh the source chip's target list (§4.3 semantics: rebuild,
    /// restore selection by id, else default monitor, else first).
    pub(crate) fn refresh_target_cache(&mut self) {
        self.target_cache = self.engine.targets();
        let current_ok = self
            .settings
            .target_id
            .as_ref()
            .map(|id| self.target_cache.iter().any(|t| &t.combo_id() == id))
            .unwrap_or(false);
        if !current_ok {
            self.settings.target_id = self
                .engine
                .default_monitor_target_id()
                .filter(|id| {
                    self.target_cache.iter().any(|t| &t.combo_id() == id)
                })
                .or_else(|| {
                    self.target_cache.first().map(|t| t.combo_id())
                });
        }
    }
}
