//! The context menu: one menu, drawn inside the window (DESIGN §3.9).
//!
//! The full window gets a card at the pointer. The mini gets a sheet that
//! fills the square: the scope's own on-screen menu, over the running beam.
//! A submenu is a page that takes the menu's place, so it can never cover
//! its parent. There is no second OS window: the old popup was a toplevel
//! of its own, and a tiling compositor put it wherever it liked.
//!
//! The mini's pointer router lives here too. egui sees every press first;
//! a window move, a resize or a restore starts only from its verdict.

use std::time::{Duration, Instant};

use egui::{Color32, FontId, Rect, Sense, pos2, vec2};
use egui_phosphor::regular as icon;
use winit::window::ResizeDirection;

use crate::chrome::{DISPLAY_MODES, MINI_SIZE_PRESETS, THEME_NAMES};
use crate::shell::{Shell, UiAction};

const CARD_WIDTH: f32 = 248.0;
const PAD: f32 = 10.0;
const PAGE_PITCH: f32 = 24.0;
const LEAVE_CLOSES_AFTER: Duration = Duration::from_millis(400);
const PAGE_FADE: f32 = 0.120;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuKind {
    Full,
    Mini,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuPage {
    Root,
    Mode,
    Beam,
    Theme,
    /// the mini's playlist (item 31): L opens the sheet on it
    Playlist,
}

pub(crate) struct MenuState {
    pub(crate) kind: MenuKind,
    page: MenuPage,
    /// where the right-click landed, in points: the card's anchor
    at: egui::Pos2,
    /// the card's measured size, one frame late; None until a page has
    /// been laid out once (that first frame is drawn at zero opacity)
    size: Option<egui::Vec2>,
    /// the frame that opened it must not also read its own click as
    /// "a second right-click"
    fresh: bool,
    page_since: Instant,
    /// set while the pointer is outside the mini
    outside_since: Option<Instant>,
}

impl MenuState {
    pub(crate) fn open(mini: bool, at: egui::Pos2) -> Self {
        Self {
            kind: if mini { MenuKind::Mini } else { MenuKind::Full },
            page: MenuPage::Root,
            at,
            size: None,
            fresh: true,
            page_since: Instant::now(),
            outside_since: None,
        }
    }

    /// When the mini's sheet closes by itself, if the pointer stays away.
    pub(crate) fn leave_due(&self) -> Option<Instant> {
        self.outside_since.map(|since| since + LEAVE_CLOSES_AFTER)
    }

    fn go(&mut self, page: MenuPage) {
        self.page = page;
        self.size = None;
        self.page_since = Instant::now();
    }
}

/// What egui saw happen on the mini's bare picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gesture {
    DoubleClick,
    DragStart,
}

/// Who a mini press belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PressOwner {
    Egui,
    WmMove,
    WmResize(ResizeDirection),
    Restore,
}

/// One decision for every press on the mini. While the menu is open every
/// press is the sheet's; a press on furniture is egui's; only a gesture on
/// the bare picture moves, resizes or restores the window.
pub(crate) fn route_mini(menu_open: bool, on_picture: bool, gesture: Gesture,
                         zone: Option<ResizeDirection>) -> PressOwner {
    if menu_open || !on_picture {
        return PressOwner::Egui;
    }
    match (gesture, zone) {
        (Gesture::DoubleClick, _) => PressOwner::Restore,
        (Gesture::DragStart, Some(direction)) => PressOwner::WmResize(direction),
        (Gesture::DragStart, None) => PressOwner::WmMove,
    }
}

/// The card's top-left: at the pointer, flipped to the other side of it
/// where it would leave the window, then held inside.
fn card_origin(at: egui::Pos2, size: egui::Vec2, screen: Rect) -> egui::Pos2 {
    let x = if at.x + size.x > screen.right() { at.x - size.x } else { at.x };
    let y = if at.y + size.y > screen.bottom() { at.y - size.y } else { at.y };
    pos2(x.min(screen.right() - size.x).max(screen.left()),
         y.min(screen.bottom() - size.y).max(screen.top()))
}

