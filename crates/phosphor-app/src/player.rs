// SPDX-License-Identifier: GPL-3.0-or-later
//! Chrome pass ii — the player: playlist model, both advance state
//! machines (PLAYER-SPEC laws, kept deliberately asymmetric: manual
//! step ALWAYS wraps and ignores repeat; auto-advance obeys repeat
//! with repeat=="one" beating shuffle), seek with the 250 ms debounce,
//! the ⌀ file-vacuum toggle, and the now-playing fade (250 ms in, hold
//! until call-time+4 s, 600 ms out).
//!
//! Gapless is new in v4: the deterministic next track preloads into
//! the engine; shuffle and repeat-one splice at EOF the old way.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::shell::{Shell, UiAction};
use egui_phosphor::regular as icon;

/// v3 AUDIO_FILE_EXTENSIONS, verbatim (13 entries).
pub const AUDIO_FILE_EXTENSIONS: [&str; 13] = [
    ".mp3", ".flac", ".ogg", ".oga", ".opus", ".wav", ".m4a", ".aac",
    ".wma", ".aif", ".aiff", ".mka", ".phos",
];

pub fn is_audio_path(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    AUDIO_FILE_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

/// v3 format_time: truncates, no hours — 90 min shows "125:07".
pub fn format_time(seconds: f64) -> String {
    let whole = seconds.max(0.0) as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

fn transport_text_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.into(), egui::TextStyle::Monospace.resolve(ui.style()),
        ui.visuals().text_color()).size().x
}

fn transport_button_width(ui: &egui::Ui, label: &str, carved: bool) -> f32 {
    // Match the existing bevel/carved control geometry, without changing its hit target.
    let font = if carved { egui::FontId::monospace(13.0) }
        else { egui::TextStyle::Button.resolve(ui.style()) };
    ui.painter().layout_no_wrap(label.into(), font, ui.visuals().text_color()).size().x
        + if carved { 18.0 } else { 13.0 }
}

fn transport_group<R>(ui: &mut egui::Ui, id: &str, width: f32,
                      contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    ui.allocate_ui_with_layout(egui::vec2(width, ui.spacing().interact_size.y),
        egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.push_id(id, contents).inner
        })
}

fn transport_filename(ui: &mut egui::Ui, filename: &str) -> egui::Response {
    let width = ui.available_width().max(transport_text_width(ui, "Track name"))
        .min(ui.max_rect().width());
    ui.add_sized([width, ui.spacing().interact_size.y],
        egui::Label::new(filename).truncate()).on_hover_text(filename)
}

fn external_metadata(ui: &mut egui::Ui, title: &str, identity: &str,
                     muted: egui::Color32) {
    let width = ui.available_width().floor().max(1.0);
    ui.allocate_ui_with_layout(egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min), |ui| {
            if !title.is_empty() {
                ui.add(egui::Label::new(title).truncate()).on_hover_text(title);
            }
            ui.add(egui::Label::new(egui::RichText::new(format!("via {identity}"))
                .small().color(muted)).truncate()).on_hover_text(format!(
                    "The beam is scoping {identity}, so the transport drives it (MPRIS)"));
        });
}

fn transport_seek(ui: &mut egui::Ui, palette: &crate::theme::Palette,
                  shown: &mut f64, duration: f64) -> egui::Response {
    ui.push_id("local-seek", |ui| {
        ui.horizontal(|ui| {
            let digits = format_time(duration).len().max(5);
            let time = format!("{:>digits$} / {:>digits$}", format_time(*shown), format_time(duration));
            let width = transport_text_width(ui, &time);
            let rail_width =
                (ui.available_width() - width - ui.spacing().item_spacing.x).max(1.0);
            let response = crate::rail::Rail::new(0.0, duration)
                .width(rail_width).hairline()
                .show(ui, palette, shown)
                .on_hover_text("Track position — drag to seek");
            ui.add_sized([width, ui.spacing().interact_size.y],
                egui::Label::new(egui::RichText::new(time).monospace()).truncate());
            response
        }).inner
    }).inner
}

