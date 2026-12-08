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
    /// the loaded track's tags, read when it started (the rail's
    /// `title — artist`; the filename stands in until they arrive)
    pub track_tags: Option<TrackTags>,
    /// every title the tags have given this session, by file: the
    /// playlist drawer names a track by it where it is known
    pub known_titles: std::collections::HashMap<PathBuf, String>,
    // now-playing overlay animation (v3 constants)
    overlay_title: String,
    overlay_subtitle: Option<String>,
    overlay_phase: OverlayPhase,
    overlay_opacity: f32,
    overlay_hold_until: Instant,
    overlay_last_tick: Instant,
}

/// A track's title and artist as its tags give them, kept with the
/// path they belong to so a stale pair never names the next track.
pub struct TrackTags {
    pub path: PathBuf,
    pub title: Option<String>,
    pub artist: Option<String>,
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
            track_tags: None,
            known_titles: Default::default(),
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

    /// A track's name in the playlist: its title from its tags where
    /// they have been read this session, else its file name.
    pub fn title_of(&self, path: &Path) -> String {
        self.known_titles.get(path).cloned().unwrap_or_else(|| {
            path.file_name().map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        })
    }

    /// The playlist as its drawer and the mini's page show it: each
    /// track's name and whether it is the one loaded.
    pub fn playlist_rows(&self) -> Vec<(String, bool)> {
        self.playlist.iter().enumerate().map(|(index, path)| {
            (self.title_of(path),
             index == self.playlist_index && self.playing.is_some())
        }).collect()
    }