/// The mini sheet's row pitch, whether the two rows that have keys
/// (Stats, Snapshot) are kept, and whether Auto gain is, for a square of
/// this side. 11 rows at 28 need 308; under that the pitch is 24, under
/// 264 Auto gain goes (10 rows), and under 240 the list is 8.
fn mini_rows(side: f32) -> (f32, bool, bool) {
    (if side >= 308.0 { 28.0 } else { PAGE_PITCH }, side >= 240.0, side >= 264.0)
}

fn stats_index(show: bool, detail: bool) -> usize {
    match (show, detail) {
        (false, _) => 0,
        (true, false) => 1,
        (true, true) => 2,
    }
}

/// The colours a menu is drawn in: the room's own for the card, light on
/// a scrim for the sheet.
struct Look {
    ink: Color32,
    ink_2: Color32,
    hover: Color32,
    bar: Color32,
    line: Color32,
    cell: Color32,
    pitch: f32,
}

impl Look {
    fn paged(&self) -> Look {
        Look { pitch: PAGE_PITCH, ..*self }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

/// What the right end of a row holds.
enum Slot<'a> {
    None,
    /// a shortcut
    Note(&'a str),
    /// the current value, and a caret: the row opens a page
    Page(&'a str),
    /// an on/off square, and its shortcut
    Toggle(bool, &'a str),
}

#[derive(Default)]
struct Outcome {
    close: bool,
    go: Option<MenuPage>,
}

fn fit(painter: &egui::Painter, text: &str, font: FontId, color: Color32,
       room: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: room.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

fn note(painter: &egui::Painter, look: &Look, text: &str, right: &mut f32,
        mid: f32) {
    if text.is_empty() {
        return;
    }
    let galley = painter.layout_no_wrap(
        text.to_owned(), FontId::monospace(12.5), look.ink_2);
    *right -= galley.size().x;
    painter.galley(pos2(*right, mid - galley.size().y / 2.0), galley,
                   look.ink_2);
    *right -= 8.0;
}

/// The one row every menu list is built from (DESIGN §3.6, kind 4): full
/// width, the whole row lights on hover, no frame, no icon, no tooltip.
fn menu_row(ui: &mut egui::Ui, look: &Look, label: &str, slot: Slot<'_>,
            current: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), look.pitch), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 0.0, look.hover);
    }
    if current {
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(2.0, rect.height())), 0.0,
            look.bar);
    }
    let mid = rect.center().y;
    let mut right = rect.right() - PAD;
    match slot {
        Slot::None => {}
        Slot::Note(text) => note(painter, look, text, &mut right, mid),
        Slot::Page(value) => {
            let caret = painter.layout_no_wrap(
                icon::CARET_RIGHT.to_owned(), FontId::proportional(12.0),
                look.ink_2);
            right -= caret.size().x;
            painter.galley(pos2(right, mid - caret.size().y / 2.0), caret,
                           look.ink_2);
            right -= 6.0;
            // in a narrow sheet the label keeps its whole word and
            // the value gives way
            let label_width = painter.layout_no_wrap(
                label.to_owned(), FontId::proportional(14.0), look.ink)
                .size().x;
            let room = right - (rect.left() + PAD) - label_width - 12.0;
            let galley = fit(painter, value, FontId::monospace(12.5),
                             look.ink_2, room);
            right -= galley.size().x;
            painter.galley(pos2(right, mid - galley.size().y / 2.0), galley,
                           look.ink_2);
            right -= 8.0;
        }
        Slot::Toggle(on, key) => {
            let square = Rect::from_min_size(
                pos2(right - 8.0, mid - 4.0), vec2(8.0, 8.0));
            if on {
                painter.rect_filled(square, 0.0, look.bar);
            } else {
                painter.rect_stroke(
                    square, 0.0, egui::Stroke::new(1.0, look.line),
                    egui::StrokeKind::Inside);
            }
            right -= 8.0 + 10.0;
            note(painter, look, key, &mut right, mid);
        }
    }
    let left = rect.left() + PAD;
    let galley = fit(painter, label, FontId::proportional(14.0), look.ink,
                     right - left);
    painter.galley(pos2(left, mid - galley.size().y / 2.0), galley, look.ink);
    response
}

