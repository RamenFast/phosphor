// SPDX-License-Identifier: GPL-3.0-or-later
//! The chrome of the full window (design 3.1, 3.2 and 3.6, items 22 to
//! 26): the strip along the top and the rail along the bottom, lying
//! over the scope as `egui::Area`s and leaving it when the pointer
//! rests, and the control kinds they are made of: the lamp toggle, the
//! icon button and the chip.
//!
//! Everything here is a free function over a palette and a plain model
//! that hands back what was pressed, so a headless egui pass can draw
//! and measure it without a Shell.
//!
//! Not to be confused with `crate::rail::Rail`, the slider widget; the
//! rail's seek hairline is one of those.

use egui::text::{LayoutJob, TextFormat};
use egui::{pos2, vec2, Align, Align2, Color32, FontFamily, FontId, Id, Layout,
           Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use egui_phosphor::regular as icon;

use crate::theme::{lerp_ink, Palette};

/// The strip: one row along the top (design 3.1).
pub(crate) const STRIP_HEIGHT: f32 = 36.0;
/// The deck card: the transport, hanging under the strip's left end
/// (Ben, 2026-12-08: "I would like the play/pause/prev/next and album art
/// to stay in the top left", and of the bottom rail it replaced: "The
/// controls don't have to have that much dead space to the right of
/// them, they can hang down and then leave the rest of the scope open").
/// Two rows beside the cover: 6 + 28 + 4 + 24 + 6.
pub(crate) const DECK_HEIGHT: f32 = 68.0;
/// The card's inset, all round.
const DECK_PAD: f32 = 6.0;
/// The cover's side: both rows high.
const DECK_ART: f32 = DECK_HEIGHT - 2.0 * DECK_PAD;
/// Every control's height, and an icon button's side (design 3.4).
pub(crate) const CONTROL: f32 = 28.0;
/// A readout chip's width (item 24).
pub(crate) const CHIP_WIDTH: f32 = 84.0;
/// Window inset at the row's ends.
const INSET: f32 = 12.0;
/// Between groups; inside a group it is `ITEM_GAP`.
const GROUP_GAP: f32 = 8.0;
const ITEM_GAP: f32 = 4.0;
/// The seek hairline's hit band along the card's bottom edge, the height
/// of the card's inset: the rows end above it, so the two never fight for
/// a press.
const SEEK_BAND: f32 = DECK_PAD;
const GLYPH: f32 = 16.0;
const LAMP: f32 = 6.0;
const CHIP_PAD: f32 = 6.0;
/// The mode chip's widest, and the source chip's range in the widest
/// class. The mode chip holds its longest name whole at its widest
/// (`Ring · oscillogram`; at 168 the default mode read `Ring ·
/// oscil…`, seen on the stage) and takes what the strip has left up
/// to it, eliding the name, never clipped (item 27).
const MODE_WIDTH: f32 = 224.0;
const SOURCE_WIDTH: std::ops::RangeInclusive<f32> = 120.0..=220.0;
/// The source chip in the middle class (design 3.1).
const SOURCE_MIDDLE: f32 = 140.0;
/// Under this the mode chip would show little but its label and arrow:
/// it is dropped instead (only a strip squeezed by docked panels gets
/// there).
const MODE_MIN: f32 = 96.0;

/// The size classes of design 3.1, by the width of the bar the strip or
/// the rail lies in (the window's, less any docked panel); a window
/// under 420 high counts as the smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SizeClass {
    /// under 560: the strip keeps LIVE, mode, mini and settings; the
    /// deck card the cover, the transport, the title and the time
    Narrow,
    /// 560 to 899: the readout chips leave the strip and the source
    /// chip is 140; volume, shuffle and repeat leave the card for the
    /// menu
    Middle,
    /// 900 and up: everything
    Wide,
}

impl SizeClass {
    pub(crate) fn of(width: f32, window_height: f32) -> SizeClass {
        if width < 560.0 || window_height < 420.0 {
            SizeClass::Narrow
        } else if width < 900.0 {
            SizeClass::Middle
        } else {
            SizeClass::Wide
        }
    }

    /// The class of the bar `ui` fills.
    fn of_bar(ui: &Ui) -> SizeClass {
        SizeClass::of(ui.max_rect().width(), ui.ctx().content_rect().height())
    }
}

/// The local deck's controls at the rail's right end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeckControl {
    Volume,
    Vacuum,
    Shuffle,
    Repeat,
    List,
}

impl DeckControl {
    #[cfg(test)]
    const ALL: [DeckControl; 5] = [DeckControl::Volume, DeckControl::Vacuum,
        DeckControl::Shuffle, DeckControl::Repeat, DeckControl::List];

    /// Whether the rail has room for it in `class` (design 3.1); what it
    /// has not, the menu carries (`in_menu`).
    pub(crate) fn on_rail(self, class: SizeClass) -> bool {
        match class {
            SizeClass::Wide => true,
            SizeClass::Middle => matches!(self, DeckControl::Vacuum
                                                | DeckControl::List),
            SizeClass::Narrow => false,
        }
    }

    pub(crate) fn in_menu(self, class: SizeClass) -> bool {
        !self.on_rail(class)
    }
}

/// Label style (design 3.3): mono 11, caps, +0.6 px letter spacing.
fn label_format(color: Color32) -> TextFormat {
    TextFormat {
        font_id: FontId::monospace(11.0),
        color,
        extra_letter_spacing: 0.6,
        valign: Align::Center,
        ..Default::default()
    }
}

/// Data style (design 3.3): mono 12.5.
pub(crate) fn data_font() -> FontId {
    FontId::monospace(12.5)
}

pub(crate) fn label_job(text: &str, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(&text.to_uppercase(), 0.0, label_format(color));
    job
}

/// The strip's bar over the scope: its top `STRIP_HEIGHT` rows.
pub(crate) fn strip_bar(scope: Rect) -> Rect {
    Rect::from_min_size(scope.min, vec2(scope.width(), STRIP_HEIGHT))
}

/// The deck card's width: what its top row holds in `class` beside the
/// cover. A local deck keeps its volume chip and four buttons at 900 and
/// up (6 + 56 + 8 + 92 + 8 + 232 + 6 = 408); every other card
/// leaves room for a title; the narrowest keeps 240.
pub(crate) fn deck_width(class: SizeClass, local: bool) -> f32 {
    match (class, local) {
        (SizeClass::Wide, true) => 408.0,
        (SizeClass::Narrow, _) => 240.0,
        _ => 280.0,
    }
}

/// The deck card over the scope: under the strip, against the left edge,
/// never wider than the scope. Everything right of it and under it is the
/// picture's.
pub(crate) fn deck_card(scope: Rect, class: SizeClass, local: bool) -> Rect {
    Rect::from_min_size(
        pos2(scope.left(), (scope.top() + STRIP_HEIGHT).min(scope.bottom())),
        vec2(deck_width(class, local).min(scope.width()),
             DECK_HEIGHT.min((scope.height() - STRIP_HEIGHT).max(0.0))))
}

/// The strip or the deck card as an `egui::Area` over the scope (item 26):
/// `bar` filled with `fill`, everything in it at `opacity`. Nothing is
/// shown at opacity 0, so the picture under it takes the pointer. The
/// area is exactly `bar`, so it occludes the scope there and nowhere
/// else.
pub(crate) fn chrome_area<R>(ctx: &egui::Context, id: &'static str, bar: Rect,
                             fill: Color32, opacity: f32,
                             add_contents: impl FnOnce(&mut Ui) -> R)
                             -> Option<R> {
    if opacity <= 0.0 {
        return None;
    }
    Some(egui::Area::new(Id::new(id))
        .order(egui::Order::Middle)
        .fixed_pos(bar.min)
        .movable(false)
        .default_size(bar.size())
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_opacity(opacity.min(1.0));
            ui.set_clip_rect(bar);
            ui.painter().rect_filled(bar, 0.0, fill);
            let inner = ui.scope_builder(UiBuilder::new().id_salt(id)
                .max_rect(bar), add_contents).inner;
            ui.expand_to_include_rect(bar);
            inner
        }).inner)
}

/// The strip's and the rail's fill (design 3.2): `surface` at 0.92 with
/// glass off; with glass on, the pane's tint plus 0.25, held to
/// 0.55..=0.94, so the chrome is the pane's own sheet, a little denser.
pub(crate) fn chrome_fill(surface: Color32, glass_tint: Option<f32>) -> Color32 {
    let alpha = match glass_tint {
        None => 0.92,
        Some(tint) => (tint + 0.25).clamp(0.55, 0.94),
    };
    Color32::from_rgba_unmultiplied(surface.r(), surface.g(), surface.b(),
                                    (alpha * 255.0f32).round() as u8)
}

/// The chrome leaves the window this long after the pointer last moved
/// (design 3.2).
pub(crate) const HIDE_AFTER: f32 = 2.5;
/// In fullscreen it leaves sooner (design 3.2, item 28).
pub(crate) const FULLSCREEN_HIDE_AFTER: f32 = 2.0;
/// It comes back in this long on any motion (design 3.2).
pub(crate) const REVEAL_SECONDS: f32 = 0.12;
/// The fade out, once it starts. The design names no length; this is
/// this build's choice.
pub(crate) const FADE_SECONDS: f32 = 0.3;

/// What keeps the strip and the rail up whatever the pointer does
/// (design 3.2).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChromeHold {
    /// `controls_autohide`; false is `Controls: always`
    pub autohide: bool,
    /// a signal moves the beam: a silent or paused scope has nothing
    /// to watch, so the chrome stays
    pub signal_live: bool,
    pub over_chrome: bool,
    /// a drawer, the menu, a popup or a dialog
    pub popup_open: bool,
    pub text_focus: bool,
    /// fullscreen: the same rules on a 2 s delay (item 28)
    pub fullscreen: bool,
}

impl ChromeHold {
    fn holds(&self) -> bool {
        !self.autohide || !self.signal_live || self.over_chrome
            || self.popup_open || self.text_focus
    }

    /// How long after the pointer's last motion the chrome leaves.
    pub(crate) fn hide_after(&self) -> f32 {
        if self.fullscreen { FULLSCREEN_HIDE_AFTER } else { HIDE_AFTER }
    }
}

/// Whether the chrome should be up, `since_motion` seconds after the
/// pointer last moved.
pub(crate) fn chrome_wanted(since_motion: f32, hold: &ChromeHold) -> bool {
    hold.holds() || since_motion < hold.hide_after()
}

/// The chrome's opacity one frame on: from `previous`, `dt` seconds
/// later. Up runs 0 to 1 in `REVEAL_SECONDS`, down runs 1 to 0 in
/// `FADE_SECONDS`, so a reveal starts from wherever a fade had got to.
pub(crate) fn chrome_opacity(previous: f32, since_motion: f32,
                             hold: &ChromeHold, dt: f32) -> f32 {
    let dt = dt.max(0.0);
    if chrome_wanted(since_motion, hold) {
        (previous + dt / REVEAL_SECONDS).min(1.0)
    } else {
        (previous - dt / FADE_SECONDS).max(0.0)
    }
}

/// The part of the scope the strip leaves bare at `opacity`: what is
/// written on the picture (the track card, stats, the quiet line, the
/// toast) sits in here. The deck card hangs into its top-left corner
/// (`deck_shadow`); its bottom edge is the window's.
pub(crate) fn uncovered(scope: Rect, opacity: f32) -> Rect {
    let mut rect = scope;
    rect.min.y += STRIP_HEIGHT * opacity.clamp(0.0, 1.0);
    rect
}

/// The corner of `uncovered` the deck card takes at `opacity`: the
/// card's width, as much of its height as the fade has brought down.
/// What is written at the top of the picture steps under it or beside it.
pub(crate) fn deck_shadow(scope: Rect, opacity: f32, class: SizeClass,
                          local: bool) -> Rect {
    let opacity = opacity.clamp(0.0, 1.0);
    let card = deck_card(scope, class, local);
    Rect::from_min_size(
        pos2(card.left(), scope.top() + STRIP_HEIGHT * opacity),
        vec2(card.width(), card.height() * opacity))
}

