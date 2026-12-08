// SPDX-License-Identifier: GPL-3.0-or-later
//! The settings drawer (design 3.10, items 29 and 30): field rows on one
//! grid. Every row is a label column 112 px wide on the left and a
//! control column 176 px wide on the right, 28 high, so every control
//! starts at one x.
//!
//! The drawer's contents are drawn from a `SettingsView`, a plain view
//! over the settings and what the drawer hands back, so a headless egui
//! pass can draw and measure it without a Shell.

use std::collections::HashSet;
use std::path::PathBuf;

use egui::text::{LayoutJob, TextWrapping};
use egui::{pos2, vec2, Align, Color32, FontFamily, FontId, Id, Layout, Rect,
           Response, Sense, Stroke, Ui, UiBuilder};
use egui_phosphor::regular as icon;
use phosphor_proto::settings::Settings;

use crate::controls::{icon_button, label_job, CONTROL};
use crate::rail::Rail;
use crate::shell::{AppearanceState, UiAction};
use crate::theme::{lerp_ink, Palette};

/// The settings drawer's width (design 3.4, item 29).
pub(crate) const DRAWER_WIDTH: f32 = 320.0;
/// The label column of a field row (design 3.6, kind 5).
pub(crate) const LABEL_WIDTH: f32 = 112.0;
/// The control column of a field row.
pub(crate) const CONTROL_WIDTH: f32 = 176.0;
/// Window inset at the drawer's sides (design 3.4).
pub(crate) const INSET: f32 = 12.0;
/// Between the label column and the control column:
/// 12 + 112 + 8 + 176 + 12 = 320.
pub(crate) const COLUMN_GAP: f32 = 8.0;
/// A field row's full width, label and control.
pub(crate) const FIELD_WIDTH: f32 = LABEL_WIDTH + COLUMN_GAP + CONTROL_WIDTH;
/// The drawer's head: the title and the close button.
pub(crate) const HEAD_HEIGHT: f32 = 44.0;
/// A slider's value box at the control column's right end.
const VALUE_WIDTH: f32 = 52.0;
const ITEM_GAP: f32 = 4.0;
const GROUP_GAP: f32 = 8.0;
/// A colour swatch inside a combo, and a theme's two chips.
const SWATCH: f32 = 12.0;
const CHIPS: f32 = 2.0 * SWATCH + 2.0;
/// The foot sits this far below the last row (design 3.10).
pub(crate) const FOOT_GAP: f32 = 12.0;

pub(crate) const SCOPE_RATE_CHOICES: [(u32, &str); 4] = [
    (48_000, "Standard · 48 kHz"),
    (96_000, "Fine · 96 kHz"),
    (192_000, "Ultra · 192 kHz"),
    (384_000, "Extreme · 384 kHz"),
];

/// (value, the closed combo's text, the open list's text): the closed
/// text fits the 176 px control whole, the list keeps the long one.
const GPU_QUALITY_CHOICES: [(u32, &str, &str); 3] = [
    (1, "Standard", "Standard"),
    (2, "High · 2×", "High · 2× supersampled"),
    (3, "Ultra · 3×", "Ultra · 3× supersampled"),
];

/// (renderer id, closed text, list text), as the GPU quality's.
const RENDERER_CHOICES: [(&str, &str, &str); 2] = [
    ("gl", "GPU · CRT beam", "GPU · CRT beam (recommended)"),
    ("cairo", "CPU · cairo", "CPU · cairo"),
];

const CPU_RESOLUTION_CHOICES: [(f32, &str); 3] = [
    (1.0, "Full resolution"),
    (0.75, "Balanced · 75 %"),
    (0.5, "Fast · 50 %"),
];

// -1 = Uncapped (new in v4); 0 = Monitor (v3 meaning); a v3 loading
// -1 clamps it to 0 -> Monitor, so the file stays cross-compatible.
const MAX_FPS_PRESETS: [i64; 11] =
    [0, -1, 30, 60, 90, 120, 144, 165, 240, 360, 480];

/// Body style (design 3.3): Plex Sans 14.
fn body_font() -> FontId {
    FontId::proportional(14.0)
}

/// `text` on one line, elided with `…` at `room`.
fn one_line(text: &str, font: FontId, color: Color32, room: f32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping {
        max_width: room.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job
}

/// Kind 5, the field row: `label` in the label column, then `add` lays
/// the row's controls into the control column from its left edge. The
/// row is 28 high and `FIELD_WIDTH` wide from the ui's cursor.
pub(crate) fn field_row<R>(ui: &mut Ui, palette: &Palette, label: &str,
                           add: impl FnOnce(&mut Ui) -> R) -> R {
    let (row, _) = ui.allocate_exact_size(vec2(FIELD_WIDTH, CONTROL),
                                          Sense::hover());
    if !label.is_empty() {
        let galley = ui.painter().layout_job(
            one_line(label, body_font(), palette.ink, LABEL_WIDTH));
        ui.painter().galley(pos2(row.left(), row.center().y - galley.size().y / 2.0),
                            galley, palette.ink);
    }
    let column = Rect::from_min_size(
        pos2(row.left() + LABEL_WIDTH + COLUMN_GAP, row.top()),
        vec2(CONTROL_WIDTH, CONTROL));
    let mut control = ui.new_child(UiBuilder::new().id_salt(("field", label))
        .max_rect(column).layout(Layout::left_to_right(Align::Center)));
    control.set_clip_rect(column.intersect(ui.clip_rect()));
    {
        let style = control.style_mut();
        style.spacing.item_spacing = vec2(ITEM_GAP, 0.0);
        style.spacing.interact_size = vec2(CONTROL, CONTROL);
        style.spacing.button_padding = vec2(6.0, 4.0);
        style.spacing.icon_width = 16.0;
        style.text_styles.insert(egui::TextStyle::Monospace,
                                 crate::controls::data_font());
        style.drag_value_text_style = egui::TextStyle::Monospace;
    }
    add(&mut control)
}

/// A combo that fills the control column.
pub(crate) fn field_combo<R>(ui: &mut Ui, id: &str,
                             selected: impl Into<egui::WidgetText>,
                             contents: impl FnOnce(&mut Ui) -> R) -> Response {
    egui::ComboBox::from_id_salt(id).width(CONTROL_WIDTH).truncate()
        .selected_text(selected).show_ui(ui, contents).response
}

/// The slider of design 3.6 (the rail, item 19) with its value in the
/// data style at the control column's right end; typing in the value
/// registers with the text-focus set.
pub(crate) fn field_rail(ui: &mut Ui, palette: &Palette, value: &mut f64,
                         rail: Rail, format: fn(f64) -> String,
                         parse: fn(&str) -> Option<f64>,
                         text_ids: &mut HashSet<Id>) -> Response {
    let (minimum, maximum) = rail.range();
    // the rail takes what the row leaves it, less the value box
    let response = rail.width((ui.available_width() - ITEM_GAP - VALUE_WIDTH).floor())
        .show(ui, palette, value);
    ui.spacing_mut().interact_size.x = VALUE_WIDTH;
    let spin = ui.add_sized(vec2(VALUE_WIDTH, CONTROL),
        egui::DragValue::new(value)
            .range(minimum..=maximum)
            .speed((maximum - minimum) / 200.0)
            .custom_formatter(move |shown, _| format(shown))
            .custom_parser(parse));
    if spin.changed() {
        *value = rail.snap(*value);
    }
    if spin.has_focus() {
        text_ids.insert(spin.id);
    }
    response | spin
}

/// `field_rail` over an f32 setting.
pub(crate) fn field_rail_f32(ui: &mut Ui, palette: &Palette, value: &mut f32,
                             rail: Rail, format: fn(f64) -> String,
                             parse: fn(&str) -> Option<f64>,
                             text_ids: &mut HashSet<Id>) -> Response {
    let mut wide = *value as f64;
    let response = field_rail(ui, palette, &mut wide, rail, format, parse,
                              text_ids);
    if response.changed() {
        *value = wide as f32;
    }
    response
}

/// A combo's selected text with `room` left free before it for a
/// swatch the row paints there.
fn swatched(text: &str, room: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(text, room, egui::TextFormat {
        font_id: body_font(), color: Color32::PLACEHOLDER,
        valign: Align::Center, ..Default::default()
    });
    job
}

/// One cell's look: the current one filled 22 % toward the accent with
/// `ink` text (design 3.6, item 10), the others `ink_2`, a hover fill.
fn cell(ui: &Ui, palette: &Palette, rect: Rect, text: &str, current: bool,
        response: &Response) {
    let painter = ui.painter();
    if current {
        painter.rect_filled(rect, 0.0, lerp_ink(palette.surface, palette.accent, 0.22));
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0,
                            lerp_ink(palette.surface_2, palette.accent, 0.14));
    }
    let ink = if current { palette.ink } else { palette.ink_2 };
    let galley = painter.layout_job(one_line(text, FontId::proportional(13.0), ink,
                                             rect.width() - 4.0));
    painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
}

/// Segmented choices for 2 to 4 options (design 3.6, kind 5): cells of
/// one width filling the control column, framed together. Returns the
/// cell clicked, if it is not the current one.
pub(crate) fn segmented(ui: &mut Ui, palette: &Palette, cells: &[&str],
                        current: Option<usize>) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(vec2(CONTROL_WIDTH, CONTROL),
                                           Sense::hover());
    let width = (CONTROL_WIDTH / cells.len() as f32).floor();
    let mut clicked = None;
    for (index, text) in cells.iter().enumerate() {
        let left = rect.left() + width * index as f32;
        let right = if index + 1 == cells.len() { rect.right() } else { left + width };
        let cell_rect = Rect::from_min_max(pos2(left, rect.top()),
                                           pos2(right, rect.bottom()));
        let response = ui.interact(cell_rect, ui.id().with(("cell", index)),
                                   Sense::click());
        let is_current = current == Some(index);
        response.widget_info(|| egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton, true, is_current, *text));
        cell(ui, palette, cell_rect, text, is_current, &response);
        if index > 0 {
            ui.painter().vline(left, rect.y_range(), Stroke::new(1.0, palette.line));
        }
        if response.clicked() && !is_current {
            clicked = Some(index);
        }
    }
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, palette.line_strong),
                             egui::StrokeKind::Inside);
    clicked
}

/// One cell that turns a quantity automatic (Gain's `Auto`), 44 wide.
fn toggle_cell(ui: &mut Ui, palette: &Palette, text: &str, on: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(44.0, CONTROL),
                                                  Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(
        egui::WidgetType::Checkbox, true, on, text));
    cell(ui, palette, rect, text, on, &response);
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, palette.line_strong),
                             egui::StrokeKind::Inside);
    response
}

/// The drawer's foot (design 3.10): the version, then two links, in
/// the label style, `FOOT_GAP` below the last row. `manual` opens the
/// manual drawer, `keys ?` the keys card.
fn foot(ui: &mut Ui, palette: &Palette, out: &mut DrawerOut) {
    ui.add_space(FOOT_GAP);
    let top = ui.cursor().top();
    let mut x = ui.cursor().left();
    let mut height: f32 = 0.0;
    for (i, part) in FOOT_PARTS.iter().enumerate() {
        let link = i % 2 == 1;
        let color = if link { palette.accent } else { palette.ink_2 };
        let galley = ui.painter().layout_job(label_job(part, color));
        let size = galley.size();
        let text = Rect::from_min_size(pos2(x, top), size);
        height = height.max(size.y);
        if link {
            // the hit area is FOOT_HIT tall about the words, so a
            // finger finds it; it reaches into the gap above
            let hit = text.expand2(vec2(2.0, ((FOOT_HIT - size.y) / 2.0).max(0.0)));
            let response = ui.interact(hit, Id::new(("settings-foot", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(
                egui::WidgetType::Link, true, part.to_uppercase()));
            if response.clicked() {
                if i == 1 { out.manual = true } else { out.keys = true }
            }
        }
        ui.painter().galley(text.min, galley, color);
        x += size.x;
    }
    ui.allocate_exact_size(vec2(FIELD_WIDTH, height), Sense::hover());
    ui.add_space(INSET.max((FOOT_HIT - height) / 2.0));
}

/// The least height of a foot link's hit area.
pub(crate) const FOOT_HIT: f32 = 24.0;

/// The foot in its parts: plain, link, plain, link.
const FOOT_PARTS: [&str; 4] = [
    concat!("Phosphor ", env!("CARGO_PKG_VERSION"), " · "), "manual", " · ", "keys ?",
];

#[cfg(test)]
pub(crate) fn foot_text() -> String {
    FOOT_PARTS.concat()
}

/// A toggle in the control column: the box alone, its name is the
/// row's label. egui's checkbox lays its box out inside an atom frame
/// a few px in from its rect; this one paints the box from the
/// column's own left edge, where every other control starts.
pub(crate) fn field_check(ui: &mut Ui, value: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(CONTROL, CONTROL),
                                                      Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let on = *value;
    response.widget_info(|| egui::WidgetInfo::selected(
        egui::WidgetType::Checkbox, ui.is_enabled(), on, ""));
    if ui.is_rect_visible(rect) {
        let visuals = *ui.style().interact(&response);
        let size = ui.spacing().icon_width;
        let check_box = Rect::from_min_size(
            pos2(rect.left(), (rect.center().y - size / 2.0).round()), vec2(size, size));
        ui.painter().rect(check_box, visuals.corner_radius, visuals.bg_fill,
                          visuals.bg_stroke, egui::StrokeKind::Inside);
        if on {
            let mark = Rect::from_center_size(check_box.center(),
                                              egui::Vec2::splat(ui.spacing().icon_width_inner));
            ui.painter().add(egui::Shape::line(vec![
                pos2(mark.left(), mark.center().y),
                pos2(mark.center().x, mark.bottom()),
                pos2(mark.right(), mark.top()),
            ], visuals.fg_stroke));
        }
    }
    response
}

/// A fraction as the drawer's percent: `30 %`, one format for every
/// percent row.
pub(crate) fn percent(value: f64) -> String {
    format!("{:.0} %", value * 100.0)
}

/// The drawer's scroll bar (item 29): thin, in the 12 px right margin,
/// `SCROLL_CLEAR` px clear of the control column's right edge even at
/// its hovered width.
pub(crate) const SCROLL_CLEAR: f32 = 5.0;
pub(crate) fn drawer_scroll_style() -> egui::style::ScrollStyle {
    let mut style = egui::style::ScrollStyle::floating();
    style.bar_outer_margin = 2.0;
    style.bar_width = INSET - SCROLL_CLEAR - style.bar_outer_margin;
    style.floating_width = 2.0;
    style
}

/// A section head (design 3.3, label style): 8 px over it, a hairline
/// under it.
pub(crate) fn section_head(ui: &mut Ui, palette: &Palette, title: &str) {
    ui.add_space(GROUP_GAP);
    let (rect, _) = ui.allocate_exact_size(vec2(FIELD_WIDTH, CONTROL),
                                           Sense::hover());
    let galley = ui.painter().layout_job(label_job(title, palette.ink_2));
    ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                        galley, palette.ink_2);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5,
                       Stroke::new(1.0, palette.line));
}

