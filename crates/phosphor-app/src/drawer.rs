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

pub(crate) const SCOPE_RATE_CHOICES: [(u32, &str); 4] = [
    (48_000, "Standard · 48 kHz"),
    (96_000, "Fine · 96 kHz"),
    (192_000, "Ultra · 192 kHz"),
    (384_000, "Extreme · 384 kHz"),
];

const GPU_QUALITY_CHOICES: [(u32, &str); 3] = [
    (1, "Standard"),
    (2, "High · 2× supersampled"),
    (3, "Ultra · 3× supersampled"),
];

const CPU_RESOLUTION_CHOICES: [(f32, &str); 3] = [
    (1.0, "Full resolution"),
    (0.75, "Balanced · 75%"),
    (0.5, "Fast · 50%"),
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
    let galley = ui.painter().layout_job(
        one_line(label, body_font(), palette.ink, LABEL_WIDTH));
    ui.painter().galley(pos2(row.left(), row.center().y - galley.size().y / 2.0),
                        galley, palette.ink);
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
    let response = rail.width(CONTROL_WIDTH - ITEM_GAP - VALUE_WIDTH)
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

/// A toggle in the control column: the box alone, its name is the
/// row's label.
pub(crate) fn field_check(ui: &mut Ui, value: &mut bool) -> Response {
    ui.checkbox(value, "")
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
    pub out: DrawerOut,
}

/// The settings drawer, docked at the window's right, 320 wide.
pub(crate) fn settings_drawer(ctx: &egui::Context, view: &mut SettingsView) {
    egui::SidePanel::right("settings")
        .resizable(false)
        .exact_width(DRAWER_WIDTH)
        .frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill))
        .show(ctx, |ui| view.show(ui));
}

