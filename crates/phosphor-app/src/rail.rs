// SPDX-License-Identifier: GPL-3.0-or-later
//! The rail: Phosphor's one slider (design items 19 and 20).
//!
//! A 4 px rail in `line_strong`, the travelled part in `ink_2`, a solid
//! 10x16 `ink` handle. No accent: on a rail the accent said "selected"
//! about a quantity. The hairline form is the seek bar: a 2 px line
//! that grows to 6 px and shows its handle only while the pointer is on
//! it or it holds focus.
//!
//! egui's own `Slider` paints its rail and its resting handle from the
//! same token (`widgets.inactive.bg_fill`), which is where the hollow
//! thumb came from; that is why this is a widget and not a style.

use egui::emath::GuiRounding as _;
use egui::{pos2, vec2, Rect, Response, Sense, Ui};

use crate::theme::Palette;

const HANDLE: egui::Vec2 = vec2(10.0, 16.0);
const HAIRLINE_HANDLE: egui::Vec2 = vec2(6.0, 14.0);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rail {
    min: f64,
    max: f64,
    logarithmic: bool,
    /// 0 = continuous
    step: f64,
    /// None = the ui's `slider_width`
    width: Option<f32>,
    hairline: bool,
    top_edge: bool,
}

impl Rail {
    pub(crate) fn new(min: f64, max: f64) -> Self {
        Self { min, max, logarithmic: false, step: 0.0, width: None,
               hairline: false, top_edge: false }
    }
    /// A log track, so a wide range keeps fine control near its low end.
    pub(crate) fn logarithmic(mut self, on: bool) -> Self {
        self.logarithmic = on;
        self
    }
    pub(crate) fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }
    pub(crate) fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    /// The seek form: a line until a hand comes near.
    pub(crate) fn hairline(mut self) -> Self {
        self.hairline = true;
        self
    }
    /// Hang from the top of the space it is given (the seek on the
    /// rail's top edge): the hit band is the ui's own height, the line
    /// grows downward from the top and the handle hangs from it.
    pub(crate) fn top_edge(mut self) -> Self {
        self.top_edge = true;
        self
    }

    fn is_log(&self) -> bool {
        self.logarithmic && self.min > 0.0
    }

    /// Where `value` sits along the rail, 0..=1.
    pub(crate) fn position(&self, value: f64) -> f32 {
        if self.max.partial_cmp(&self.min)
            != Some(std::cmp::Ordering::Greater)
        {
            return 0.0;
        }
        let value = value.clamp(self.min, self.max);
        let t = if self.is_log() {
            (value / self.min).ln() / (self.max / self.min).ln()
        } else {
            (value - self.min) / (self.max - self.min)
        };
        t as f32
    }

    /// The value at `t` along the rail, snapped to the step.
    pub(crate) fn value_at(&self, t: f32) -> f64 {
        let t = t.clamp(0.0, 1.0) as f64;
        let value = if self.is_log() {
            self.min * (self.max / self.min).powf(t)
        } else {
            self.min + (self.max - self.min) * t
        };
        self.snap(value)
    }

    pub(crate) fn snap(&self, value: f64) -> f64 {
        let value = if self.step > 0.0 {
            self.min + ((value - self.min) / self.step).round() * self.step
        } else {
            value
        };
        if self.max >= self.min { value.clamp(self.min, self.max) } else { self.min }
    }

    pub(crate) fn show(self, ui: &mut Ui, palette: &Palette,
                       value: &mut f64) -> Response {
        let width = self.width.unwrap_or(ui.spacing().slider_width)
            .max(HANDLE.x * 2.0);
        let height = if self.top_edge {
            ui.available_height().max(1.0)
        } else {
            ui.spacing().interact_size.y.max(HANDLE.y)
        };
        let (rect, mut response) = ui.allocate_exact_size(
            vec2(width, height), Sense::click_and_drag());
        // the handle's centre travels the rail less half a handle at
        // each end, so it never hangs over the edge
        let travel = rect.x_range().shrink(HANDLE.x / 2.0);

        if let Some(pointer) = response.interact_pointer_pos() {
            let next = self.value_at(
                (pointer.x - travel.min) / travel.span().max(1.0));
            if next != *value {
                *value = next;
                response.mark_changed();
            }
        }
        if response.has_focus() {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                }));
            let nudge = ui.input(|input| {
                input.num_presses(egui::Key::ArrowRight) as i32
                    - input.num_presses(egui::Key::ArrowLeft) as i32
            });
            if nudge != 0 {
                let next = if self.step > 0.0 {
                    self.snap(*value + nudge as f64 * self.step)
                } else {
                    self.value_at(
                        self.position(*value) + nudge as f32 * 0.01)
                };
                if next != *value {
                    *value = next;
                    response.mark_changed();
                }
            }
        }
        let enabled = ui.is_enabled();
        let now = *value;
        response.widget_info(
            || egui::WidgetInfo::slider(enabled, now, ""));

        if ui.is_rect_visible(rect) {
            let hot = response.hovered() || response.dragged()
                || response.has_focus();
            let grow = if self.hairline {
                ui.ctx().animate_bool(response.id, hot)
            } else {
                1.0
            };
            let painter = ui.painter();
            let scale = painter.pixels_per_point();
            let rail_height = if self.hairline { 2.0 + 4.0 * grow } else { 4.0 };
            let middle = if self.top_edge {
                rect.top() + rail_height / 2.0
            } else {
                rect.center().y
            };
            let x = (travel.min + travel.span() * self.position(*value))
                .round_to_pixels(scale);
            let rail = Rect::from_min_max(
                pos2(rect.left(), middle - rail_height / 2.0),
                pos2(rect.right(), middle + rail_height / 2.0))
                .round_to_pixels(scale);
            painter.rect_filled(rail, 0.0, palette.line_strong);
            painter.rect_filled(
                Rect::from_min_max(rail.min, pos2(x, rail.max.y)), 0.0,
                palette.ink_2);
            if grow > 0.0 {
                let size = if self.hairline { HAIRLINE_HANDLE } else { HANDLE };
                let handle = if self.top_edge {
                    Rect::from_min_size(pos2(x - size.x / 2.0, rect.top()), size)
                } else {
                    Rect::from_center_size(pos2(x, middle), size)
                }.round_to_pixels(scale);
                painter.rect_filled(
                    handle, 0.0, palette.ink.gamma_multiply(grow));
                if response.has_focus() {
                    painter.rect_stroke(
                        handle.expand(2.0), 0.0,
                        egui::Stroke::new(1.0, palette.accent),
                        egui::StrokeKind::Outside);
                }
            }
        }
        response
    }

    pub(crate) fn show_f32(self, ui: &mut Ui, palette: &Palette,
                           value: &mut f32) -> Response {
        let mut wide = *value as f64;
        let response = self.show(ui, palette, &mut wide);
        if response.changed() {
            *value = wide as f32;
        }
        response
    }
}