/// A row whose right end is 2 to 4 cells, one of them current. Returns
/// the cell that was clicked.
fn segmented(ui: &mut egui::Ui, look: &Look, label: &str, cells: &[&str],
             current: Option<usize>) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), look.pitch), Sense::hover());
    let mut clicked = None;
    let mid = rect.center().y;
    let mut right = rect.right() - 2.0;
    // a square too narrow for the words keeps the cells and lets the
    // label give way
    let side_pad = if rect.width() < 240.0 { 5.0 } else { 8.0 };
    for (index, cell) in cells.iter().enumerate().rev() {
        let is_current = current == Some(index);
        let color = if is_current { look.ink } else { look.ink_2 };
        let galley = ui.painter().layout_no_wrap(
            (*cell).to_owned(), FontId::proportional(13.0), color);
        let width = galley.size().x + 2.0 * side_pad;
        let cell_rect = Rect::from_min_max(
            pos2(right - width, rect.top() + 2.0),
            pos2(right, rect.bottom() - 2.0));
        let response = ui.interact(
            cell_rect, ui.id().with(("menu-cell", label, index)),
            Sense::click());
        if is_current {
            ui.painter().rect_filled(cell_rect, 0.0, look.cell);
        } else if response.hovered() {
            ui.painter().rect_filled(cell_rect, 0.0, look.hover);
        }
        ui.painter().galley(
            pos2(cell_rect.left() + side_pad, mid - galley.size().y / 2.0),
            galley, color);
        if response.clicked() {
            clicked = Some(index);
        }
        right -= width;
    }
    let left = rect.left() + PAD;
    let galley = fit(ui.painter(), label, FontId::proportional(14.0),
                     look.ink, right - 6.0 - left);
    ui.painter().galley(pos2(left, mid - galley.size().y / 2.0), galley,
                        look.ink);
    clicked
}

fn rule(ui: &mut egui::Ui, look: &Look) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y,
                       egui::Stroke::new(1.0, look.line));
}

impl Shell {
    /// Esc steps back out of a page first, then closes.
    pub(crate) fn menu_escape(&mut self) {
        match self.menu.as_mut() {
            Some(menu) if menu.page != MenuPage::Root => {
                menu.go(MenuPage::Root);
                self.chrome_dirty = true;
            }
            _ => self.close_menu(),
        }
    }