/// The row's controls: `CONTROL` high, centred in a bar of `height`.
fn row_rect(bar: Rect) -> Rect {
    Rect::from_min_max(
        pos2(bar.left() + INSET, bar.center().y - CONTROL / 2.0),
        pos2(bar.right() - INSET, bar.center().y + CONTROL / 2.0))
}

/// Stone with the two-stroke bevel (the bevel tier of chrome.rs).
pub(crate) fn bevel(ui: &Ui, palette: &Palette, rect: Rect, pressed: bool,
                    face: Color32) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, face);
    let hi = Stroke::new(1.0, palette.stone_hi);
    let lo = Stroke::new(1.0, palette.stone_lo);
    let (top_left, bottom_right) = if pressed { (lo, hi) } else { (hi, lo) };
    painter.line_segment([rect.left_top(), rect.right_top()], top_left);
    painter.line_segment([rect.left_top(), rect.left_bottom()], top_left);
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], bottom_right);
    painter.line_segment([rect.right_top(), rect.right_bottom()], bottom_right);
}

fn focus_ring(ui: &Ui, palette: &Palette, rect: Rect, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect.shrink(2.0), 0.0,
            Stroke::new(1.0, palette.accent), StrokeKind::Inside);
    }
}

/// Kind 2, the icon button: bevel, 28x28, a 16 px glyph. On = the face
/// tinted 22 % toward the accent and a 2 px accent line along the
/// bottom.
pub(crate) fn icon_button(ui: &mut Ui, palette: &Palette, glyph: &str,
                          on: bool, tooltip: &str) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(CONTROL, CONTROL), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(
        egui::WidgetType::Button, enabled, on, tooltip));
    if ui.is_rect_visible(rect) {
        let pressed = response.is_pointer_button_down_on();
        let on_mix = ui.ctx().animate_bool(response.id.with("on"), on);
        let hover = ui.ctx().animate_bool(
            response.id.with("hover"), response.hovered());
        let face = lerp_ink(palette.stone, palette.accent,
                            0.22 * on_mix + 0.10 * hover);
        bevel(ui, palette, rect, pressed, face);
        if on_mix > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0),
                                   rect.right_bottom()),
                0.0, palette.accent.gamma_multiply(on_mix));
        }
        let nudge = if pressed { vec2(1.0, 1.0) } else { egui::Vec2::ZERO };
        let ink = if enabled { palette.ink } else { palette.muted };
        ui.painter().text(rect.center() + nudge, Align2::CENTER_CENTER, glyph,
                          FontId::proportional(GLYPH), ink);
        focus_ring(ui, palette, rect, &response);
    }
    response.on_hover_text(tooltip)
}

/// An icon-font glyph at 16 px, as a lamp toggle's label (the vacuum).
pub(crate) fn glyph_job(glyph: &str) -> LayoutJob {
    LayoutJob::simple_singleline(glyph.to_string(), FontId::proportional(GLYPH),
                                 Color32::PLACEHOLDER)
}

/// Kind 1, the lamp toggle: carved stone, 28 high, a 6 px square lamp
/// left of the label, `beam` when on and `line_strong` when off.
/// The label is a job in `Color32::PLACEHOLDER`, so the toggle inks it.
pub(crate) fn lamp_toggle(ui: &mut Ui, palette: &Palette, beam: Color32,
                          label: LayoutJob, on: bool, tooltip: &str)
                          -> Response {
    let galley = ui.painter().layout_job(label);
    let width = (10.0 + LAMP + 6.0 + galley.size().x + 10.0).round();
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, CONTROL), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(
        egui::WidgetType::Checkbox, enabled, on, tooltip));
    if ui.is_rect_visible(rect) {
        let pressed = response.is_pointer_button_down_on();
        let on_mix = ui.ctx().animate_bool(response.id.with("on"), on);
        palette.carve_with_face(ui.painter(), rect, pressed, 0.0);
        let nudge = if pressed { vec2(1.0, 1.0) } else { egui::Vec2::ZERO };
        let lamp = Rect::from_center_size(
            pos2(rect.left() + 10.0 + LAMP / 2.0, rect.center().y), vec2(LAMP, LAMP));
        ui.painter().rect_filled(lamp.translate(nudge), 0.0,
            lerp_ink(palette.line_strong, beam, on_mix));
        let text = pos2(lamp.right() + 6.0,
                        rect.center().y - galley.size().y / 2.0) + nudge;
        ui.painter().galley(text, galley,
            lerp_ink(palette.ink_2, palette.ink, on_mix));
        focus_ring(ui, palette, rect, &response);
    }
    response.on_hover_text(tooltip)
}

/// A chip's quantity: its range, its gestures and its readout.
pub(crate) struct ChipSpec {
    pub label: &'static str,
    pub minimum: f64,
    pub maximum: f64,
    /// a wheel notch multiplies by 1.08 (wide ranges) instead of adding
    /// `scroll_step`
    pub logarithmic: bool,
    pub scroll_step: f64,
    /// value units per point of sideways drag
    pub drag_speed: f64,
    pub display: fn(f64) -> String,
    /// what typing means ("71" in a percent chip is 0.71)
    pub parse: fn(&str) -> Option<f64>,
    pub tooltip: &'static str,
}

impl ChipSpec {
    /// The value after `notches` wheel notches (up is positive).
    pub(crate) fn scrolled(&self, value: f64, notches: f64) -> f64 {
        let next = if self.logarithmic {
            value * 1.08f64.powf(notches)
        } else {
            value + notches * self.scroll_step
        };
        next.clamp(self.minimum, self.maximum)
    }
}

/// Parse a typed number, ignoring the readout's own unit marks.
pub(crate) fn parse_plain(text: &str) -> Option<f64> {
    text.trim().trim_start_matches('×').trim_end_matches('%').trim()
        .parse().ok()
}

/// Parse a typed percent into a fraction.
pub(crate) fn parse_percent(text: &str) -> Option<f64> {
    parse_plain(text).map(|percent| percent / 100.0)
}

/// What a chip did this frame.
pub(crate) struct ChipOutput {
    pub changed: bool,
    /// the chip's text field, while it is being typed in
    pub editing: Option<Id>,
}

/// Kind 3, the chip: `GAIN ×1.42`, the label style then the data style
/// on a `surface_2` face, no frame at rest, a `line_strong` frame on
/// hover. Drag sideways or scroll to change it; a click types it (the
/// DragValue's own text field).
pub(crate) fn chip(ui: &mut Ui, palette: &Palette, spec: &ChipSpec,
                   value: &mut f64) -> ChipOutput {
    let label = ui.painter().layout_job(label_job(spec.label, palette.ink_2));
    let (rect, _) =
        ui.allocate_exact_size(vec2(CHIP_WIDTH, CONTROL), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette.surface_2);
    let mut field = ui.new_child(UiBuilder::new().id_salt(spec.label)
        .max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    // The DragValue is a button the chip's whole width, and a button
    // centres its text: over the label (seen on the stage, `GLO70 %`).
    // So its own text shows only while it is a text field; at rest the
    // chip paints the value at its right edge, where AUTO stands too.
    let typing = {
        let id = field.next_auto_id();
        field.memory(|memory| memory.has_focus(id))
    };
    let value_ink = if typing { palette.ink } else { Color32::TRANSPARENT };
    {
        let style = field.style_mut();
        style.spacing.interact_size = vec2(CHIP_WIDTH, CONTROL);
        style.spacing.button_padding = vec2(CHIP_PAD, 0.0);
        style.drag_value_text_style = egui::TextStyle::Monospace;
        let widgets = &mut style.visuals.widgets;
        for state in [&mut widgets.inactive, &mut widgets.hovered,
                      &mut widgets.active] {
            state.bg_fill = Color32::TRANSPARENT;
            state.weak_bg_fill = Color32::TRANSPARENT;
            state.bg_stroke = Stroke::NONE;
            state.expansion = 0.0;
            state.fg_stroke = Stroke::new(1.0, value_ink);
        }
    }
    let mut shown = *value;
    let display = spec.display;
    let parse = spec.parse;
    let response = field.add(egui::DragValue::new(&mut shown)
        .range(spec.minimum..=spec.maximum)
        // an f32 setting widened to f64 can sit a hair past its end
        // (0.98f32 > 0.98): leave it, or every frame would "change" it
        .clamp_existing_to_range(false)
        .speed(spec.drag_speed)
        .custom_formatter(move |v, _| display(v))
        .custom_parser(parse))
        .on_hover_text(spec.tooltip);
    let mut changed = response.changed();
    if response.hovered() {
        let wheel = ui.input(|input| input.raw_scroll_delta.y);
        if wheel != 0.0 {
            // one wheel click is 40 points (egui's line_scroll_speed)
            shown = spec.scrolled(shown, wheel as f64 / 40.0);
            changed = true;
            ui.input_mut(|input| {
                input.raw_scroll_delta = egui::Vec2::ZERO;
                input.smooth_scroll_delta = egui::Vec2::ZERO;
            });
        }
    }
    if changed {
        *value = shown;
    }
    let editing = response.has_focus().then_some(response.id);
    if ui.is_rect_visible(rect) && editing.is_none() {
        let hot = response.hovered() || response.dragged();
        if !typing {
            ui.painter().text(pos2(rect.right() - CHIP_PAD, rect.center().y),
                Align2::RIGHT_CENTER, display(shown), data_font(), palette.ink);
        }
        chip_dress(ui, palette, rect, label, hot);
    }
    ChipOutput { changed, editing }
}

/// The chip while its quantity is automatic: the label, then `AUTO` in
/// `ink_2`; no drag, no wheel. The caller decides what a click means.
pub(crate) fn auto_chip(ui: &mut Ui, palette: &Palette, spec: &ChipSpec,
                        tooltip: &str) -> Response {
    let label = ui.painter().layout_job(label_job(spec.label, palette.ink_2));
    let (rect, response) =
        ui.allocate_exact_size(vec2(CHIP_WIDTH, CONTROL), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(
        egui::WidgetType::Button, ui.is_enabled(), format!("{} AUTO", spec.label)));
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 0.0, palette.surface_2);
        ui.painter().text(pos2(rect.right() - CHIP_PAD, rect.center().y),
            Align2::RIGHT_CENTER, "AUTO", data_font(), palette.ink_2);
        chip_dress(ui, palette, rect, label, response.hovered());
        focus_ring(ui, palette, rect, &response);
    }
    response.on_hover_text(tooltip)
}

/// The chip's label at its left and its hover frame.
fn chip_dress(ui: &Ui, palette: &Palette, rect: Rect,
              label: std::sync::Arc<egui::Galley>, hot: bool) {
    let at = pos2(rect.left() + CHIP_PAD,
                  rect.center().y - label.size().y / 2.0);
    ui.painter().galley(at, label, palette.ink_2);
    if hot {
        ui.painter().rect_stroke(rect, 0.0,
            Stroke::new(1.0, palette.line_strong), StrokeKind::Inside);
    }
}

/// The three readouts of the strip (item 24): the 100 px slider tracks
/// that stood there are gone; settings keep their sliders.
pub(crate) const GAIN: ChipSpec = ChipSpec {
    label: "Gain",
    minimum: crate::protocol::GAIN_MIN,
    maximum: crate::protocol::GAIN_MAX,
    logarithmic: true,
    scroll_step: 0.0,
    drag_speed: 0.02,
    // two decimals below ×10, one above, so the chip stays 84 wide
    display: |v| if v < 9.995 { format!("×{v:.2}") } else { format!("×{v:.1}") },
    parse: parse_plain,
    tooltip: "Deflection scale — ×1 is unity; also mouse scroll over the scope",
};