impl SettingsView<'_> {
    /// The head, then the rows, `INSET` in from the drawer's sides.
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let body = Rect::from_min_max(pos2(area.left() + INSET, area.top()),
                                      pos2(area.right() - INSET, area.bottom()));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("settings-body")
            .max_rect(body).layout(Layout::top_down(Align::Min)));
        let palette = self.palette;
        let (head, _) = ui.allocate_exact_size(vec2(FIELD_WIDTH, HEAD_HEIGHT),
                                               Sense::hover());
        let title = ui.painter().layout_no_wrap(
            "Settings".into(), FontId::new(16.0, FontFamily::Name("plex-medium".into())),
            palette.ink);
        ui.painter().galley(pos2(head.left(), head.center().y - title.size().y / 2.0),
                            title, palette.ink);
        let close = Rect::from_center_size(
            pos2(head.right() - CONTROL / 2.0, head.center().y),
            vec2(CONTROL, CONTROL));
        if icon_button(&mut ui.new_child(UiBuilder::new().max_rect(close)),
                       &palette, icon::X, false, "Close").clicked() {
            self.out.closed = true;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false])
            // a press on a rail is the rail's, never a scroll
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: false,
                ..Default::default()
            })
            .show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, ITEM_GAP);
            ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
            self.renderer(ui);
            self.scope(ui);
            self.appearance(ui);
            self.kit(ui);
            self.performance(ui);
            ui.add_space(INSET);
        });
    }

    fn renderer(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Renderer");
        let renderer_label = if self.settings.renderer == "cairo" {
            "CPU · cairo"
        } else {
            "GPU · CRT beam (recommended)"
        };
        field_row(ui, &palette, "Renderer", |ui| {
            field_combo(ui, "renderer", renderer_label, |ui| {
                for (id, label) in [("gl", "GPU · CRT beam (recommended)"),
                                    ("cairo", "CPU · cairo")] {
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
        let quality_label = GPU_QUALITY_CHOICES.iter()
            .find(|(v, _)| *v == self.settings.gl_supersample)
            .map(|(_, l)| *l)
            .unwrap_or("Standard");
        field_row(ui, &palette, "GPU quality", |ui| {
            field_combo(ui, "gpu-quality", quality_label, |ui| {
                for (value, label) in GPU_QUALITY_CHOICES {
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

    fn scope(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Scope");
        let rate_label = SCOPE_RATE_CHOICES.iter()
            .find(|(v, _)| *v == self.settings.scope_sample_rate)
            .map(|(_, l)| *l)
            .unwrap_or("Fine · 96 kHz");
        field_row(ui, &palette, "Scope detail", |ui| {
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
        if field_row(ui, &palette, "Auto gain", |ui| {
            field_check(ui, &mut self.settings.auto_gain).on_hover_text(
                "Autosize the trace to the screen — gain follows the \
                 signal's\npeak so quiet tracks still fill the display")
        }).changed() {
            self.actions.push(UiAction::SignalTuning);
        }
        if field_row(ui, &palette, "Grid", |ui| {
            field_check(ui, &mut self.settings.grid_enabled)
                .on_hover_text("The graticule behind the beam (G)")
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
        if field_row(ui, &palette, "AMOLED scope", |ui| {
            field_check(ui, &mut self.settings.amoled_background).on_hover_text(
                "True-black scope ground — pixels rest fully off on \
                 OLED\npanels; the beam floats in nothing")
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
        if field_row(ui, &palette, "Glass scope", |ui| {
            field_check(ui, &mut self.settings.scope_glass).on_hover_text(
                "Translucent scope pane — the beam glows over whatever \
                 is\nbehind the window (needs a compositing desktop; \
                 pairs\nbeautifully with the mini view and Aero glass)")
        }).changed() {
            self.actions.push(UiAction::RenderTuning);
        }
        self.glass_tint(ui, self.settings.scope_glass);
    }

    /// The glass tint, remembered for each UI style.
    fn glass_tint(&mut self, ui: &mut Ui, enabled: bool) {
        let palette = self.palette;
        let style = self.settings.ui_style.clone();
        let mut tint = *self.settings.glass_tints.get(&style)
            .unwrap_or(&self.settings.glass_tint);
        let text_ids = &mut *self.text_ids;
        if field_row(ui, &palette, "Glass tint", |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                field_rail_f32(ui, &palette, &mut tint,
                    Rail::new(0.0, 0.95).step(0.01),
                    |v| format!("{:.0}%", v * 100.0),
                    |s| s.trim().trim_end_matches('%').trim()
                        .parse::<f64>().ok().map(|p| p / 100.0), text_ids)
                    .on_hover_text(
                        "How dark the glass smokes the desktop behind the \
                         scope —\nfully clear on the left, nearly opaque on \
                         the right.\nRemembered separately for each UI style.")
            }).inner
        }).changed() {
            self.settings.glass_tints.insert(style, tint);
            self.actions.push(UiAction::RenderTuning);
        }
    }

    fn appearance(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Appearance");
        // the scope's PHOSPHOR color (P7 Green, Amber…) — labeled
        // "Beam" to distinguish from the UI "Theme" combo below
        let beam_name = self.settings.theme_name.clone();
        field_row(ui, &palette, "Beam", |ui| {
            field_combo(ui, "beam", beam_name, |ui| {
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
        });
        if self.settings.theme_name == "Custom" {
            self.custom_block(ui, true);
        }
        self.theme_row(ui);
        field_row(ui, &palette, "Pin button", |ui| {
            field_check(ui, &mut self.settings.show_pin_button);
        });
        self.controls_row(ui);
        field_row(ui, &palette, "Notifications", |ui| {
            field_check(ui, &mut self.settings.track_notifications).on_hover_text(
                "A systemwide toast with the album art when the song \
                 changes —\nfor files Phosphor plays and for the \
                 player the beam is scoping");
        });
        field_row(ui, &palette, "Track info", |ui| {
            field_check(ui, &mut self.settings.show_now_playing).on_hover_text(
                "Fade the album art + artist/title into the corner \
                 when the song\nchanges — for files Phosphor plays \
                 and for the player the beam\nis scoping (MPRIS)");
        });
    }

    /// Theme: the palettes, each with its ground and accent chips.
    fn theme_row(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        // The v3 aero-coupling law retires with the old style set —
        // glass is now a fully manual toggle usable with any theme (a
        // deliberate v4 divergence, recorded in PARITY.md).
        let current_style = self.settings.ui_style.clone();
        let current_label = crate::theme::palette(&current_style).label;
        field_row(ui, &palette, "Theme", |ui| {
            field_combo(ui, "theme", current_label, |ui| {
                for choice in crate::theme::PALETTES {
                    // swatch row: ground + accent chips make the
                    // difference visible BEFORE committing
                    ui.horizontal(|ui| {
                        theme_chips(ui, &palette, &choice);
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
        });
    }

    /// design 3.2: `Controls: auto-hide | always`
    fn controls_row(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        let mut autohide = self.settings.controls_autohide;
        field_row(ui, &palette, "Controls", |ui| {
            field_combo(ui, "controls", if autohide { "Auto-hide" } else { "Always" },
                        |ui| {
                ui.selectable_value(&mut autohide, true, "Auto-hide");
                ui.selectable_value(&mut autohide, false, "Always");
            }).on_hover_text(
                "Auto-hide: the strip and the rail leave the picture 2.5 s \
                 after\nthe pointer stops, while a signal plays, and come \
                 back when it moves");
        });
        if autohide != self.settings.controls_autohide {
            self.settings.controls_autohide = autohide;
            self.actions.push(UiAction::SaveSettings);
        }
    }

    /// The Custom beam's block: undo and redo on its head row, then the
    /// colours with + and −, the cycle's gradient at the control
    /// column's full width, Advance and Transition. `grid` keeps the
    /// grid colour in the block.
    fn custom_block(&mut self, ui: &mut Ui, grid: bool) {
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
        if grid {
            field_row(ui, &palette, "Custom grid", |ui| {
                if ui.color_edit_button_rgb(&mut self.settings.custom_grid_color)
                    .changed() {
                    retune = true;
                }
            });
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

    fn kit(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Signal kit");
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

    fn performance(&mut self, ui: &mut Ui) {
        let palette = self.palette;
        section_head(ui, &palette, "Performance");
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
                 rate;\npick a preset or type any rate up to 1000.");
        });
        field_row(ui, &palette, "Nerd HUD", |ui| {
            field_check(ui, &mut self.settings.show_fps_detail).on_hover_text(
                "With Show FPS on: cpu/gpu frame times, p99, dropped \
                 frames, segment and rate counts (F cycles)");
        });
        field_row(ui, &palette, "Show FPS", |ui| {
            field_check(ui, &mut self.settings.show_fps);
        });
    }
}

/// A palette's ground and accent, two 12 px chips.
fn theme_chips(ui: &mut Ui, palette: &Palette, choice: &Palette) {
    let (chips, _) = ui.allocate_exact_size(vec2(26.0, 12.0), Sense::hover());
    let painter = ui.painter();
    let ground = Rect::from_min_size(chips.min, vec2(12.0, 12.0));
    let accent = Rect::from_min_size(chips.min + vec2(14.0, 0.0), vec2(12.0, 12.0));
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
            .filter(|w| area.contains_rect(w.rect)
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
    }

    pub(crate) fn settings_frame(ctx: &egui::Context, raw: egui::RawInput,
                                 settings: &mut Settings) -> Frame {
        let mut ids = HashSet::new();
        let mut prompt = None;
        let kits = [PathBuf::from("/kits/rotate.phoskit")];
        let mut view = SettingsView {
            settings, palette: crate::theme::palette("blossom-dark"),
            actions: Vec::new(), text_ids: &mut ids,
            epilepsy_prompt: &mut prompt, can_undo: true, can_redo: false,
            kits: &kits, out: DrawerOut::default(),
        };
        let mut scope = Rect::NOTHING;
        let output = ctx.run(raw, |ctx| {
            settings_drawer(ctx, &mut view);
            egui::CentralPanel::default().frame(egui::Frame::NONE)
                .show(ctx, |ui| scope = ui.max_rect());
        });
        let drawer = ctx.memory(|memory| memory.area_rect(Id::new("settings")))
            .unwrap_or_else(|| {
                // a docked panel is a layer of its own, not an area
                let screen = ctx.content_rect();
                Rect::from_min_max(pos2(scope.right(), screen.top()), screen.max)
            });
        Frame {
            drawer, controls: controls_in(ctx, drawer), output,
            out: std::mem::take(&mut view.out),
            actions: std::mem::take(&mut view.actions),
        }
    }

    /// Three passes of the same input, the last kept.
    pub(crate) fn settled_settings(ctx: &egui::Context, raw: egui::RawInput,
                                   settings: &mut Settings) -> Frame {
        for _ in 0..2 {
            let _ = settings_frame(ctx, raw.clone(), settings);
        }
        settings_frame(ctx, raw, settings)
    }

    /// Settings that show every row: the Custom beam cycling three
    /// colours, glass on.
    pub(crate) fn every_row() -> Settings {
        Settings {
            theme_name: "Custom".into(),
            beam_cycle_count: 3,
            scope_glass: true,
            ..Settings::default()
        }
    }

    /// Item 29: every control in the drawer starts at the control
    /// column's x, 12 + 112 + 8 = 132 px in, ends inside it at 308, is
    /// 28 high, and every combo fills the column, 176 wide.
    #[test]
    fn every_field_row_starts_its_control_at_one_x() {
        let ctx = context();
        let mut settings = every_row();
        let frame = settled_settings(&ctx, input(1100.0, 1400.0), &mut settings);
        assert_eq!(frame.drawer.width(), DRAWER_WIDTH, "the drawer is 320 wide");
        let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
        assert_eq!(column - frame.drawer.left(), 132.0);
        let rows: Vec<_> = frame.controls.iter()
            .filter(|w| w.rect.top() >= frame.drawer.top() + HEAD_HEIGHT)
            .collect();
        assert!(rows.len() >= 20, "the rows are laid out: {}", rows.len());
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
        // Renderer, GPU quality, CPU resolution, Scope detail, Beam,
        // Advance, Theme, Controls, Kit, Max FPS
        let combos = rows.iter()
            .filter(|w| (w.rect.width() - CONTROL_WIDTH).abs() < 0.01).count();
        assert_eq!(combos, 10, "every combo fills the column");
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
        let frame = settled_settings(&ctx, input(1100.0, 1400.0), &mut settings);
        let label_left = frame.drawer.left() + INSET;
        let texts = painted_text(&frame.output);
        for name in ["Renderer", "GPU quality", "CPU resolution", "Scope detail",
                     "Focus", "Glass tint", "Beam", "Custom beam", "Colours",
                     "Advance", "Transition", "Theme", "Controls",
                     "Notifications", "Kit", "Apply kit", "Max FPS"] {
            let label = texts.iter().find(|t| t.text == name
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
        }
    }

    /// The head's close button closes the drawer, and a toggle in a
    /// row acts as the old checkbox did.
    #[test]
    fn the_close_button_and_a_toggle_act() {
        let ctx = context();
        let mut settings = every_row();
        let first = settled_settings(&ctx, input(1100.0, 1400.0), &mut settings);
        let close = pos2(first.drawer.right() - INSET - CONTROL / 2.0,
                         first.drawer.top() + HEAD_HEIGHT / 2.0);
        let grid = first.controls.iter()
            .find(|w| w.rect.width() == CONTROL && w.rect.top()
                  > first.drawer.top() + HEAD_HEIGHT && {
                      let texts = painted_text(&first.output);
                      texts.iter().any(|t| t.text == "Grid"
                          && (t.rect.center().y - w.rect.center().y).abs() < 1.0)
                  })
            .expect("the Grid toggle").rect.center();
        let press = |at, pressed| egui::Event::PointerButton {
            pos: at, button: egui::PointerButton::Primary, pressed,
            modifiers: Default::default(),
        };
        let click = |at: egui::Pos2, settings: &mut Settings| {
            let mut raw = input(1100.0, 1400.0);
            raw.events = vec![egui::Event::PointerMoved(at)];
            let _ = settings_frame(&ctx, raw.clone(), settings);
            raw.events = vec![press(at, true)];
            let _ = settings_frame(&ctx, raw.clone(), settings);
            raw.events = vec![press(at, false)];
            settings_frame(&ctx, raw, settings)
        };
        let was = settings.grid_enabled;
        let toggled = click(grid, &mut settings);
        assert_eq!(settings.grid_enabled, !was, "the Grid toggle flips the grid");
        assert!(toggled.actions.iter().any(|a| matches!(a, UiAction::RenderTuning)));
        assert!(!toggled.out.closed);
        assert!(click(close, &mut settings).out.closed, "the close button closes");
    }

    /// Item 29: a slider is the rail then its value box, the rail
    /// starting at the column and the value ending at its right edge.
    #[test]
    fn a_slider_fills_the_control_column() {
        let ctx = context();
        let mut settings = every_row();
        let frame = settled_settings(&ctx, input(1100.0, 1400.0), &mut settings);
        let column = frame.drawer.left() + INSET + LABEL_WIDTH + COLUMN_GAP;
        let rail_width = CONTROL_WIDTH - ITEM_GAP - VALUE_WIDTH;
        let rails: Vec<_> = frame.controls.iter()
            .filter(|w| (w.rect.width() - rail_width).abs() < 0.01).collect();
        assert_eq!(rails.len(), 2, "Focus and Glass tint");
        for rail in rails {
            assert_eq!(rail.rect.left(), column);
            let value = frame.controls.iter()
                .find(|w| w.rect.top() == rail.rect.top() && w.id != rail.id)
                .expect("the value box beside the rail");
            assert_eq!(value.rect.right(), column + CONTROL_WIDTH);
            assert_eq!(value.rect.width(), VALUE_WIDTH);
        }
    }
}