pub struct PlayerState {
    pub playlist: Vec<PathBuf>,
    pub playlist_index: usize,
    pub playing: Option<PathBuf>,
    pub duration: Option<f64>,
    pub paused: bool,
    /// (target seconds, when the slider went still)
    pub seek_debounce: Option<(f64, Instant)>,
    /// slider position while the user owns it
    pub drag_position: Option<f64>,
    pub panel_open: bool,
    // now-playing overlay animation (v3 constants)
    overlay_title: String,
    overlay_subtitle: Option<String>,
    overlay_phase: OverlayPhase,
    overlay_opacity: f32,
    overlay_hold_until: Instant,
    overlay_last_tick: Instant,
}

impl Default for PlayerState {
    fn default() -> PlayerState {
        PlayerState {
            playlist: Vec::new(),
            playlist_index: 0,
            playing: None,
            duration: None,
            paused: false,
            seek_debounce: None,
            drag_position: None,
            panel_open: false,
            overlay_title: String::new(),
            overlay_subtitle: None,
            overlay_phase: OverlayPhase::Off,
            overlay_opacity: 0.0,
            overlay_hold_until: Instant::now(),
            overlay_last_tick: Instant::now(),
        }
    }
}

/// Seconds for the now-playing line to fade in, and to fade out.
const OVERLAY_IN: f32 = 0.250;
const OVERLAY_OUT: f32 = 0.600;

#[derive(Default, PartialEq)]
enum OverlayPhase {
    #[default]
    Off,
    In,
    Hold,
    Out,
}

impl PlayerState {
    /// v3 flash_now_playing: text swaps instantly, animation restarts
    /// from blank; hold_until is call time + 4 s (fade-in eats into it).
    pub fn flash_now_playing(&mut self, title: &str, subtitle: Option<&str>) {
        self.overlay_title = title.to_string();
        self.overlay_subtitle = subtitle.map(str::to_string);
        self.overlay_phase = OverlayPhase::In;
        self.overlay_opacity = 0.0;
        self.overlay_hold_until = Instant::now() + Duration::from_secs(4);
        self.overlay_last_tick = Instant::now();
    }

    /// Advance the fade by the time since the last call: 250 ms in,
    /// 600 ms out (DESKTOP-PASS-DESIGN.md §3.7).
    pub fn tick_overlay(&mut self) {
        if self.overlay_phase == OverlayPhase::Off {
            return;
        }
        let now = Instant::now();
        let elapsed = now.duration_since(self.overlay_last_tick)
            .as_secs_f32();
        self.overlay_last_tick = now;
        match self.overlay_phase {
            OverlayPhase::In => {
                self.overlay_opacity =
                    (self.overlay_opacity + elapsed / OVERLAY_IN).min(1.0);
                if self.overlay_opacity >= 1.0 {
                    self.overlay_phase = OverlayPhase::Hold;
                }
            }
            OverlayPhase::Hold => {
                if now >= self.overlay_hold_until {
                    self.overlay_phase = OverlayPhase::Out;
                }
            }
            OverlayPhase::Out => {
                self.overlay_opacity -= elapsed / OVERLAY_OUT;
                if self.overlay_opacity <= 0.0 {
                    self.overlay_opacity = 0.0;
                    self.overlay_phase = OverlayPhase::Off;
                }
            }
            OverlayPhase::Off => {}
        }
    }

    /// The playing file's title and its "artist · album" line, for the
    /// menu's first row. None with no file playing.
    pub fn track_names(&self) -> Option<(String, Option<String>)> {
        let path = self.playing.as_ref()?;
        let title = if self.overlay_title.is_empty() {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            self.overlay_title.clone()
        };
        Some((title, self.overlay_subtitle.clone()))
    }

    /// The title last flashed (the one `overlay_art` was loaded for).
    pub fn flashed_title(&self) -> &str {
        &self.overlay_title
    }

    pub fn overlay_visible(&self) -> Option<(String, Option<String>, f32)> {
        if self.overlay_phase == OverlayPhase::Off {
            return None;
        }
        Some((self.overlay_title.clone(), self.overlay_subtitle.clone(),
              self.overlay_opacity))
    }
}