pub(crate) const GLOW: ChipSpec = ChipSpec {
    label: "Glow",
    minimum: 0.0,
    maximum: 0.98,
    logarithmic: false,
    scroll_step: 0.02,
    drag_speed: 0.005,
    display: |v| format!("{:.0} %", v * 100.0),
    parse: parse_percent,
    tooltip: "Phosphor persistence — how long trails linger",
};

pub(crate) const BEAM: ChipSpec = ChipSpec {
    label: "Beam",
    minimum: 1.0,
    maximum: 30.0,
    logarithmic: false,
    scroll_step: 1.0,
    drag_speed: 0.1,
    display: |v| format!("×{v:.0}"),
    parse: parse_plain,
    tooltip: "Beam brightness budget — higher keeps fast strokes visible",
};

/// The values the three readout chips show.
pub(crate) struct Readouts {
    /// the gain in use (the automatic one while `auto_gain`)
    pub gain: f32,
    pub auto_gain: bool,
    pub glow: f32,
    pub beam: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReadoutEvent {
    Gain(f32),
    /// a click on `GAIN AUTO`
    AutoGainOff,
    Glow(f32),
    Beam(f32),
}

/// GAIN, GLOW, BEAM side by side, 4 px apart.
pub(crate) fn readout_chips(ui: &mut Ui, palette: &Palette, values: &Readouts,
                            text_ids: &mut std::collections::HashSet<Id>)
                            -> Vec<ReadoutEvent> {
    let mut events = Vec::new();
    ui.spacing_mut().item_spacing.x = ITEM_GAP;
    if values.auto_gain {
        if auto_chip(ui, palette, &GAIN,
            "Auto gain is on: the trace is sized to the signal's peak.\n\
             Click to set the gain by hand.").clicked()
        {
            events.push(ReadoutEvent::AutoGainOff);
        }
    } else {
        let mut gain = values.gain as f64;
        let output = chip(ui, palette, &GAIN, &mut gain);
        if output.changed {
            events.push(ReadoutEvent::Gain(gain as f32));
        }
        text_ids.extend(output.editing);
    }
    let mut glow = values.glow as f64;
    let output = chip(ui, palette, &GLOW, &mut glow);
    if output.changed {
        events.push(ReadoutEvent::Glow(glow as f32));
    }
    text_ids.extend(output.editing);
    let mut beam = values.beam as f64;
    let output = chip(ui, palette, &BEAM, &mut beam);
    if output.changed {
        events.push(ReadoutEvent::Beam(beam as f32));
    }
    text_ids.extend(output.editing);
    events
}

/// A chip that opens a list (the source and the mode): the chip's face
/// and frame on egui's ComboBox, `width` wide and `CONTROL` high.
fn combo_chip<R>(ui: &mut Ui, palette: &Palette, id: &str, width: f32,
                 selected: LayoutJob, tooltip: &str,
                 contents: impl FnOnce(&mut Ui) -> R) -> Response {
    ui.allocate_ui_with_layout(vec2(width, CONTROL),
        Layout::left_to_right(Align::Center), |ui| {
        let style = ui.style_mut();
        style.spacing.interact_size.y = CONTROL;
        style.spacing.button_padding = vec2(CHIP_PAD, 4.0);
        let widgets = &mut style.visuals.widgets;
        widgets.inactive.bg_stroke = Stroke::NONE;
        for state in [&mut widgets.hovered, &mut widgets.active,
                      &mut widgets.open] {
            state.bg_stroke = Stroke::new(1.0, palette.line_strong);
        }
        for state in [&mut widgets.inactive, &mut widgets.hovered,
                      &mut widgets.active, &mut widgets.open] {
            state.weak_bg_fill = palette.surface_2;
            state.expansion = 0.0;
            state.fg_stroke = Stroke::new(1.0, palette.ink_2);
        }
        egui::ComboBox::from_id_salt(id).width(width).truncate()
            .selected_text(selected).show_ui(ui, contents)
            .response.on_hover_text(tooltip)
    }).inner
}

/// What the strip shows.
pub(crate) struct StripModel<'a> {
    pub capture_on: bool,
    /// the live beam colour, lent to the LIVE lamp
    pub beam: Color32,
    /// the source kind's icon, inside the source chip
    pub source_glyph: &'a str,
    /// `File` while a file plays, else the scoped target's name
    pub source: &'a str,
    pub source_hover: &'a str,
    /// (combo id, label) of every capture target
    pub targets: &'a [(String, String)],
    /// the target that feeds the beam now, if one does
    pub scoping: Option<&'a str>,
    pub mixing: bool,
    pub mode: &'a str,
    pub readouts: Readouts,
    /// (on, hover) while the float button is shown
    pub float: Option<(bool, &'a str)>,
    pub manual_open: bool,
    pub settings_open: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum StripEvent {
    Live,
    Target(String),
    Mix,
    Rescan,
    Mode(&'static str),
    Readout(ReadoutEvent),
    Snapshot,
    Clip,
    Float,
    Mini,
    Help,
    Settings,
}

/// The strip (design 3.1): LIVE, the source chip, the mode chip, the
/// three readout chips, a gap, then snapshot, clip, float, mini, help
/// and settings as icon buttons, as the size class allows (item 27).
/// The icon buttons are laid first from the right; the source chip
/// takes its width, and the mode chip what is left, up to its widest.
/// `ui` is the strip's whole bar.
pub(crate) fn strip(ui: &mut Ui, palette: &Palette, model: &StripModel,
                    text_ids: &mut std::collections::HashSet<Id>)
                    -> Vec<StripEvent> {
    let mut events = Vec::new();
    let bar = ui.max_rect();
    let class = SizeClass::of_bar(ui);
    let full = class != SizeClass::Narrow;
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5,
                       Stroke::new(1.0, palette.line));
    let row = row_rect(bar);

    let right = ui.scope_builder(UiBuilder::new().id_salt("strip-right")
        .max_rect(row).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing = vec2(ITEM_GAP, 0.0);
        if icon_button(ui, palette, icon::GEAR, model.settings_open,
                       "Settings").clicked() {
            events.push(StripEvent::Settings);
        }
        if full && icon_button(ui, palette, icon::BOOK_OPEN, model.manual_open,
                               "Manual").clicked() {
            events.push(StripEvent::Help);
        }
        if icon_button(ui, palette, icon::PICTURE_IN_PICTURE, false,
                       "Mini (M)").clicked() {
            events.push(StripEvent::Mini);
        }
        if !full {
            return;
        }
        if let Some((on, hover)) = model.float
            && icon_button(ui, palette, icon::PUSH_PIN, on, hover).clicked()
        {
            events.push(StripEvent::Float);
        }
        if icon_button(ui, palette, icon::RECORD, false,
                       "Save the last 10 s as mp4 with sound (C)").clicked() {
            events.push(StripEvent::Clip);
        }
        if icon_button(ui, palette, icon::CAMERA, false,
                       "Snapshot to ~/Pictures/Phosphor (S)").clicked() {
            events.push(StripEvent::Snapshot);
        }
    }).response.rect;

    let left_rect = Rect::from_min_max(row.min,
        pos2((right.left() - GROUP_GAP).max(row.left()), row.max.y));
    let mut left = ui.new_child(UiBuilder::new().id_salt("strip-left")
        .max_rect(left_rect).layout(Layout::left_to_right(Align::Center)));
    left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
    left.spacing_mut().item_spacing = vec2(ITEM_GAP, 0.0);
    if lamp_toggle(&mut left, palette, model.beam,
                   label_job("Live", Color32::PLACEHOLDER), model.capture_on,
                   "Scope live audio; a loaded track pauses. Off = zero CPU.").clicked() {
        events.push(StripEvent::Live);
    }
    left.add_space(GROUP_GAP - ITEM_GAP);
    // the widths: the readouts (and the gap before them) only in the
    // widest class, the source chip by class, the mode chip what is left
    let readouts = class == SizeClass::Wide;
    let readout_width = 3.0 * CHIP_WIDTH + 2.0 * ITEM_GAP + GROUP_GAP;
    let mut room = (left.available_width()
        - if readouts { readout_width } else { 0.0 }).floor();
    let source_width = match class {
        SizeClass::Narrow => None,
        SizeClass::Middle => Some(SOURCE_MIDDLE),
        SizeClass::Wide => Some((room - GROUP_GAP - MODE_WIDTH)
            .clamp(*SOURCE_WIDTH.start(), *SOURCE_WIDTH.end())),
    };
    if let Some(source_width) = source_width {
        source_chip(&mut left, palette, model, source_width, &mut events);
        left.add_space(GROUP_GAP - ITEM_GAP);
        room -= source_width + GROUP_GAP;
    }
    let mode_width = room.min(MODE_WIDTH);
    if mode_width >= MODE_MIN {
        let mut mode = label_job("Mode", palette.ink_2);
        let mode_label = crate::chrome::DISPLAY_MODES.iter()
            .find(|(id, _)| *id == model.mode)
            .map(|(_, label)| *label)
            .unwrap_or("XY (scope art)");
        mode.append(mode_label, 8.0, TextFormat {
            font_id: data_font(), color: palette.ink,
            valign: Align::Center, ..Default::default()
        });
        combo_chip(&mut left, palette, "mode", mode_width, mode,
                   "The ways to see sound — XY scope art, waveforms, \
                    spectra, true 3D", |ui| {
            for (id, label) in crate::chrome::DISPLAY_MODES {
                if ui.selectable_label(model.mode == id, label).clicked() {
                    events.push(StripEvent::Mode(id));
                }
            }
        });
    }
    if readouts {
        left.add_space(GROUP_GAP - ITEM_GAP);
        events.extend(readout_chips(&mut left, palette, &model.readouts,
                                    text_ids)
            .into_iter().map(StripEvent::Readout));
    }
    events
}

/// The source chip: the kind's icon, then the source's name.
fn source_chip(ui: &mut Ui, palette: &Palette, model: &StripModel,
               width: f32, events: &mut Vec<StripEvent>) {
    combo_chip(ui, palette, "target", width,
               source_text(palette, model.source_glyph, model.source),
               model.source_hover, |ui| source_list(ui, palette, model.targets,
                                                    model.scoping, model.mixing,
                                                    events));
}

/// What names the source, in the chip and in the settings' Source
/// row: the kind's icon, then the source's name in the data style.
pub(crate) fn source_text(palette: &Palette, glyph: &str, name: &str) -> LayoutJob {
    let mut source = LayoutJob::default();
    source.append(glyph, 0.0, TextFormat {
        font_id: FontId::proportional(14.0), color: palette.ink_2,
        valign: Align::Center, ..Default::default()
    });
    source.append(name, 8.0, TextFormat {
        font_id: data_font(), color: palette.ink,
        valign: Align::Center, ..Default::default()
    });
    source
}

/// The source as the shell sees it, owned: what the strip's chip and
/// the settings' Source row both show and open.
#[derive(Clone, Debug, Default)]
pub(crate) struct SourceView {
    pub glyph: &'static str,
    pub name: String,
    pub hover: String,
    /// (combo id, label) of every capture target
    pub targets: Vec<(String, String)>,
    /// the target that feeds the beam now, if one does
    pub scoping: Option<String>,
    pub mixing: bool,
}

/// The open source list's greatest width (F5 of the 4.9 look); in a
/// window narrower than it and 16 more, the window less 16.
const SOURCE_LIST_MAX: f32 = 440.0;

/// The open source list (item 34, design 3.6): the targets under their
/// kind's head, then the mix and the re-scan rows. Each row is a list
/// row, 28 apart (item 21); the head already says the kind, so a row
/// drops its `APP · `, `OUT · ` or `IN · `. The source feeding the beam
/// wears the accent bar; nothing does while a file plays (the
/// ghost-selection bug). The strip's chip and the settings' Source row
/// both open this one list.
pub(crate) fn source_list(ui: &mut Ui, palette: &Palette, targets: &[(String, String)],
                          scoping: Option<&str>, mixing: bool,
                          events: &mut Vec<StripEvent>) {
    use crate::drawer::{list_row, list_row_width, name_row};
    let mix = format!("{}  Mix several apps…", icon::STACK);
    let rescan = format!("{}  Re-scan devices and apps", icon::ARROW_CLOCKWISE);
    // as wide as its longest row needs (F5 of the 4.9 look: at a fixed
    // 280 three names of five lost their endings), within the window
    let margin = ui.style().spacing.menu_margin.sum().x;
    let cap = SOURCE_LIST_MAX.min(ui.ctx().content_rect().width() - 16.0) - margin;
    let need = targets.iter().map(|(id, label)| list_row_width(ui, row_name(id, label)))
        .chain([list_row_width(ui, &mix), list_row_width(ui, &rescan)])
        .fold(0.0, f32::max);
    // never narrower than the chip or combo that opens it
    let width = need.min(cap).max(ui.available_width().min(cap));
    ui.set_min_width(width);
    ui.set_max_width(width);
    ui.spacing_mut().item_spacing.y = 0.0;
    // grouped: OUT (whole outputs) · APP (one program) · IN
    // (microphones) — a flat list made the three kinds blur
    let mut last_kind = "";
    for (id, label) in targets {
        let kind = source_kind(id).0;
        if kind != last_kind {
            list_head(ui, palette, kind, !last_kind.is_empty());
            last_kind = kind;
        }
        if name_row(ui, palette, row_name(id, label), scoping == Some(id.as_str()))
            .clicked()
        {
            events.push(StripEvent::Target(id.clone()));
        }
    }
    ui.add_space(ITEM_GAP);
    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rule.x_range(), rule.center().y, Stroke::new(1.0, palette.line));
    ui.add_space(ITEM_GAP);
    if list_row(ui, palette, &mix, mixing).clicked() {
        events.push(StripEvent::Mix);
    }
    // the refresh button that sat beside the old source combo
    if list_row(ui, palette, &rescan, false).clicked() {
        events.push(StripEvent::Rescan);
    }
}