    /// Draw the open menu, if there is one. Called once per frame, after
    /// the picture, so the menu is the last thing laid out and the first
    /// thing hit.
    pub(crate) fn menu_ui(&mut self, ctx: &egui::Context) {
        let Some(mut menu) = self.menu.take() else { return };
        // a menu left open across a mode switch would wear the old
        // mode's shape: it closes instead
        if (menu.kind == MenuKind::Mini) != self.is_mini {
            return;
        }
        let screen = ctx.content_rect();
        let palette = self.active_palette;
        // the beam, lent to the sheet's current-row bar (design 3.5)
        let beam = crate::theme::beam_ink(self.current_theme().beam_color);
        let fade = (menu.page_since.elapsed().as_secs_f32() / PAGE_FADE)
            .min(1.0);
        if fade < 1.0 {
            ctx.request_repaint();
        }
        let page = menu.page;
        let mut outcome = Outcome::default();
        let mut pressed_outside = false;
        match menu.kind {
            MenuKind::Mini => {
                let (pitch, _, _) = mini_rows(screen.width().min(screen.height()));
                let on_scrim = Color32::from_gray(238);
                let look = Look {
                    ink: on_scrim,
                    ink_2: Color32::from_gray(170),
                    hover: Color32::from_white_alpha(26),
                    bar: beam,
                    line: Color32::from_white_alpha(90),
                    cell: mix(Color32::BLACK, palette.accent, 0.45),
                    pitch,
                };
                egui::Area::new(egui::Id::new("phosphor-menu-sheet"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(screen.min)
                    .show(ctx, |ui| {
                        // while the sheet is open every press is its
                        // own: none reaches the picture, none starts a
                        // window move
                        let (rect, _) = ui.allocate_exact_size(
                            screen.size(), Sense::click_and_drag());
                        ui.painter().rect_filled(
                            rect, 0.0, Color32::from_black_alpha(204));
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(rect), |ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                ui.set_opacity(fade);
                                egui::ScrollArea::vertical()
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        outcome = match page {
                                            MenuPage::Root =>
                                                self.menu_mini(ui, &look),
                                            page => self.menu_page(
                                                ui, &look.paged(), page),
                                        };
                                    });
                            });
                    });
                let inside = ctx.input(|input| input.pointer.has_pointer());
                menu.outside_since = if inside {
                    None
                } else {
                    Some(menu.outside_since.unwrap_or_else(Instant::now))
                };
            }
            MenuKind::Full => {
                let look = Look {
                    ink: palette.ink,
                    ink_2: palette.ink_2,
                    hover: mix(palette.surface_2, palette.accent, 0.14),
                    bar: palette.accent,
                    line: palette.line_strong,
                    cell: mix(palette.surface, palette.accent, 0.22),
                    pitch: 28.0,
                };
                let size = menu.size.unwrap_or(vec2(CARD_WIDTH, 0.0));
                let origin = card_origin(menu.at, size, screen.shrink(4.0));
                // the first frame of a page only measures it
                let opacity = if menu.size.is_some() { fade } else { 0.0 };
                let card = egui::Area::new(egui::Id::new("phosphor-menu-card"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(origin)
                    .show(ctx, |ui| {
                        ui.set_opacity(opacity);
                        egui::Frame::NONE
                            .fill(palette.surface)
                            .stroke(egui::Stroke::new(1.0, palette.line_strong))
                            .inner_margin(egui::Margin::symmetric(0, 4))
                            .shadow(egui::Shadow {
                                offset: [0, 4],
                                blur: 12,
                                spread: 0,
                                color: Color32::from_black_alpha(102),
                            })
                            .show(ui, |ui| {
                                ui.set_width(CARD_WIDTH);
                                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                // an Area hands its last size down as
                                // the room to fill: a short page before
                                // a long one would crop the long one
                                ui.set_max_height(screen.height() - 24.0);
                                egui::ScrollArea::vertical()
                                    .max_height(screen.height() - 24.0)
                                    .show(ui, |ui| {
                                        outcome = match page {
                                            MenuPage::Root =>
                                                self.menu_full(ui, &look),
                                            page => self.menu_page(
                                                ui, &look.paged(), page),
                                        };
                                    });
                            });
                    })
                    .response
                    .rect;
                if menu.size != Some(card.size()) {
                    menu.size = Some(card.size());
                    ctx.request_repaint();
                }
                pressed_outside = ctx.input(|input| {
                    input.pointer.any_pressed()
                        && input.pointer.interact_pos()
                            .is_some_and(|at| !card.contains(at))
                });
            }
        }
        let again = ctx.input(|input| input.pointer.secondary_clicked());
        let close = outcome.close
            || (!menu.fresh && (again || pressed_outside));
        menu.fresh = false;
        if let Some(page) = outcome.go {
            menu.go(page);
            ctx.request_repaint();
        }
        if close {
            self.chrome_dirty = true;
            ctx.request_repaint();
        } else {
            self.menu = Some(menu);
        }
    }