/// A text button on the stone bevel, 28 high (the standard tier).
pub(crate) fn bevel_text(ui: &mut Ui, palette: &Palette, label: &str,
                         tooltip: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), body_font(),
                                             palette.ink);
    let (rect, response) = ui.allocate_exact_size(
        vec2((galley.size().x + 20.0).round(), CONTROL), Sense::click());
    if ui.is_rect_visible(rect) {
        let pressed = response.is_pointer_button_down_on();
        let hover = ui.ctx().animate_bool(response.id.with("hover"),
                                          response.hovered());
        crate::controls::bevel(ui, palette, rect, pressed,
            lerp_ink(palette.stone, palette.accent, 0.10 * hover));
        let nudge = if pressed { vec2(1.0, 1.0) } else { egui::Vec2::ZERO };
        ui.painter().galley(rect.center() - galley.size() / 2.0 + nudge,
                            galley, palette.ink);
    }
    response.on_hover_text(tooltip)
}

/// Every .phoskit the kit combo offers: the user's, the package's and
/// the repo's starters, one per name, in name order.
pub(crate) fn kit_files() -> Vec<PathBuf> {
    let mut kits: Vec<PathBuf> = Vec::new();
    let mut scan = |dir: PathBuf| {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("phoskit"))
                {
                    kits.push(path);
                }
            }
        }
    };
    let home = std::env::var_os("HOME").unwrap_or_default();
    scan(PathBuf::from(&home).join(".local/share/phosphor/kits"));
    // the deb's starter kits (v3 shipped these too); the relative
    // dir keeps repo-cwd development working
    scan(PathBuf::from("/usr/share/phosphor/kits"));
    scan(PathBuf::from("kits"));
    // one row per kit NAME (sort by stem so duplicates from different
    // dirs sit adjacent for dedup — running from the repo with the deb
    // installed listed every starter twice, caught by the 4.4.0
    // hover-card receipt); stem order is also the alphabetical display
    // order users expect
    kits.sort_by_key(|path| (path.file_stem()
        .map(|stem| stem.to_os_string()), path.clone()));
    kits.dedup_by_key(|path| path.file_stem()
        .map(|stem| stem.to_os_string()));
    kits
}

/// What the drawer hands back besides its actions.
#[derive(Default)]
pub(crate) struct DrawerOut {
    pub closed: bool,
    pub undo: bool,
    pub redo: bool,
    /// the Custom appearance before this frame's gesture, when the
    /// gesture may have changed it (the shell banks it for undo)
    pub appearance_before: Option<AppearanceState>,
    /// the Source list's Mix row was picked: the shell opens the mixer
    pub mix: bool,
    /// the foot's `manual` was clicked: the shell opens the manual
    pub manual: bool,
    /// the foot's `keys ?` was clicked: the shell opens the keys card
    pub keys: bool,
}

/// The settings drawer's view of the world.
pub(crate) struct SettingsView<'a> {
    pub settings: &'a mut Settings,
    pub palette: Palette,
    pub actions: Vec<UiAction>,
    pub text_ids: &'a mut HashSet<Id>,
    /// the photosensitivity prompt's requested leg, when one is asked
    pub epilepsy_prompt: &'a mut Option<f64>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub kits: &'a [PathBuf],
    /// the source, for the Source row: the strip's chip, at every width
    pub source: &'a crate::controls::SourceView,
    /// the gain auto gain has set, shown while it is on
    pub effective_gain: f32,
    /// the session can float the scope over a game (layer-shell): the
    /// float rows apply
    pub float_available: bool,
    pub out: DrawerOut,
}

/// The settings body's inset from the drawer's edges: 12, but in a
/// drawer as wide as a window narrower than 320 the insets give way
/// first, so the rows keep their 296 whole.
pub(crate) fn body_inset(drawer_width: f32) -> f32 {
    ((drawer_width - FIELD_WIDTH) / 2.0).clamp(0.0, INSET)
}

/// The playlist drawer's width (design 3.1).
pub(crate) const PLAYLIST_WIDTH: f32 = 280.0;

/// Which side of the window a drawer lies on (design 3.1): settings and
/// the manual on the right, the playlist on the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

/// Where a drawer lies over the scope (item 31): against its side,
/// `width` wide but never wider than the window, from under the strip to
/// the window's floor. `deck` is the deck card's width while it shows: a
/// drawer that would lie on the card starts under it (the left one
/// always, the right one in a window narrow enough for the two to meet),
/// so the three never share a pixel and the strip's and the card's
/// buttons stay in reach. `slide` 0..=1 is how far it has come in from
/// its side.
pub(crate) fn drawer_rect(window: Rect, side: Side, width: f32, deck: Option<f32>,
                          slide: f32) -> Rect {
    use crate::controls::{DECK_HEIGHT, STRIP_HEIGHT};
    let width = width.min(window.width());
    let hidden = (1.0 - slide.clamp(0.0, 1.0)) * width;
    let meets_card = deck.is_some_and(|card| match side {
        Side::Left => true,
        Side::Right => window.right() - width < window.left() + card,
    });
    let under_card = if meets_card { DECK_HEIGHT } else { 0.0 };
    let top = (window.top() + STRIP_HEIGHT + under_card).min(window.bottom());
    let bottom = window.bottom();
    let left = match side {
        Side::Left => window.left() - hidden,
        Side::Right => window.right() - width + hidden,
    };
    Rect::from_min_max(pos2(left, top), pos2(left + width, bottom))
}

/// Which drawers stay open this frame. Two drawers never lie on each
/// other: when the window is narrower than both side by side, the one
/// that was already open gives way to the one just opened (or, both
/// new, the playlist gives way). (left, right) now, and last frame.
pub(crate) fn drawers_that_fit(window_width: f32, open: (bool, bool),
                               were: (bool, bool)) -> (bool, bool) {
    let (left, right) = open;
    if !(left && right) || window_width >= PLAYLIST_WIDTH + DRAWER_WIDTH {
        return open;
    }
    match were {
        (true, false) => (false, true),
        (false, true) => (true, false),
        _ => (false, true),
    }
}

/// Where a drawer is drawn and what it is filled with: the chrome's
/// sheet (design 3.2).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet {
    pub rect: Rect,
    pub side: Side,
    pub fill: Color32,
}

/// A drawer as an `egui::Area` over the scope (item 31): `sheet.rect`
/// filled, a hairline on its inner edge, `add_contents` inside it. The
/// area is exactly the rect, so it takes the pointer there and nowhere
/// else, and the scope under it keeps its size.
pub(crate) fn drawer_area<R>(ctx: &egui::Context, id: &'static str, sheet: Sheet,
                             palette: &Palette,
                             add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let rect = sheet.rect;
    egui::Area::new(Id::new(id))
        .order(egui::Order::Middle)
        .fixed_pos(rect.min)
        .movable(false)
        .default_size(rect.size())
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            let clip = rect.intersect(ctx.content_rect());
            ui.set_clip_rect(clip);
            ui.painter().rect_filled(rect, 0.0, sheet.fill);
            let edge = match sheet.side {
                Side::Left => rect.right() - 0.5,
                Side::Right => rect.left() + 0.5,
            };
            ui.painter().vline(edge, rect.y_range(),
                               Stroke::new(1.0, palette.line_strong));
            let inner = ui.scope_builder(UiBuilder::new().id_salt(id).max_rect(rect),
                                         add_contents).inner;
            ui.expand_to_include_rect(rect);
            inner
        }).inner
}

/// The settings drawer: the right drawer's sheet with the settings in
/// it.
pub(crate) fn settings_drawer(ctx: &egui::Context, view: &mut SettingsView,
                              sheet: Sheet) {
    let palette = view.palette;
    drawer_area(ctx, "settings", sheet, &palette, |ui| view.show(ui));
}

/// The drawer's head (design 3.10): its title in the title style and
/// one close icon button. True when the close button was clicked.
pub(crate) fn drawer_head(ui: &mut Ui, palette: &Palette, title: &str,
                          width: f32) -> bool {
    let (head, _) = ui.allocate_exact_size(vec2(width, HEAD_HEIGHT), Sense::hover());
    let close = Rect::from_center_size(
        pos2(head.right() - CONTROL / 2.0, head.center().y), vec2(CONTROL, CONTROL));
    let title = ui.painter().layout_job(one_line(title,
        FontId::new(16.0, FontFamily::Name("plex-medium".into())), palette.ink,
        close.left() - ITEM_GAP - head.left()));
    ui.painter().galley(pos2(head.left(), head.center().y - title.size().y / 2.0),
                        title, palette.ink);
    icon_button(&mut ui.new_child(UiBuilder::new().max_rect(close)),
                palette, icon::X, false, "Close").clicked()
}

/// Kind 4, the list row (design 3.6, item 21): the list's full width,
/// 28 high, the label 10 px in; hover fills the row toward the accent;
/// the current row wears a 2 px accent bar at its left edge.
pub(crate) fn list_row(ui: &mut Ui, palette: &Palette, label: &str,
                       current: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), CONTROL), Sense::click());
    row_info(&response, label, current);
    paint_list_row(ui, palette, label, current, rect, &response);
    response
}

fn row_info(response: &Response, label: &str, current: bool) {
    response.widget_info(|| egui::WidgetInfo::selected(
        egui::WidgetType::SelectableLabel, true, current, label));
}

/// A list row for a name whose ending tells it apart (F5 of the 4.9
/// look: two devices of one card differ only at the end): what does
/// not fit is elided in the middle, and the whole name shows on hover.
pub(crate) fn name_row(ui: &mut Ui, palette: &Palette, name: &str,
                       current: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), CONTROL), Sense::click());
    row_info(&response, name, current);
    let shown = elide_middle(ui.painter(), name, body_font(), rect.width() - 20.0);
    paint_list_row(ui, palette, &shown, current, rect, &response);
    if shown != name {
        response.on_hover_text(name)
    } else {
        response
    }
}

/// The width a list row needs to show `label` whole.
pub(crate) fn list_row_width(ui: &Ui, label: &str) -> f32 {
    ui.painter().layout_no_wrap(label.to_owned(), body_font(), Color32::WHITE)
        .size().x + 20.0
}

/// `text` whole if it fits `room`, else its head, `…`, and its tail,
/// the tail the longer half, as many characters as fit.
pub(crate) fn elide_middle(painter: &egui::Painter, text: &str, font: FontId,
                           room: f32) -> String {
    let width = |s: String| painter.layout_no_wrap(s, font.clone(), Color32::WHITE).size().x;
    if width(text.to_owned()) <= room {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |kept: usize| {
        let head = kept / 2;
        let tail = kept - head;
        let mut s: String = chars[..head].iter().collect();
        s.push('…');
        s.extend(&chars[chars.len() - tail..]);
        s
    };
    // the most characters kept that still fit (none fits: just `…`)
    let (mut fits, mut over) = (0, chars.len());
    while over - fits > 1 {
        let mid = (fits + over) / 2;
        if width(cut(mid)) <= room { fits = mid } else { over = mid }
    }
    cut(fits)
}

fn paint_list_row(ui: &Ui, palette: &Palette, label: &str, current: bool,
                  rect: Rect, response: &Response) {
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 0.0,
                                lerp_ink(palette.surface_2, palette.accent, 0.14));
        }
        if current {
            painter.rect_filled(Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
                                0.0, palette.accent);
        }
        let galley = painter.layout_job(one_line(label, body_font(), palette.ink,
                                                 rect.width() - 20.0));
        painter.galley(pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
                       galley, palette.ink);
    }
}

/// What the playlist drawer shows.
pub(crate) struct PlaylistModel<'a> {
    /// each track's title (from its tags where known, else its file
    /// name) and whether it is the one loaded
    pub rows: &'a [(String, bool)],
    /// the loaded file can be sent as a signal postcard
    pub postcard: bool,
}

#[derive(Default, Debug, PartialEq)]
pub(crate) struct PlaylistOut {
    pub closed: bool,
    pub play: Option<usize>,
    pub postcard: bool,
}

/// The playlist drawer (item 31): its head, the tracks as list rows,
/// and `Export signal postcard…` at its foot while it applies.
pub(crate) fn playlist_drawer(ctx: &egui::Context, palette: &Palette,
                              model: &PlaylistModel, sheet: Sheet) -> PlaylistOut {
    drawer_area(ctx, "playlist", sheet, palette, |ui| {
        let mut out = PlaylistOut::default();
        let area = ui.max_rect();
        let inset = INSET.min(area.width() / 4.0);
        let head = Rect::from_min_max(pos2(area.left() + inset, area.top()),
                                      pos2(area.right() - inset, area.top() + HEAD_HEIGHT));
        let mut head_ui = ui.new_child(UiBuilder::new().max_rect(head));
        out.closed = drawer_head(&mut head_ui, palette, "Playlist", head.width());
        let foot_height = if model.postcard { CONTROL + 2.0 * ITEM_GAP + 1.0 } else { 0.0 };
        let list = Rect::from_min_max(pos2(area.left(), head.bottom()),
                                      pos2(area.right(), area.bottom() - foot_height));
        let mut list_ui = ui.new_child(UiBuilder::new().id_salt("playlist-rows")
            .max_rect(list).layout(Layout::top_down(Align::Min)));
        list_ui.set_clip_rect(list.intersect(ui.clip_rect()));
        list_ui.painter().hline(list.x_range(), list.top() + 0.5,
                                Stroke::new(1.0, palette.line));
        egui::ScrollArea::vertical().auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource { drag: false,
                                                             ..Default::default() })
            .show(&mut list_ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
                if model.rows.is_empty() {
                    ui.add_space(ITEM_GAP);
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), CONTROL), Sense::hover());
                    let galley = ui.painter().layout_job(one_line(
                        "No tracks. Open a file (O).", body_font(), palette.ink_2,
                        rect.width() - 20.0));
                    ui.painter().galley(pos2(rect.left() + 10.0,
                        rect.center().y - galley.size().y / 2.0), galley, palette.ink_2);
                }
                for (index, (title, current)) in model.rows.iter().enumerate() {
                    if list_row(ui, palette, title, *current).clicked() {
                        out.play = Some(index);
                    }
                }
            });
        if model.postcard {
            let foot = Rect::from_min_max(pos2(area.left(), list.bottom()), area.max);
            ui.painter().hline(foot.x_range(), foot.top() + 0.5,
                               Stroke::new(1.0, palette.line));
            let row = Rect::from_min_size(pos2(foot.left(), foot.top() + 1.0 + ITEM_GAP),
                                          vec2(foot.width(), CONTROL));
            let mut foot_ui = ui.new_child(UiBuilder::new().id_salt("playlist-foot")
                .max_rect(row).layout(Layout::top_down(Align::Min)));
            if list_row(&mut foot_ui, palette, "Export signal postcard…", false)
                .on_hover_text("Send the loaded track as a .phos postcard: the \
                                trace a friend can drop on their Phosphor")
                .clicked()
            {
                out.postcard = true;
            }
        }
        out
    })
}