/// The settings form: the rail, its value box, its name.
pub(crate) fn rail_row(ui: &mut Ui, palette: &Palette, label: &str,
                       value: &mut f64, rail: Rail,
                       format: fn(f64) -> String,
                       parse: fn(&str) -> Option<f64>) -> Response {
    ui.horizontal(|ui| {
        let response = rail.show(ui, palette, value);
        let spin = ui.add(egui::DragValue::new(value)
            .range(rail.min..=rail.max)
            .speed((rail.max - rail.min) / 200.0)
            .custom_formatter(move |shown, _| format(shown))
            .custom_parser(parse));
        if spin.changed() {
            *value = rail.snap(*value);
        }
        ui.label(label);
        response | spin
    }).inner
}

pub(crate) fn rail_row_f32(ui: &mut Ui, palette: &Palette, label: &str,
                           value: &mut f32, rail: Rail,
                           format: fn(f64) -> String,
                           parse: fn(&str) -> Option<f64>) -> Response {
    let mut wide = *value as f64;
    let response = rail_row(ui, palette, label, &mut wide, rail, format,
                            parse);
    if response.changed() {
        *value = wide as f32;
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_and_values_agree_linear_log_and_stepped() {
        let linear = Rail::new(0.0, 2.0);
        assert_eq!(linear.position(0.5), 0.25);
        assert_eq!(linear.value_at(0.25), 0.5);
        assert_eq!(linear.position(9.0), 1.0, "clamped");
        // gain 0.1..20: x1 sits near the middle of a log rail, not at
        // one twentieth of a linear one
        let gain = Rail::new(0.1, 20.0).logarithmic(true);
        let one = gain.position(1.0);
        assert!((one - 0.4346).abs() < 0.001, "{one}");
        assert!((gain.value_at(one) - 1.0).abs() < 1e-6);
        // a log rail whose low end is 0 falls back to linear
        assert_eq!(Rail::new(0.0, 4.0).logarithmic(true).position(1.0), 0.25);
        let stepped = Rail::new(0.3, 3.0).step(0.1);
        assert!((stepped.value_at(0.5) - 1.7).abs() < 1e-9,
                "{}", stepped.value_at(0.5));
        assert!((stepped.snap(2.96) - 3.0).abs() < 1e-9);
        // an empty range holds still instead of dividing by zero
        assert_eq!(Rail::new(0.0, 0.0).position(0.0), 0.0);
        assert_eq!(Rail::new(0.0, 0.0).value_at(0.7), 0.0);
    }

    #[test]
    fn a_press_on_the_rail_sets_the_value_under_the_pointer() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette("basalt");
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 100.0));
        let frame = |events: Vec<egui::Event>, value: &mut f64,
                     rect: &mut Rect, changed: &mut bool| {
            let input = egui::RawInput {
                screen_rect: Some(screen), events, ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = Rail::new(0.0, 1.0).width(210.0)
                        .show(ui, &palette, value);
                    *rect = response.rect;
                    *changed |= response.changed();
                });
            });
        };
        let (mut value, mut rect, mut changed) = (0.0, Rect::NOTHING, false);
        frame(vec![], &mut value, &mut rect, &mut changed);
        assert_eq!(rect.width(), 210.0);
        assert!(rect.height() >= 16.0);
        // travel = 210 less half a handle each side = 200 px
        let at = pos2(rect.left() + 5.0 + 150.0, rect.center().y);
        frame(vec![egui::Event::PointerMoved(at)],
              &mut value, &mut rect, &mut changed);
        frame(vec![egui::Event::PointerButton {
            pos: at, button: egui::PointerButton::Primary, pressed: true,
            modifiers: Default::default(),
        }], &mut value, &mut rect, &mut changed);
        frame(vec![], &mut value, &mut rect, &mut changed);
        assert!(changed, "the press did not reach the rail");
        assert!((value - 0.75).abs() < 0.006, "{value}");
    }
}