    /// The first row: the track and its transport, or Live with no track.
    fn menu_header(&mut self, ui: &mut egui::Ui, look: &Look) {
        let Some((title, subtitle)) = self.player.track_names() else {
            if menu_row(ui, look, "Live",
                        Slot::Toggle(self.capture_on, "Space"), false)
                .clicked()
            {
                self.actions.push(if self.capture_on {
                    UiAction::CaptureOff
                } else {
                    UiAction::CaptureOn
                });
            }
            return;
        };
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), look.pitch), Sense::hover());
        let mid = rect.center().y;
        let mut right = rect.right() - PAD + 4.0;
        let play = if self.player.paused { icon::PLAY } else { icon::PAUSE };
        let buttons = [
            (icon::SKIP_FORWARD, UiAction::PlayerNext),
            (play, UiAction::PlayerTogglePause),
            (icon::SKIP_BACK, UiAction::PlayerPrevious),
        ];
        for (index, (glyph, action)) in buttons.into_iter().enumerate() {
            let button = Rect::from_center_size(
                pos2(right - 12.0, mid), vec2(24.0, 24.0));
            let response = ui.interact(
                button, ui.id().with(("menu-transport", index)),
                Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(button, 0.0, look.hover);
            }
            ui.painter().text(
                button.center(), egui::Align2::CENTER_CENTER, glyph,
                FontId::proportional(16.0), look.ink);
            if response.clicked() {
                self.actions.push(action);
            }
            right -= 24.0;
        }
        let line = match subtitle.as_deref()
            .and_then(crate::on_picture::artist_of)
        {
            Some(artist) => format!("{title} — {artist}"),
            None => title,
        };
        let left = rect.left() + PAD;
        let galley = fit(ui.painter(), &line, FontId::proportional(14.0),
                         look.ink, right - 6.0 - left);
        ui.painter().galley(pos2(left, mid - galley.size().y / 2.0), galley,
                            look.ink);
    }

    /// The local deck's controls the rail has no room for at this width
    /// (design 3.1, item 27): volume, shuffle and repeat under 900, the
    /// vacuum and the playlist too under 560. They act as the rail's
    /// own do, and leave the card open so the change is seen.
    fn menu_deck(&mut self, ui: &mut egui::Ui, look: &Look) {
        use crate::controls::{DeckControl, RailEvent, SizeClass};
        if self.player.playing.is_none() {
            return;
        }
        let class = SizeClass::of(self.scope_rect.width(),
                                  ui.ctx().content_rect().height());
        let moved = |control: DeckControl| control.in_menu(class);
        if moved(DeckControl::Volume) {
            self.menu_volume(ui, look);
        }
        if moved(DeckControl::Vacuum)
            && menu_row(ui, look, "Vacuum",
                        Slot::Toggle(self.settings.vacuum_enabled, ""), false)
                .clicked()
        {
            self.apply_rail_event(RailEvent::Vacuum);
        }
        if moved(DeckControl::Shuffle)
            && menu_row(ui, look, "Shuffle",
                        Slot::Toggle(self.settings.shuffle, ""), false)
                .clicked()
        {
            self.apply_rail_event(RailEvent::Shuffle);
        }
        if moved(DeckControl::Repeat) {
            const REPEATS: [&str; 3] = ["off", "all", "one"];
            let current = REPEATS.iter()
                .position(|mode| *mode == self.settings.repeat_mode);
            if let Some(choice) = segmented(
                ui, look, "Repeat", &["Off", "All", "One"], current)
                && current != Some(choice)
            {
                self.settings.repeat_mode = REPEATS[choice].to_string();
                self.actions.push(UiAction::SaveSettings);
                self.actions.push(UiAction::GaplessRequeue);
            }
        }
        if moved(DeckControl::List)
            && menu_row(ui, look, "Playlist",
                        Slot::Toggle(self.player.panel_open, "L"), false)
                .clicked()
        {
            self.apply_rail_event(RailEvent::List);
        }
    }

    /// A row with the rail's volume chip at its right end.
    fn menu_volume(&mut self, ui: &mut egui::Ui, look: &Look) {
        use crate::controls::{chip, RailEvent, CHIP_WIDTH, CONTROL, VOLUME};
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), look.pitch), Sense::hover());
        let mid = rect.center().y;
        let at = Rect::from_center_size(
            pos2(rect.right() - PAD - CHIP_WIDTH / 2.0, mid),
            vec2(CHIP_WIDTH, CONTROL));
        let mut field = ui.new_child(egui::UiBuilder::new()
            .id_salt("menu-volume").max_rect(at)
            .layout(egui::Layout::left_to_right(egui::Align::Center)));
        let palette = self.active_palette;
        let mut volume = self.settings.playback_volume as f64;
        let output = chip(&mut field, &palette, &VOLUME, &mut volume);
        if output.changed {
            self.apply_rail_event(RailEvent::Volume(volume as f32));
        }
        self.text_focus_ids.extend(output.editing);
        let left = rect.left() + PAD;
        let galley = fit(ui.painter(), "Track volume",
                         FontId::proportional(14.0), look.ink,
                         at.left() - 8.0 - left);
        ui.painter().galley(pos2(left, mid - galley.size().y / 2.0), galley,
                            look.ink);
    }

    fn mode_label(&self) -> &'static str {
        DISPLAY_MODES.iter()
            .find(|(id, _)| *id == self.settings.display_mode)
            .map_or("", |(_, label)| *label)
    }

    fn menu_stats(&mut self, ui: &mut egui::Ui, look: &Look) {
        let current = stats_index(self.settings.show_fps,
                                  self.settings.show_fps_detail);
        if let Some(choice) = segmented(ui, look, "Stats",
                                        &["Off", "FPS", "All"], Some(current))
        {
            self.settings.show_fps = choice > 0;
            self.settings.show_fps_detail = choice > 1;
            self.actions.push(UiAction::SaveSettings);
        }
    }

    /// Auto gain (Ben, 2026-12-08: "right click autogain on/off was a
    /// pretty useful feature"; the old right-click had it and the card
    /// had lost it). The row stays open, as the other toggles do.
    fn menu_auto_gain(&mut self, ui: &mut egui::Ui, look: &Look) {
        if menu_row(ui, look, "Auto gain",
                    Slot::Toggle(self.settings.auto_gain, ""), false)
            .clicked()
        {
            self.toggle_auto_gain();
        }
    }

    /// A row that does one thing and closes the menu.
    fn menu_act(&mut self, ui: &mut egui::Ui, look: &Look, label: &str,
                key: &str, action: UiAction, out: &mut Outcome) {
        if menu_row(ui, look, label, Slot::Note(key), false).clicked() {
            self.actions.push(action);
            out.close = true;
        }
    }

    /// The full window's list. Toggles and segmented cells leave the card
    /// open, so the change is seen where it was made; everything else
    /// closes it.
    fn menu_full(&mut self, ui: &mut egui::Ui, look: &Look) -> Outcome {
        let mut out = Outcome::default();
        self.menu_header(ui, look);
        self.menu_deck(ui, look);
        rule(ui, look);
        let mode = self.mode_label();
        if menu_row(ui, look, "Mode", Slot::Page(mode), false).clicked() {
            out.go = Some(MenuPage::Mode);
        }
        let beam = self.settings.theme_name.clone();
        if menu_row(ui, look, "Beam", Slot::Page(&beam), false).clicked() {
            out.go = Some(MenuPage::Beam);
        }
        let theme = crate::theme::PALETTES.iter()
            .find(|palette| palette.id == self.settings.ui_style)
            .map_or("", |palette| palette.label);
        if menu_row(ui, look, "Theme", Slot::Page(theme), false).clicked() {
            out.go = Some(MenuPage::Theme);
        }
        self.menu_auto_gain(ui, look);
        if menu_row(ui, look, "Grid",
                    Slot::Toggle(self.settings.grid_enabled, "G"), false)
            .clicked()
        {
            self.settings.grid_enabled = !self.settings.grid_enabled;
            self.actions.push(UiAction::RenderTuning);
            self.actions.push(UiAction::SaveSettings);
        }
        if menu_row(ui, look, "Glass",
                    Slot::Toggle(self.settings.scope_glass, ""), false)
            .clicked()
        {
            self.settings.scope_glass = !self.settings.scope_glass;
            self.actions.push(UiAction::RenderTuning);
        }
        self.menu_stats(ui, look);
        // the vacuum has no other control yet: it keeps its row here
        // while an app is the source
        let app_target = self.settings.target_id.as_deref()
            .is_some_and(|id| id.starts_with("app:"));
        if self.player.playing.is_none()
            && (app_target || self.app_vacuum.is_some())
        {
            let on = self.app_vacuum.is_some();
            if menu_row(ui, look, "Vacuum this app", Slot::Toggle(on, ""),
                        false).clicked()
            {
                self.actions.push(UiAction::VacuumApp(!on));
                out.close = true;
            }
        }
        rule(ui, look);
        self.menu_act(ui, look, "Open file…", "O", UiAction::OpenFile,
                      &mut out);
        self.menu_act(ui, look, "Compose", "D", UiAction::ComposeToggle,
                      &mut out);
        // an export with no other door yet (the postcard's door is the
        // playlist drawer's foot, design 3.9)
        if self.composing && self.compose_loop_points.is_some() {
            self.menu_act(ui, look, "Export drawing as WAV", "",
                          UiAction::ExportDrawing, &mut out);
        }
        self.menu_act(ui, look, "Snapshot", "S", UiAction::SaveSnapshot,
                      &mut out);
        self.menu_act(ui, look, "Save last 10 s", "C", UiAction::SaveClip,
                      &mut out);
        rule(ui, look);
        self.menu_act(ui, look, "Mini", "M", UiAction::MiniToggle, &mut out);
        let fullscreen = if self.is_fullscreen {
            "Leave fullscreen"
        } else {
            "Fullscreen"
        };
        self.menu_act(ui, look, fullscreen, "F11",
                      UiAction::FullscreenToggle, &mut out);
        self.menu_act(ui, look, "Quit", "Q", UiAction::Quit, &mut out);
        out
    }

    /// The mini's list: what a mini menu is for (the picture, its size,
    /// its place over a game, the way back) and nothing else.
    fn menu_mini(&mut self, ui: &mut egui::Ui, look: &Look) -> Outcome {
        let mut out = Outcome::default();
        let (_, whole, gain_row) = mini_rows(ui.available_width());
        self.menu_header(ui, look);
        let mode = self.mode_label();
        if menu_row(ui, look, "Mode", Slot::Page(mode), false).clicked() {
            out.go = Some(MenuPage::Mode);
        }
        let beam = self.settings.theme_name.clone();
        if menu_row(ui, look, "Beam", Slot::Page(&beam), false).clicked() {
            out.go = Some(MenuPage::Beam);
        }
        const BACKINGS: [&str; 4] = ["off", "vignette", "solid", "trace"];
        let backing = BACKINGS.iter()
            .position(|name| *name == self.settings.float_backing);
        if let Some(choice) = segmented(
            ui, look, "Backing", &["Off", "Soft", "Solid", "Trace"], backing)
        {
            self.settings.float_backing = BACKINGS[choice].to_string();
            self.actions.push(UiAction::SaveSettings);
        }
        let size = MINI_SIZE_PRESETS.iter()
            .position(|(_, size)| *size == self.settings.mini_size);
        if let Some(choice) = segmented(
            ui, look, "Size", &["S", "M", "L", "XL"], size)
        {
            self.actions.push(
                UiAction::MiniSizePreset(MINI_SIZE_PRESETS[choice].1));
        }
        let pin = self.caps.pin();
        if menu_row(ui, look, pin.label(), Slot::Toggle(self.pin_is_on(), "P"),
                    false).clicked()
        {
            // a refusal answers with its reason in a toast
            self.actions.push(UiAction::PinToggle);
            out.close = true;
        }
        if gain_row {
            self.menu_auto_gain(ui, look);
        }
        if whole {
            self.menu_stats(ui, look);
            self.menu_act(ui, look, "Snapshot", "S", UiAction::SaveSnapshot,
                          &mut out);
        }
        self.menu_act(ui, look, "Restore window", "M", UiAction::MiniToggle,
                      &mut out);
        self.menu_act(ui, look, "Quit", "Q", UiAction::Quit, &mut out);
        out
    }

    /// A page: `‹ Name` goes back, then the choices, the current one
    /// marked. A choice applies and closes.
    fn menu_page(&mut self, ui: &mut egui::Ui, look: &Look, page: MenuPage)
        -> Outcome
    {
        let mut out = Outcome::default();
        let name = match page {
            MenuPage::Mode => "Mode",
            MenuPage::Beam => "Beam",
            MenuPage::Theme => "Theme",
            MenuPage::Playlist => "Playlist",
            MenuPage::Root => return out,
        };
        let back = format!("{}  {name}", icon::CARET_LEFT);
        if menu_row(ui, look, &back, Slot::None, false).clicked() {
            out.go = Some(MenuPage::Root);
        }
        match page {
            MenuPage::Mode => {
                for (id, label) in DISPLAY_MODES {
                    let current = self.settings.display_mode == id;
                    if menu_row(ui, look, label, Slot::None, current)
                        .clicked()
                    {
                        self.settings.display_mode = id.to_string();
                        self.actions.push(UiAction::ModeChanged);
                        out.close = true;
                    }
                }
            }
            MenuPage::Beam => {
                for name in THEME_NAMES {
                    let current = self.settings.theme_name == name;
                    if menu_row(ui, look, name, Slot::None, current).clicked()
                    {
                        self.settings.theme_name = name.to_string();
                        self.actions.push(UiAction::RenderTuning);
                        self.actions.push(UiAction::SaveSettings);
                        out.close = true;
                    }
                }
            }
            MenuPage::Theme => {
                for palette in crate::theme::PALETTES {
                    let current = self.settings.ui_style == palette.id;
                    if menu_row(ui, look, palette.label, Slot::None, current)
                        .clicked()
                    {
                        self.settings.ui_style = palette.id.to_string();
                        self.actions.push(UiAction::SaveSettings);
                        out.close = true;
                    }
                }
            }
            MenuPage::Playlist => {
                let rows = self.player.playlist_rows();
                if rows.is_empty() {
                    menu_row(ui, look, "No tracks. Open a file (O).", Slot::None,
                             false);
                }
                for (index, (title, current)) in rows.iter().enumerate() {
                    if menu_row(ui, look, title, Slot::None, *current).clicked()
                        && let Some(path) = self.player.playlist.get(index)
                    {
                        self.actions.push(UiAction::PlayPath(path.clone()));
                        out.close = true;
                    }
                }
            }
            MenuPage::Root => {}
        }
        out
    }

    /// L in the mini (item 31): the playlist is a page of the sheet.
    /// L opens the sheet on it, and closes the sheet while it shows it.
    pub(crate) fn toggle_mini_playlist(&mut self) {
        if self.menu.as_ref().is_some_and(|menu| menu.page == MenuPage::Playlist) {
            self.close_menu();
            return;
        }
        let mut menu = MenuState::open(true, egui::Pos2::ZERO);
        menu.go(MenuPage::Playlist);
        self.menu = Some(menu);
        self.chrome_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_menu_owns_every_mini_press() {
        for gesture in [Gesture::DoubleClick, Gesture::DragStart] {
            for zone in [None, Some(ResizeDirection::SouthEast)] {
                assert_eq!(route_mini(true, true, gesture, zone),
                           PressOwner::Egui);
            }
        }
    }

    #[test]
    fn a_press_on_furniture_is_never_a_window_grab() {
        for gesture in [Gesture::DoubleClick, Gesture::DragStart] {
            assert_eq!(
                route_mini(false, false, gesture,
                           Some(ResizeDirection::East)),
                PressOwner::Egui);
        }
    }

    #[test]
    fn the_bare_picture_moves_resizes_and_restores() {
        assert_eq!(route_mini(false, true, Gesture::DragStart, None),
                   PressOwner::WmMove);
        assert_eq!(
            route_mini(false, true, Gesture::DragStart,
                       Some(ResizeDirection::NorthWest)),
            PressOwner::WmResize(ResizeDirection::NorthWest));
        // a double-click restores from a corner too: it is not a drag
        assert_eq!(
            route_mini(false, true, Gesture::DoubleClick,
                       Some(ResizeDirection::NorthWest)),
            PressOwner::Restore);
    }

    #[test]
    fn the_card_flips_at_the_edges_and_stays_inside() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        let size = vec2(248.0, 400.0);
        // room on both sides: the pointer is its top-left corner
        assert_eq!(card_origin(pos2(100.0, 50.0), size, screen),
                   pos2(100.0, 50.0));
        // against the right edge: it opens leftward
        assert_eq!(card_origin(pos2(900.0, 50.0), size, screen),
                   pos2(652.0, 50.0));
        // against the bottom: it opens upward
        assert_eq!(card_origin(pos2(100.0, 500.0), size, screen),
                   pos2(100.0, 100.0));
        // nowhere to flip to: held inside rather than cut off
        let origin = card_origin(pos2(100.0, 300.0), size, screen);
        assert_eq!(origin, pos2(100.0, 0.0));
        assert!(screen.contains_rect(Rect::from_min_size(origin, size)));
    }

    #[test]
    fn the_mini_list_fits_its_square_without_scrolling() {
        for side in 192..=1000 {
            let (pitch, whole, gain_row) = mini_rows(side as f32);
            let rows = 8.0 + if whole { 2.0 } else { 0.0 }
                + if gain_row { 1.0 } else { 0.0 };
            assert!(rows * pitch <= side as f32, "side {side}");
        }
        assert_eq!(mini_rows(308.0), (28.0, true, true));
        assert_eq!(mini_rows(280.0), (24.0, true, true));
        assert_eq!(mini_rows(250.0), (24.0, true, false));
        assert_eq!(mini_rows(200.0), (24.0, false, false));
    }

    #[test]
    fn stats_cells_follow_the_f_key_cycle() {
        assert_eq!(stats_index(false, false), 0);
        assert_eq!(stats_index(false, true), 0);
        assert_eq!(stats_index(true, false), 1);
        assert_eq!(stats_index(true, true), 2);
    }
}