/// v3 _build_playlist: every audio file beside the opened one,
/// case-insensitive alphabetical; the opened file is guaranteed in.
pub fn build_playlist(path: &Path) -> (Vec<PathBuf>, usize) {
    let directory = path.parent().unwrap_or(Path::new("."));
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort_by_key(|name| name.to_lowercase());
    let mut playlist: Vec<PathBuf> = names
        .iter()
        .filter(|name| {
            let lower = name.to_lowercase();
            AUDIO_FILE_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
        })
        .map(|name| directory.join(name))
        .collect();
    if !playlist.iter().any(|p| p == path) {
        playlist.insert(0, path.to_path_buf());
    }
    let index = playlist.iter().position(|p| p == path).unwrap_or(0);
    (playlist, index)
}

impl Shell {
    pub(crate) fn play_file(&mut self, path: &Path, rebuild_playlist: bool) {
        // a track replaces the compose loop; no explicit stop needed —
        // start_file below stops the previous stream (v3 law)
        self.exit_compose(false);
        if rebuild_playlist {
            let (playlist, index) = build_playlist(path);
            self.player.playlist = playlist;
            self.player.playlist_index = index;
        } else if let Some(index) =
            self.player.playlist.iter().position(|p| p == path)
        {
            self.player.playlist_index = index;
        } else {
            // the path came from OUTSIDE the list (ctl open, MPRIS
            // OpenUri, file-manager forward): the file-dialog law
            // applies — folder siblings become the playlist. Without
            // this the playlist stayed EMPTY on external opens: bare
            // panel, dead next/previous, no gapless (BUGLOG #3).
            // Drag-drop is unaffected — it seeds its single-track
            // list before calling here, so its path is always found.
            let (playlist, index) = build_playlist(path);
            self.player.playlist = playlist;
            self.player.playlist_index = index;
        }
        self.engine.stop_capture();
        self.capture_on = false;
        let vacuum = self.settings.vacuum_enabled;
        self.engine.set_volume(cubic_volume(self.settings.playback_volume));
        self.engine.start_file(path, 0.0, false, vacuum);
        self.player.playing = Some(path.to_path_buf());
        self.player.paused = false;
        self.player.duration = None; // TrackStarted fills it
        self.sync_beam_source(None);
        self.wake_render_loop();
        self.queue_gapless_next();
    }

    /// Deterministic-next preload (albums get true gapless; shuffle
    /// and repeat-one keep the EOF splice).
    pub(crate) fn queue_gapless_next(&mut self) {
        let next = if self.settings.repeat_mode == "one"
            || self.settings.shuffle
        {
            None
        } else if self.player.playlist_index + 1 < self.player.playlist.len() {
            self.player.playlist
                .get(self.player.playlist_index + 1).cloned()
        } else if self.settings.repeat_mode == "all" {
            self.player.playlist.first().cloned()
        } else {
            None
        };
        self.engine.set_next_track(next);
    }

    /// v3 _step_playlist: modulo wrap, repeat ignored, shuffle picks
    /// uniformly among the other indices (both directions).
    pub(crate) fn step_playlist(&mut self, step: i64) {
        if self.player.playlist.is_empty() {
            return;
        }
        let length = self.player.playlist.len();
        let index = if self.settings.shuffle && length > 1 {
            let mut pick = pseudo_random(length - 1);
            if pick >= self.player.playlist_index {
                pick += 1; // uniform over i != current
            }
            pick
        } else {
            (self.player.playlist_index as i64 + step)
                .rem_euclid(length as i64) as usize
        };
        let path = self.player.playlist[index].clone();
        self.play_file(&path, false);
    }

    /// v3 handle_track_finished: exact precedence.
    pub(crate) fn handle_track_finished(&mut self) {
        let finished = self
            .player
            .playing
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let repeat = self.settings.repeat_mode.clone();
        let length = self.player.playlist.len();
        if repeat == "one" && self.player.playlist_index < length {
            let path =
                self.player.playlist[self.player.playlist_index].clone();
            self.play_file(&path, false);
        } else if (self.settings.shuffle && length > 1)
            || (length > 0 && self.player.playlist_index + 1 < length)
        {
            self.step_playlist(1);
        } else if repeat == "all" && length > 0 {
            let path = self.player.playlist[0].clone();
            self.play_file(&path, false);
        } else {
            self.player.playing = None;
            self.player.duration = None;
            self.status_line = format!("finished: {finished}");
            self.sync_beam_source(None);
        }
    }