/// A target's kind, as its head says it, and the prefix its label
/// wears for that kind.
fn source_kind(id: &str) -> (&'static str, &'static str) {
    if id.starts_with("app:") {
        ("Applications", "APP · ")
    } else if id.ends_with(".monitor") {
        ("Outputs", "OUT · ")
    } else {
        ("Microphones", "IN · ")
    }
}

/// A target's name under its head: its label less the kind's prefix.
fn row_name<'a>(id: &str, label: &'a str) -> &'a str {
    label.strip_prefix(source_kind(id).1).unwrap_or(label)
}

/// A head in a list (label style, 11 px), its text where the rows'
/// text starts; `GROUP_GAP` over it when a group came before.
fn list_head(ui: &mut Ui, palette: &Palette, title: &str, after_group: bool) {
    if after_group {
        ui.add_space(GROUP_GAP);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0),
                                           Sense::hover());
    let galley = ui.painter().layout_job(label_job(title, palette.ink_2));
    ui.painter().galley(pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
                        galley, palette.ink_2);
}

/// The track volume chip on the rail.
pub(crate) const VOLUME: ChipSpec = ChipSpec {
    label: "Vol",
    minimum: 0.0,
    maximum: 1.0,
    logarithmic: false,
    scroll_step: 0.05,
    drag_speed: 0.005,
    display: |v| format!("{:.0} %", v * 100.0),
    parse: parse_percent,
    tooltip: "Track volume — just this stream, not the whole system",
};

/// The local deck's own controls, the right end of the rail.
pub(crate) struct LocalDeck {
    pub volume: f32,
    pub vacuum: bool,
    pub shuffle: bool,
    /// "off" | "all" | "one"
    pub repeat: String,
    pub list_open: bool,
    /// (position shown, duration) while the duration is known
    pub seek: Option<(f64, f64)>,
}

/// What the deck card shows: a loaded track, or the external player the
/// beam is scoping (they share the one card).
pub(crate) struct RailModel<'a> {
    pub art: Option<egui::TextureId>,
    pub can_control: bool,
    /// shows the pause glyph
    pub playing: bool,
    pub play_hover: &'a str,
    pub title: &'a str,
    pub artist: Option<&'a str>,
    pub hover: &'a str,
    /// None for an external player
    pub local: Option<LocalDeck>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RailEvent {
    Previous,
    PlayPause,
    Next,
    /// the seek hairline was pressed or dragged to this position
    Seek(f64),
    Volume(f32),
    Vacuum,
    Shuffle,
    Repeat,
    List,
}

/// The deck card: the cover (56) at the left, both rows high; beside it
/// previous / play / next and, at the row's right end, the local deck's
/// volume chip, vacuum, shuffle, repeat and list; under them `title —
/// artist` elided, and the time. The seek bar is a hairline on the card's
/// bottom edge across its width. A narrower class keeps fewer of the
/// deck's controls (item 27): the middle one gives volume, shuffle and
/// repeat to the menu, the narrowest all five. `ui` is the whole card;
/// `class` is the window's.
pub(crate) fn rail(ui: &mut Ui, palette: &Palette, beam: Color32,
                   class: SizeClass, model: &RailModel,
                   text_ids: &mut std::collections::HashSet<Id>)
                   -> Vec<RailEvent> {
    let mut events = Vec::new();
    let card = ui.max_rect();
    let local = model.local.as_ref();
    let inner = card.shrink(DECK_PAD);

    let mut left_edge = inner.left();
    if let Some(art) = model.art {
        let rect = Rect::from_min_size(inner.min, vec2(DECK_ART, DECK_ART));
        ui.put(rect, egui::Image::new(
            egui::load::SizedTexture::new(art, rect.size())));
        ui.painter().rect_stroke(rect, 0.0,
            Stroke::new(1.0, palette.line), StrokeKind::Inside);
        left_edge = rect.right() + GROUP_GAP;
    }
    let buttons = Rect::from_min_max(
        pos2(left_edge, inner.top()),
        pos2(inner.right().max(left_edge), inner.top() + CONTROL));
    let text = Rect::from_min_max(
        pos2(left_edge, buttons.bottom() + ITEM_GAP),
        pos2(buttons.right(), inner.bottom()));

    // the buttons' right end first: the deck's own controls
    ui.scope_builder(UiBuilder::new().id_salt("rail-right")
        .max_rect(buttons).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing = vec2(ITEM_GAP, 0.0);
        let Some(deck) = local else { return };
        let shows = |control: DeckControl| control.on_rail(class);
        if shows(DeckControl::List)
            && icon_button(ui, palette, icon::LIST, deck.list_open,
                           "Playlist (L)").clicked()
        {
            events.push(RailEvent::List);
        }
        let repeat = match deck.repeat.as_str() {
            "all" => icon::REPEAT,
            "one" => icon::REPEAT_ONCE,
            _ => icon::ARROW_RIGHT,
        };
        if shows(DeckControl::Repeat)
            && icon_button(ui, palette, repeat, deck.repeat != "off",
                           "Repeat: off → all → one").clicked()
        {
            events.push(RailEvent::Repeat);
        }
        if shows(DeckControl::Shuffle)
            && icon_button(ui, palette, icon::SHUFFLE, deck.shuffle,
                           "Shuffle").clicked()
        {
            events.push(RailEvent::Shuffle);
        }
        if shows(DeckControl::Vacuum)
            && lamp_toggle(ui, palette, beam, glyph_job(icon::PROHIBIT),
                deck.vacuum,
                "Vacuum — light only: the track plays full-tilt into the \
                 void,\nnothing reaches the speakers, the beam sees \
                 everything.\n(Sound can't cross a vacuum; a CRT is a \
                 vacuum tube.)").clicked()
        {
            events.push(RailEvent::Vacuum);
        }
        if shows(DeckControl::Volume) {
            let mut volume = deck.volume as f64;
            let output = chip(ui, palette, &VOLUME, &mut volume);
            if output.changed {
                events.push(RailEvent::Volume(volume as f32));
            }
            text_ids.extend(output.editing);
        }
    });

    // previous / play / next, in every class
    let mut left = ui.new_child(UiBuilder::new().id_salt("rail-left")
        .max_rect(buttons).layout(Layout::left_to_right(Align::Center)));
    left.spacing_mut().item_spacing = vec2(ITEM_GAP, 0.0);
    left.add_enabled_ui(model.can_control, |ui| {
        let (back, forward) = if local.is_some() {
            ("Previous track in folder", "Next track in folder")
        } else {
            ("Previous track", "Next track")
        };
        if icon_button(ui, palette, icon::SKIP_BACK, false, back).clicked() {
            events.push(RailEvent::Previous);
        }
        let play = if model.playing { icon::PAUSE } else { icon::PLAY };
        if icon_button(ui, palette, play, false, model.play_hover).clicked() {
            events.push(RailEvent::PlayPause);
        }
        if icon_button(ui, palette, icon::SKIP_FORWARD, false, forward)
            .clicked()
        {
            events.push(RailEvent::Next);
        }
    });

    // the text row: the time at its right end, the title takes the rest
    let time = ui.scope_builder(UiBuilder::new().id_salt("rail-time")
        .max_rect(text).layout(Layout::right_to_left(Align::Center)), |ui| {
        if let Some((shown, duration)) = local.and_then(|deck| deck.seek) {
            ui.label(egui::RichText::new(time_text(shown, duration))
                .font(data_font()).color(palette.ink));
        }
    }).response.rect;
    let title_rect = Rect::from_min_max(text.min,
        pos2((time.left() - GROUP_GAP).max(text.left()), text.max.y));
    let mut title = ui.new_child(UiBuilder::new().id_salt("rail-title")
        .max_rect(title_rect).layout(Layout::left_to_right(Align::Center)));
    title.set_clip_rect(title_rect.intersect(ui.clip_rect()));
    title.add(egui::Label::new(title_job(palette, model.title, model.artist))
        .truncate()).on_hover_text(model.hover);

    // the card's right edge, and its bottom edge: the seek hairline last,
    // so its handle draws over the text row
    ui.painter().vline(card.right() - 0.5, card.y_range(),
                       Stroke::new(1.0, palette.line));
    match local.and_then(|deck| deck.seek) {
        Some((shown, duration)) => {
            let band = Rect::from_min_max(
                pos2(card.left(), card.bottom() - SEEK_BAND), card.max);
            let mut seek = ui.new_child(UiBuilder::new().id_salt("rail-seek")
                .max_rect(band).layout(Layout::left_to_right(Align::Min)));
            let mut value = shown;
            let response = crate::rail::Rail::new(0.0, duration)
                .width(card.width()).hairline().bottom_edge()
                .show(&mut seek, palette, &mut value)
                .on_hover_text("Track position — drag to seek");
            if response.dragged() || response.changed() {
                events.push(RailEvent::Seek(value));
            }
        }
        None => {
            ui.painter().hline(card.x_range(), card.bottom() - 0.5,
                               Stroke::new(1.0, palette.line));
        }
    }
    events
}

/// `1:23 / 4:56`, the position padded to the duration's digits so the
/// row does not move as the digits change.
fn time_text(shown: f64, duration: f64) -> String {
    let total = crate::player::format_time(duration);
    let digits = total.len();
    format!("{:>digits$} / {total}", crate::player::format_time(shown))
}