    /// The loaded file can be sent as a signal postcard (a `.phos` is
    /// one already).
    pub fn can_postcard(&self) -> bool {
        self.playing.as_ref().is_some_and(|path| {
            !path.extension().and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("phos"))
        })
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
            self.toast_now(format!("finished: {finished}"));
            self.sync_beam_source(None);
        }
    }

    /// Whether the deck card shows: a track is loaded, or the beam is
    /// scoping an external player the card can drive (design 3.1).
    pub(crate) fn rail_shown(&self) -> bool {
        self.player.playing.is_some()
            || self.transport_external_player().is_some()
    }

    /// The window's size class and whether the card is the local deck's
    /// (a loaded track) or an external player's: what sizes the card.
    pub(crate) fn deck_kind(&self, scope: egui::Rect)
                            -> (crate::controls::SizeClass, bool) {
        (crate::controls::SizeClass::of(scope.width(), scope.height()),
         self.transport_external_player().is_none())
    }

    /// The scoped player's cover for the rail, as the track card has it
    /// (Ben, 2026-12-08, scoping another player: "album art and alignment
    /// of the controls is a little messed up in the ui"; the rail drew no
    /// cover for a scoped player). Its client fetched the file;
    /// it is decoded once per player and file, from the first track on,
    /// not only on a change. A file that does not decode stays empty
    /// until the file changes.
    fn external_rail_art(&mut self, ctx: &egui::Context,
                         player: &crate::mpris_client::ExternalPlayer)
                         -> Option<egui::TextureId> {
        let path = player.art_local.clone()?;
        let key = (player.bus_name.clone(), path);
        if self.rail_art.as_ref().map(|(held, _)| held) != Some(&key) {
            let texture = std::fs::read(&key.1).ok()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|decoded| {
                    let thumb = decoded.thumbnail(96, 96).to_rgba8();
                    let size = [thumb.width() as usize, thumb.height() as usize];
                    ctx.load_texture("rail-art",
                        egui::ColorImage::from_rgba_unmultiplied(size, &thumb),
                        Default::default())
                });
            self.rail_art = Some((key, texture));
        }
        self.rail_art.as_ref()
            .and_then(|(_, texture)| texture.as_ref())
            .map(egui::TextureHandle::id)
    }

    /// The rail (item 23): the loaded local track owns it, even while
    /// capture scopes an external player (BUGLOG #17); on an empty deck
    /// the linked external player gets the same rail, and stays
    /// resumable after a pause (#31).
    pub(crate) fn ui_rail(&mut self, ui: &mut egui::Ui) {
        use crate::controls::{LocalDeck, RailEvent, RailModel};
        let palette = self.active_palette;
        let beam = crate::theme::beam_ink(self.current_theme().beam_color);
        let mut text_ids = std::mem::take(&mut self.text_focus_ids);
        let window = ui.ctx().content_rect();
        let class = crate::controls::SizeClass::of(window.width(), window.height());
        if let Some(player) = self.transport_external_player() {
            let art = self.external_rail_art(ui.ctx(), &player);
            let title = player.title.clone()
                .unwrap_or_else(|| player.identity.clone());
            let hover = format!(
                "{title}\nThe beam is scoping {}, so the rail drives it (MPRIS)",
                player.identity);
            let model = RailModel {
                art,
                can_control: player.can_control,
                playing: player.status == "Playing",
                play_hover: "Play/pause",
                title: &title,
                artist: player.artist.as_deref(),
                hover: &hover,
                local: None,
            };
            let events = crate::controls::rail(
                ui, &palette, beam, class, &model, &mut text_ids);
            if let Some(client) = &self.mpris_client {
                use crate::mpris_client::ClientCommand;
                let bus = player.bus_name.clone();
                for event in events {
                    let command = match event {
                        RailEvent::Previous => ClientCommand::Previous(bus.clone()),
                        RailEvent::PlayPause => ClientCommand::PlayPause(bus.clone()),
                        RailEvent::Next => ClientCommand::Next(bus.clone()),
                        _ => continue,
                    };
                    let _ = client.commands.send(command);
                }
            }
        } else if let Some(playing) = self.player.playing.clone() {
            let filename = playing.file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            let tags = self.player.track_tags.as_ref()
                .filter(|tags| tags.path == playing);
            let title = tags.and_then(|tags| tags.title.clone())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| filename.clone());
            let artist = tags.and_then(|tags| tags.artist.clone());
            let seek = self.player.duration.filter(|d| *d > 0.0)
                .map(|duration| {
                    let live = self.engine.playback_position_seconds();
                    (self.player.drag_position.unwrap_or(live).min(duration),
                     duration)
                });
            let model = RailModel {
                art: self.cover_texture.as_ref()
                    .filter(|(source, _)| *source == playing)
                    .map(|(_, texture)| texture.id()),
                can_control: true,
                playing: !self.player.paused,
                play_hover: if self.player.paused && self.capture_on {
                    // scoping paused this track — say what resume costs
                    "Resume the track — takes the beam back from capture"
                } else {
                    "Play/pause the loaded file"
                },
                title: &title,
                artist: artist.as_deref(),
                hover: &filename,
                local: Some(LocalDeck {
                    volume: self.settings.playback_volume,
                    vacuum: self.settings.vacuum_enabled,
                    shuffle: self.settings.shuffle,
                    repeat: self.settings.repeat_mode.clone(),
                    list_open: self.player.panel_open,
                    seek,
                }),
            };
            let events = crate::controls::rail(
                ui, &palette, beam, class, &model, &mut text_ids);
            for event in events {
                self.apply_rail_event(event);
            }
        }
        self.text_focus_ids = text_ids;
    }

    pub(crate) fn apply_rail_event(&mut self, event: crate::controls::RailEvent) {
        use crate::controls::RailEvent;
        match event {
            RailEvent::Previous => self.actions.push(UiAction::PlayerPrevious),
            RailEvent::PlayPause =>
                self.actions.push(UiAction::PlayerTogglePause),
            RailEvent::Next => self.actions.push(UiAction::PlayerNext),
            RailEvent::Seek(shown) => {
                self.player.drag_position = Some(shown);
                self.player.seek_debounce = Some((shown, Instant::now()));
            }
            RailEvent::Volume(volume) => {
                self.settings.playback_volume = volume;
                self.engine.set_volume(cubic_volume(volume));
            }
            RailEvent::Vacuum => {
                self.settings.vacuum_enabled = !self.settings.vacuum_enabled;
                self.actions.push(UiAction::PlayerVacuumToggled);
                self.actions.push(UiAction::SaveSettings);
            }
            RailEvent::Shuffle => {
                self.settings.shuffle = !self.settings.shuffle;
                self.actions.push(UiAction::SaveSettings);
                self.actions.push(UiAction::GaplessRequeue);
            }
            RailEvent::Repeat => {
                self.settings.repeat_mode =
                    match self.settings.repeat_mode.as_str() {
                        "off" => "all".into(),
                        "all" => "one".into(),
                        _ => "off".into(),
                    };
                self.actions.push(UiAction::SaveSettings);
                self.actions.push(UiAction::GaplessRequeue);
            }
            RailEvent::List => {
                self.player.panel_open = !self.player.panel_open;
                self.settings.playlist_panel_open = self.player.panel_open;
            }
        }
    }

    /// The drawers' slide (design 3.10: 150 ms).
    pub(crate) const PANE_SLIDE_SECONDS: f32 = 0.15;

    /// The playlist drawer (item 31): the left drawer's sheet over the
    /// scope, the tracks by their tag titles where known, the current
    /// one barred, `Export signal postcard…` at its foot while the
    /// loaded file can be sent as one.
    pub(crate) fn ui_playlist_drawer(&mut self, ctx: &egui::Context,
                                     sheet: crate::drawer::Sheet) {
        let rows = self.player.playlist_rows();
        let model = crate::drawer::PlaylistModel {
            rows: &rows,
            postcard: self.player.can_postcard(),
        };
        let out = crate::drawer::playlist_drawer(
            ctx, &self.active_palette, &model, sheet);
        if out.closed {
            self.player.panel_open = false;
            self.settings.playlist_panel_open = false;
        }
        if let Some(index) = out.play
            && let Some(path) = self.player.playlist.get(index)
        {
            self.actions.push(UiAction::PlayPath(path.clone()));
        }
        if out.postcard {
            self.actions.push(UiAction::OpenPostcard);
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

    /// Item 31: the playlist names a track by its tag title once the
    /// tags have given one, else by its file name; the loaded track is
    /// the current row only while something plays; a postcard applies
    /// to a loaded file that is not one already.
    #[test]
    fn the_playlist_reads_tag_titles_where_known() {
        let mut player = PlayerState {
            playlist: vec![PathBuf::from("/music/01 galore.flac"),
                           PathBuf::from("/music/02.ogg")],
            playlist_index: 1,
            ..PlayerState::default()
        };
        player.known_titles.insert(PathBuf::from("/music/01 galore.flac"),
                                   "Galore".into());
        assert_eq!(player.playlist_rows(),
                   vec![("Galore".to_string(), false), ("02.ogg".to_string(), false)]);
        assert!(!player.can_postcard());
        player.playing = Some(PathBuf::from("/music/02.ogg"));
        assert_eq!(player.playlist_rows()[1], ("02.ogg".to_string(), true));
        assert!(player.can_postcard());
        player.playing = Some(PathBuf::from("/cards/hello.PHOS"));
        assert!(!player.can_postcard());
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