    /// The loaded local track owns the transport, even while capture
    /// scopes an external player (BUGLOG #17). On an empty deck, the
    /// linked external player remains resumable after pause (#31).
    pub(crate) fn ui_transport(&mut self, ui: &mut egui::Ui) {
        // the loaded track owns the deck; the beam's player gets the
        // controls only when nothing is loaded (BUGLOG #17)
        if self.transport_external_player().is_some() {
            self.ui_external_transport(ui);
            return;
        }
        let Some(playing) = self.player.playing.clone() else {
            return;
        };
        let gap = ui.spacing().item_spacing.x;
        let cover = self.cover_texture.as_ref().is_some_and(|(source, _)| *source == playing);
        let play_width = transport_button_width(ui, icon::PLAY, false)
            .max(transport_button_width(ui, icon::PAUSE, false));
        let command_width = transport_button_width(ui, icon::SKIP_BACK, false)
            + play_width + transport_button_width(ui, icon::SKIP_FORWARD, false)
            + 2.0 * gap + if cover { 22.0 + gap } else { 0.0 };
        let volume_width = ui.spacing().slider_width
            + transport_text_width(ui, "100 %")
            + transport_button_width(ui, icon::PROHIBIT, true) + 2.0 * gap;
        let repeat_width = [icon::REPEAT, icon::REPEAT_ONCE, icon::ARROW_RIGHT]
            .iter().map(|label| transport_button_width(ui, label, false)).fold(0.0, f32::max);
        let queue_width = transport_button_width(ui, icon::SHUFFLE, false)
            + repeat_width + transport_button_width(ui, icon::LIST, false) + 2.0 * gap;
        let filename = playing.file_name()
            .map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            transport_group(ui, "local-playback", command_width, |ui| {
                // cover-art thumbnail (hairline-framed), when the playing
                // track carries embedded art
                if let Some((source, texture)) = &self.cover_texture
                    && *source == playing
                {
                    let rect = ui.image(egui::load::SizedTexture::new(
                        texture.id(), egui::vec2(22.0, 22.0))).rect;
                    ui.painter().rect_stroke(rect, 0.0,
                        egui::Stroke::new(1.0, self.active_palette.line),
                        egui::StrokeKind::Inside);
                }
                if self.bevel_button(ui, icon::SKIP_BACK,
                                     "Previous track in folder").clicked()
                {
                    self.actions.push(UiAction::PlayerPrevious);
                }
                let play_label = if self.player.paused { icon::PLAY } else { icon::PAUSE };
                let play_hover = if self.player.paused && self.capture_on {
                    // scoping paused this track — say what resume costs
                    "Resume the track — takes the beam back from capture"
                } else {
                    "Play/pause the loaded file"
                };
                if self.bevel_button(ui, play_label, play_hover).clicked() {
                    self.actions.push(UiAction::PlayerTogglePause);
                }
                if self.bevel_button(ui, icon::SKIP_FORWARD,
                                     "Next track in folder").clicked()
                {
                    self.actions.push(UiAction::PlayerNext);
                }
            });
            transport_group(ui, "local-volume", volume_width, |ui| {
                let mut volume = self.settings.playback_volume;
                if crate::rail::Rail::new(0.0, 1.0)
                    .show_f32(ui, &self.active_palette, &mut volume)
                    .on_hover_text("Track volume — just this stream, not \
                                    the whole system")
                    .changed()
                {
                    self.settings.playback_volume = volume;
                    self.engine.set_volume(cubic_volume(volume));
                }
                // the readout the volume never had (slider audit)
                ui.label(egui::RichText::new(
                    format!("{:>3.0} %", volume * 100.0)).monospace());
                // Vacuum is a signature control → carved/dimensional.
                // Icon-font glyph (U+2300 was a tofu candidate).
                if self.carved_toggle(ui, icon::PROHIBIT,
                    self.settings.vacuum_enabled,
                    "Vacuum — light only: the track plays full-tilt into \
                     the void,\nnothing reaches the speakers, the beam \
                     sees everything.\n(Sound can't cross a vacuum; a CRT \
                     is a vacuum tube.)")
                {
                    self.settings.vacuum_enabled = !self.settings.vacuum_enabled;
                    self.actions.push(UiAction::PlayerVacuumToggled);
                    self.actions.push(UiAction::SaveSettings);
                }
            });
            transport_group(ui, "local-queue", queue_width, |ui| {
                if self.bevel_toggle(ui, icon::SHUFFLE, self.settings.shuffle,
                                     "Shuffle")
                {
                    self.settings.shuffle = !self.settings.shuffle;
                    self.actions.push(UiAction::SaveSettings);
                    self.actions.push(UiAction::GaplessRequeue);
                }
                let repeat_label = match self.settings.repeat_mode.as_str() {
                    "all" => icon::REPEAT,
                    "one" => icon::REPEAT_ONCE,
                    _ => icon::ARROW_RIGHT,
                };
                if self.bevel_toggle(ui, repeat_label,
                                     self.settings.repeat_mode != "off",
                                     "Repeat: off → all → one")
                {
                    self.settings.repeat_mode =
                        match self.settings.repeat_mode.as_str() {
                            "off" => "all".into(),
                            "all" => "one".into(),
                            _ => "off".into(),
                        };
                    self.actions.push(UiAction::SaveSettings);
                    self.actions.push(UiAction::GaplessRequeue);
                }
                if self.bevel_toggle(ui, icon::LIST, self.player.panel_open,
                                     "Playlist (L)")
                {
                    self.player.panel_open = !self.player.panel_open;
                    self.settings.playlist_panel_open = self.player.panel_open;
                }
            });
            transport_filename(ui, &filename);
        });
        if let Some(duration) = self.player.duration.filter(|d| *d > 0.0) {
            let live_position = self.engine.playback_position_seconds();
            let mut shown = self.player.drag_position.unwrap_or(live_position).min(duration);
            let response = transport_seek(
                ui, &self.active_palette, &mut shown, duration);
            if response.dragged() || response.changed() {
                self.player.drag_position = Some(shown);
                self.player.seek_debounce = Some((shown, Instant::now()));
            }
        }
    }

    /// The external transport: drives the MPRIS player the beam is
    /// scoping (Spotify, a browser…). Drawn only while capture is the
    /// source and a matching player exists.
    fn ui_external_transport(&mut self, ui: &mut egui::Ui) {
        let Some(player) = self.transport_external_player() else { return };
        let Some(client) = &self.mpris_client else { return };
        let commands = client.commands.clone();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(player.can_control, |ui| {
                if self.bevel_button(ui, icon::SKIP_BACK,
                                     "Previous track").clicked()
                {
                    let _ = commands.send(
                        crate::mpris_client::ClientCommand::Previous(
                            player.bus_name.clone()));
                }
                let glyph = if player.status == "Playing" {
                    icon::PAUSE
                } else {
                    icon::PLAY
                };
                if self.bevel_button(ui, glyph, "Play/pause").clicked() {
                    let _ = commands.send(
                        crate::mpris_client::ClientCommand::PlayPause(
                            player.bus_name.clone()));
                }
                if self.bevel_button(ui, icon::SKIP_FORWARD,
                                     "Next track").clicked()
                {
                    let _ = commands.send(
                        crate::mpris_client::ClientCommand::Next(
                            player.bus_name.clone()));
                }
            });
            let what = match (&player.title, &player.artist) {
                (Some(title), Some(artist)) =>
                    format!("{artist} — {title}"),
                (Some(title), None) => title.clone(),
                _ => String::new(),
            };
            external_metadata(ui, &what, &player.identity, self.active_palette.ink_2);
        });
    }

    /// One slide, both shapes (docked + mini's slide-over) — matches
    /// the house animation_time neighborhood.
    pub(crate) const PANE_SLIDE_SECONDS: f32 = 0.15;

    /// Playlist pane (key L): click to play, current highlighted.
    /// ONE shape in every view — it slides in from the LEFT (Ben:
    /// "the L menu appears consistently sliding in from the left on
    /// all views"). Normal + fullscreen dock it (the scope yields the
    /// strip); mini can't afford to dock a 200–520 px square, so it
    /// gets a left-anchored slide-OVER wearing the same pane clothes,
    /// riding the same slide. L works EVERYWHERE.
    pub(crate) fn ui_playlist_panel(&mut self, ctx: &egui::Context) {
        let open = self.player.panel_open;
        if self.is_mini {
            let slide = ctx.animate_bool_with_time(
                egui::Id::new("mini-playlist-slide"), open,
                Self::PANE_SLIDE_SECONDS);
            if slide <= 0.0 {
                return;
            }
            let content = ctx.content_rect();
            let width = (content.width() * 0.72).min(200.0);
            let offset_x = -(1.0 - slide) * width;
            let panel_fill = ctx.style().visuals.panel_fill;
            let edge = self.active_palette.line_strong;
            egui::Area::new(egui::Id::new("mini-playlist"))
                .anchor(egui::Align2::LEFT_TOP, [offset_x, 0.0])
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(panel_fill)
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(width - 16.0);
                            ui.set_min_height(content.height() - 16.0);
                            self.playlist_pane_contents(ui);
                        });
                    // the pane's right hairline — the docked panel's
                    // resize edge, mimed so the two shapes match
                    let rect = ui.min_rect();
                    ui.painter().line_segment(
                        [egui::pos2(rect.max.x, rect.min.y),
                         egui::pos2(rect.max.x, content.max.y)],
                        egui::Stroke::new(1.0, edge));
                });
            return;
        }
        egui::SidePanel::left("playlist")
            .default_width(240.0)
            .show_animated(ctx, open, |ui| {
                self.playlist_pane_contents(ui);
            });
    }

    /// The pane's one body: heading + close affordance + the rows
    /// (shared by the docked panel and mini's slide-over).
    fn playlist_pane_contents(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Playlist");
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if ui.button(icon::X)
                        .on_hover_text("Close (L)")
                        .clicked()
                    {
                        self.player.panel_open = false;
                        self.settings.playlist_panel_open = false;
                    }
                });
        });
        ui.separator();
        self.playlist_rows(ui);
    }

    fn playlist_rows(&mut self, ui: &mut egui::Ui) {
        let mut clicked: Option<PathBuf> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (index, path) in
                self.player.playlist.iter().enumerate()
            {
                let name = path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let current =
                    index == self.player.playlist_index
                    && self.player.playing.is_some();
                if ui.selectable_label(current, name).clicked() {
                    clicked = Some(path.clone());
                }
            }
        });
        if let Some(path) = clicked {
            self.actions.push(UiAction::PlayPath(path));
        }
    }

    /// 250 ms after the slider went still: the real seek (v3 law).
    pub(crate) fn service_seek_debounce(&mut self) {
        let Some((target, at)) = self.player.seek_debounce else { return };
        if at.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.player.seek_debounce = None;
        self.player.drag_position = None;
        let Some(path) = self.player.playing.clone() else { return };
        let was_paused = self.player.paused;
        let vacuum = self.settings.vacuum_enabled;
        self.engine.start_file(&path, target, false, vacuum);
        self.computer.reset(); // no beam line bridging old→new position
        if was_paused {
            self.engine.set_playback_paused(true);
        }
        self.queue_gapless_next();
        self.mpris_seeked(target); // v4 fix: Seeked really emits
        self.wake_render_loop();
    }
}