/// Who holds the right drawer (item 33): the settings or the manual,
/// never both. `manual` and `settings` are what is asked for this
/// frame, `showed_manual` what the drawer held last. When both are
/// asked for, the one just asked for wins. Returns (manual, settings,
/// shows manual); with neither asked for the drawer keeps showing what
/// it held, so it slides out with it.
pub(crate) fn right_drawer(manual: bool, settings: bool, showed_manual: bool)
                           -> (bool, bool, bool) {
    match (manual, settings) {
        (true, true) if showed_manual => (false, true, false),
        (true, _) => (true, false, true),
        (false, true) => (false, true, false),
        (false, false) => (false, false, showed_manual),
    }
}

/// The manual's prose (item 33): each section's head and its text,
/// in the app's own voice. Things are named as the strip and the
/// deck card show them.
pub(crate) fn manual_prose() -> [(&'static str, String); 7] {
    [
        ("The scope", "In XY mode the left channel moves the beam horizontally, the \
          right vertically — stereo music draws itself. The beam behaves like a real \
          CRT: brightness falls as it moves faster, and the phosphor decays in two \
          layers. Pick a display mode from the MODE chip in the strip — the \
          goniometer, waveform, spectrum family, and two true-3D views you can orbit \
          with the mouse.".to_string()),
        ("Sources & the light", format!("The source chip at the left of the \
          strip picks what to scope: an output (everything playing on it), one \
          application, or a microphone. Picking a source starts scoping it; opening a \
          file pauses scoping and plays instead — the chip always shows what actually \
          feeds the beam. VACUUM (the {} lamp on the deck card) plays sound as light \
          only: the track or app pours into a silent sink and nothing reaches the \
          speakers. Sound is always restored — even after a crash.", icon::PROHIBIT)),
        ("Player", "Open a file (O) and the folder becomes a playlist: gapless, \
          shuffle, repeat, seek, cover art. The deck card hangs under the strip's \
          left end: the cover, previous, play and next, the title and the time, its \
          bottom edge the seek line. The rest of the window is the scope's. Space is \
          play/pause. Media keys work — and when you're scoping another player, the \
          card shows that player's cover and drives it instead.".to_string()),
        ("Kits & postcards", "A .phoskit is a chain of signal transforms (rotate, \
          widen, ring-mod, delay…) that bends whatever plays — drop one on the window \
          to wear it. The kit editor composes chains against the live beam. A .phos \
          postcard is a recorded trace a friend can drop on their Phosphor; it plays \
          with your credit fading in.".to_string()),
        ("Compose", "Press D and draw on the scope — the shape becomes audio, \
          looping until you leave. Scroll retunes the pitch. Export the drawing as a \
          WAV from the right-click menu and play it on any oscilloscope on \
          earth.".to_string()),
        ("Mini & glass", "M shrinks Phosphor to a square mini scope — drag it \
          anywhere, edges snap, corners resize, double-click restores; right-click \
          opens its menu inside it. Glass makes the pane translucent so the beam \
          floats over your desktop. F11 is fullscreen: nothing but light.".to_string()),
        ("The float", "P lifts the scope out of its window onto a layer above \
          everything, a fullscreen game included. It takes no clicks and no keys, so \
          what is under it plays on; P again brings it back. To move it, place it \
          (`phosphor ctl float place`, or the key your desk binds): drag it anywhere, \
          turn the wheel or pull an edge to size it, Esc or Enter sets it. Its backing \
          (Off, Soft, Solid, Trace) says how much of the screen behind it \
          dims.".to_string()),
    ]
}

pub(crate) const MANUAL_URL: &str =
    "https://github.com/RamenFast/phosphor/blob/master/docs/MANUAL.md";

/// A manual paragraph: the body style, and each `ticked` span (a
/// command, a file) in the data style without its ticks (F6 of the
/// 4.9 look: the ticks showed as they were written).
pub(crate) fn prose_job(text: &str, palette: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (n, span) in text.split('`').enumerate() {
        let font_id = if n % 2 == 1 { crate::controls::data_font() } else { body_font() };
        job.append(span, 0.0, egui::TextFormat {
            font_id, color: palette.ink, valign: Align::Center, ..Default::default()
        });
    }
    job
}

#[derive(Default, Debug, PartialEq)]
pub(crate) struct ManualOut {
    pub closed: bool,
    /// the link to the full manual was clicked
    pub link: bool,
}

/// The manual (item 33, design 3.11): the right drawer's sheet with
/// the prose in it, under the same head as the settings.
pub(crate) fn manual_drawer(ctx: &egui::Context, palette: &Palette, sheet: Sheet,
                            desk: bool) -> ManualOut {
    drawer_area(ctx, "manual", sheet, palette, |ui| {
        let mut out = ManualOut::default();
        let area = ui.max_rect();
        let inset = body_inset(area.width());
        let body = Rect::from_min_max(pos2(area.left() + inset, area.top()),
                                      pos2(area.right() - inset, area.bottom()));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("manual-body")
            .max_rect(body).layout(Layout::top_down(Align::Min)));
        out.closed = drawer_head(&mut ui, palette, "Manual", body.width());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, ITEM_GAP);
            ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
            let text = |ui: &mut Ui, text: &str| {
                ui.label(prose_job(text, palette));
            };
            for (head, prose) in manual_prose() {
                section_head(ui, palette, head);
                text(ui, &prose);
            }
            section_head(ui, palette, "Keys");
            // the keys card's table, so the two never disagree; the
            // action wraps in its column
            let key_column = crate::keys_card::KEY_COLUMN;
            for (key, what) in crate::keys_card::groups(desk)
                .flat_map(|(_, keys)| keys.iter().copied())
            {
                let width = ui.available_width();
                let key = ui.painter().layout_job(LayoutJob::simple(key.to_owned(),
                    crate::controls::data_font(), palette.ink_2, key_column - 8.0));
                let what = ui.painter().layout_job(LayoutJob::simple(what.to_owned(),
                    body_font(), palette.ink, width - key_column));
                let (rect, _) = ui.allocate_exact_size(
                    vec2(width, what.size().y.max(key.size().y)), Sense::hover());
                // the key sits on the action's first line
                let line = what.size().y.min(key.size().y.max(18.0));
                ui.painter().galley(rect.min + vec2(0.0, ((line - key.size().y) / 2.0).max(0.0)),
                                    key, palette.ink_2);
                ui.painter().galley(rect.min + vec2(key_column, 0.0), what, palette.ink);
            }
            section_head(ui, palette, "Agents & the full story");
            text(ui, "Phosphor is drivable without pixels: `phosphor probe`, `ctl`, \
                      `tap` — see `phosphor schema` or docs/AGENTS.md. The full manual \
                      with every setting explained:");
            let link = egui::RichText::new("MANUAL.md on GitHub").font(body_font())
                .color(palette.accent).underline();
            if ui.add(egui::Label::new(link).sense(Sense::click()))
                .on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
            {
                out.link = true;
            }
            ui.add_space(INSET);
        });
        out
    })
}

