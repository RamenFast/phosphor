//! The keys card (design 3.11, item 32): `?`, `H` or F1 shows every
//! single key on one card, centred over a 40 % black wash on the scope.
//! The same key, Esc or a click on the wash closes it; its foot opens
//! the manual. The manual's own keys table reads from `groups` too, so
//! the two never disagree. On a desk whose compositor binds chords to
//! Phosphor (Greenhouse on Sway), those chords get a group of their own.

use egui::text::LayoutJob;
use egui::{pos2, vec2, Color32, FontId, Id, Rect, Sense, Stroke, Ui};

use crate::controls::{data_font, label_job};
use crate::theme::Palette;

/// The card's width in a window wide enough for it.
pub(crate) const CARD_WIDTH: f32 = 520.0;
/// The least room the card leaves at a narrow window's edges.
const MARGIN: f32 = 12.0;
/// The card's padding inside its line.
const PAD: f32 = 16.0;
/// The key column; the action column takes the rest. Wide enough for
/// `Super+Ctrl+P` on one line.
pub(crate) const KEY_COLUMN: f32 = 112.0;
/// A head's row, its hairline at the bottom (the section head's look).
const HEAD: f32 = 24.0;
/// The space over every head but the first.
const HEAD_GAP: f32 = 8.0;
/// A key's row, unless its action wraps. At 20 (and heads at 24) every
/// group, the desk's included, shows in a 700 px window without a scroll.
const ROW: f32 = 20.0;
/// The foot's row under its hairline.
const FOOT: f32 = 28.0;
/// The wash over the scope: black at 40 %.
pub(crate) const WASH: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 102);

/// Every single key under its head (design 3.11): the key as the
/// keyboard reads it, then what it does.
pub(crate) const KEYS: [Group; 5] = [
    ("Play", &[
        ("Space", "play / pause · capture on or off"),
        ("O", "open an audio file"),
        ("L", "playlist drawer"),
        ("D", "compose — draw a shape"),
    ]),
    ("View", &[
        ("G", "graticule"),
        ("F", "stats, top middle: fps → all → off"),
        ("← → ↑ ↓", "orbit a 3D view"),
        ("right-click", "the menu: mode, beam, auto gain, the rest"),
    ]),
    ("Capture", &[
        ("S", "snapshot"),
        ("C", "10 s clip"),
    ]),
    ("Window", &[
        ("M", "mini"),
        ("F11", "fullscreen"),
        ("? · H · F1", "this card"),
        ("Esc", "close or leave what is open · else quit"),
        ("Q", "quit"),
    ]),
    ("Float", &[
        ("P", "the scope over everything, a game too · back"),
        ("drag · wheel", "while placing it: move · size · Esc or Enter sets"),
    ]),
];

/// A head and its keys.
pub(crate) type Group = (&'static str, &'static [(&'static str, &'static str)]);

/// The chords a Greenhouse desk binds to Phosphor in Sway (SetupScripts
/// `dotfiles/sway/config`, D-127): the compositor's keys, not this
/// window's, so they work from a game too. Shown only on such a desk.
pub(crate) const DESK_KEYS: Group = ("Desk", &[
    ("Super+O", "show or hide Phosphor"),
    ("Super+Ctrl+P", "the float, from anywhere · again takes it away"),
    ("Super+Ctrl+O", "place the float by hand"),
]);

/// Whether this is such a desk: Sway is the compositor and the helper its
/// chords run (`phosphor-toggle`) is on the PATH. Asked once.
pub(crate) fn on_a_bound_desk() -> bool {
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        std::env::var_os("SWAYSOCK").is_some()
            && std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path)
                .any(|dir| dir.join("phosphor-toggle").is_file()))
    })
}

/// Every group the card and the manual show: `KEYS`, then the desk's.
pub(crate) fn groups(desk: bool) -> impl Iterator<Item = Group> {
    KEYS.into_iter().chain(desk.then_some(DESK_KEYS))
}

/// The foot's words: where the rest is.
pub(crate) const FOOT_TEXT: &str = "Open the manual ›";

#[derive(Default, Debug, PartialEq)]
pub(crate) struct CardOut {
    /// the wash was clicked
    pub closed: bool,
    /// the foot was clicked: open the manual
    pub manual: bool,
}

fn body_font() -> FontId {
    FontId::proportional(14.0)
}

fn wrapped(text: &str, font: FontId, color: Color32, width: f32) -> LayoutJob {
    LayoutJob::simple(text.to_owned(), font, color, width)
}

/// The card's width in `window`: 520, or the window less its margins.
pub(crate) fn card_width(window: Rect) -> f32 {
    CARD_WIDTH.min(window.width() - 2.0 * MARGIN).max(0.0)
}

