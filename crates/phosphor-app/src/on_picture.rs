//! What is drawn on the picture itself: the track line and the stats.
//!
//! One look for two carriers, the mini window and the float. Both sit on a
//! black scrim in near-white type whatever the palette, because what is
//! behind the picture may be a game (DESKTOP-PASS-DESIGN.md §3.8). Corners
//! stay square. Nothing here takes input.

use egui::{Color32, FontFamily, FontId, Painter, Rect, pos2, vec2};

/// Near-white ink; the two strengths text is drawn at over a scrim.
const INK: u8 = 0xf5;
const ON_SCRIM: f32 = 0.92;
const ON_SCRIM_2: f32 = 0.60;
/// The scrim plate's alpha, of 255.
const SCRIM: f32 = 166.0;
/// Distance from the square's edge to a plate.
const EDGE: f32 = 8.0;
/// Under this width the art is left out and `All` shows three rows.
const NARROW: f32 = 240.0;

/// The quieter on-picture ink (`on_scrim_2`), for a line of status laid
/// on the picture by the shell itself ("no signal").
pub(crate) fn quiet_ink() -> Color32 {
    ink(ON_SCRIM_2, 1.0)
}
const ART: f32 = 24.0;
const ART_GAP: f32 = 8.0;
const PAD_X: f32 = 6.0;
const PAD_Y: f32 = 4.0;
const DATA: f32 = 11.0;
const PITCH: f32 = 14.0;

fn ink(share: f32, opacity: f32) -> Color32 {
    let alpha = (255.0 * share * opacity.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(INK, INK, INK, alpha)
}


fn scrim(opacity: f32) -> Color32 {
    Color32::from_black_alpha((SCRIM * opacity.clamp(0.0, 1.0)).round() as u8)
}

/// The artist out of the player's subtitle. The subtitle is built for the
/// full window's card (`artist — album  ·  via player`, or a bare
/// `via player`); the line on the picture names the artist alone.
/// The quiet line ("no signal · <source>") along the bottom of the
/// picture: one row, centred, elided with `…` so a long source name
/// never runs off a small picture (the mini cut it at both edges).
pub(crate) fn quiet_line(painter: &Painter, area: Rect, text: &str) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: FontId::monospace(12.0),
            color: quiet_ink(),
            ..Default::default()
        });
    job.wrap = egui::text::TextWrapping {
        max_width: (area.width() - 2.0 * EDGE).max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(area.center().x - galley.size().x / 2.0,
             area.max.y - 18.0 - galley.size().y),
        galley, Color32::PLACEHOLDER);
}

/// The toast's box for text of `text` size: centred one clear row above
/// the quiet line, which ends 18 px over `area`'s bottom edge (at 30 the
/// toast was drawn over it, seen on the stage). `area` is the picture
/// the chrome leaves bare, so both sit above the rail while it shows.
pub(crate) fn toast_rect(area: Rect, text: egui::Vec2) -> Rect {
    Rect::from_center_size(pos2(area.center().x, area.max.y - 56.0),
                           text + vec2(18.0, 10.0))
}

pub(crate) fn artist_of(subtitle: &str) -> Option<&str> {
    let head = subtitle.split("  ·  ").next().unwrap_or("");
    if head.starts_with("via ") {
        return None;
    }
    let artist = head.split(" — ").next().unwrap_or("").trim();
    (!artist.is_empty()).then_some(artist)
}

/// Whether a square this wide drops the art and the long stats.
pub(crate) fn narrow(side: f32) -> bool {
    side < NARROW
}

/// The width the line's text may take: the square less 8 px each side,
/// less the plate's padding, less the art when it is drawn.
pub(crate) fn text_room(side: f32, with_art: bool) -> f32 {
    let art = if with_art { ART + ART_GAP } else { 0.0 };
    (side - 2.0 * EDGE - 2.0 * PAD_X - art).max(0.0)
}

pub(crate) struct TrackLine<'a> {
    pub title: &'a str,
    pub artist: Option<&'a str>,
    pub art: Option<egui::TextureId>,
    /// 0 to 1: the line's own fade times the carrier's opacity.
    pub opacity: f32,
}