impl SettingsView<'_> {
    /// The head, then the rows, `INSET` in from the drawer's sides.
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let inset = body_inset(area.width());
        let body = Rect::from_min_max(pos2(area.left() + inset, area.top()),
                                      pos2(area.right() - inset, area.bottom()));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("settings-body")
            .max_rect(body).layout(Layout::top_down(Align::Min)));
        let palette = self.palette;
        if drawer_head(&mut ui, &palette, "Settings", FIELD_WIDTH) {
            self.out.closed = true;
        }
        // the scroll area reaches the drawer's right edge so its bar
        // lies in the right margin, never on a control
        let scroll = Rect::from_min_max(pos2(body.left(), ui.cursor().top()),
                                        pos2(area.right(), area.bottom()));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("settings-scroll")
            .max_rect(scroll).layout(Layout::top_down(Align::Min)));
        ui.spacing_mut().scroll = drawer_scroll_style();
        egui::ScrollArea::vertical().auto_shrink([false, false])
            // a press on a rail is the rail's, never a scroll
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: false,
                ..Default::default()
            })
            .show(&mut ui, |ui| {
            // field rows lie 28 apart (item 29): no gap between them
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            self.look(ui);
            self.signal(ui);
            self.window(ui);
            self.engine(ui);
            foot(ui, &palette, &mut self.out);
        });
    }

    /// LOOK (design 3.10): the beam, its custom block, the theme, the
    /// glass, the grid, the ground.
    fn look(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Look");
        // the scope's PHOSPHOR color (P7 Green, Amber…) — labeled
        // "Beam" to distinguish from the UI "Theme" combo below
        let beam_name = self.settings.theme_name.clone();
        let beam_ink = crate::theme::beam_ink(
            crate::render::build_theme(self.settings).beam_color);
        field_row(ui, &palette, "Beam", |ui| {
            let combo = field_combo(ui, "beam", swatched(&beam_name, SWATCH + 6.0),
                                    |ui| {
                for name in crate::chrome::THEME_NAMES {
                    if ui.selectable_label(self.settings.theme_name == name, name)
                        .clicked() && self.settings.theme_name != name
                    {
                        self.settings.theme_name = name.to_string();
                        self.actions.push(UiAction::RenderTuning);
                        self.actions.push(UiAction::SaveSettings);
                    }
                }
            }).on_hover_text("The scope's phosphor color");
            let swatch = Rect::from_min_size(
                pos2(combo.rect.left() + 6.0, combo.rect.center().y - SWATCH / 2.0),
                vec2(SWATCH, SWATCH));
            ui.painter().rect_filled(swatch, 0.0, beam_ink);
            ui.painter().rect_stroke(swatch, 0.0, Stroke::new(1.0, palette.line_strong),
                                     egui::StrokeKind::Inside);
        });
        if self.settings.theme_name == "Custom" {
            self.custom_block(ui);
        }
        self.theme_row(ui);
        if field_row(ui, &palette, "Glass", |ui| {
            field_check(ui, &mut self.settings.scope_glass).on_hover_text(
                "Translucent scope pane — the beam glows over whatever \
                 is\nbehind the window (needs a compositing desktop; \
                 pairs\nbeautifully with the mini view and Aero glass)")
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
        if self.settings.scope_glass {
            self.glass_tint(ui);
        }
        if field_row(ui, &palette, "Grid", |ui| {
            field_check(ui, &mut self.settings.grid_enabled)
                .on_hover_text("The graticule behind the beam (G)")
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
        // the grid's colour is the Custom beam's own: under a preset the
        // preset decides it
        if self.settings.theme_name == "Custom" && self.settings.grid_enabled {
            let before = AppearanceState::of(self.settings);
            if field_row(ui, &palette, "Grid colour", |ui| {
                ui.color_edit_button_rgb(&mut self.settings.custom_grid_color)
            }).changed() {
                self.actions.push(UiAction::RenderTuning);
                self.out.appearance_before.get_or_insert(before);
            }
        }
        if field_row(ui, &palette, "Black ground", |ui| {
            field_check(ui, &mut self.settings.amoled_background).on_hover_text(
                "True-black scope ground — pixels rest fully off on \
                 OLED\npanels; the beam floats in nothing")
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
    }

    /// SIGNAL: gain with auto, glow, beam energy (the strip's readout
    /// chips, here at every width), focus, detail, the kit.
    fn signal(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Signal");
        self.source_row(ui);
        self.gain_row(ui);
        let text_ids = &mut *self.text_ids;
        if field_row(ui, &palette, "Glow", |ui| {
            field_rail_f32(ui, &palette, &mut self.settings.persistence,
                Rail::new(0.0, 0.98).step(0.01), crate::controls::GLOW.display,
                crate::controls::parse_percent, text_ids)
                .on_hover_text(crate::controls::GLOW.tooltip)
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
        let text_ids = &mut *self.text_ids;
        if field_row(ui, &palette, "Beam energy", |ui| {
            field_rail_f32(ui, &palette, &mut self.settings.beam_energy,
                Rail::new(1.0, 30.0).step(1.0), crate::controls::BEAM.display,
                crate::controls::parse_plain, text_ids)
                .on_hover_text(crate::controls::BEAM.tooltip)
        }).changed() {
            self.actions.push(UiAction::SignalTuning);
        }
        let text_ids = &mut *self.text_ids;
        if field_row(ui, &palette, "Focus", |ui| {
            field_rail_f32(ui, &palette, &mut self.settings.beam_focus,
                Rail::new(0.3, 3.0).step(0.1), |v| format!("{v:.1}"),
                |s| s.trim().parse().ok(), text_ids)
                .on_hover_text("Beam focus — narrower keeps dense scenes \
                                from washing out")
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
        let rate_label = SCOPE_RATE_CHOICES.iter()
            .find(|(v, _)| *v == self.settings.scope_sample_rate)
            .map(|(_, l)| *l)
            .unwrap_or("Fine · 96 kHz");
        field_row(ui, &palette, "Detail", |ui| {
            field_combo(ui, "scope-detail", rate_label, |ui| {
                for (value, label) in SCOPE_RATE_CHOICES {
                    if ui.selectable_label(
                        self.settings.scope_sample_rate == value, label)
                        .clicked() && self.settings.scope_sample_rate != value
                    {
                        self.settings.scope_sample_rate = value;
                        self.actions.push(UiAction::ScopeRateChanged);
                        self.actions.push(UiAction::SaveSettings);
                    }
                }
            }).on_hover_text(
                "Scope feed sample rate — higher rates trace the true \
                 curves\nbetween samples, recovering fine scope-art detail");
        });
        self.kit(ui);
    }

    /// Source (F2 of the 4.9 look): the strip's source chip as a row, at
    /// every width, since a narrow strip drops the chip. It shows what
    /// the chip shows and opens the chip's own list; a pick there does
    /// what a pick in the chip's does.
    fn source_row(&mut self, ui: &mut Ui) {
        use crate::controls::{source_list, source_text, StripEvent};
        let palette = self.palette;
        let source = self.source;
        let mut events = Vec::new();
        field_row(ui, &palette, "Source", |ui| {
            field_combo(ui, "settings-source",
                        source_text(&palette, source.glyph, &source.name), |ui| {
                source_list(ui, &palette, &source.targets, source.scoping.as_deref(),
                            source.mixing, &mut events);
            }).on_hover_text(&source.hover);
        });
        for event in events {
            match event {
                StripEvent::Target(id) => self.actions.push(UiAction::TargetPicked(id)),
                StripEvent::Mix => self.out.mix = true,
                StripEvent::Rescan => self.actions.push(UiAction::RefreshTargets),
                _ => {}
            }
        }
    }

    /// Gain with Auto: the Auto cell, then the gain's rail while it is
    /// set by hand, or the gain auto gain chose while it is on. Turning
    /// auto off hands the gain back where the trace is, as the strip's
    /// `GAIN AUTO` chip does.
    fn gain_row(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        let auto = self.settings.auto_gain;
        let effective = self.effective_gain;
        let text_ids = &mut *self.text_ids;
        let mut gain = (self.settings.gain as f64).ln();
        let (toggled, moved) = field_row(ui, &palette, "Gain", |ui| {
            let toggled = toggle_cell(ui, &palette, "Auto", auto).on_hover_text(
                "Autosize the trace to the screen — gain follows the \
                 signal's\npeak so quiet tracks still fill the display")
                .clicked();
            let mut moved = false;
            if auto {
                // the gain auto gain chose, at the column's right end
                let column = ui.max_rect();
                ui.painter().text(pos2(column.right(), column.center().y),
                    egui::Align2::RIGHT_CENTER,
                    (crate::controls::GAIN.display)(effective as f64),
                    crate::controls::data_font(), palette.ink_2);
            } else {
                // the rail is logarithmic, as the chip's wheel is
                moved = field_rail(ui, &palette, &mut gain,
                    Rail::new(crate::protocol::GAIN_MIN.ln(),
                              crate::protocol::GAIN_MAX.ln()),
                    |v| (crate::controls::GAIN.display)(v.exp()),
                    |s| crate::controls::parse_plain(s)
                        .filter(|v| *v > 0.0).map(f64::ln), text_ids)
                    .on_hover_text(crate::controls::GAIN.tooltip)
                    .changed();
            }
            (toggled, moved)
        });
        if toggled {
            self.settings.auto_gain = !auto;
            if auto {
                // hand control back at the gain the trace is at now, so
                // the picture does not jump
                self.settings.gain = effective.clamp(
                    crate::protocol::GAIN_MIN as f32,
                    crate::protocol::GAIN_MAX as f32);
            }
            self.actions.push(UiAction::SignalTuning);
        } else if moved {
            self.settings.gain = (gain.exp() as f32).clamp(
                crate::protocol::GAIN_MIN as f32, crate::protocol::GAIN_MAX as f32);
            self.actions.push(UiAction::SignalTuning);
        }
    }

    /// WINDOW: the chrome, what is written on the picture, the mini,
    /// and the float over a game where the session can float.
    fn window(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Window");
        // design 3.2: `Controls: auto-hide | always`
        let autohide = usize::from(!self.settings.controls_autohide);
        if let Some(choice) = field_row(ui, &palette, "Controls", |ui| {
            segmented(ui, &palette, &["Auto-hide", "Always"], Some(autohide))
        }) {
            self.settings.controls_autohide = choice == 0;
            self.actions.push(UiAction::SaveSettings);
        }
        field_row(ui, &palette, "Track line", |ui| {
            field_check(ui, &mut self.settings.show_now_playing).on_hover_text(
                "Fade the album art + artist/title onto the picture \
                 when the song\nchanges — for files Phosphor plays \
                 and for the player the beam\nis scoping (MPRIS)");
        });
        field_row(ui, &palette, "Notifications", |ui| {
            field_check(ui, &mut self.settings.track_notifications).on_hover_text(
                "Track notifications: a systemwide toast with the album \
                 art when the song changes —\nfor files Phosphor plays \
                 and for the player the beam is scoping");
        });
        let stats = match (self.settings.show_fps, self.settings.show_fps_detail) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        };
        if let Some(choice) = field_row(ui, &palette, "Stats", |ui| {
            segmented(ui, &palette, &["Off", "FPS", "All"], Some(stats))
        }) {
            self.settings.show_fps = choice > 0;
            self.settings.show_fps_detail = choice > 1;
            self.actions.push(UiAction::SaveSettings);
        }
        let size = crate::chrome::MINI_SIZE_PRESETS.iter()
            .position(|(_, size)| *size == self.settings.mini_size);
        if let Some(choice) = field_row(ui, &palette, "Mini size", |ui| {
            segmented(ui, &palette, &["S", "M", "L", "XL"], size)
        }) {
            self.actions.push(UiAction::MiniSizePreset(
                crate::chrome::MINI_SIZE_PRESETS[choice].1));
            self.actions.push(UiAction::SaveSettings);
        }
        if self.float_available {
            self.float_rows(ui);
        }
    }

    /// Float: its corner, its two insets, its opacity, its backing and
    /// the backing's strength (`ctl float` sets the same).
    fn float_rows(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        const CORNERS: [&str; 4] = ["tl", "tr", "bl", "br"];
        let corner = CORNERS.iter().position(|c| *c == self.settings.float_corner);
        if let Some(choice) = field_row(ui, &palette, "Float corner", |ui| {
            segmented(ui, &palette, &["TL", "TR", "BL", "BR"], corner)
        }) {
            self.settings.float_corner = CORNERS[choice].into();
            self.actions.push(UiAction::FloatTuning { moved: true });
            self.actions.push(UiAction::SaveSettings);
        }
        for (label, which) in [("Inset x", 0), ("Inset y", 1)] {
            let mut inset = if which == 0 { self.settings.float_inset_x }
                            else { self.settings.float_inset_y } as f64;
            let text_ids = &mut *self.text_ids;
            if field_row(ui, &palette, label, |ui| {
                field_rail(ui, &palette, &mut inset, Rail::new(0.0, 400.0).step(1.0),
                           |v| format!("{v:.0}"), crate::controls::parse_plain,
                           text_ids)
            }).changed() {
                let inset = inset.round() as i64;
                if which == 0 {
                    self.settings.float_inset_x = inset;
                } else {
                    self.settings.float_inset_y = inset;
                }
                self.actions.push(UiAction::FloatTuning { moved: true });
            }
        }
        let text_ids = &mut *self.text_ids;
        if field_row(ui, &palette, "Opacity", |ui| {
            field_rail_f32(ui, &palette, &mut self.settings.float_opacity,
                Rail::new(0.4, 1.0).step(0.01), |v| format!("{:.0} %", v * 100.0),
                crate::controls::parse_percent, text_ids)
        }).changed() {
            self.actions.push(UiAction::FloatTuning { moved: false });
        }
        const BACKINGS: [&str; 4] = ["off", "vignette", "solid", "trace"];
        let backing = BACKINGS.iter().position(|b| *b == self.settings.float_backing);
        if let Some(choice) = field_row(ui, &palette, "Backing", |ui| {
            // four cells: the vignette reads "Soft" (a soft-edged dark square)
            segmented(ui, &palette, &["Off", "Soft", "Solid", "Trace"], backing)
        }) {
            self.settings.float_backing = BACKINGS[choice].into();
            self.actions.push(UiAction::FloatTuning { moved: false });
            self.actions.push(UiAction::SaveSettings);
        }
        if self.settings.float_backing != "off" {
            let text_ids = &mut *self.text_ids;
            if field_row(ui, &palette, "Strength", |ui| {
                field_rail_f32(ui, &palette, &mut self.settings.float_backing_strength,
                    Rail::new(0.0, 0.9).step(0.01),
                    |v| format!("{:.0} %", v * 100.0),
                    crate::controls::parse_percent, text_ids)
            }).changed() {
                self.actions.push(UiAction::FloatTuning { moved: false });
            }
        }
    }

    /// ENGINE: who draws the beam, and how hard.
    fn engine(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Engine");
        let cpu = self.settings.renderer == "cairo";
        let renderer_label = RENDERER_CHOICES[usize::from(cpu)].1;
        field_row(ui, &palette, "Renderer", |ui| {
            field_combo(ui, "renderer", renderer_label, |ui| {
                for (id, _, label) in RENDERER_CHOICES {
                    if ui.selectable_label(self.settings.renderer == id, label)
                        .clicked() && self.settings.renderer != id
                    {
                        self.settings.renderer = id.to_string();
                        self.actions.push(UiAction::RendererChanged);
                        self.actions.push(UiAction::SaveSettings);
                    }
                }
            }).on_hover_text(
                "Who draws the beam: the GPU's analytic CRT model \
                 (fast,\nthe intended look) or the cairo software \
                 path (no GPU needed)");
        });
        if !cpu {
            let quality_label = GPU_QUALITY_CHOICES.iter()
                .find(|(v, _, _)| *v == self.settings.gl_supersample)
                .map(|(_, closed, _)| *closed)
                .unwrap_or("Standard");
            field_row(ui, &palette, "GPU quality", |ui| {
                field_combo(ui, "gpu-quality", quality_label, |ui| {
                    for (value, _, label) in GPU_QUALITY_CHOICES {
                        if ui.selectable_label(
                            self.settings.gl_supersample == value, label).clicked()
                        {
                            self.settings.gl_supersample = value;
                            self.actions.push(UiAction::RendererChanged);
                            self.actions.push(UiAction::SaveSettings);
                        }
                    }
                }).on_hover_text(
                    "Supersampling — the beam is rendered larger and \
                     scaled\ndown: smoother edges, more GPU work");
            });
        } else {
            // nearest-value match, v3's quirk (§3.2 cairo_resolution)
            let nearest = *CPU_RESOLUTION_CHOICES.iter()
                .min_by(|a, b| {
                    (a.0 - self.settings.cairo_resolution).abs()
                        .total_cmp(&(b.0 - self.settings.cairo_resolution).abs())
                })
                .unwrap();
            field_row(ui, &palette, "CPU resolution", |ui| {
                field_combo(ui, "cpu-resolution", nearest.1, |ui| {
                    for (value, label) in CPU_RESOLUTION_CHOICES {
                        if ui.selectable_label(nearest.0 == value, label).clicked() {
                            self.settings.cairo_resolution = value;
                            self.actions.push(UiAction::RendererChanged);
                            self.actions.push(UiAction::SaveSettings);
                        }
                    }
                }).on_hover_text(
                    "CPU render scale — lower is faster on big windows;\n\
                     the beam math is identical, only the canvas shrinks");
            });
        }
        let fps_label = |fps: i64| match fps {
            0 => "Monitor".to_string(),
            fps if fps < 0 => "Uncapped".to_string(),
            fps => fps.to_string(),
        };
        field_row(ui, &palette, "Max FPS", |ui| {
            field_combo(ui, "max-fps", fps_label(self.settings.max_fps), |ui| {
                for preset in MAX_FPS_PRESETS {
                    if ui.selectable_label(self.settings.max_fps == preset,
                                           fps_label(preset)).clicked()
                    {
                        self.settings.max_fps = preset;
                        self.actions.push(UiAction::SaveSettings);
                    }
                }
            }).on_hover_text(
                "Frame rate cap — Monitor follows the display's refresh \
                 rate.\nOn Wayland the display is the ceiling: a window is \
                 shown once per refresh,\nso a higher cap shows no more \
                 frames.");
        });
    }

    /// The glass tint, remembered for each UI style; shown only while
    /// the glass is on.
    fn glass_tint(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        let style = self.settings.ui_style.clone();
        let mut tint = *self.settings.glass_tints.get(&style)
            .unwrap_or(&self.settings.glass_tint);
        let text_ids = &mut *self.text_ids;
        if field_row(ui, &palette, "Glass tint", |ui| {
            field_rail_f32(ui, &palette, &mut tint,
                Rail::new(0.0, 0.95).step(0.01),
                percent, crate::controls::parse_percent, text_ids)
                .on_hover_text(
                    "How dark the glass smokes the desktop behind the \
                     scope —\nfully clear on the left, nearly opaque on \
                     the right.\nRemembered separately for each UI style.")
        }).changed() {
            self.settings.glass_tints.insert(style, tint);
            self.actions.push(UiAction::RenderTuning);
        }
    }

    /// Theme: the palettes, each with its ground and accent chips, the
    /// current one's chips inside the combo.
    fn theme_row(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        // The v3 aero-coupling law retires with the old style set —
        // glass is now a fully manual toggle usable with any theme (a
        // deliberate v4 divergence, recorded in PARITY.md).
        let current_style = self.settings.ui_style.clone();
        let current = crate::theme::palette(&current_style);
        field_row(ui, &palette, "Theme", |ui| {
            let combo = field_combo(ui, "theme", swatched(current.label, CHIPS + 6.0),
                                    |ui| {
                for choice in crate::theme::PALETTES {
                    // swatch row: ground + accent chips make the
                    // difference visible BEFORE committing
                    ui.horizontal(|ui| {
                        let (chips, _) = ui.allocate_exact_size(
                            vec2(CHIPS, SWATCH), Sense::hover());
                        theme_chips(ui, &palette, &choice, chips.min);
                        if ui.selectable_label(current_style == choice.id,
                                               choice.label).clicked()
                            && current_style != choice.id
                        {
                            self.settings.ui_style = choice.id.to_string();
                            self.actions.push(UiAction::RenderTuning);
                            self.actions.push(UiAction::SaveSettings);
                        }
                    });
                }
            });
            theme_chips(ui, &palette, &current,
                        pos2(combo.rect.left() + 6.0,
                             combo.rect.center().y - SWATCH / 2.0));
        });
    }

    /// The Custom beam's block: undo and redo on its head row, then the
    /// colours with + and −, the cycle's gradient at the control
    /// column's full width, Advance and Transition.
    fn custom_block(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        // Up to three beam colors (v4.1): one is the static custom
        // color, two or three cycle on the transition timer. A removed
        // slot keeps its pick — re-adding remembers.
        let count = self.settings.beam_cycle_count.clamp(1, 3);
        let mut retune = false;
        let mut save = false;
        let (can_undo, can_redo) = (self.can_undo, self.can_redo);
        field_row(ui, &palette, "Custom beam", |ui| {
            ui.add_enabled_ui(can_undo, |ui| {
                if icon_button(ui, &palette, icon::ARROW_COUNTER_CLOCKWISE, false,
                               "Undo the last appearance change (5 remembered)")
                    .clicked() {
                    self.out.undo = true;
                }
            });
            ui.add_enabled_ui(can_redo, |ui| {
                if icon_button(ui, &palette, icon::ARROW_CLOCKWISE, false,
                               "Redo the undone appearance change").clicked() {
                    self.out.redo = true;
                }
            });
        });
        // the BEFORE state — banked by the shell iff this frame changed
        // anything (undo/redo, 5 gestures deep)
        let before = AppearanceState::of(self.settings);
        field_row(ui, &palette, if count == 1 { "Colour" } else { "Colours" }, |ui| {
            let slots = [&mut self.settings.custom_beam_color,
                         &mut self.settings.custom_beam_color_2,
                         &mut self.settings.custom_beam_color_3];
            for slot in slots.into_iter().take(count as usize) {
                if ui.color_edit_button_rgb(slot).changed() {
                    retune = true;
                }
            }
            if count < 3 && icon_button(ui, &palette, icon::PLUS, false,
                if count == 1 {
                    "Add a second color — the beam cycles between your colors"
                } else {
                    "Add a third color to the cycle"
                }).clicked()
            {
                self.settings.beam_cycle_count = count + 1;
                retune = true;
                save = true;
            }
            if count > 1 && icon_button(ui, &palette, icon::MINUS, false,
                "Drop the last color — its pick is remembered").clicked()
            {
                self.settings.beam_cycle_count = count - 1;
                retune = true;
                save = true;
            }
        });
        if self.settings.beam_cycle_count > 1 {
            self.cycle_rows(ui, &mut retune, &mut save);
        }
        if retune {
            self.actions.push(UiAction::RenderTuning);
        }
        if save {
            self.actions.push(UiAction::SaveSettings);
        }
        if retune || save {
            self.out.appearance_before = Some(before);
        }
    }

    /// The colour cycle: its gradient, how it advances, how long a leg.
    fn cycle_rows(&mut self, ui: &mut Ui, retune: &mut bool, save: &mut bool) {
        let palette = self.palette;
        // the ring, previewed: a slim gradient strip sampling the whole
        // cycle start→wrap, the journey the beam will take, visible
        // before it takes it (it live-updates as swatches change)
        let (row, _) = ui.allocate_exact_size(vec2(FIELD_WIDTH, 8.0),
                                              Sense::hover());
        let strip = Rect::from_min_size(
            pos2(row.left() + LABEL_WIDTH + COLUMN_GAP, row.top() + 1.0),
            vec2(CONTROL_WIDTH, 6.0));
        if ui.is_rect_visible(strip) {
            let painter = ui.painter();
            let steps = 48;
            let ring = self.settings.beam_cycle_count as f64;
            for index in 0..steps {
                let fraction = index as f32 / steps as f32;
                let color = crate::render::cycle_beam_color_phase(
                    self.settings, fraction as f64 * ring);
                let x0 = strip.min.x + strip.width() * fraction;
                let x1 = strip.min.x
                    + strip.width() * (index + 1) as f32 / steps as f32;
                painter.rect_filled(
                    Rect::from_min_max(pos2(x0, strip.min.y), pos2(x1, strip.max.y)),
                    0.0,
                    Color32::from_rgb((color[0] * 255.0) as u8,
                                      (color[1] * 255.0) as u8,
                                      (color[2] * 255.0) as u8));
            }
            painter.rect_stroke(strip, 0.0, Stroke::new(1.0, palette.line_strong),
                                egui::StrokeKind::Inside);
        }
        // how the ring advances: continuously on a timer, or one step
        // per song ("just want 1 color change per song" — Ben's spec).
        // Switching INTO timer mode with a sub-1 s leg re-arms the
        // photosensitivity prompt.
        let track_mode = self.settings.beam_cycle_mode == "track";
        field_row(ui, &palette, "Advance", |ui| {
            field_combo(ui, "beam-cycle-advance",
                        if track_mode { "Every song" } else { "On a timer" }, |ui| {
                if ui.selectable_label(!track_mode, "On a timer").clicked()
                    && track_mode
                {
                    self.settings.beam_cycle_mode = "timer".into();
                    if self.settings.beam_cycle_seconds < 1.0
                        && !self.settings.epilepsy_acknowledged
                    {
                        *self.epilepsy_prompt =
                            Some(self.settings.beam_cycle_seconds);
                        self.settings.beam_cycle_seconds = 1.0;
                    }
                    *retune = true;
                    *save = true;
                }
                if ui.selectable_label(track_mode, "Every song").clicked()
                    && !track_mode
                {
                    self.settings.beam_cycle_mode = "track".into();
                    *retune = true;
                    *save = true;
                }
            }).on_hover_text(
                "On a timer: colors crossfade continuously. Every song: \
                 one color step per track change (yours or the scoped \
                 player's).");
        });
        field_row(ui, &palette, "Transition", |ui| {
            let mut seconds = self.settings.beam_cycle_seconds;
            ui.spacing_mut().interact_size.x = 72.0;
            let response = ui.add(egui::DragValue::new(&mut seconds)
                .range(0.1..=60.0).speed(0.05).max_decimals(2).suffix(" s"));
            if response.has_focus() {
                // focus-trap law: every text-capable widget registers
                // (BUGLOG standing laws)
                self.text_ids.insert(response.id);
            }
            if response.on_hover_text("Seconds per color→color leg. Under \
                                       1 s asks for a photosensitivity \
                                       confirmation.").changed()
            {
                if seconds < 1.0 && !self.settings.epilepsy_acknowledged
                    && self.settings.beam_cycle_mode != "track"
                {
                    // pin at 1 s until the prompt is answered. Track mode
                    // is exempt: one fade per song is not a strobe (the
                    // timer-mode switch re-checks).
                    *self.epilepsy_prompt = Some(f64::max(seconds, 0.1));
                    self.settings.beam_cycle_seconds = 1.0;
                } else {
                    self.settings.beam_cycle_seconds = seconds.clamp(0.1, 60.0);
                }
                *retune = true;
                *save = true;
            }
        });
    }

    /// The kit: which, whether, and the editor.
    fn kit(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        let selected = self.settings.kit_path.clone();
        let selected_name = selected.as_deref()
            .and_then(|p| std::path::Path::new(p).file_stem()
                      .map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| "—".into());
        let kits = self.kits;
        field_row(ui, &palette, "Kit", |ui| {
            field_combo(ui, "kit", selected_name, |ui| {
                for kit in kits {
                    let name = kit.file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let is_selected = selected.as_deref()
                        == Some(kit.to_string_lossy().as_ref());
                    // hover = the kit's card: author + each stage's op
                    // explained (Ben: "the options inside should tell you
                    // more about what they do"). Loaded lazily — only the
                    // hovered row reads its ~300-byte file.
                    let row = ui.selectable_label(is_selected, name)
                        .on_hover_ui(|ui| kit_card(ui, kit));
                    if row.clicked() {
                        self.settings.kit_path =
                            Some(kit.to_string_lossy().to_string());
                        self.actions.push(UiAction::KitChanged);
                    }
                }
            }).on_hover_text(
                "A .phoskit transform chain bent into whatever plays — \
                 rotate, widen, ring-mod, delay… Friends send these; \
                 drop one on the window to import it. Hover a kit for \
                 what's inside.");
        });
        if field_row(ui, &palette, "Apply kit", |ui| {
            field_check(ui, &mut self.settings.kit_enabled).on_hover_text(
                "Run the chosen kit's ops on the signal before every \
                 display mode — the figure, the goniometer, the \
                 tunnel, all of it")
        }).changed() {
            self.actions.push(UiAction::KitChanged);
        }
        if field_row(ui, &palette, "", |ui| {
            bevel_text(ui, &palette, "Kit editor…",
                       "Build or tweak a chain live and save it as a \
                        .phoskit postcard")
        }).clicked() {
            self.actions.push(UiAction::OpenKitEditor);
        }
    }

}

/// A palette's ground and accent, two 12 px chips from `at`.
fn theme_chips(ui: &Ui, palette: &Palette, choice: &Palette, at: egui::Pos2) {
    let painter = ui.painter();
    let ground = Rect::from_min_size(at, vec2(SWATCH, SWATCH));
    let accent = Rect::from_min_size(at + vec2(SWATCH + 2.0, 0.0),
                                     vec2(SWATCH, SWATCH));
    for (rect, fill) in [(ground, choice.plane), (accent, choice.accent)] {
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, palette.line_strong),
                            egui::StrokeKind::Inside);
    }
}

/// The hover card of a kit in the list: its name, author and stages.
fn kit_card(ui: &mut Ui, kit: &std::path::Path) {
    match phosphor_proto::phoskit::load(kit) {
        Ok(loaded) => {
            ui.label(egui::RichText::new(format!(
                "{} — by {}", loaded.name, loaded.author)).strong());
            for (op, _) in &loaded.stages {
                ui.label(format!("{op} — {}",
                    phosphor_proto::phoskit::op_description(op)));
            }
        }
        Err(error) => {
            ui.label(format!("unreadable: {error}"));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn context() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::shell::phosphor_fonts());
        crate::theme::palette("blossom-dark").apply(&ctx, 255);
        ctx
    }

    pub(crate) fn input(width: f32, height: f32) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO,
                                                  vec2(width, height))),
            ..Default::default()
        }
    }

    /// A piece of painted text: where it lands, its clip, its glyphs.
    #[derive(Debug)]
    pub(crate) struct Painted {
        pub rect: Rect,
        pub clip: Rect,
        pub text: String,
        pub elided: bool,
    }

    pub(crate) fn painted_text(output: &egui::FullOutput) -> Vec<Painted> {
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

    /// What senses a click or a drag inside `area`, on any layer.
    pub(crate) fn controls_in(ctx: &egui::Context, area: Rect)
                              -> Vec<egui::WidgetRect> {
        ctx.viewport(|viewport| viewport.this_pass.widgets.layers()
            .flat_map(|(_, widgets)| widgets.iter())
            // the drawer's own area senses a click (it keeps the press
            // from the scope under it); it is not one of its controls
            .filter(|w| area.contains_rect(w.rect) && w.rect != area
                && (w.sense.senses_click() || w.sense.senses_drag()))
            .cloned().collect())
    }

    pub(crate) fn overlap(a: Rect, b: Rect) -> bool {
        let both = a.intersect(b);
        both.width() > 0.01 && both.height() > 0.01
    }

    /// One frame of the window with the settings drawer open over
    /// `settings`: (the drawer's rect, the scope's rect, the output).
    pub(crate) struct Frame {
        pub drawer: Rect,
        pub controls: Vec<egui::WidgetRect>,
        pub output: egui::FullOutput,
        pub out: DrawerOut,
        pub actions: Vec<UiAction>,
        /// the scope's rect under the drawer (the central panel's)
        pub scope: Rect,
    }

    /// The gain auto gain has chosen in these tests.
    pub(crate) const EFFECTIVE: f32 = 2.5;

    pub(crate) fn settings_frame(ctx: &egui::Context, raw: egui::RawInput,
                                 settings: &mut Settings) -> Frame {
        settings_frame_on(ctx, raw, settings, true)
    }

    /// `float`: the session can float (the float rows apply).
    pub(crate) fn settings_frame_on(ctx: &egui::Context, raw: egui::RawInput,
                                    settings: &mut Settings, float: bool)
                                    -> Frame {
        let mut ids = HashSet::new();
        let mut prompt = None;
        let kits = [PathBuf::from("/kits/rotate.phoskit")];
        let source = test_source();
        let mut view = SettingsView {
            settings, palette: crate::theme::palette("blossom-dark"),
            actions: Vec::new(), text_ids: &mut ids,
            epilepsy_prompt: &mut prompt, can_undo: true, can_redo: false,
            kits: &kits, effective_gain: EFFECTIVE, float_available: float,
            source: &source,
            out: DrawerOut::default(),
        };
        let mut scope = Rect::NOTHING;
        let output = ctx.run(raw, |ctx| {
            let window = ctx.content_rect();
            let sheet = Sheet {
                rect: drawer_rect(window, Side::Right, DRAWER_WIDTH, None, 1.0),
                side: Side::Right, fill: view.palette.surface,
            };
            settings_drawer(ctx, &mut view, sheet);
            egui::CentralPanel::default().frame(egui::Frame::NONE)
                .show(ctx, |ui| scope = ui.max_rect());
        });
        let drawer = ctx.memory(|memory| memory.area_rect(Id::new("settings")))
            .expect("the settings drawer is an area over the scope");
        Frame {
            drawer, scope, controls: controls_in(ctx, drawer), output,
            out: std::mem::take(&mut view.out),
            actions: std::mem::take(&mut view.actions),
        }
    }

    /// Three passes of the same input, the last kept.
    pub(crate) fn settled_settings(ctx: &egui::Context, raw: egui::RawInput,
                                   settings: &mut Settings) -> Frame {
        settled_on(ctx, raw, settings, true)
    }

    pub(crate) fn settled_on(ctx: &egui::Context, raw: egui::RawInput,
                             settings: &mut Settings, float: bool) -> Frame {
        for _ in 0..2 {
            let _ = settings_frame_on(ctx, raw.clone(), settings, float);
        }
        settings_frame_on(ctx, raw, settings, float)
    }

    /// Settings that show every row: the Custom beam cycling three
    /// colours, glass on, the grid on, a vignette behind the float.
    pub(crate) fn every_row() -> Settings {
        Settings {
            theme_name: "Custom".into(),
            beam_cycle_count: 3,
            scope_glass: true,
            grid_enabled: true,
            float_backing: "vignette".into(),
            ..Settings::default()
        }
    }

    /// The labels painted at the label column's x, top to bottom.
    pub(crate) fn labels(frame: &Frame) -> Vec<(String, Rect)> {
        let left = frame.drawer.left() + body_inset(frame.drawer.width());
        let mut found: Vec<_> = painted_text(&frame.output).into_iter()
            .filter(|t| (t.rect.left() - left).abs() < 0.5
                && frame.drawer.contains_rect(t.rect)
                && t.rect.top() > frame.drawer.top() + HEAD_HEIGHT)
            .map(|t| (t.text, t.rect)).collect();
        found.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        found
    }

    /// The design's rows, in the design's order, for `every_row` on a
    /// session that can float, the GPU renderer.
    const LOOK: [&str; 11] = ["Beam", "Custom beam", "Colours", "Advance",
        "Transition", "Theme", "Glass", "Glass tint", "Grid", "Grid colour",
        "Black ground"];
    const SIGNAL: [&str; 9] = ["Source", "Gain", "Glow", "Beam energy", "Focus", "Detail",
        "Kit", "Apply kit", ""];
    const WINDOW: [&str; 11] = ["Controls", "Track line", "Notifications", "Stats",
        "Mini size", "Float corner", "Inset x", "Inset y", "Opacity", "Backing",
        "Strength"];
    const ENGINE: [&str; 3] = ["Renderer", "GPU quality", "Max FPS"];

    /// Item 29: every control in the drawer starts at the control
    /// column's x, 12 + 112 + 8 = 132 px in, ends inside it at 308, is
    /// 28 high, and every combo fills the column, 176 wide.
    #[test]
    fn every_field_row_starts_its_control_at_one_x() {
        let ctx = context();
        let mut settings = every_row();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        assert_eq!(frame.drawer.width(), DRAWER_WIDTH, "the drawer is 320 wide");
        let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
        assert_eq!(column - frame.drawer.left(), 132.0);
        // the foot's two links are no field rows
        let links = [Id::new(("settings-foot", 1)), Id::new(("settings-foot", 3))];
        let rows: Vec<_> = frame.controls.iter()
            .filter(|w| w.rect.top() >= frame.drawer.top() + HEAD_HEIGHT
                    && !links.contains(&w.id))
            .collect();
        assert!(rows.len() >= 30, "the rows are laid out: {}", rows.len());
        let mut lefts: std::collections::BTreeMap<i32, f32> = Default::default();
        for widget in &rows {
            assert_eq!(widget.rect.height(), CONTROL, "28 high: {:?}", widget.rect);
            assert!(widget.rect.left() >= column - 0.01
                    && widget.rect.right() <= column + CONTROL_WIDTH + 0.01,
                    "inside the control column: {:?}", widget.rect);
            let left = lefts.entry(widget.rect.top().round() as i32)
                .or_insert(f32::MAX);
            *left = left.min(widget.rect.left());
        }
        for (top, left) in &lefts {
            assert_eq!(*left, column, "the row at {top} starts at one x");
        }
        // Beam, Advance, Theme, Source, Detail, Kit, Renderer, GPU
        // quality, Max FPS
        let combos = rows.iter()
            .filter(|w| (w.rect.width() - CONTROL_WIDTH).abs() < 0.01).count();
        assert_eq!(combos, 9, "every combo fills the column");
        for widget in &rows {
            for other in rows.iter().filter(|o| o.id != widget.id) {
                assert!(!overlap(widget.rect, other.rect),
                        "two controls on one pixel: {:?} {:?}",
                        widget.rect, other.rect);
            }
        }
    }

    /// Item 29: every field label lies in the label column, 12 px in and
    /// at most 112 wide, whole; and nothing painted in the drawer is cut
    /// by its clip.
    #[test]
    fn labels_sit_in_the_label_column_whole() {
        let ctx = context();
        let mut settings = every_row();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let label_left = frame.drawer.left() + INSET;
        let texts = painted_text(&frame.output);
        for name in LOOK.iter().chain(&SIGNAL).chain(&WINDOW).chain(&ENGINE)
            .filter(|name| !name.is_empty())
        {
            let label = texts.iter().find(|t| t.text == *name
                    && (t.rect.left() - label_left).abs() < 0.5)
                .unwrap_or_else(|| panic!("the label `{name}` at x {label_left}"));
            assert!(label.rect.right() <= label_left + LABEL_WIDTH + 0.01,
                    "`{name}` inside 112 px: {:?}", label.rect);
            assert!(!label.elided, "`{name}` whole");
        }
        for text in texts.iter().filter(|t| frame.drawer.contains_rect(t.rect)) {
            assert!(text.clip.expand(0.5).contains_rect(text.rect),
                    "`{}` cut by its clip: {:?} in {:?}", text.text, text.rect,
                    text.clip);
            assert!(!text.elided || text.text.ends_with('…'), "`{}`", text.text);
        }
        // every segmented cell reads whole
        for cell in ["Auto-hide", "Always", "Off", "FPS", "All", "XL", "TL", "BR",
                     "Soft", "Solid", "Trace", "Auto"] {
            assert!(texts.iter().any(|t| t.text == cell && !t.elided),
                    "the cell `{cell}` whole");
        }
    }

    /// Items 19 and 29: a slider is the rail then its value box, the
    /// rail starting at the column and the value ending at its right
    /// edge; Gain's rail starts after its Auto cell.
    #[test]
    fn a_slider_fills_the_control_column() {
        let ctx = context();
        let mut settings = every_row();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
        let value_beside = |rail: &egui::WidgetRect| {
            let value = frame.controls.iter()
                .find(|w| w.rect.top() == rail.rect.top()
                      && w.rect.left() > rail.rect.right())
                .expect("the value box beside the rail");
            assert_eq!(value.rect.right(), column + CONTROL_WIDTH,
                       "{:?} beside {:?}", value.rect, rail.rect);
            assert_eq!(value.rect.width(), VALUE_WIDTH);
        };
        let rail_width = CONTROL_WIDTH - ITEM_GAP - VALUE_WIDTH;
        let rails: Vec<_> = frame.controls.iter()
            .filter(|w| (w.rect.width() - rail_width).abs() < 0.01).collect();
        // Glass tint, Glow, Beam energy, Focus, Inset x, Inset y,
        // Opacity, Strength
        assert_eq!(rails.len(), 8);
        for rail in rails {
            assert_eq!(rail.rect.left(), column);
            value_beside(rail);
        }
        let gain_row = labels(&frame).into_iter().find(|(t, _)| t == "Gain")
            .expect("the Gain row").1;
        let gain = frame.controls.iter()
            .find(|w| (w.rect.center().y - gain_row.center().y).abs() < 1.0
                  && (w.rect.width() - (rail_width - 44.0 - ITEM_GAP)).abs() < 0.01)
            .expect("Gain's rail, after the 44 px Auto cell");
        assert_eq!(gain.rect.left(), column + 44.0 + ITEM_GAP);
        value_beside(gain);
    }

    /// Every rect painted (filled or framed), and the clip it is cut by.
    pub(crate) fn painted_rects(output: &egui::FullOutput) -> Vec<(Rect, Rect)> {
        fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<(Rect, Rect)>) {
            match shape {
                egui::Shape::Rect(rect) => out.push((rect.rect, clip)),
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

    /// Item 29: field rows lie 28 apart inside a section, label centre
    /// to label centre (the first pass had them 32 apart).
    #[test]
    fn field_rows_lie_28_apart() {
        let ctx = context();
        let mut settings = Settings::default();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let found = labels(&frame);
        let centre = |name: &str| found.iter().find(|(t, _)| t == name)
            .unwrap_or_else(|| panic!("the row `{name}`")).1.center().y;
        for section in [&["Gain", "Glow", "Beam energy", "Focus", "Detail", "Kit"][..],
                        &["Controls", "Track line", "Notifications", "Stats",
                          "Mini size"][..]] {
            for pair in section.windows(2) {
                assert_eq!(centre(pair[1]) - centre(pair[0]), CONTROL,
                           "{pair:?} lie 28 apart");
            }
        }
    }

    /// Item 29: a toggle's box starts at the control column's x, as
    /// every other control does (egui's own checkbox put it 4 px in).
    #[test]
    fn a_toggle_box_starts_at_the_control_column() {
        let ctx = context();
        let mut settings = every_row();
        settings.show_now_playing = true;
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
        let rects = painted_rects(&frame.output);
        for name in ["Glass", "Grid", "Black ground", "Track line", "Notifications"] {
            let row = labels(&frame).into_iter().find(|(t, _)| t == name)
                .unwrap_or_else(|| panic!("the row `{name}`")).1;
            let found = rects.iter().find(|(r, _)| (r.center().y - row.center().y).abs() < 1.0
                    && (r.width() - r.height()).abs() < 0.01
                    && (12.0..=20.0).contains(&r.width()))
                .unwrap_or_else(|| panic!("`{name}`'s box"));
            assert_eq!(found.0.left(), column, "`{name}`'s box at the column: {:?}",
                       found.0);
        }
    }

    /// Item 29: every percent reads one way, `30 %`, never `5%`.
    #[test]
    fn every_percent_reads_one_way() {
        let ctx = context();
        let mut settings = every_row();
        settings.glass_tint = 0.05;
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let texts = painted_text(&frame.output);
        assert!(texts.iter().any(|t| t.text == "5 %"), "the glass tint reads `5 %`");
        for text in texts.iter().filter(|t| frame.drawer.contains_rect(t.rect)) {
            let glued = text.text.char_indices().any(|(at, c)| c == '%' && at > 0
                && text.text[..at].ends_with(|d: char| d.is_ascii_digit()));
            assert!(!glued, "`{}` glues its percent to the number", text.text);
        }
    }

    /// Item 29: a combo's closed text fits the 176 px control whole, for
    /// every choice of every combo in ENGINE and Detail.
    #[test]
    fn closed_combos_read_whole() {
        let ctx = context();
        let mut cases: Vec<Settings> = Vec::new();
        for value in GPU_QUALITY_CHOICES.map(|choice| choice.0) {
            cases.push(Settings { gl_supersample: value, ..Settings::default() });
        }
        for value in CPU_RESOLUTION_CHOICES.map(|choice| choice.0) {
            cases.push(Settings { renderer: "cairo".into(), cairo_resolution: value,
                                  ..Settings::default() });
        }
        for value in SCOPE_RATE_CHOICES.map(|choice| choice.0) {
            cases.push(Settings { scope_sample_rate: value, ..Settings::default() });
        }
        for mut settings in cases {
            let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
            let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
            for text in painted_text(&frame.output).iter()
                .filter(|t| frame.drawer.contains_rect(t.rect) && t.rect.left() >= column)
            {
                assert!(!text.elided, "`{}` is cut in its control", text.text);
            }
        }
    }

    /// Item 29: when the drawer scrolls, its bar lies in the right
    /// margin, at least 4 px clear of every control, at every width
    /// (the first pass drew it on the control column's right border).
    #[test]
    fn the_scroll_bar_lies_clear_of_the_controls() {
        for width in [1100.0, 800.0, 520.0, 320.0] {
            let ctx = context();
            let mut settings = every_row();
            let mut raw = input(width, 500.0);
            raw.events.push(egui::Event::PointerMoved(pos2(width - 4.0, 250.0)));
            let mut frame = settings_frame(&ctx, raw.clone(), &mut settings);
            for _ in 0..40 {
                frame = settings_frame(&ctx, raw.clone(), &mut settings);
            }
            let column = frame.drawer.left() + body_inset(frame.drawer.width())
                + LABEL_WIDTH + COLUMN_GAP;
            let right = column + CONTROL_WIDTH;
            // the bar: a rect taller than any row and no wider than the
            // margin, near the controls' right edge or past it
            let beyond: Vec<Rect> = painted_rects(&frame.output).into_iter()
                .map(|(rect, _)| rect)
                .filter(|r| frame.drawer.contains_rect(*r)
                        && r.width() <= INSET && r.height() > CONTROL
                        && r.right() > right - INSET)
                .collect();
            assert!(!beyond.is_empty(), "at {width} the drawer scrolls and shows its bar");
            for rect in beyond {
                assert!(rect.left() >= right + 4.0,
                        "at {width} {rect:?} is within 4 px of the controls' edge {right}");
            }
        }
    }

    /// The head's close button closes the drawer, and a toggle in a
    /// row acts as the old checkbox did.
    #[test]
    fn the_close_button_and_a_toggle_act() {
        let ctx = context();
        let mut settings = every_row();
        let first = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let close = pos2(first.drawer.right() - INSET - CONTROL / 2.0,
                         first.drawer.top() + HEAD_HEIGHT / 2.0);
        let grid_label = labels(&first).into_iter().find(|(t, _)| t == "Grid")
            .expect("the Grid row").1;
        let grid = pos2(first.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP
                        + CONTROL / 2.0, grid_label.center().y);
        let was = settings.grid_enabled;
        let toggled = click(&ctx, grid, &mut settings);
        assert_eq!(settings.grid_enabled, !was, "the Grid toggle flips the grid");
        assert!(toggled.actions.iter().any(|a| matches!(a, UiAction::RenderTuning)));
        assert!(!toggled.out.closed);
        assert!(click(&ctx, close, &mut settings).out.closed, "the close button closes");
    }

    /// A press and a release at `at`, the pointer having come there.
    pub(crate) fn click(ctx: &egui::Context, at: egui::Pos2,
                        settings: &mut Settings) -> Frame {
        let press = |pressed| egui::Event::PointerButton {
            pos: at, button: egui::PointerButton::Primary, pressed,
            modifiers: Default::default(),
        };
        let mut raw = input(1100.0, 1600.0);
        raw.events = vec![egui::Event::PointerMoved(at)];
        let _ = settings_frame(ctx, raw.clone(), settings);
        raw.events = vec![press(true)];
        let _ = settings_frame(ctx, raw.clone(), settings);
        raw.events = vec![press(false)];
        settings_frame(ctx, raw, settings)
    }

    /// Targets as a desk might have them: an output, an app, a mic.
    pub(crate) fn test_source() -> crate::controls::SourceView {
        crate::controls::SourceView {
            glyph: "♪", name: "File".into(), hover: "long.flac".into(),
            targets: vec![
                ("alsa_output.desk.monitor".into(), "OUT · Desk speakers".into()),
                ("app:firefox".into(), "APP · Firefox".into()),
                ("alsa_input.desk".into(), "IN · Desk mic".into()),
            ],
            scoping: None, mixing: false,
        }
    }

    /// F2 of the 4.9 look: at every width Source is SIGNAL's first row
    /// (a narrow strip drops its chip); it opens the chip's own list,
    /// the same heads and rows, and a pick there is the chip's pick.
    #[test]
    fn the_source_row_opens_the_chips_list() {
        for width in [1100.0, 800.0, 520.0, 320.0] {
            let ctx = context();
            let mut settings = Settings::default();
            let frame = settled_settings(&ctx, input(width, 1600.0), &mut settings);
            let found = labels(&frame);
            let signal = found.iter().position(|(t, _)| t == "SIGNAL")
                .expect("the SIGNAL head");
            assert_eq!(found.get(signal + 1).map(|(t, _)| t.as_str()), Some("Source"),
                       "at {width} Source is SIGNAL's first row");
        }
        let ctx = context();
        let mut settings = Settings::default();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let row = labels(&frame).into_iter().find(|(t, _)| t == "Source")
            .expect("the Source row").1;
        let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
        let _ = click(&ctx, pos2(column + 40.0, row.center().y), &mut settings);
        let open = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let texts = painted_text(&open.output);
        for want in ["Outputs", "Applications", "Microphones", "Desk speakers",
                     "Firefox", "Desk mic", "Mix several apps…",
                     "Re-scan devices and apps"] {
            assert!(texts.iter().any(|t| t.text.to_lowercase().ends_with(&want.to_lowercase())),
                    "the open list shows `{want}`");
        }
        assert!(!texts.iter().any(|t| t.text.contains("APP · ")),
                "its rows drop their prefixes, as the chip's do");
        let firefox = texts.iter().find(|t| t.text == "Firefox").expect("Firefox's row").rect;
        let picked = click(&ctx, firefox.center(), &mut settings);
        assert!(picked.actions.iter().any(|a| matches!(a,
                    UiAction::TargetPicked(id) if id == "app:firefox")),
                "a pick in the row's list is the chip's TargetPicked");
    }

    /// Item 30, design 3.10: four sections in the order they are used,
    /// LOOK, SIGNAL, WINDOW, ENGINE, each with its rows in the design's
    /// order and nothing else; the `Pin button` row is gone.
    #[test]
    fn sections_and_rows_follow_design_3_10() {
        let ctx = context();
        let mut settings = every_row();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let found = labels(&frame);
        let heads: Vec<_> = found.iter()
            .filter(|(t, _)| ["LOOK", "SIGNAL", "WINDOW", "ENGINE"].contains(&t.as_str()))
            .map(|(t, _)| t.as_str()).collect();
        assert_eq!(heads, ["LOOK", "SIGNAL", "WINDOW", "ENGINE"]);
        let rows: Vec<_> = found.iter().map(|(t, _)| t.as_str())
            .filter(|t| !t.starts_with("PHOSPHOR")).collect();
        let mut want = vec!["LOOK"];
        want.extend(LOOK);
        want.push("SIGNAL");
        want.extend(SIGNAL.iter().filter(|t| !t.is_empty()));
        want.push("WINDOW");
        want.extend(WINDOW);
        want.push("ENGINE");
        want.extend(ENGINE);
        assert_eq!(rows, want);
        assert!(!painted_text(&frame.output).iter().any(|t| t.text.contains("Pin")),
                "no Pin button row");
    }

    /// Item 30: a row that does not apply is not drawn at all (no
    /// greyed control stands in its place).
    #[test]
    fn rows_that_do_not_apply_are_hidden() {
        let ctx = context();
        let names = |settings: &mut Settings, float: bool| {
            let frame = settled_on(&ctx, input(1100.0, 1600.0), settings, float);
            labels(&frame).into_iter().map(|(t, _)| t).collect::<Vec<_>>()
        };
        let plain = names(&mut Settings {
            theme_name: "P7 Green".into(), scope_glass: false, grid_enabled: true,
            renderer: "cairo".into(), float_backing: "off".into(),
            ..Settings::default()
        }, false);
        for gone in ["Custom beam", "Colours", "Advance", "Transition", "Grid colour",
                     "Glass tint", "GPU quality", "Float corner", "Inset x",
                     "Inset y", "Opacity", "Backing", "Strength"] {
            assert!(!plain.iter().any(|t| t == gone), "`{gone}` hidden: {plain:?}");
        }
        for kept in ["Beam", "Theme", "Glass", "Grid", "Gain", "CPU resolution",
                     "Mini size", "Stats", "Controls"] {
            assert!(plain.iter().any(|t| t == kept), "`{kept}` shown: {plain:?}");
        }
        // one colour: no cycle rows; a vignette: its strength
        let one = names(&mut Settings {
            theme_name: "Custom".into(), beam_cycle_count: 1, grid_enabled: false,
            float_backing: "vignette".into(), ..Settings::default()
        }, true);
        assert!(one.iter().any(|t| t == "Colour") && one.iter().any(|t| t == "Strength"));
        for gone in ["Advance", "Transition", "Grid colour"] {
            assert!(!one.iter().any(|t| t == gone), "`{gone}` hidden: {one:?}");
        }
    }

    /// Item 30, and the readouts of item 27: GAIN, GLOW and BEAM leave
    /// the strip under 900 px; in the drawer they are rows at every
    /// width, and a press on Glow's rail sets the glow.
    #[test]
    fn gain_glow_and_beam_are_in_the_drawer_at_every_width() {
        let ctx = context();
        for width in [1600.0, 1100.0, 800.0, 520.0, 316.0] {
            let mut settings = Settings::default();
            let frame = settled_settings(&ctx, input(width, 1600.0), &mut settings);
            let found = labels(&frame);
            for name in ["Gain", "Glow", "Beam energy"] {
                assert!(found.iter().any(|(t, _)| t == name),
                        "{name} at {width}: {found:?} in {:?}", frame.drawer);
            }
        }
        let mut settings = Settings::default();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let glow = labels(&frame).into_iter().find(|(t, _)| t == "Glow").unwrap().1;
        let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
        // 3/4 of the travel: the rail less half a 10 px handle each end
        let travel = CONTROL_WIDTH - ITEM_GAP - VALUE_WIDTH - 10.0;
        let at = pos2(column + 5.0 + 0.75 * travel, glow.center().y);
        let pressed = click(&ctx, at, &mut settings);
        assert!((settings.persistence - 0.735).abs() < 0.011,
                "glow {}", settings.persistence);
        assert!(pressed.actions.iter().any(|a| matches!(a, UiAction::RenderTuning)));
    }

    /// Item 30: Gain's Auto cell. While auto gain is on the gain shows
    /// as auto gain chose it and no rail; a click on Auto hands the gain
    /// back at that value, as the strip's `GAIN AUTO` chip does.
    #[test]
    fn auto_hands_the_gain_back_where_the_trace_is() {
        let ctx = context();
        let mut settings = Settings { auto_gain: true, gain: 1.0, ..Settings::default() };
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let gain = labels(&frame).into_iter().find(|(t, _)| t == "Gain").unwrap().1;
        let row: Vec<_> = frame.controls.iter()
            .filter(|w| (w.rect.center().y - gain.center().y).abs() < 1.0).collect();
        assert_eq!(row.len(), 1, "the Auto cell alone, no rail");
        assert!(painted_text(&frame.output).iter().any(|t| t.text == "×2.50"));
        let pressed = click(&ctx, row[0].rect.center(), &mut settings);
        assert!(!settings.auto_gain);
        assert_eq!(settings.gain, EFFECTIVE);
        assert!(pressed.actions.iter().any(|a| matches!(a, UiAction::SignalTuning)));
    }

    /// Item 30, design 3.10: the foot names the version in the label
    /// style, 12 px below the last row.
    #[test]
    fn the_foot_reads_the_version_12_px_under_the_last_row() {
        let ctx = context();
        let mut settings = every_row();
        let frame = settled_settings(&ctx, input(1100.0, 1600.0), &mut settings);
        let texts = painted_text(&frame.output);
        let want = format!("PHOSPHOR {} · ", env!("CARGO_PKG_VERSION"));
        let foot = texts.iter().find(|t| t.text == want).expect("the foot");
        assert_eq!(foot.rect.left(), frame.drawer.left() + INSET);
        let mut line: Vec<_> = texts.iter()
            .filter(|t| (t.rect.top() - foot.rect.top()).abs() < 0.5).collect();
        line.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
        let read: String = line.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(read, format!("PHOSPHOR {} · MANUAL · KEYS ?",
                                 env!("CARGO_PKG_VERSION")));
        assert_eq!(read, foot_text().to_uppercase());
        // the rows above the foot (the foot's own links lie on it)
        let last = frame.controls.iter().map(|w| w.rect.bottom())
            .filter(|b| *b < foot.rect.top())
            .fold(f32::MIN, f32::max);
        assert!((foot.rect.top() - last - FOOT_GAP).abs() < 0.5,
                "12 under the last row: {} {last}", foot.rect.top());
        assert!(foot.rect.height() < 16.0, "label style, 11 px: {:?}", foot.rect);
    }

    /// F3 of the 4.9 look: the foot's `manual` and `keys ?` are links,
    /// each a click target at least `FOOT_HIT` tall with a pointing
    /// hand, at the widest drawer and the narrowest; the version is not.
    #[test]
    fn the_foot_links_open_the_manual_and_the_keys_card() {
        for width in [1100.0, 320.0] {
            let ctx = context();
            let mut settings = every_row();
            let frame = settled_settings(&ctx, input(width, 1600.0), &mut settings);
            let texts = painted_text(&frame.output);
            let find = |want: &str| texts.iter().find(|t| t.text == want)
                .unwrap_or_else(|| panic!("`{want}` at {width}")).rect;
            let (manual, keys) = (find("MANUAL"), find("KEYS ?"));
            assert!(keys.right() <= frame.drawer.right() - INSET,
                    "the foot fits at {width}: {keys:?}");
            let click = |at: egui::Pos2, settings: &mut Settings| {
                let mut raw = input(width, 1600.0);
                raw.events = vec![egui::Event::PointerMoved(at)];
                let hovered = settings_frame(&ctx, raw.clone(), settings);
                for pressed in [true, false] {
                    raw.events = vec![egui::Event::PointerButton {
                        pos: at, button: egui::PointerButton::Primary, pressed,
                        modifiers: Default::default(),
                    }];
                    let frame = settings_frame(&ctx, raw.clone(), settings);
                    if !pressed {
                        return (frame.out.manual, frame.out.keys,
                                hovered.output.platform_output.cursor_icon);
                    }
                }
                unreachable!()
            };
            let reach = FOOT_HIT / 2.0 - 1.0;
            for dy in [-reach, 0.0, reach] {
                let (m, k, cursor) = click(manual.center() + vec2(0.0, dy), &mut settings);
                assert_eq!((m, k), (true, false), "manual at {width}, dy {dy}");
                assert_eq!(cursor, egui::CursorIcon::PointingHand);
                let (m, k, cursor) = click(keys.center() + vec2(0.0, dy), &mut settings);
                assert_eq!((m, k), (false, true), "keys at {width}, dy {dy}");
                assert_eq!(cursor, egui::CursorIcon::PointingHand);
            }
            let version = pos2(frame.drawer.left() + INSET + 8.0, manual.center().y);
            assert!(!click(version, &mut settings).0, "the version is no link");
        }
    }

    /// One pass of the window with the drawers asked for, over a central
    /// panel standing for the scope.
    pub(crate) struct Drawers {
        pub scope: Rect,
        pub settings: Option<Rect>,
        pub playlist: Option<Rect>,
        pub output: egui::FullOutput,
        pub out: PlaylistOut,
    }

    /// The local deck's card width in `window`, as the shell asks it.
    fn deck_width_in(window: Rect) -> f32 {
        crate::controls::deck_width(
            crate::controls::SizeClass::of(window.width(), window.height()), true)
            .min(window.width())
    }

    pub(crate) fn drawers_frame(ctx: &egui::Context, raw: egui::RawInput,
                                settings_open: bool,
                                playlist: Option<&PlaylistModel>, rail: bool)
                                -> Drawers {
        let mut settings = Settings::default();
        let mut ids = HashSet::new();
        let mut prompt = None;
        let kits: [PathBuf; 0] = [];
        let source = super::tests::test_source();
        let palette = crate::theme::palette("blossom-dark");
        let mut view = SettingsView {
            settings: &mut settings, palette, actions: Vec::new(),
            text_ids: &mut ids, epilepsy_prompt: &mut prompt, can_undo: false,
            can_redo: false, kits: &kits, source: &source, effective_gain: EFFECTIVE,
            float_available: true, out: DrawerOut::default(),
        };
        let mut scope = Rect::NOTHING;
        let mut out = PlaylistOut::default();
        let output = ctx.run(raw, |ctx| {
            let window = ctx.content_rect();
            let rail = rail.then(|| deck_width_in(window));
            if settings_open {
                let rect = drawer_rect(window, Side::Right, DRAWER_WIDTH, rail, 1.0);
                settings_drawer(ctx, &mut view,
                                Sheet { rect, side: Side::Right, fill: palette.surface });
            }
            if let Some(model) = playlist {
                let rect = drawer_rect(window, Side::Left, PLAYLIST_WIDTH, rail, 1.0);
                out = playlist_drawer(ctx, &palette, model,
                                      Sheet { rect, side: Side::Left, fill: palette.surface });
            }
            egui::CentralPanel::default().frame(egui::Frame::NONE)
                .show(ctx, |ui| scope = ui.max_rect());
        });
        let area = |id: &str, shown: bool| shown.then(|| {
            ctx.memory(|memory| memory.area_rect(Id::new(id)))
        }).flatten();
        Drawers {
            scope, settings: area("settings", settings_open),
            playlist: area("playlist", playlist.is_some()), output, out,
        }
    }

    const ROWS: [(&str, bool); 3] = [("Galore", false), ("second take.flac", true),
                                     ("A title long enough to be cut at the drawer's edge \
                                       before it reaches the other side", false)];

    fn rows() -> Vec<(String, bool)> {
        ROWS.iter().map(|(t, c)| (t.to_string(), *c)).collect()
    }

    /// Item 31: the drawers lie over the scope. At every width, with
    /// either drawer, both or none, the scope is the whole window; each
    /// drawer stands against its side from under the strip (or under the
    /// deck card, where it would lie on it) to the floor, as wide as the
    /// design says or as the window, never wider, and the two never share
    /// a pixel with each other, the strip or the card.
    #[test]
    fn a_drawer_lies_over_the_scope_and_never_moves_it() {
        let rows = rows();
        let model = PlaylistModel { rows: &rows, postcard: true };
        for width in [1100.0, 800.0, 520.0, 316.0] {
            let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 600.0));
            let mut cases = vec![(false, false), (true, false), (false, true)];
            if width >= PLAYLIST_WIDTH + DRAWER_WIDTH {
                cases.push((true, true));
            }
            for (settings, playlist) in cases {
                for rail in [true, false] {
                    let ctx = context();
                    let mut frame = drawers_frame(&ctx, input(width, 600.0), settings,
                                                  playlist.then_some(&model), rail);
                    for _ in 0..2 {
                        frame = drawers_frame(&ctx, input(width, 600.0), settings,
                                              playlist.then_some(&model), rail);
                    }
                    let case = format!("{width} settings {settings} playlist {playlist} \
                                        rail {rail}");
                    assert_eq!(frame.scope, window, "the scope is the window: {case}");
                    assert_eq!((frame.settings.is_some(), frame.playlist.is_some()),
                               (settings, playlist), "the drawers are areas: {case}");
                    let strip = crate::controls::strip_bar(window);
                    let card = crate::controls::deck_card(
                        window, crate::controls::SizeClass::of(width, 600.0), true);
                    assert_eq!(card.height(), 68.0);
                    if let Some(rect) = frame.settings {
                        // under the card only where the two would meet
                        let left = width - DRAWER_WIDTH.min(width);
                        let top = if rail && left < card.right() { 104.0 } else { 36.0 };
                        let expect = Rect::from_min_max(
                            pos2(left, top), pos2(width, 600.0));
                        assert_eq!(rect, expect, "settings: {case}");
                    }
                    if let Some(rect) = frame.playlist {
                        let top = if rail { 104.0 } else { 36.0 };
                        let expect = Rect::from_min_max(
                            pos2(0.0, top), pos2(PLAYLIST_WIDTH.min(width), 600.0));
                        assert_eq!(rect, expect, "playlist: {case}");
                    }
                    for rect in frame.settings.iter().chain(&frame.playlist) {
                        assert!(rect.width() <= width, "{case}");
                        assert!(!overlap(*rect, strip), "under the strip: {case}");
                        assert!(!rail || !overlap(*rect, card), "clear of the card: {case}");
                    }
                    if let (Some(a), Some(b)) = (frame.settings, frame.playlist) {
                        assert!(!overlap(a, b), "the drawers apart: {case}");
                    }
                }
            }
        }
    }

    /// Item 31: a drawer comes in from its own side; at 0 it is wholly
    /// out of the window, half of it shows at 0.5.
    #[test]
    fn a_drawer_slides_in_from_its_side() {
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(1100.0, 600.0));
        let right = |slide| drawer_rect(window, Side::Right, DRAWER_WIDTH, Some(408.0), slide);
        let left = |slide| drawer_rect(window, Side::Left, PLAYLIST_WIDTH, Some(408.0), slide);
        assert_eq!(right(0.0).left(), 1100.0);
        assert_eq!(right(0.5).left(), 1100.0 - 160.0);
        assert_eq!(right(1.0).left(), 1100.0 - 320.0);
        assert_eq!(left(0.0).right(), 0.0);
        assert_eq!(left(0.5).right(), 140.0);
        assert_eq!(left(1.0).right(), 280.0);
        for slide in [0.0, 0.5, 1.0] {
            assert_eq!(right(slide).width(), 320.0);
            assert_eq!(left(slide).width(), 280.0);
        }
    }

    /// Item 31: when the window is narrower than both drawers side by
    /// side (600), the one opened last stays; wide enough, both stay.
    #[test]
    fn the_drawer_opened_last_stays_when_both_do_not_fit() {
        let both = (true, true);
        assert_eq!(drawers_that_fit(600.0, both, (true, false)), both);
        assert_eq!(drawers_that_fit(599.0, both, (true, false)), (false, true));
        assert_eq!(drawers_that_fit(599.0, both, (false, true)), (true, false));
        // the window narrowed under two open drawers: the playlist goes
        assert_eq!(drawers_that_fit(599.0, both, both), (false, true));
        assert_eq!(drawers_that_fit(316.0, (true, false), (false, false)), (true, false));
        assert_eq!(drawers_that_fit(316.0, (false, true), (false, false)), (false, true));
    }

    /// The painted rects of one fill colour, in paint order.
    fn filled(output: &egui::FullOutput, fill: Color32) -> Vec<Rect> {
        output.shapes.iter().filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape) if shape.fill == fill => Some(shape.rect),
            _ => None,
        }).collect()
    }

    /// Item 31 and item 21: the playlist drawer's head, its tracks as
    /// list rows 28 apart and cut whole at its edge, a 2 px accent bar
    /// on the loaded track's row and nowhere else, `Export signal
    /// postcard…` at its foot while it applies; a click plays a row or
    /// asks for the postcard, and no two of its controls share a pixel.
    #[test]
    fn the_playlist_drawer_names_bars_and_carries_the_postcard() {
        let rows = rows();
        let model = PlaylistModel { rows: &rows, postcard: true };
        let ctx = context();
        for _ in 0..2 {
            drawers_frame(&ctx, input(1100.0, 600.0), false, Some(&model), true);
        }
        let frame = drawers_frame(&ctx, input(1100.0, 600.0), false, Some(&model), true);
        let drawer = frame.playlist.unwrap();
        let texts = painted_text(&frame.output);
        let find = |name: &str| texts.iter().find(|t| t.text.starts_with(name)
                && drawer.contains_rect(t.rect))
            .unwrap_or_else(|| panic!("`{name}` in the drawer"));
        let title = find("Playlist");
        assert!(title.rect.top() < drawer.top() + HEAD_HEIGHT);
        let first = find("Galore");
        let second = find("second take.flac");
        let third = find("A title long");
        assert!((second.rect.center().y - first.rect.center().y - CONTROL).abs() < 0.5,
                "rows 28 apart: {:?} {:?}", first.rect, second.rect);
        assert!(third.elided && third.text.ends_with('…'), "{}", third.text);
        for text in texts.iter().filter(|t| drawer.contains_rect(t.rect)) {
            assert!(text.clip.expand(0.5).contains_rect(text.rect),
                    "`{}` cut by its clip: {:?} in {:?}", text.text, text.rect, text.clip);
            assert!(text.rect.right() <= drawer.right(), "`{}`", text.text);
        }
        let palette = crate::theme::palette("blossom-dark");
        let bars = filled(&frame.output, palette.accent);
        assert_eq!(bars.len(), 1, "one bar: {bars:?}");
        assert_eq!(bars[0].width(), 2.0);
        assert_eq!(bars[0].height(), CONTROL);
        assert_eq!(bars[0].left(), drawer.left());
        assert!((bars[0].center().y - second.rect.center().y).abs() < 1.0);
        let foot = find("Export signal postcard…");
        assert!(foot.rect.bottom() <= drawer.bottom()
                && foot.rect.top() >= drawer.bottom() - ITEM_GAP - CONTROL - 1.0,
                "at the foot: {:?} in {drawer:?}", foot.rect);
        let controls = controls_in(&ctx, drawer);
        for (i, a) in controls.iter().enumerate() {
            for b in &controls[i + 1..] {
                assert!(!overlap(a.rect, b.rect), "{:?} and {:?} share pixels", a.rect, b.rect);
            }
        }
        let click = |at: egui::Pos2| {
            let press = |pressed| egui::Event::PointerButton {
                pos: at, button: egui::PointerButton::Primary, pressed,
                modifiers: Default::default(),
            };
            let mut out = PlaylistOut::default();
            for events in [vec![egui::Event::PointerMoved(at)], vec![press(true)],
                           vec![press(false)]] {
                let mut raw = input(1100.0, 600.0);
                raw.events = events;
                out = drawers_frame(&ctx, raw, false, Some(&model), true).out;
            }
            out
        };
        assert_eq!(click(first.rect.center()).play, Some(0));
        assert_eq!(click(third.rect.center()).play, Some(2));
        assert!(click(foot.rect.center()).postcard);
        // no loaded file to send: no foot
        let model = PlaylistModel { rows: &rows, postcard: false };
        let frame = drawers_frame(&ctx, input(1100.0, 600.0), false, Some(&model), true);
        assert!(!painted_text(&frame.output).iter()
            .any(|t| t.text.starts_with("Export signal")));
    }

    /// Item 31: in a window narrower than the drawer the settings fill
    /// the window and every row still reads whole inside its clip, no
    /// two controls sharing a pixel.
    #[test]
    fn settings_read_whole_in_a_narrow_window() {
        for width in [520.0, 316.0] {
            let ctx = context();
            let mut settings = every_row();
            let frame = settled_settings(&ctx, input(width, 1600.0), &mut settings);
            assert_eq!(frame.drawer.width(), DRAWER_WIDTH.min(width));
            assert_eq!(frame.drawer.right(), width);
            assert_eq!(frame.scope.width(), width, "the scope is the window");
            for text in painted_text(&frame.output).iter()
                .filter(|t| frame.drawer.intersects(t.rect))
            {
                assert!(text.clip.expand(0.5).contains_rect(text.rect),
                        "`{}` cut by its clip at {width}: {:?} in {:?}",
                        text.text, text.rect, text.clip);
                assert!(frame.drawer.expand(0.5).contains_rect(text.rect),
                        "`{}` past the drawer at {width}", text.text);
            }
            for (i, a) in frame.controls.iter().enumerate() {
                for b in &frame.controls[i + 1..] {
                    assert!(!overlap(a.rect, b.rect), "{width}: {:?} and {:?}",
                            a.rect, b.rect);
                }
            }
        }
    }

    /// Item 33: the manual opens as the right drawer — the settings'
    /// rect, over the scope, which stays the window — and its prose
    /// reads whole inside it at every width. Nothing in it names a
    /// thing the window no longer has (a toolbar, a sidebar, a combo,
    /// a panel, a Pin button, M for the modes).
    #[test]
    fn the_manual_is_the_right_drawer_and_names_what_exists() {
        let palette = crate::theme::palette("blossom-dark");
        for width in [1100.0, 800.0, 520.0, 316.0] {
            let ctx = context();
            let run = || {
                let mut scope = Rect::NOTHING;
                let output = ctx.run(input(width, 2400.0), |ctx| {
                    let rect = drawer_rect(ctx.content_rect(), Side::Right, DRAWER_WIDTH,
                                           None, 1.0);
                    manual_drawer(ctx, &palette,
                                  Sheet { rect, side: Side::Right, fill: palette.surface },
                                  false);
                    egui::CentralPanel::default().frame(egui::Frame::NONE)
                        .show(ctx, |ui| scope = ui.max_rect());
                });
                (scope, output)
            };
            run();
            run();
            let (scope, output) = run();
            let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 2400.0));
            assert_eq!(scope, window, "the scope is the window at {width}");
            let drawer = ctx.memory(|memory| memory.area_rect(Id::new("manual")))
                .expect("the manual is an area");
            assert_eq!(drawer, drawer_rect(window, Side::Right, DRAWER_WIDTH, None, 1.0),
                       "the manual is the right drawer at {width}");
            let texts = painted_text(&output);
            assert!(texts.iter().any(|t| t.text == "Manual"), "its head at {width}");
            assert!(texts.iter().any(|t| t.text.contains("XY")),
                    "its prose is painted at {width}");
            for text in &texts {
                assert!(text.clip.expand(0.5).contains_rect(text.rect),
                        "`{}` cut by its clip at {width}: {:?} in {:?}",
                        text.text, text.rect, text.clip);
                assert!(drawer.expand(0.5).contains_rect(text.rect),
                        "`{}` past the drawer at {width}", text.text);
            }
        }
        let mut words: Vec<String> = manual_prose().into_iter().map(|(_, p)| p).collect();
        words.extend(crate::keys_card::KEYS.iter().flat_map(|(_, keys)| keys.iter())
            .map(|(k, w)| format!("{k} {w}")));
        for line in &words {
            for gone in ["toolbar", "sidebar", "Pin", "(or press M)", "combo", "panel"] {
                assert!(!line.contains(gone), "the manual still says `{gone}`: {line}");
            }
        }
        assert!(words[0].contains("MODE chip in the strip"), "{}", words[0]);
    }

    /// F6 of the 4.9 look: the manual showed its markdown ticks
    /// (`phosphor probe`) as they were written; the ticked spans paint
    /// in the data face (mono) without the ticks, the rest in the body.
    #[test]
    fn the_manual_paints_ticked_spans_in_mono_without_ticks() {
        let palette = crate::theme::palette("blossom-dark");
        for width in [1100.0, 316.0] {
            let ctx = context();
            let mut output = None;
            for _ in 0..3 {
                output = Some(ctx.run(input(width, 2400.0), |ctx| {
                    let rect = drawer_rect(ctx.content_rect(), Side::Right, DRAWER_WIDTH,
                                           None, 1.0);
                    manual_drawer(ctx, &palette,
                                  Sheet { rect, side: Side::Right, fill: palette.surface },
                                  false);
                }));
            }
            let output = output.unwrap();
            assert!(!painted_text(&output).iter().any(|t| t.text.contains('`')),
                    "no tick is painted at {width}");
            let mut spans = Vec::new();
            for clipped in &output.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let job = &text.galley.job;
                    for section in &job.sections {
                        spans.push((job.text[section.byte_range.clone()].to_owned(),
                                    section.format.font_id.family.clone()));
                    }
                }
            }
            for command in ["phosphor probe", "ctl", "tap", "phosphor schema"] {
                assert!(spans.iter().any(|(s, family)| s == command
                                         && *family == egui::FontFamily::Monospace),
                        "`{command}` is its own mono span at {width}: {spans:?}");
            }
            assert!(spans.iter().any(|(s, family)| s.starts_with("Phosphor is drivable")
                                     && *family == egui::FontFamily::Proportional),
                    "the prose around them in the body face");
        }
    }

    /// Item 33: the right drawer holds one thing; asking for the other
    /// swaps it, and closing keeps what it showed for the slide out.
    #[test]
    fn the_right_drawer_holds_the_settings_or_the_manual() {
        // the settings are open; the book is clicked: the manual
        assert_eq!(right_drawer(true, true, false), (true, false, true));
        // the manual is open; the gear is clicked: the settings
        assert_eq!(right_drawer(true, true, true), (false, true, false));
        assert_eq!(right_drawer(true, false, false), (true, false, true));
        assert_eq!(right_drawer(false, true, true), (false, true, false));
        assert_eq!(right_drawer(false, false, true), (false, false, true));
        assert_eq!(right_drawer(false, false, false), (false, false, false));
    }
}