/// The keys card over the whole window: the wash, then the card.
pub(crate) fn keys_card(ctx: &egui::Context, palette: &Palette, desk: bool) -> CardOut {
    let window = ctx.content_rect();
    egui::Area::new(Id::new("keys-card"))
        .order(egui::Order::Foreground)
        .fixed_pos(window.min)
        .movable(false)
        .default_size(window.size())
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| card(ui, palette, window, desk)).inner
}

fn card(ui: &mut Ui, palette: &Palette, window: Rect, desk: bool) -> CardOut {
    let mut out = CardOut::default();
    ui.set_clip_rect(window);
    let wash = ui.allocate_rect(window, Sense::click());
    ui.painter().rect_filled(window, 0.0, WASH);
    let width = card_width(window);
    let action_width = width - 2.0 * PAD - KEY_COLUMN;
    // lay the rows out first: the card's height is theirs
    let painter = ui.painter().clone();
    let groups: Vec<_> = groups(desk).map(|(head, keys)| {
        let rows: Vec<_> = keys.iter().map(|(key, what)| {
            let key = painter.layout_job(wrapped(key, data_font(), palette.ink_2,
                                                  KEY_COLUMN - 8.0));
            let what = painter.layout_job(wrapped(what, body_font(), palette.ink,
                                                   action_width));
            let height = ROW.max(what.size().y + 2.0);
            (key, what, height)
        }).collect();
        (painter.layout_job(label_job(head, palette.ink_2)), rows)
    }).collect();
    let rows_height = groups.iter().enumerate().map(|(i, (_, rows))| {
        HEAD + if i > 0 { HEAD_GAP } else { 0.0 }
            + rows.iter().map(|(_, _, h)| h).sum::<f32>()
    }).sum::<f32>();
    // the foot under the rows: a gap, its hairline, its row
    let foot_height = HEAD_GAP + 1.0 + FOOT;
    let height = 2.0 * PAD + rows_height + foot_height;
    // never taller than the window less its margins: the rows scroll
    // and the foot stays
    let size = vec2(width, height.min(window.height() - 2.0 * MARGIN).max(0.0));
    let mut rect = Rect::from_center_size(window.center(), size);
    rect = rect.translate(vec2(0.0, (window.top() + MARGIN - rect.top()).max(0.0)));
    let card = ui.allocate_rect(rect, Sense::click());
    painter.rect(rect, 0.0, palette.surface, Stroke::new(1.0, palette.line_strong),
                 egui::StrokeKind::Inside);
    let painter = painter.with_clip_rect(rect.shrink(1.0).intersect(window));
    let left = rect.left() + PAD;
    let right = rect.right() - PAD;
    // the rows' window: from the top pad to the foot; its scroll bar
    // lies in the right pad, clear of the words
    let body = Rect::from_min_max(
        pos2(left, rect.top() + PAD),
        pos2(rect.right() - 2.0, (rect.bottom() - PAD - foot_height).max(rect.top() + PAD)));
    let mut rows_ui = ui.new_child(egui::UiBuilder::new().id_salt("keys-card-rows")
        .max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
    rows_ui.set_clip_rect(body.intersect(window));
    rows_ui.spacing_mut().scroll = crate::drawer::drawer_scroll_style();
    egui::ScrollArea::vertical().id_salt("keys-card-scroll")
        .auto_shrink([false, false]).max_height(body.height())
        .show(&mut rows_ui, |ui| {
        let (area, _) = ui.allocate_exact_size(vec2(right - left, rows_height),
                                               Sense::hover());
        let painter = ui.painter();
        let mut y = area.top();
        for (i, (head, rows)) in groups.into_iter().enumerate() {
            if i > 0 {
                y += HEAD_GAP;
            }
            painter.galley(pos2(left, y + (HEAD - head.size().y) / 2.0), head,
                           palette.ink_2);
            painter.hline(left..=right, y + HEAD - 0.5, Stroke::new(1.0, palette.line));
            y += HEAD;
            for (key, what, height) in rows {
                painter.galley(pos2(left, y + (ROW - key.size().y) / 2.0), key,
                               palette.ink_2);
                // one line sits in the row's middle; a wrapped one
                // starts at the key's line
                let top = if what.size().y < ROW { (ROW - what.size().y) / 2.0 }
                          else { 2.0 };
                painter.galley(pos2(left + KEY_COLUMN, y + top), what, palette.ink);
                y += height;
            }
        }
    });
    let mut y = body.bottom() + HEAD_GAP;
    painter.hline(left..=right, y + 0.5, Stroke::new(1.0, palette.line));
    y += 1.0;
    let foot = Rect::from_min_max(pos2(left, y), pos2(right, y + FOOT))
        .intersect(rect.shrink(1.0));
    let galley = painter.layout_job(wrapped(FOOT_TEXT, body_font(), palette.accent,
                                            right - left));
    painter.galley(pos2(left, foot.center().y - galley.size().y / 2.0), galley,
                   palette.accent);
    let link = ui.interact(foot, Id::new("keys-card-foot"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    out.manual = link.clicked();
    out.closed = wash.clicked() && !card.clicked();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawer::tests::{context, input, painted_text};

    fn frame(ctx: &egui::Context, raw: egui::RawInput) -> (egui::FullOutput, CardOut) {
        frame_on(ctx, raw, false)
    }

    fn frame_on(ctx: &egui::Context, raw: egui::RawInput, desk: bool)
                -> (egui::FullOutput, CardOut) {
        let palette = crate::theme::palette("blossom-dark");
        let mut out = CardOut::default();
        let output = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |_| ());
            out = keys_card(ctx, &palette, desk);
        });
        (output, out)
    }

    /// The desk's chords: their own group, last, only on such a desk; each
    /// chord on one line in the key column.
    #[test]
    fn a_bound_desk_gets_its_chords_and_no_other_desk_does() {
        for width in [1100.0, 520.0, 316.0] {
            let ctx = context();
            frame_on(&ctx, input(width, 900.0), true);
            let (output, _) = frame_on(&ctx, input(width, 900.0), true);
            let texts = painted_text(&output);
            let at = |needle: &str| texts.iter().find(|t| t.text == needle)
                .unwrap_or_else(|| panic!("`{needle}` is painted at {width}")).rect;
            assert!(at("DESK").top() > at("FLOAT").top());
            let key_x = at("Space").left();
            for (key, _) in DESK_KEYS.1 {
                assert_eq!(at(key).left(), key_x, "`{key}` in the key column");
                assert!(at(key).height() < ROW, "`{key}` on one line at {width}");
            }
            let ctx = context();
            frame(&ctx, input(width, 900.0));
            let (plain, _) = frame(&ctx, input(width, 900.0));
            assert!(!painted_text(&plain).iter().any(|t| t.text.contains("Super")),
                    "no chords where nothing binds them, at {width}");
        }
        assert_eq!(groups(false).count(), 5);
        assert_eq!(groups(true).last().map(|(head, _)| head), Some("Desk"));
    }

    /// The card's painted body: the surface rect with its 1 px line.
    fn card_rect(output: &egui::FullOutput, palette: &Palette) -> Rect {
        output.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape) if shape.fill == palette.surface
                && shape.stroke == Stroke::new(1.0, palette.line_strong) => Some(shape.rect),
            _ => None,
        }).expect("the card is painted")
    }

    /// Item 32 (design 3.11): the card is centred, 520 wide or the
    /// window less 12 a side, over a 40 % black wash on the whole
    /// window painted under it; its five heads come in order, every
    /// key and action is painted whole inside the card, keys in one
    /// column and actions in another, and the foot names the manual.
    #[test]
    fn the_keys_card_reads_whole_at_every_width() {
        let palette = crate::theme::palette("blossom-dark");
        for width in [1100.0, 800.0, 520.0, 316.0] {
            let ctx = context();
            // tall enough that no row scrolls (the short window has its
            // own test): at 316 the actions wrap and the card is long
            frame(&ctx, input(width, 1000.0));
            let (output, _) = frame(&ctx, input(width, 1000.0));
            let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 1000.0));
            let card = card_rect(&output, &palette);
            assert_eq!(card.width(), CARD_WIDTH.min(width - 24.0), "at {width}");
            assert!((card.center() - window.center()).length() < 0.01,
                    "centred at {width}: {card:?}");
            assert!(window.contains_rect(card), "inside the window at {width}");
            let fills: Vec<(Rect, Color32)> = output.shapes.iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(shape) => Some((shape.rect, shape.fill)),
                    _ => None,
                }).collect();
            let wash = fills.iter().position(|(r, f)| *f == WASH && *r == window)
                .expect("the wash covers the window");
            let body = fills.iter().position(|(r, _)| *r == card).unwrap();
            assert!(wash < body, "the wash is under the card");
            assert_eq!(WASH.a(), 102, "40 % of 255");
            let texts = painted_text(&output);
            for text in &texts {
                assert!(card.contains_rect(text.rect),
                        "`{}` past the card at {width}: {:?}", text.text, text.rect);
                assert!(text.clip.expand(0.5).contains_rect(text.rect),
                        "`{}` cut at {width}", text.text);
            }
            // glyphs are read back without telling a space from none
            let at = |needle: &str| texts.iter()
                .find(|t| t.text.replace(' ', "") == needle.replace(' ', ""))
                .unwrap_or_else(|| panic!("`{needle}` is painted at {width}")).rect;
            let heads: Vec<f32> = ["PLAY", "VIEW", "CAPTURE", "WINDOW",
                                   "FLOAT"].iter()
                .map(|head| at(head).top()).collect();
            assert!(heads.windows(2).all(|pair| pair[0] < pair[1]), "{heads:?}");
            let key_x = at("Space").left();
            let action_x = at("graticule").left();
            for (_, keys) in KEYS {
                for (key, _) in keys {
                    assert_eq!(at(key).left(), key_x,
                               "`{key}` in the key column at {width}");
                }
            }
            assert_eq!(at("snapshot").left(), action_x);
            assert!(texts.iter().any(|t| t.text == "Open the manual ›"),
                    "the foot asks for no book, a narrow strip has none");
        }
    }

    /// F4 of the 4.9 look: in a window shorter than the card (1100 x
    /// 500, the card wants ~520) the card is the window less 12 a side;
    /// its foot is painted whole, the rows end above it, and a wheel
    /// over the card scrolls the rows until the last one, `Q`, reads
    /// whole, the foot still in place. Esc's action is one line at the
    /// card's full 520 and at a 520 window.
    #[test]
    fn a_short_window_scrolls_the_rows_and_keeps_the_foot() {
        let palette = crate::theme::palette("blossom-dark");
        let ctx = context();
        let (w, h) = (1100.0, 500.0);
        frame(&ctx, input(w, h));
        let (output, _) = frame(&ctx, input(w, h));
        let card = card_rect(&output, &palette);
        assert!(card.height() <= h - 24.0 + 0.01, "{card:?}");
        let whole = |output: &egui::FullOutput, text: &str| painted_text(output).into_iter()
            .find(|t| t.text == text)
            .filter(|t| t.clip.expand(0.5).contains_rect(t.rect) && card.contains_rect(t.rect))
            .map(|t| t.rect);
        let foot = whole(&output, FOOT_TEXT).expect("the foot reads whole");
        assert!(whole(&output, "quit").is_none(), "Q's row is below the fold at first");
        let esc = whole(&output, "close or leave what is open · else quit");
        let mut raw = input(w, h);
        raw.events = vec![egui::Event::PointerMoved(card.center()),
                          egui::Event::MouseWheel {
                              unit: egui::MouseWheelUnit::Point,
                              delta: vec2(0.0, -2000.0),
                              modifiers: Default::default(),
                          }];
        let mut last = None;
        for n in 0..40 {
            raw.time = Some(n as f64 * 0.05);
            last = Some(frame(&ctx, raw.clone()).0);
            raw.events = vec![egui::Event::PointerMoved(card.center())];
        }
        let scrolled = last.unwrap();
        let q = whole(&scrolled, "quit").expect("Q's row reads whole after the wheel");
        assert!(q.bottom() <= foot.top(), "the rows end above the foot: {q:?} {foot:?}");
        assert_eq!(whole(&scrolled, FOOT_TEXT), Some(foot), "the foot stays");
        let esc = esc.or_else(|| whole(&scrolled, "close or leave what is open · else quit"))
            .expect("Esc's row reads whole");
        assert!(esc.height() < ROW, "Esc's action is one line at 520: {esc:?}");
        // and in a 520 window, the card 496 wide
        let ctx = context();
        frame(&ctx, input(520.0, 900.0));
        let (output, _) = frame(&ctx, input(520.0, 900.0));
        let esc = painted_text(&output).into_iter()
            .find(|t| t.text == "close or leave what is open · else quit")
            .expect("Esc's row at 520").rect;
        assert!(esc.height() < ROW, "one line in a 520 window: {esc:?}");
    }

    /// Item 32: a click on the foot asks for the manual, a click on the
    /// wash closes the card, a click on the card itself does neither.
    #[test]
    fn the_foot_opens_the_manual_and_the_wash_closes() {
        let palette = crate::theme::palette("blossom-dark");
        let ctx = context();
        frame(&ctx, input(1100.0, 700.0));
        let (output, _) = frame(&ctx, input(1100.0, 700.0));
        let card = card_rect(&output, &palette);
        let foot = painted_text(&output).into_iter()
            .find(|t| t.text.contains("manual")).unwrap().rect;
        let run = |at: egui::Pos2| {
            let press = |pressed| egui::Event::PointerButton {
                pos: at, button: egui::PointerButton::Primary, pressed,
                modifiers: Default::default(),
            };
            let mut raw = input(1100.0, 700.0);
            raw.events = vec![egui::Event::PointerMoved(at)];
            frame(&ctx, raw.clone());
            raw.events = vec![press(true)];
            frame(&ctx, raw.clone());
            raw.events = vec![press(false)];
            frame(&ctx, raw).1
        };
        assert_eq!(run(foot.center()), CardOut { closed: false, manual: true });
        assert_eq!(run(pos2(20.0, 20.0)), CardOut { closed: true, manual: false });
        assert_eq!(run(card.center()), CardOut::default());
    }
}