/// One quiet line at the bottom-left of `square`: art, title, artist, on a
/// plate that hugs them. Elided with `…`, never clipped, never wrapped.
pub(crate) fn track_line(painter: &Painter, square: Rect, line: &TrackLine<'_>) {
    if line.opacity <= 0.0 || line.title.is_empty() {
        return;
    }
    let art = line.art.filter(|_| !narrow(square.width()));
    let mut job = egui::text::LayoutJob::default();
    job.append(line.title, 0.0, egui::TextFormat {
        font_id: FontId::new(13.0, FontFamily::Name("plex-medium".into())),
        color: ink(ON_SCRIM, line.opacity),
        ..Default::default()
    });
    if let Some(artist) = line.artist {
        job.append(&format!(" — {artist}"), 0.0, egui::TextFormat {
            font_id: FontId::proportional(13.0),
            color: ink(ON_SCRIM_2, line.opacity),
            ..Default::default()
        });
    }
    job.wrap = egui::text::TextWrapping {
        max_width: text_room(square.width(), art.is_some()),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    let art_width = if art.is_some() { ART + ART_GAP } else { 0.0 };
    let inner_height =
        if art.is_some() { galley.size().y.max(ART) } else { galley.size().y };
    let plate = Rect::from_min_size(
        pos2(square.min.x + EDGE,
             square.max.y - EDGE - inner_height - 2.0 * PAD_Y),
        vec2(art_width + galley.size().x + 2.0 * PAD_X,
             inner_height + 2.0 * PAD_Y));
    painter.rect_filled(plate, 0.0, scrim(line.opacity));
    let mut x = plate.min.x + PAD_X;
    if let Some(art) = art {
        let art_rect = Rect::from_min_size(
            pos2(x, plate.center().y - ART / 2.0), vec2(ART, ART));
        painter.image(
            art, art_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::from_white_alpha(
                (255.0 * line.opacity.clamp(0.0, 1.0)).round() as u8));
        x += ART + ART_GAP;
    }
    painter.galley(
        pos2(x, plate.center().y - galley.size().y / 2.0),
        galley, Color32::PLACEHOLDER);
}

const CARD_EDGE: f32 = 12.0;
const CARD_PAD: f32 = 8.0;
const CARD_ART: f32 = 44.0;
const CARD_GAP: f32 = 10.0;
const CARD_TEXT_MAX: f32 = 420.0;

pub(crate) struct TrackCard<'a> {
    pub title: &'a str,
    /// `artist — album`, then `  ·  via player` for a linked player.
    pub subtitle: Option<&'a str>,
    pub art: Option<egui::TextureId>,
    pub opacity: f32,
}

/// The width the card's text may take over a picture this wide: what the
/// margins, the plate's padding and the art leave, and never past 420.
pub(crate) fn card_text_room(width: f32, with_art: bool) -> f32 {
    let art = if with_art { CARD_ART + CARD_GAP } else { 0.0 };
    (width - 2.0 * CARD_EDGE - 2.0 * CARD_PAD - art).clamp(0.0, CARD_TEXT_MAX)
}