/// v3 set volume as a pulse percentage; PW stream volume is linear
/// amplitude, and pulse's percent scale is perceptual (cubic).
pub fn cubic_volume(fraction: f32) -> f32 {
    fraction.clamp(0.0, 1.0).powi(3)
}

/// Tiny deterministic-enough pick for shuffle (v3 used random.choice;
/// the distribution matters, the generator does not).
fn pseudo_random(bound: usize) -> usize {
    use std::time::{SystemTime, UNIX_EPOCH};
    if bound == 0 {
        return 0;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    (nanos ^ (nanos >> 13) ^ (nanos << 7)) % bound
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_metadata_leaves_transport_inside_narrow_panels() {
        for width in [320.0, 480.0, 640.0, 980.0] {
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO,
                    egui::vec2(width, 240.0))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let bounds = ui.max_rect();
                    ui.horizontal(|ui| {
                        for _ in 0..3 { let _ = ui.button("Play"); }
                        external_metadata(ui, &"long artist and title ".repeat(30),
                            &"long player identity ".repeat(20), egui::Color32::GRAY);
                    });
                    assert!(ui.min_rect().right() <= bounds.right() + 0.1,
                        "external metadata expanded past the panel at {width}px: {:?} vs {:?}", ui.min_rect(), bounds);
                });
            });
        }
    }

    fn transport_layout(width: f32, shown: f64) -> (egui::Rect, egui::Id) {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        ctx.set_fonts(fonts);
        crate::theme::palette("blossom-dark").apply(&ctx, 255);
        let mut result = None;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO,
                egui::vec2(width, 600.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::TopBottomPanel::top("transport-layout-test").show(ctx, |ui| {
                let bounds = ui.max_rect();
                ui.horizontal_wrapped(|ui| {
                    // Oversized command groups exercise wrapping, not only the roomy path.
                    let mut groups = Vec::new();
                    for (id, width) in [("play", 180.0), ("volume", 220.0), ("queue", 180.0)] {
                        let group = transport_group(ui, id, width, |ui| {
                            let gap = ui.spacing().item_spacing.x;
                            let part = (width - 2.0 * gap) / 3.0;
                            (0..3).map(|_| ui.allocate_exact_size(
                                egui::vec2(part, 24.0), egui::Sense::click()).0)
                                .collect::<Vec<_>>()
                        });
                        for control in &group.inner {
                            assert!((control.top() - group.inner[0].top()).abs() < 0.1,
                                "command group split across rows");
                            assert!(control.right() <= bounds.right() + 0.1);
                        }
                        groups.push(group.response.rect);
                    }
                    if bounds.width() < 600.0 {
                        assert!(groups[2].top() > groups[0].top(), "groups did not wrap");
                    }
                    let title = transport_filename(ui, &"long track title ".repeat(30));
                    assert!(title.rect.right() <= bounds.right() + 0.1,
                        "filename escaped the transport width");
                });
                let mut shown = shown;
                let seek = transport_seek(
                    ui, &crate::theme::palette("basalt"), &mut shown, 7200.0);
                assert!(seek.rect.width() > bounds.width() * 0.65,
                    "seek axis did not receive the available row width");
                assert!(ui.min_rect().right() <= bounds.right() + 0.1,
                    "transport overflowed its panel");
                result = Some((seek.rect, seek.id));
            });
        });
        result.unwrap()
    }

    #[test]
    fn transport_groups_and_long_titles_fit_desktop_widths() {
        let mut id = None;
        for width in [480.0, 640.0, 980.0] {
            let (_, current) = transport_layout(width, 9.0);
            if let Some(id) = id { assert_eq!(id, current, "seek identity changed on resize"); }
            id = Some(current);
        }
    }

    #[test]
    fn transport_time_does_not_move_seek_axis_at_digit_boundaries() {
        let (first, _) = transport_layout(640.0, 9.0);
        for position in [59.0, 600.0, 5999.0, 7200.0] {
            let (rect, _) = transport_layout(640.0, position);
            assert_eq!(rect, first, "time digit transition moved the seek axis");
        }
    }

    #[test]
    fn time_format_truncates_no_hours() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(59.9), "0:59");
        assert_eq!(format_time(60.0), "1:00");
        assert_eq!(format_time(90.0 * 60.0 + 7.4), "90:07");
        assert_eq!(format_time(125.0 * 60.0 + 7.0), "125:07");
    }

    #[test]
    fn audio_extensions_match_case_insensitively() {
        assert!(is_audio_path(Path::new("/x/SONG.FLAC")));
        assert!(is_audio_path(Path::new("/x/trace.phos")));
        assert!(!is_audio_path(Path::new("/x/notes.txt")));
    }

    #[test]
    fn playlist_builds_sorted_casefold_and_contains_opened() {
        let dir = std::env::temp_dir().join("phosphor-playlist-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["b.flac", "A.mp3", "c.txt", "D.phos"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let opened = dir.join("b.flac");
        let (playlist, index) = build_playlist(&opened);
        let names: Vec<String> = playlist.iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["A.mp3", "b.flac", "D.phos"]);
        assert_eq!(index, 1);
        // opened file outside the listing still lands at index 0
        let stray = dir.join("zz-not-listed.ogg");
        std::fs::write(&stray, b"x").unwrap();
        std::fs::remove_file(&stray).unwrap();
        let (playlist2, index2) = build_playlist(&stray);
        assert_eq!(playlist2[0], stray);
        assert_eq!(index2, 0);
    }
}