/// `title — artist`: the title style (Plex Medium 16, ink), the artist
/// in the body style (14, ink_2).
fn title_job(palette: &Palette, title: &str, artist: Option<&str>) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(title, 0.0, TextFormat {
        font_id: FontId::new(16.0, FontFamily::Name("plex-medium".into())),
        color: palette.ink,
        valign: Align::Center,
        ..Default::default()
    });
    if let Some(artist) = artist.filter(|artist| !artist.is_empty()) {
        job.append(&format!(" — {artist}"), 0.0, TextFormat {
            font_id: FontId::proportional(14.0),
            color: palette.ink_2,
            valign: Align::Center,
            ..Default::default()
        });
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::shell::phosphor_fonts());
        crate::theme::palette("blossom-dark").apply(&ctx, 255);
        ctx
    }

    fn input(width: f32, height: f32) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO, vec2(width, height))),
            ..Default::default()
        }
    }

    /// Every widget the pass registered inside `area`, on any layer,
    /// but the chrome areas' own (an interactable area senses clicks
    /// across the whole of itself).
    fn widgets_in(ctx: &egui::Context, area: Rect) -> Vec<egui::WidgetRect> {
        let own = [Id::new("strip").with("move"), Id::new("rail").with("move")];
        ctx.viewport(|viewport| viewport.this_pass.widgets.layers()
            .flat_map(|(_, widgets)| widgets.iter())
            .filter(|widget| !own.contains(&widget.id)
                && area.contains_rect(widget.rect))
            .cloned().collect())
    }

    /// What senses a click or a drag inside `area`.
    fn controls_in(ctx: &egui::Context, area: Rect) -> Vec<egui::WidgetRect> {
        widgets_in(ctx, area).into_iter()
            .filter(|w| w.sense.senses_click() || w.sense.senses_drag())
            .collect()
    }

    /// One frame of the full window.
    struct Shown {
        scope: Rect,
        /// the strip's and the rail's areas as egui keeps them, while
        /// they are shown
        strip: Option<Rect>,
        rail: Option<Rect>,
        strip_controls: Vec<egui::WidgetRect>,
        rail_controls: Vec<egui::WidgetRect>,
        scope_hovered: bool,
        strip_events: Vec<StripEvent>,
        rail_events: Vec<RailEvent>,
        output: egui::FullOutput,
    }

    /// One frame laid out as the shell lays it: the scope a frameless
    /// CentralPanel, the strip and (given a model) the deck card over it
    /// at `opacity`.
    fn window_frame(ctx: &egui::Context, raw: egui::RawInput, opacity: f32,
                    strip_model: &StripModel, rail_model: Option<&RailModel>)
                    -> Shown {
        let palette = crate::theme::palette("blossom-dark");
        let mut shown = Shown {
            scope: Rect::NOTHING, strip: None, rail: None,
            strip_controls: Vec::new(), rail_controls: Vec::new(),
            scope_hovered: false, strip_events: Vec::new(),
            rail_events: Vec::new(), output: Default::default(),
        };
        let (mut strip_up, mut rail_up) = (false, false);
        shown.output = ctx.run(raw, |ctx| {
            let area = ctx.available_rect();
            egui::CentralPanel::default().frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    shown.scope = ui.max_rect();
                    shown.scope_hovered = ui.interact(shown.scope,
                        ui.id().with("scope"), Sense::click_and_drag())
                        .hovered();
                });
            let fill = chrome_fill(palette.surface, None);
            let mut ids = Default::default();
            strip_up = chrome_area(ctx, "strip", strip_bar(area), fill,
                                   opacity, |ui| {
                shown.strip_events = strip(ui, &palette, strip_model, &mut ids);
            }).is_some();
            let class = SizeClass::of(area.width(), area.height());
            if let Some(model) = rail_model {
                let card = deck_card(area, class, model.local.is_some());
                rail_up = chrome_area(ctx, "rail", card, fill, opacity, |ui| {
                    shown.rail_events = rail(ui, &palette, Color32::GREEN,
                                             class, model, &mut ids);
                }).is_some();
                shown.rail_controls = controls_in(ctx, card);
            }
            shown.strip_controls = controls_in(ctx, strip_bar(area));
        });
        let area_rect = |id: &str| ctx.memory(|memory| memory.area_rect(Id::new(id)));
        shown.strip = area_rect("strip").filter(|_| strip_up);
        shown.rail = area_rect("rail").filter(|_| rail_up);
        shown
    }

    /// Three frames of the same input, the last kept: an area's first
    /// frame is egui's invisible sizing pass, and what the pointer is
    /// over is decided from the frame before.
    fn settled(ctx: &egui::Context, raw: egui::RawInput, opacity: f32,
               strip_model: &StripModel, rail_model: Option<&RailModel>)
               -> Shown {
        for _ in 0..2 {
            let _ = window_frame(ctx, raw.clone(), opacity, strip_model,
                                 rail_model);
        }
        window_frame(ctx, raw, opacity, strip_model, rail_model)
    }

    /// Nothing painted is cut by its clip, and what egui elided ends
    /// in `…`: the eye sees no glyph sliced through.
    fn assert_nothing_cut(shown: &Shown, at: &str) {
        for text in painted_text(&shown.output) {
            assert!(text.clip.expand(0.5).contains_rect(text.rect),
                    "`{}` cut by its clip at {at}: {:?} in {:?}",
                    text.text, text.rect, text.clip);
            if text.elided {
                assert!(text.text.ends_with('…'),
                        "`{}` elided without `…` at {at}", text.text);
            }
        }
    }

    /// A piece of painted text: where it lands, the clip it is painted
    /// under, what its glyphs read (`…` and all), and whether egui
    /// elided it.
    #[derive(Debug)]
    struct Painted {
        rect: Rect,
        clip: Rect,
        text: String,
        elided: bool,
    }

    fn painted_text(output: &egui::FullOutput) -> Vec<Painted> {
        fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<Painted>) {
            match shape {
                egui::Shape::Text(text) => out.push(Painted {
                    rect: text.galley.rect.translate(text.pos.to_vec2()),
                    clip,
                    text: text.galley.rows.iter()
                        .flat_map(|row| row.glyphs.iter().map(|g| g.chr))
                        .collect(),
                    elided: text.galley.elided,
                }),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        walk(shape, clip, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in &output.shapes {
            walk(&clipped.shape, clipped.clip_rect, &mut out);
        }
        out
    }

    fn moved_to(width: f32, height: f32, at: egui::Pos2) -> egui::RawInput {
        let mut raw = input(width, height);
        raw.events = vec![egui::Event::PointerMoved(at)];
        raw
    }

    fn local_model(title: &str) -> RailModel<'_> {
        RailModel {
            art: None,
            can_control: true,
            playing: true,
            play_hover: "Play/pause",
            title,
            artist: Some("Oklou"),
            hover: title,
            local: Some(LocalDeck {
                volume: 0.42, vacuum: false, shuffle: true,
                repeat: "all".into(), list_open: false,
                seek: Some((83.0, 296.0)),
            }),
        }
    }

    fn strip_model(targets: &[(String, String)]) -> StripModel<'_> {
        StripModel {
            capture_on: true,
            beam: Color32::GREEN,
            source_glyph: icon::FILE_AUDIO,
            source: "File",
            source_hover: "/music/01 galore.flac",
            targets,
            scoping: None,
            mixing: false,
            mode: "xy45",
            readouts: Readouts { gain: 1.42, auto_gain: false, glow: 0.3,
                                 beam: 8.0 },
            float: Some((false, "Float (P)")),
            manual_open: false,
            settings_open: true,
        }
    }

    fn targets() -> Vec<(String, String)> {
        vec![("app:spotify".into(), "Spotify".into()),
             ("alsa_output.pci.analog-stereo.monitor".into(),
              "Built-in Audio Analog Stereo".into())]
    }

    /// Item 26: the scope is the window; the strip is its top 36 rows
    /// and the deck card hangs under the strip's left end, 68 high, as
    /// areas over it. Right of the card and under it is the picture.
    #[test]
    fn the_scope_is_the_whole_window_and_the_chrome_lies_over_it() {
        let ctx = context();
        let targets = targets();
        let deck = local_model("galore");
        for (width, height) in [(900.0, 640.0), (980.0, 700.0), (1600.0, 900.0)] {
            let shown = settled(&ctx, input(width, height), 1.0,
                                &strip_model(&targets), Some(&deck));
            assert_eq!(shown.scope, Rect::from_min_size(egui::Pos2::ZERO,
                vec2(width, height)), "the scope is the window at {width}");
            assert_eq!(shown.strip, Some(Rect::from_min_size(egui::Pos2::ZERO,
                vec2(width, STRIP_HEIGHT))), "the strip at {width}");
            assert_eq!(shown.rail, Some(Rect::from_min_size(
                pos2(0.0, STRIP_HEIGHT), vec2(408.0, DECK_HEIGHT))),
                "the deck card at {width}");
            assert!(!shown.strip_controls.is_empty()
                    && !shown.rail_controls.is_empty());
        }
        assert_eq!((STRIP_HEIGHT, DECK_HEIGHT, DECK_ART), (36.0, 68.0, 56.0));
        // the card never outgrows a small window
        let small = Rect::from_min_size(egui::Pos2::ZERO, vec2(200.0, 80.0));
        assert_eq!(deck_card(small, SizeClass::Narrow, true),
                   Rect::from_min_max(pos2(0.0, 36.0), pos2(200.0, 80.0)));
    }

    /// Item 26: where the chrome lies the pointer is the chrome's, even
    /// between its controls; with the chrome gone nothing of it is left
    /// to press and the scope has the pointer there again.
    #[test]
    fn the_chrome_takes_the_pointer_where_it_lies_and_gives_it_back_gone() {
        let ctx = context();
        let targets = targets();
        let model = strip_model(&targets);
        let deck = local_model("galore");
        // in the strip's end inset and between the card's two rows,
        // where no control is, and clear of each area's edge by more
        // than egui's 5 px pointer radius (a pointer circle that leaves
        // the area lets egui look behind it)
        for at in [pos2(7.0, STRIP_HEIGHT / 2.0),
                   pos2(200.0, STRIP_HEIGHT + DECK_PAD + CONTROL + 2.0)] {
            let shown = settled(&ctx, moved_to(980.0, 640.0, at), 1.0,
                                &model, Some(&deck));
            assert!(!shown.scope_hovered, "the chrome covers {at:?}");
            let gone = settled(&ctx, moved_to(980.0, 640.0, at), 0.0,
                               &model, Some(&deck));
            assert_eq!((gone.strip, gone.rail), (None, None));
            assert!(gone.strip_controls.is_empty()
                    && gone.rail_controls.is_empty(), "nothing left to press");
            assert!(gone.scope_hovered, "the scope has {at:?} back");
        }
        let middle = settled(&ctx, moved_to(980.0, 640.0, pos2(490.0, 320.0)),
                             1.0, &model, Some(&deck));
        assert!(middle.scope_hovered, "the picture is the scope's");
        // right of the card and where the rail used to lie, too
        for at in [pos2(700.0, STRIP_HEIGHT + 30.0), pos2(100.0, 640.0 - 20.0)] {
            let open = settled(&ctx, moved_to(980.0, 640.0, at), 1.0,
                               &model, Some(&deck));
            assert!(open.scope_hovered, "the scope has {at:?}");
        }
    }

    fn live() -> ChromeHold {
        ChromeHold { autohide: true, signal_live: true, over_chrome: false,
                     popup_open: false, text_focus: false, fullscreen: false }
    }

    /// The opacity after `frames` steps of `dt` seconds from `from`, the
    /// pointer having last moved `since` seconds before the first.
    fn run_fade(from: f32, since: f32, hold: &ChromeHold, dt: f32,
                frames: usize) -> f32 {
        (1..=frames).fold(from, |opacity, frame| chrome_opacity(
            opacity, since + frame as f32 * dt, hold, dt))
    }

    /// Item 26 and design 3.2: up for 2.5 s after the pointer stops,
    /// then gone; back in 120 ms on motion.
    #[test]
    fn the_chrome_leaves_after_2_5_s_and_returns_in_120_ms() {
        assert_eq!((HIDE_AFTER, REVEAL_SECONDS), (2.5, 0.12));
        let dt = 0.01;
        // 2.49 s after the last motion: whole
        assert_eq!(run_fade(1.0, 0.0, &live(), dt, 249), 1.0);
        // half of the fade gone at 2.5 + 0.15 s, all of it by 2.8 s
        let half = run_fade(1.0, 0.0, &live(), dt, 265);
        assert!((half - 0.5).abs() < 0.05, "{half}");
        assert_eq!(run_fade(1.0, 0.0, &live(), dt, 285), 0.0);
        // motion: from nothing, half way in 60 ms, whole in 120 ms
        let back = run_fade(0.0, 0.0, &live(), dt, 6);
        assert!((back - 0.5).abs() < 1e-3, "{back}");
        assert!(run_fade(0.0, 0.0, &live(), dt, 12) > 0.999);
        assert_eq!(run_fade(0.0, 0.0, &live(), dt, 13), 1.0);
        // a reveal starts from wherever the fade had got to
        assert!((run_fade(0.5, 0.0, &live(), dt, 6) - 1.0).abs() < 1e-3);
    }

    /// Design 3.2: over the chrome, a drawer or popup open, a text field
    /// focused, the scope silent or paused, or `Controls: always`, the
    /// chrome stays, and comes back if it had gone.
    #[test]
    fn the_chrome_stays_while_anything_holds_it() {
        let holds = [
            ChromeHold { over_chrome: true, ..live() },
            ChromeHold { popup_open: true, ..live() },
            ChromeHold { text_focus: true, ..live() },
            ChromeHold { signal_live: false, ..live() },
            ChromeHold { autohide: false, ..live() },
        ];
        for hold in &holds {
            assert_eq!(run_fade(1.0, 60.0, hold, 1.0 / 60.0, 600), 1.0,
                       "{hold:?}");
            assert_eq!(run_fade(0.0, 60.0, hold, 0.01, 13), 1.0, "{hold:?}");
        }
        // and nothing holding, long after the last motion, it is gone
        assert_eq!(run_fade(1.0, 60.0, &live(), 1.0 / 60.0, 30), 0.0);
    }

    /// Item 28 and design 3.2: fullscreen reveals the same chrome on
    /// motion and lets it go after 2 s, not 2.5, with the same holds and
    /// the same 120 ms return.
    #[test]
    fn fullscreen_lets_the_chrome_go_after_2_s() {
        assert_eq!(FULLSCREEN_HIDE_AFTER, 2.0);
        let full = ChromeHold { fullscreen: true, ..live() };
        assert_eq!(full.hide_after(), 2.0);
        assert_eq!(live().hide_after(), 2.5);
        let dt = 0.01;
        assert_eq!(run_fade(1.0, 0.0, &full, dt, 199), 1.0, "whole at 1.99 s");
        let half = run_fade(1.0, 0.0, &full, dt, 215);
        assert!((half - 0.5).abs() < 0.05, "half gone at 2.15 s: {half}");
        assert_eq!(run_fade(1.0, 0.0, &full, dt, 235), 0.0, "gone by 2.35 s");
        // the window's chrome is still whole at that moment
        assert_eq!(run_fade(1.0, 0.0, &live(), dt, 235), 1.0);
        // motion brings it back in 120 ms
        assert_eq!(run_fade(0.0, 0.0, &full, dt, 13), 1.0);
        assert!((run_fade(0.0, 0.0, &full, dt, 6) - 0.5).abs() < 1e-3);
        // and what holds the window's chrome holds fullscreen's
        for hold in [ChromeHold { over_chrome: true, ..full },
                     ChromeHold { popup_open: true, ..full },
                     ChromeHold { text_focus: true, ..full },
                     ChromeHold { signal_live: false, ..full },
                     ChromeHold { autohide: false, ..full }] {
            assert_eq!(run_fade(1.0, 60.0, &hold, 1.0 / 60.0, 600), 1.0,
                       "{hold:?}");
        }
    }

    /// Design 3.2: `surface` at 0.92 with glass off; with glass on the
    /// pane's tint plus 0.25, held to 0.55..=0.94.
    #[test]
    fn the_chrome_fill_follows_the_glass() {
        let surface = crate::theme::palette("blossom-dark").surface;
        let alpha = |tint| chrome_fill(surface, tint).a();
        assert_eq!(alpha(None), 235);       // 0.92
        assert_eq!(alpha(Some(0.5)), 191);  // 0.75
        assert_eq!(alpha(Some(0.1)), 140);  // 0.35, held at 0.55
        assert_eq!(alpha(Some(0.95)), 240); // 1.20, held at 0.94
        let [r, g, b, _] = chrome_fill(surface, None).to_srgba_unmultiplied();
        for (got, want) in [(r, surface.r()), (g, surface.g()), (b, surface.b())] {
            assert!(got.abs_diff(want) <= 1, "the fill is the surface");
        }
    }

    /// Item 26: the quiet line and the toast are painted where the
    /// chrome leaves the picture bare: above the rail while it shows,
    /// the toast a clear row over the line, and back down when it goes.
    #[test]
    fn the_toast_and_the_quiet_line_sit_over_the_floor() {
        let ctx = context();
        for opacity in [1.0, 0.0] {
            let mut toast = Rect::NOTHING;
            let mut scope = Rect::NOTHING;
            let output = ctx.run(input(980.0, 640.0), |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        scope = ui.max_rect();
                        let picture = uncovered(scope, opacity);
                        crate::on_picture::quiet_line(ui.painter(), picture,
                            "no signal · Built-in Audio Analog Stereo");
                        let text = ui.painter().layout_no_wrap(
                            "saved phosphor-0001.png".into(),
                            FontId::monospace(12.0), Color32::WHITE);
                        toast = crate::on_picture::toast_rect(picture,
                                                              text.size());
                    });
            });
            let quiet = painted_text(&output).into_iter()
                .find(|text| text.text.starts_with("no signal"))
                .expect("the quiet line is painted");
            // nothing of the chrome lies along the bottom any more
            let floor = scope.bottom();
            assert!(quiet.rect.bottom() <= floor - 18.0 + 0.5,
                    "the line over the floor at {opacity}: {:?}", quiet.rect);
            assert!(quiet.rect.bottom() >= floor - 18.0 - 0.5,
                    "and no higher at {opacity}: {:?}", quiet.rect);
            assert!(toast.bottom() < quiet.rect.top(),
                    "the toast clear of the line at {opacity}: {toast:?}");
            assert!(toast.top() > STRIP_HEIGHT);
        }
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(980.0, 640.0));
        assert_eq!(uncovered(window, 1.0).top(), STRIP_HEIGHT,
            "the track card and the stats start under the strip");
        // the card's corner comes down with the fade
        assert_eq!(deck_shadow(window, 1.0, SizeClass::Wide, true),
                   deck_card(window, SizeClass::Wide, true));
        assert_eq!(deck_shadow(window, 0.5, SizeClass::Wide, true),
                   Rect::from_min_size(pos2(0.0, 18.0), vec2(408.0, 34.0)));
        assert_eq!(deck_shadow(window, 0.0, SizeClass::Wide, true).height(), 0.0);
    }

    #[test]
    fn the_deck_card_is_68_high_and_its_buttons_share_one_top_edge() {
        let ctx = context();
        let long = "galore ".repeat(40);
        let targets = targets();
        let deck = local_model(&long);
        // (width, the card's width, controls on the button row, 28x28 of
        // them, volume chips) by class: previous, play, next; those and
        // vacuum, list; all eight
        for (width, card_width, on_row, squares, chips) in [
            (480.0, 240.0, 3, 3, 0), (640.0, 280.0, 5, 4, 0),
            (980.0, 408.0, 8, 6, 1), (1600.0, 408.0, 8, 6, 1),
        ] {
            let shown = settled(&ctx, input(width, 640.0), 1.0,
                                &strip_model(&targets), Some(&deck));
            let card = shown.rail.expect("the deck card is up");
            assert_eq!(card, Rect::from_min_size(pos2(0.0, STRIP_HEIGHT),
                vec2(card_width, DECK_HEIGHT)), "the card at {width}");
            // (labels are selectable, so they sense too: the seek is
            // told apart by sitting in the band on the bottom edge)
            let seek: Vec<_> = shown.rail_controls.iter()
                .filter(|w| w.rect.bottom() == card.bottom()
                    && w.rect.height() <= SEEK_BAND).collect();
            assert_eq!(seek.len(), 1, "one seek hairline at {width}");
            assert_eq!(seek[0].rect.width(), card_width, "seek spans the card");
            let row: Vec<_> = shown.rail_controls.iter()
                .filter(|w| w.rect.height() >= CONTROL).collect();
            // (the title may be elided but is a label, not a control)
            assert_eq!(row.len(), on_row, "card controls at {width}");
            for widget in &row {
                assert_eq!(widget.rect.height(), CONTROL);
                assert_eq!(widget.rect.top(), card.top() + DECK_PAD,
                           "one top edge at {width}: {:?}", widget.rect);
                assert!(widget.rect.left() >= card.left() + DECK_PAD - 0.01
                        && widget.rect.right() <= card.right() - DECK_PAD + 0.01,
                        "inside the card's inset at {width}: {:?}", widget.rect);
            }
            assert_eq!(row.iter().filter(|w| w.rect.width() == CONTROL)
                .count(), squares, "28x28 icon buttons at {width}");
            assert_eq!(row.iter().filter(|w| w.rect.width() == CHIP_WIDTH)
                .count(), chips, "the 84 px volume chip at {width}");
            // the time is painted in every class
            assert!(painted_text(&shown.output).iter()
                .any(|text| text.text.contains("1:23 / 4:56")),
                "the time at {width}");
        }
    }

    /// The card with a cover: the cover is 56 square in the card's inset,
    /// and the rows start 8 right of it.
    #[test]
    fn the_cover_is_both_rows_high_and_the_rows_start_beside_it() {
        let ctx = context();
        let targets = targets();
        let model = RailModel {
            art: Some(egui::TextureId::Managed(0)),
            ..local_model("galore")
        };
        let shown = settled(&ctx, input(980.0, 640.0), 1.0,
                            &strip_model(&targets), Some(&model));
        let card = shown.rail.expect("the deck card is up");
        let first = shown.rail_controls.iter()
            .filter(|w| w.rect.size() == vec2(CONTROL, CONTROL))
            .map(|w| w.rect.left()).fold(f32::INFINITY, f32::min);
        assert_eq!(first, card.left() + DECK_PAD + DECK_ART + GROUP_GAP);
        let title = painted_text(&shown.output).into_iter()
            .find(|text| text.text.starts_with("galore"))
            .expect("the title is painted");
        assert!(title.rect.left() >= first - 0.5, "the title beside the cover");
        assert!(title.rect.top() >= card.top() + DECK_PAD + CONTROL,
                "the title under the buttons: {:?}", title.rect);
    }

    #[test]
    fn the_strip_is_one_row_of_twelve_at_900_and_up() {
        let ctx = context();
        let targets = targets();
        // the "everything" size class: 900 px and up
        for width in [900.0, 980.0, 1600.0] {
            let shown = settled(&ctx, input(width, 640.0), 1.0,
                                &strip_model(&targets), None);
            assert!(shown.strip_events.is_empty());
            let controls = &shown.strip_controls;
            // LIVE, source, mode, three readouts, six icon buttons
            // (snapshot, clip, float, mini, help, settings)
            assert_eq!(controls.len(), 12, "strip controls at {width}");
            for widget in controls {
                assert_eq!(widget.rect.height(), CONTROL,
                           "one height at {width}: {:?}", widget.rect);
                assert_eq!(widget.rect.top(),
                           (STRIP_HEIGHT - CONTROL) / 2.0,
                           "one top edge at {width}: {:?}", widget.rect);
                assert!(widget.rect.left() >= INSET - 0.01
                        && widget.rect.right() <= width - INSET + 0.01,
                        "inside the strip at {width}: {:?}", widget.rect);
            }
            let width_of = |w: f32| controls.iter()
                .filter(|c| (c.rect.width() - w).abs() < 0.01).count();
            assert_eq!(width_of(CONTROL), 6, "28x28 icon buttons");
            assert_eq!(width_of(CHIP_WIDTH), 3, "84 px readout chips");
            // at 900 the source chip is at its narrowest and the mode
            // chip gives the last pixels; from 980 it is at its widest
            if width >= 980.0 {
                assert_eq!(width_of(MODE_WIDTH), 1, "the mode chip");
            }
            let mut sorted = controls.clone();
            sorted.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
            for pair in sorted.windows(2) {
                assert!(pair[0].rect.right() <= pair[1].rect.left() + 0.01,
                        "overlap at {width}: {:?}", pair);
            }
            assert_eq!(shown.strip.map(|rect| rect.height()), Some(STRIP_HEIGHT));
            assert_nothing_cut(&shown, &format!("{width}"));
        }
    }

    /// The strip at its most crowded: the longest mode name, a long
    /// source, every button.
    fn crowded_strip(targets: &[(String, String)]) -> StripModel<'_> {
        StripModel {
            source_glyph: icon::SPEAKER_HIGH,
            source: "Built-in Audio Analog Stereo",
            mode: "ring",
            ..strip_model(targets)
        }
    }

    /// Two controls share no pixel (touching edges are fine).
    fn overlap(a: Rect, b: Rect) -> bool {
        let both = a.intersect(b);
        both.width() > 0.01 && both.height() > 0.01
    }

    /// The laid-out row as the eye would check it: every control inside
    /// its bar's insets (the strip's 12, the card's 6; the seek line
    /// spans the card), no two controls on one pixel, no text cut by a
    /// clip, every elision ending in `…`.
    fn assert_row_reads(shown: &Shown, width: f32, at: &str) {
        for (bar, inset, controls) in [(shown.strip, INSET, &shown.strip_controls),
                                       (shown.rail, DECK_PAD, &shown.rail_controls)] {
            let Some(bar) = bar else { continue };
            assert!(bar.right() <= width + 0.01, "wider than the window at {at}");
            for widget in controls.iter() {
                assert!(bar.contains_rect(widget.rect),
                        "outside its bar at {at}: {:?}", widget.rect);
                if widget.rect.height() > SEEK_BAND {
                    assert!(widget.rect.left() >= bar.left() + inset - 0.01
                            && widget.rect.right() <= bar.right() - inset + 0.01,
                            "past the inset at {at}: {:?}", widget.rect);
                }
                // the seek line is a band on the card's bottom edge, the
                // rows end over it
                for other in controls.iter().filter(|o| o.id != widget.id) {
                    assert!(!overlap(widget.rect, other.rect),
                            "two controls on one pixel at {at}: {:?} {:?}",
                            widget.rect, other.rect);
                }
            }
        }
        assert_nothing_cut(shown, at);
    }

    /// Item 27: from 320 wide up, short and tall, with the longest
    /// names, nothing in the strip or the rail is cut mid-glyph or laid
    /// on another control: what does not fit is elided or dropped.
    #[test]
    fn nothing_is_cut_mid_glyph_from_320_up() {
        let ctx = context();
        let targets = targets();
        let model = crowded_strip(&targets);
        let long = "a very long title that will not fit ".repeat(3);
        let deck = local_model(&long);
        let external = RailModel {
            art: None, can_control: true, playing: true,
            play_hover: "Play/pause", title: &long,
            artist: Some("Oklou"), hover: "via Spotify", local: None,
        };
        let widths = (320..=1600).step_by(8).map(|w| w as f32)
            .chain([559.0, 560.0, 561.0, 899.0, 900.0, 901.0]);
        for width in widths {
            for height in [400.0, 640.0] {
                for rail in [&deck, &external] {
                    let shown = settled(&ctx, input(width, height), 1.0,
                                        &model, Some(rail));
                    assert_row_reads(&shown, width,
                                     &format!("{width}x{height}"));
                }
            }
        }
    }

    /// Item 27, design 3.1: the class is the bar's width, and a window
    /// under 420 high is the smallest whatever its width.
    #[test]
    fn size_classes_follow_the_design_table() {
        use SizeClass::*;
        for (width, height, class) in [(1600.0, 900.0, Wide), (900.0, 640.0, Wide),
                                       (899.0, 640.0, Middle), (560.0, 640.0, Middle),
                                       (559.0, 640.0, Narrow), (320.0, 640.0, Narrow),
                                       (1100.0, 419.0, Narrow), (1100.0, 420.0, Wide)] {
            assert_eq!(SizeClass::of(width, height), class, "{width}x{height}");
        }
    }

    /// Item 27: what each class keeps, counted on the laid-out strip.
    #[test]
    fn each_strip_class_keeps_what_the_table_gives_it() {
        let ctx = context();
        let targets = targets();
        let model = crowded_strip(&targets);
        // (size, controls, 28x28 buttons, 84 px chips, a 140 px source)
        for ((width, height), controls, squares, chips, source_140) in [
            ((1000.0, 640.0), 12, 6, 3, false),
            ((700.0, 640.0), 9, 6, 0, true),
            ((400.0, 640.0), 4, 2, 0, false),
            ((1100.0, 400.0), 4, 2, 0, false),
        ] {
            let shown = settled(&ctx, input(width, height), 1.0, &model, None);
            let at = format!("{width}x{height}");
            let row = &shown.strip_controls;
            assert_eq!(row.len(), controls, "strip controls at {at}");
            let width_of = |w: f32| row.iter()
                .filter(|c| (c.rect.width() - w).abs() < 0.01).count();
            assert_eq!(width_of(CONTROL), squares, "buttons at {at}");
            assert_eq!(width_of(CHIP_WIDTH), chips, "readout chips at {at}");
            assert_eq!(width_of(SOURCE_MIDDLE) == 1, source_140,
                       "the source chip at {at}");
            let texts = painted_text(&shown.output);
            assert!(texts.iter().any(|t| t.text.starts_with("MODE")),
                    "the mode chip at {at}");
            assert!(texts.iter().any(|t| t.text == "LIVE"), "LIVE at {at}");
        }
    }

    /// Item 27: where the strip is short of room the mode chip gives
    /// way: its name is elided with `…` and its arrow stays inside it.
    #[test]
    fn the_mode_chip_shrinks_and_elides_and_keeps_its_arrow() {
        let ctx = context();
        let targets = targets();
        let model = crowded_strip(&targets);
        for (width, elided) in [(1000.0, false), (600.0, true), (560.0, true),
                                (320.0, true)] {
            let shown = settled(&ctx, input(width, 640.0), 1.0, &model, None);
            let texts = painted_text(&shown.output);
            let name = texts.iter().find(|t| t.text.starts_with("MODE"))
                .unwrap_or_else(|| panic!("the mode chip at {width}"));
            let chip = shown.strip_controls.iter()
                .find(|w| w.rect.contains_rect(name.rect))
                .unwrap_or_else(|| panic!("the chip around its name at {width}"));
            assert!(chip.rect.width() <= MODE_WIDTH);
            assert_eq!(name.elided, elided, "{} at {width}", name.text);
            if elided {
                assert!(name.text.ends_with('…'), "{}", name.text);
            } else {
                assert_eq!(name.text, "MODERing · oscillogram");
            }
            // the arrow: a filled path wholly inside the chip, right of
            // the name
            let arrow = shown.output.shapes.iter().any(|clipped| matches!(
                &clipped.shape, egui::Shape::Path(path)
                    if path.points.len() == 3
                    && path.points.iter().all(|p| chip.rect.contains(*p)
                                              && p.x > name.rect.right())));
            assert!(arrow, "the arrow inside the mode chip at {width}");
        }
    }

    /// Item 27: every deck control the rail drops in a class is the
    /// menu's in that class, and the other way round.
    #[test]
    fn what_the_rail_drops_the_menu_carries() {
        use SizeClass::*;
        for class in [Wide, Middle, Narrow] {
            for control in DeckControl::ALL {
                assert_ne!(control.on_rail(class), control.in_menu(class));
            }
        }
        let in_menu = |class| DeckControl::ALL.into_iter()
            .filter(|c| c.in_menu(class)).collect::<Vec<_>>();
        assert!(in_menu(Wide).is_empty());
        assert_eq!(in_menu(Middle), [DeckControl::Volume, DeckControl::Shuffle,
                                     DeckControl::Repeat]);
        assert_eq!(in_menu(Narrow), DeckControl::ALL);
    }

    #[test]
    fn an_external_player_gets_the_same_card_without_the_deck() {
        let ctx = context();
        let targets = targets();
        let model = RailModel {
            art: None, can_control: false, playing: false,
            play_hover: "Play/pause", title: "galore",
            artist: Some("Oklou"), hover: "via Spotify", local: None,
        };
        let shown = settled(&ctx, input(980.0, 640.0), 1.0,
                            &strip_model(&targets), Some(&model));
        assert!(shown.rail_events.is_empty());
        assert_eq!(shown.rail.map(|rect| rect.size()),
                   Some(vec2(280.0, DECK_HEIGHT)), "an external player's card");
        let squares = shown.rail_controls.iter()
            .filter(|w| w.rect.size() == vec2(CONTROL, CONTROL)).count();
        assert_eq!(squares, 3, "previous, play, next only");
    }

    #[test]
    fn readout_chips_are_84_by_28_and_say_auto_while_gain_is_automatic() {
        let ctx = context();
        for auto_gain in [false, true] {
            let _ = ctx.run(input(980.0, 640.0), |ctx| {
                let palette = crate::theme::palette("blossom-dark");
                let values = Readouts { gain: 19.7, auto_gain, glow: 0.98,
                                        beam: 30.0 };
                let mut ids = Default::default();
                let area = egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        assert!(readout_chips(ui, &palette, &values, &mut ids)
                            .is_empty());
                    }).response.rect
                }).inner;
                let chips: Vec<_> = widgets_in(ctx, area).into_iter()
                    .filter(|w| w.sense.senses_click()).collect();
                assert_eq!(chips.len(), 3);
                for widget in &chips {
                    assert_eq!(widget.rect.size(), vec2(CHIP_WIDTH, CONTROL));
                    assert_eq!(widget.rect.top(), chips[0].rect.top());
                }
            });
        }
        // the widest readouts still fit beside their labels
        for (spec, value) in [(&GAIN, 19.99), (&GAIN, 9.999), (&GLOW, 0.98),
                              (&BEAM, 30.0)] {
            assert!((spec.display)(value).chars().count() <= 5,
                    "{} {}", spec.label, (spec.display)(value));
        }
    }

    /// By measure, not by character count: the label at the chip's
    /// left, a gap, and the widest value at its right fit in 84 px.
    #[test]
    fn a_chips_label_and_its_widest_value_do_not_meet() {
        let ctx = context();
        let _ = ctx.run(input(980.0, 640.0), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (spec, value) in [(&GAIN, 19.99), (&GAIN, 9.999),
                                      (&GLOW, 0.98), (&BEAM, 30.0),
                                      (&VOLUME, VOLUME.maximum)] {
                    let label = ui.painter()
                        .layout_job(label_job(spec.label, Color32::WHITE));
                    let text = ui.painter().layout_no_wrap(
                        (spec.display)(value), data_font(), Color32::WHITE);
                    let used = CHIP_PAD + label.size().x + ITEM_GAP
                        + text.size().x + CHIP_PAD;
                    assert!(used <= CHIP_WIDTH, "{} {}: {used} of {CHIP_WIDTH}",
                            spec.label, (spec.display)(value));
                }
            });
        });
    }

    #[test]
    fn a_click_on_gain_auto_hands_the_gain_back() {
        let ctx = context();
        let palette = crate::theme::palette("basalt");
        let values = Readouts { gain: 2.0, auto_gain: true, glow: 0.5,
                                beam: 8.0 };
        let frame = |events: Vec<egui::Event>| {
            let mut raw = input(980.0, 640.0);
            raw.events = events;
            let mut out = Vec::new();
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE)
                    .show(ctx, |ui| ui.horizontal(|ui| {
                        out = readout_chips(ui, &palette, &values,
                                            &mut Default::default());
                    }));
            });
            out
        };
        assert!(frame(vec![]).is_empty());
        // the first chip starts at the panel's corner
        let at = pos2(CHIP_WIDTH / 2.0, CONTROL / 2.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at, button: egui::PointerButton::Primary, pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![button(true)]);
        assert_eq!(frame(vec![button(false)]), vec![ReadoutEvent::AutoGainOff]);
    }

    #[test]
    fn chips_step_by_the_wheel_inside_their_range() {
        assert!((GAIN.scrolled(1.0, 1.0) - 1.08).abs() < 1e-9);
        assert_eq!(GAIN.scrolled(19.0, 5.0), crate::protocol::GAIN_MAX);
        assert_eq!(BEAM.scrolled(1.0, -3.0), 1.0);
        assert!((VOLUME.scrolled(0.5, 1.0) - 0.55).abs() < 1e-9);
        assert_eq!(VOLUME.scrolled(0.98, 2.0), 1.0);
        assert_eq!(VOLUME.scrolled(0.02, -1.0), 0.0);
        assert!((parse_percent("71 %").unwrap() - 0.71).abs() < 1e-9);
        assert_eq!(parse_plain("×1.5"), Some(1.5));
        assert_eq!(time_text(9.0, 600.0), " 0:09 / 10:00");
        assert_eq!(time_text(599.0, 600.0).len(),
                   time_text(9.0, 600.0).len());
    }

    /// The open source list drawn alone in a 300 wide area, as its
    /// popup holds it: (painted output, its clickable rows).
    fn source_list_frame(ctx: &egui::Context, model: &StripModel)
                         -> (egui::FullOutput, Vec<egui::WidgetRect>) {
        let palette = crate::theme::palette("blossom-dark");
        let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 600.0));
        let output = ctx.run(input(1100.0, 700.0), |ctx| {
            // no fade: the bar is read at its full colour
            egui::Area::new(Id::new("source-list")).fixed_pos(area.min).fade_in(false)
                .show(ctx, |ui| {
                    ui.set_width(area.width());
                    let mut events = Vec::new();
                    source_list(ui, &palette, model.targets, model.scoping,
                                model.mixing, &mut events);
                });
        });
        let own = Id::new("source-list").with("move");
        (output, controls_in(ctx, area).into_iter().filter(|w| w.id != own).collect())
    }

    fn spaceless(text: &str) -> String {
        text.replace(' ', "")
    }

    /// Item 34 and item 21: in the open source list the rows drop the
    /// `APP · `, `OUT · `, `IN · ` prefixes their heads already say;
    /// the heads are in the label style (11 px), in kind order; the rows
    /// are list rows, 28 high and 28 apart; the source feeding the beam
    /// wears a 2 px accent bar at its row's left edge. The closed chip,
    /// with no head over it, keeps its prefix.
    #[test]
    fn the_source_list_drops_the_prefixes_under_its_heads() {
        let palette = crate::theme::palette("blossom-dark");
        let targets: Vec<(String, String)> = vec![
            ("app:spotify".into(), "APP · Spotify".into()),
            ("app:firefox".into(), "APP · Firefox".into()),
            ("alsa_output.pci.analog-stereo.monitor".into(),
             "OUT · Built-in Audio Analog Stereo".into()),
            ("alsa_input.usb-q2u".into(), "IN · Q2U Microphone".into()),
        ];
        let model = StripModel {
            scoping: Some("alsa_output.pci.analog-stereo.monitor"),
            ..strip_model(&targets)
        };
        let ctx = context();
        for _ in 0..2 {
            source_list_frame(&ctx, &model);
        }
        let (output, rows) = source_list_frame(&ctx, &model);
        let texts = painted_text(&output);
        for text in &texts {
            for prefix in ["APP·", "OUT·", "IN·"] {
                assert!(!spaceless(&text.text).starts_with(prefix),
                        "`{}` keeps its prefix under its head", text.text);
            }
        }
        let at = |needle: &str| texts.iter()
            // a row may start with its icon
            .find(|t| spaceless(&t.text).ends_with(&spaceless(needle)))
            .unwrap_or_else(|| panic!("`{needle}` is painted")).rect;
        let heads: Vec<Rect> = ["APPLICATIONS", "OUTPUTS", "MICROPHONES"].iter()
            .map(|head| at(head)).collect();
        for head in &heads {
            assert!(head.height() < 16.0, "label style, 11 px: {head:?}");
        }
        assert!(heads.windows(2).all(|pair| pair[0].top() < pair[1].top()));
        let (mix, rescan) = (at("Mix several apps…").center(),
                             at("Re-scan devices and apps").center());
        let target_rows: Vec<Rect> = rows.iter().map(|w| w.rect)
            .filter(|r| !r.contains(mix) && !r.contains(rescan))
            .collect();
        assert_eq!(target_rows.len(), 4, "{target_rows:?}");
        for row in &rows {
            assert_eq!(row.rect.height(), 28.0, "a list row is 28 high: {:?}", row.rect);
        }
        assert_eq!(target_rows[1].top() - target_rows[0].top(), 28.0,
                   "rows of one kind are 28 apart");
        let spotify = target_rows[0];
        assert!(spotify.contains(at("Spotify").center()));
        let current = rows.iter().map(|w| w.rect)
            .find(|r| r.contains(at("Built-in Audio Analog Stereo").center()))
            .expect("the output row");
        let bars: Vec<Rect> = output.shapes.iter().filter_map(|c| match &c.shape {
            egui::Shape::Rect(shape) if shape.fill == palette.accent
                && shape.rect.width() == 2.0 => Some(shape.rect),
            _ => None,
        }).collect();
        assert_eq!(bars, vec![Rect::from_min_size(current.min, vec2(2.0, 28.0))],
                   "one bar, on the row feeding the beam");
        // the closed chip keeps its prefix: no head stands over it
        let closed = StripModel { source: "OUT · Built-in Audio Analog Stereo",
                                  source_glyph: icon::SPEAKER_HIGH, ..model };
        let shown = settled(&ctx, input(1100.0, 700.0), 1.0, &closed, None);
        assert!(painted_text(&shown.output).iter()
                    .any(|t| spaceless(&t.text).contains("OUT·Built-in")),
                "the closed chip reads `OUT · name`");
    }

    /// The source list opened from a 120 wide chip in a window `width`
    /// wide, the pointer at `hover` (if any) for a second: (painted
    /// output, the list's rows).
    fn open_source_list(width: f32, targets: &[(String, String)],
                        hover: Option<egui::Pos2>)
                        -> (egui::FullOutput, Vec<egui::WidgetRect>) {
        let ctx = context();
        let palette = crate::theme::palette("blossom-dark");
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 700.0));
        let chip = std::cell::Cell::new(Rect::NOTHING);
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.1;
            let raw = egui::RawInput { events, time: Some(time), ..input(width, 700.0) };
            ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut events = Vec::new();
                    chip.set(combo_chip(ui, &palette, "target", 120.0,
                                      LayoutJob::simple_singleline("File".into(),
                                          FontId::proportional(14.0), palette.ink),
                                      "", |ui| source_list(ui, &palette, targets, None,
                                                           false, &mut events)).rect);
                });
            })
        };
        for _ in 0..2 {
            frame(vec![]);
        }
        let at = chip.get().center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at, button: egui::PointerButton::Primary, pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        frame(vec![egui::Event::PointerMoved(pos2(width - 1.0, 699.0))]);
        let mut output = frame(vec![]);
        if let Some(hover) = hover {
            output = frame(vec![egui::Event::PointerMoved(hover)]);
            for _ in 0..12 {
                output = frame(vec![]);
            }
        }
        let rows = controls_in(&ctx, window).into_iter()
            .filter(|w| w.rect.height() == 28.0 && w.rect.top() > chip.get().bottom())
            .collect();
        (output, rows)
    }

    /// F5 of the 4.9 look: the open source list is as wide as its
    /// longest name needs, up to the least of 440 and the window less
    /// 16; a name that still does not fit loses its middle, not its
    /// ending, and shows whole on hover. (At a fixed 280, three of five
    /// names lost their endings and two rows read the same.)
    #[test]
    fn the_source_list_is_as_wide_as_its_names() {
        let names = ["Starship/Matisse HD Audio Controller Analog Stereo",
                     "Q2U handheld mic with XLR Analog Stereo",
                     "HD Webcam C615 Mono", "Phosphor — phosphor-playback",
                     "Starship/Matisse HD Audio Controller Digital Stereo (IEC958)"];
        let targets: Vec<(String, String)> = vec![
            ("app:phosphor".into(), format!("APP · {}", names[3])),
            ("alsa_output.starship.analog-stereo.monitor".into(),
             format!("OUT · {}", names[0])),
            ("alsa_output.starship.iec958.monitor".into(), format!("OUT · {}", names[4])),
            ("alsa_input.starship.analog-stereo".into(), format!("IN · {}", names[0])),
            ("alsa_input.q2u".into(), format!("IN · {}", names[1])),
            ("alsa_input.c615".into(), format!("IN · {}", names[2])),
        ];
        let margin = egui::Style::default().spacing.menu_margin.sum().x;
        for width in [1100.0, 520.0, 320.0] {
            let (output, rows) = open_source_list(width, &targets, None);
            let texts = painted_text(&output);
            assert_eq!(rows.len(), 8, "six targets, mix, re-scan at {width}: {rows:?}");
            let list = rows[0].rect;
            assert!(rows.iter().all(|r| r.rect.x_range() == list.x_range()));
            let cap = 440.0_f32.min(width - 16.0);
            assert!(list.width() + margin <= cap + 0.5,
                    "the list is {} + {margin} wide at {width}, over {cap}", list.width());
            assert!(list.left() >= 0.0 && list.right() <= width,
                    "the list inside the window at {width}: {list:?}");
            let shown: Vec<&Painted> = texts.iter()
                .filter(|t| rows.iter().any(|r| r.rect.contains(t.rect.center())))
                .collect();
            for name in names {
                let row = shown.iter().find(|t| {
                    let (head, tail) = t.text.split_once('…').unwrap_or((&t.text, ""));
                    name.starts_with(head) && name.ends_with(tail)
                }).unwrap_or_else(|| panic!("`{name}` has a row at {width}: {shown:?}"));
                assert!(!row.elided, "`{}`: no ending cut at {width}", row.text);
                if width == 1100.0 {
                    assert_eq!(row.text, name, "whole at 1100");
                } else if row.text != name {
                    let tail = row.text.split_once('…').unwrap().1;
                    assert!(tail.len() >= 6 && name.ends_with(tail),
                            "`{}` keeps the ending of `{name}`", row.text);
                }
            }
            if width == 1100.0 {
                let need = shown.iter().map(|t| t.rect.width() + 20.0).fold(0.0, f32::max);
                assert!((list.width() - need).abs() <= 2.0,
                        "as wide as the longest name needs: {} vs {need}", list.width());
            }
            let outputs: Vec<&str> = shown.iter().map(|t| t.text.as_str())
                .filter(|t| t.starts_with("Starship")).collect();
            assert_eq!(outputs.len(), 3, "{outputs:?}");
            assert_ne!(outputs[0], outputs[1], "the two outputs read apart at {width}");
        }
        // at 320 an elided name shows whole on hover
        let (output, _) = open_source_list(320.0, &targets, None);
        let cut = painted_text(&output).into_iter()
            .find(|t| t.text.contains('…') && t.text.starts_with("Starship"))
            .expect("a name elided at 320");
        let (hovered, _) = open_source_list(320.0, &targets, Some(cut.rect.center()));
        assert!(painted_text(&hovered).iter().any(|t| names.contains(&t.text.as_str())
                                                  && t.text.starts_with("Starship")
                                                  && t.text.ends_with(cut.text.split_once('…').unwrap().1)),
                "the whole name shows on hover");
    }
}