/// The full window's now-playing card at the top-left of `area`: art, the
/// title and one line under it, on a plate that hugs them. Each line is
/// one row, elided with `…`.
pub(crate) fn track_card(painter: &Painter, area: Rect, card: &TrackCard<'_>) {
    if card.opacity <= 0.0 || card.title.is_empty() {
        return;
    }
    let room = card_text_room(area.width(), card.art.is_some());
    let one_row = |text: &str, font: FontId, color: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_string(), font, color);
        job.wrap = egui::text::TextWrapping {
            max_width: room,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        painter.layout_job(job)
    };
    let title = one_row(
        card.title,
        FontId::new(16.0, FontFamily::Name("plex-medium".into())),
        ink(ON_SCRIM, card.opacity));
    let subtitle = card.subtitle.filter(|text| !text.is_empty()).map(|text| {
        one_row(text, FontId::proportional(12.0), ink(ON_SCRIM_2, card.opacity))
    });
    let title_height = title.size().y;
    let text_width = title.size().x
        .max(subtitle.as_ref().map_or(0.0, |galley| galley.size().x));
    let text_height = title_height
        + subtitle.as_ref().map_or(0.0, |galley| 2.0 + galley.size().y);
    let art_width = if card.art.is_some() { CARD_ART + CARD_GAP } else { 0.0 };
    let inner_height =
        if card.art.is_some() { text_height.max(CARD_ART) } else { text_height };
    let plate = Rect::from_min_size(
        area.min + vec2(CARD_EDGE, CARD_EDGE),
        vec2(art_width + text_width + 2.0 * CARD_PAD,
             inner_height + 2.0 * CARD_PAD));
    painter.rect_filled(plate, 0.0, scrim(card.opacity));
    let mut x = plate.min.x + CARD_PAD;
    if let Some(art) = card.art {
        let art_rect = Rect::from_min_size(
            pos2(x, plate.center().y - CARD_ART / 2.0),
            vec2(CARD_ART, CARD_ART));
        painter.image(
            art, art_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::from_white_alpha(
                (255.0 * card.opacity.clamp(0.0, 1.0)).round() as u8));
        x += CARD_ART + CARD_GAP;
    }
    let y = plate.center().y - text_height / 2.0;
    painter.galley(pos2(x, y), title, Color32::PLACEHOLDER);
    if let Some(subtitle) = subtitle {
        painter.galley(
            pos2(x, y + title_height + 2.0), subtitle, Color32::PLACEHOLDER);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StatsMode {
    Fps,
    All,
}

/// The stats setting as a mode: off, the one number, or the plate.
pub(crate) fn stats_mode(show_fps: bool, detail: bool) -> Option<StatsMode> {
    match (show_fps, detail) {
        (false, _) => None,
        (true, false) => Some(StatsMode::Fps),
        (true, true) => Some(StatsMode::All),
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stats {
    pub fps: f64,
    pub cpu_ms: f32,
    pub cpu_p99_ms: f32,
    /// GPU time of the beam pass, where the adapter reports it.
    pub gpu_ms: Option<f32>,
    /// The CPU renderer's raster time, when that renderer draws.
    pub raster_ms: Option<f32>,
    pub segments_per_second: f64,
    pub sample_rate: u32,
    pub width: u32,
    pub height: u32,
    pub drops: u32,
}

/// The plate's rows, label then value. A narrow square keeps fps, cpu, px.
pub(crate) fn stats_rows(stats: &Stats, narrow: bool) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("fps", format!("{:.0}", stats.fps)),
        ("cpu", format!("{:.2} ms · p99 {:.2}",
                        stats.cpu_ms, stats.cpu_p99_ms)),
    ];
    if !narrow {
        if let Some(gpu_ms) = stats.gpu_ms {
            rows.push(("gpu", format!("{gpu_ms:.2} ms")));
        }
        if let Some(raster_ms) = stats.raster_ms {
            rows.push(("ras", format!("{raster_ms:.2} ms")));
        }
        rows.push(("seg", format!("{:.0} k/s · {} kHz",
                                  stats.segments_per_second / 1000.0,
                                  stats.sample_rate / 1000)));
    }
    rows.push(("px", format!("{}×{} · {} drops",
                             stats.width, stats.height, stats.drops)));
    rows
}

/// Where a stats plate of `size` sits: the top middle of `square`, the
/// one number and the whole plate alike (Ben, 2026-12-08: "they should be
/// in the same corner not swap corners upon toggle, let's go with top
/// middle"). Where that would lie on `avoid` (the deck card's corner), it
/// steps down under it.
pub(crate) fn stats_plate(square: Rect, size: egui::Vec2, avoid: Option<Rect>) -> Rect {
    let plate = Rect::from_min_size(
        pos2(square.center().x - size.x / 2.0, square.min.y + EDGE), size);
    match avoid {
        Some(card) if card.is_positive() && plate.expand(EDGE).intersects(card) =>
            plate.translate(vec2(0.0, card.bottom() + EDGE - plate.top())),
        _ => plate,
    }
}

/// Stats at the top middle of `square` (`stats_plate`): `Fps` is one
/// value, `All` a two-column plate. No accent, no frame.
pub(crate) fn stats(painter: &Painter, square: Rect, mode: StatsMode,
                    stats: &Stats, opacity: f32, avoid: Option<Rect>) {
    let font = FontId::monospace(DATA);
    match mode {
        StatsMode::Fps => {
            let mut job = egui::text::LayoutJob::default();
            job.append(&format!("{:.0}", stats.fps), 0.0, egui::TextFormat {
                font_id: font.clone(),
                color: ink(ON_SCRIM, opacity),
                ..Default::default()
            });
            job.append(" fps", 0.0, egui::TextFormat {
                font_id: font,
                color: ink(ON_SCRIM_2, opacity),
                ..Default::default()
            });
            let galley = painter.layout_job(job);
            let size = galley.size() + vec2(2.0 * PAD_X, 2.0 * PAD_Y);
            let plate = stats_plate(square, size, avoid);
            painter.rect_filled(plate, 0.0, scrim(opacity));
            painter.galley(plate.min + vec2(PAD_X, PAD_Y), galley,
                           Color32::PLACEHOLDER);
        }
        StatsMode::All => {
            let rows = stats_rows(stats, narrow(square.width()));
            let labels: Vec<_> = rows.iter().map(|(label, _)| {
                painter.layout_no_wrap(
                    (*label).to_string(), font.clone(),
                    ink(ON_SCRIM_2, opacity))
            }).collect();
            let values: Vec<_> = rows.iter().map(|(_, value)| {
                painter.layout_no_wrap(
                    value.clone(), font.clone(), ink(ON_SCRIM, opacity))
            }).collect();
            let label_width = labels.iter()
                .map(|galley| galley.size().x).fold(0.0f32, f32::max);
            let value_width = values.iter()
                .map(|galley| galley.size().x).fold(0.0f32, f32::max);
            let gap = 8.0;
            let plate = stats_plate(
                square,
                vec2(label_width + gap + value_width + 2.0 * PAD_X,
                     PITCH * rows.len() as f32 + 2.0 * PAD_Y),
                avoid);
            painter.rect_filled(plate, 0.0, scrim(opacity));
            let label_right = plate.min.x + PAD_X + label_width;
            for (row, (label, value)) in
                labels.into_iter().zip(values).enumerate()
            {
                let top = plate.min.y + PAD_Y + PITCH * row as f32
                    + (PITCH - label.size().y) / 2.0;
                painter.galley(
                    pos2(label_right - label.size().x, top), label,
                    Color32::PLACEHOLDER);
                painter.galley(
                    pos2(label_right + gap, top), value,
                    Color32::PLACEHOLDER);
            }
        }
    }
}

/// The float's frame (Ben, 2026-12-08: the border helps line it up and is
/// unneeded once it is set). It is lit while the float is placed, for a
/// moment after it first goes up, and it fades once it is set.
pub(crate) struct PlaceFrame {
    /// 0..1: 0.6 at rest, 0.85 under the pointer, 1 while held
    pub light: f32,
    /// the side, written while the hand sizes the float
    pub side: Option<u32>,
    /// placing: one row at the top says how
    pub hint: bool,
}

const PLACE_HINT: &str = "drag · wheel to size · Esc";

/// The frame shows this long after the float or the mini first goes up.
pub(crate) const FRAME_FIRST: std::time::Duration = std::time::Duration::from_millis(1200);
/// The frame's light at rest, while it is shown and not touched.
pub(crate) const FRAME_REST: f32 = 0.6;
const FRAME_FADE_SECONDS: f32 = 0.45;
/// The mini's frame under the pointer once it is set: a faint glow (Ben,
/// 2026-12-08: "Maybe a faint glow on mouse hover would be nice too"); as
/// faint as the 1 px edge it replaces, in the frame's 2 px.
pub(crate) const MINI_GLOW: f32 = 0.35;

/// The frame's light after it was lit until `until`: at rest until then,
/// fading out over 0.45 s after; 0 when it was never lit.
pub(crate) fn afterglow(until: Option<std::time::Instant>, now: std::time::Instant) -> f32 {
    match until {
        Some(until) if now < until => FRAME_REST,
        Some(until) => {
            let faded = now.duration_since(until).as_secs_f32() / FRAME_FADE_SECONDS;
            (FRAME_REST * (1.0 - faded)).max(0.0)
        }
        None => 0.0,
    }
}

/// 2 px of the picture's ink inside the square's edge, a plate with the
/// side at the bottom right while it is sized, the hint at the top while
/// the square is wide enough for it.
pub(crate) fn place_frame(painter: &Painter, square: Rect, frame: &PlaceFrame) {
    let light = frame.light.clamp(0.0, 1.0);
    painter.rect_stroke(square, 0.0, egui::Stroke::new(2.0, ink(ON_SCRIM, light)),
                        egui::StrokeKind::Inside);
    let plate = |text: String, anchor: egui::Align2, at: egui::Pos2| {
        let galley = painter.layout_no_wrap(text, FontId::monospace(DATA), ink(ON_SCRIM, light));
        let rect = anchor.anchor_size(at, galley.size() + vec2(2.0 * PAD_X, 2.0 * PAD_Y));
        painter.rect_filled(rect, 0.0, scrim(light));
        painter.galley(rect.min + vec2(PAD_X, PAD_Y), galley, Color32::PLACEHOLDER);
    };
    if let Some(side) = frame.side {
        plate(format!("{side} px"), egui::Align2::RIGHT_BOTTOM,
              square.right_bottom() - vec2(EDGE, EDGE));
    }
    if frame.hint && !narrow(square.width()) {
        plate(PLACE_HINT.to_string(), egui::Align2::CENTER_TOP,
              square.center_top() + vec2(0.0, EDGE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_the_artist_and_nothing_after() {
        assert_eq!(artist_of("Oklou — choke enough  ·  via Spotify"),
                   Some("Oklou"));
        assert_eq!(artist_of("Oklou  ·  via Spotify"), Some("Oklou"));
        assert_eq!(artist_of("Oklou"), Some("Oklou"));
        assert_eq!(artist_of("via Spotify"), None);
        assert_eq!(artist_of(""), None);
    }

    #[test]
    fn the_text_never_reaches_past_the_square_less_sixteen() {
        // plate = text + padding (+ art); plate <= side - 16
        for (side, with_art) in [(280.0, true), (200.0, false), (520.0, true)] {
            let art = if with_art { ART + ART_GAP } else { 0.0 };
            let plate = text_room(side, with_art) + 2.0 * PAD_X + art;
            assert!(plate <= side - 16.0 + 0.001, "{side}: {plate}");
        }
        assert_eq!(text_room(10.0, true), 0.0);
    }

    #[test]
    fn a_small_square_drops_the_art_and_the_long_rows() {
        assert!(narrow(200.0));
        assert!(!narrow(240.0));
        let stats = Stats {
            fps: 164.6, cpu_ms: 0.42, cpu_p99_ms: 0.8, gpu_ms: Some(0.31),
            raster_ms: None, segments_per_second: 412_300.0,
            sample_rate: 192_000, width: 560, height: 560, drops: 0,
        };
        let wide: Vec<_> = stats_rows(&stats, false)
            .into_iter().map(|(label, _)| label).collect();
        assert_eq!(wide, ["fps", "cpu", "gpu", "seg", "px"]);
        let small = stats_rows(&stats, true);
        let labels: Vec<_> = small.iter().map(|(label, _)| *label).collect();
        assert_eq!(labels, ["fps", "cpu", "px"]);
        assert_eq!(small[0].1, "165");
        assert_eq!(small[2].1, "560×560 · 0 drops");
    }

    #[test]
    fn the_stats_sit_top_middle_and_step_under_the_deck_card() {
        let square = Rect::from_min_max(pos2(0.0, 36.0), pos2(980.0, 640.0));
        let (one, plate) = (vec2(60.0, 20.0), vec2(180.0, 90.0));
        let fps = stats_plate(square, one, None);
        let all = stats_plate(square, plate, None);
        // the one number and the whole plate: the same place
        assert_eq!((fps.center().x, all.center().x), (490.0, 490.0));
        assert_eq!((fps.top(), all.top()), (36.0 + EDGE, 36.0 + EDGE));
        // the deck card's corner: what would lie on it steps under it,
        // what clears it stays
        let card = Rect::from_min_size(pos2(0.0, 36.0), vec2(408.0, 68.0));
        assert_eq!(stats_plate(square, plate, Some(card)).top(), 104.0 + EDGE);
        assert_eq!(stats_plate(square, plate, Some(card)).center().x, 490.0);
        assert_eq!(stats_plate(square, one, Some(card)), fps);
        // a card the fade has not brought down yet takes no room
        let gone = Rect::from_min_size(pos2(0.0, 0.0), vec2(408.0, 0.0));
        assert_eq!(stats_plate(square, plate, Some(gone)), all);
    }

    #[test]
    fn the_stats_setting_reads_as_off_fps_or_all() {
        assert_eq!(stats_mode(false, true), None);
        assert_eq!(stats_mode(true, false), Some(StatsMode::Fps));
        assert_eq!(stats_mode(true, true), Some(StatsMode::All));
    }

    #[test]
    fn the_card_keeps_its_text_inside_the_picture() {
        // a wide picture: the text stops at 420, not at the window
        assert_eq!(card_text_room(1100.0, true), 420.0);
        // a narrow one: margins 12, padding 8, art 44 and its gap 10
        assert_eq!(card_text_room(320.0, true), 320.0 - 24.0 - 16.0 - 54.0);
        assert_eq!(card_text_room(320.0, false), 320.0 - 24.0 - 16.0);
        assert_eq!(card_text_room(30.0, true), 0.0);
    }
}
