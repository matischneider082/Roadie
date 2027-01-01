//! The song as a row of bars. One drag chooses a passage, or a tap on its first and one on its last bar, and both can
//! be typed.

use crate::{
    theme::{self, size},
    ui::widgets::{line, line_width, paint, text_field, Button},
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Id, Key, Rect, Response, Sense, Ui, WidgetInfo,
};
use rh_practice::{Settings, Song};

/// The first and the last bar that are played, of a song with so many.
pub(super) fn ends(s: &Settings, bars: u32) -> [u32; 2] {
    let first = s.first.clamp(1, bars.max(1));
    let last = if s.last == 0 { bars } else { s.last };
    [first, last.clamp(first, bars.max(1))]
}

/// A song can go on a little behind its last bar line, so its last bar is written as 0, which is the end.
pub(super) fn choose(s: &mut Settings, first: u32, last: u32, bars: u32) {
    (s.first, s.last) = (first, if last >= bars { 0 } else { last });
}

/// "bars 3–5", or nothing for the whole song.
pub(super) fn words(s: &Settings, bars: u32) -> String {
    match ends(s, bars) {
        [1, last] if last == bars => String::new(),
        [first, last] if first == last => format!("bar {first}"),
        [first, last] => format!("bars {first}–{last}"),
    }
}

/// "8 bars"
pub(super) fn count(bars: u32) -> String {
    format!("{bars} {}", if bars == 1 { "bar" } else { "bars" })
}

#[derive(Default)]
pub(super) struct Bars {
    /// The bar of the first tap. The next one closes the passage.
    anchor: Option<u32>,
    /// What stands in the two fields, and which of them is being written in.
    typed: [String; 2],
    writing: Option<usize>,
    /// It gets the cursor back in the next picture.
    again: Option<usize>,
}

/// Between two numbers above the bars.
const NUMBERS: f32 = 44.0;

impl Bars {
    /// A row of controls, and under it the bars.
    pub const HEIGHT: f32 = 112.0;
    const STRIP: f32 = 56.0;
    /// Of it, the part in which the bars are numbered.
    const HEAD: f32 = 18.0;

    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        s: &mut Settings,
        repeat: &mut bool,
        song: &Song,
    ) {
        let bars = song.bars();
        self.controls(
            ui,
            rect.with_max_y(rect.top() + size::TOUCH),
            s,
            repeat,
            bars,
        );
        self.strip(
            ui,
            rect.with_min_y(rect.bottom() - Self::STRIP),
            s,
            song,
            bars,
        );
    }

    fn controls(&mut self, ui: &mut Ui, row: Rect, s: &mut Settings, repeat: &mut bool, bars: u32) {
        let title = line(
            ui.painter(),
            row.left_center(),
            Align2::LEFT_CENTER,
            "Bars",
            &theme::medium(21.0),
            theme::IVORY,
            120.0,
        );
        super::said::aloud(ui, title, "bars", Role::Heading, "Bars");
        let mut x = title.right() + 28.0;
        for (which, name) in ["First bar", "Last bar"].into_iter().enumerate() {
            let font = theme::label(size::LABEL);
            let at = pos2(x, row.center().y);
            let left = Align2::LEFT_CENTER;
            x = line(ui.painter(), at, left, name, &font, theme::CHOICE, 120.0).right() + 10.0;
            // A field a little higher than the row has its words in the middle.
            let field = Rect::from_min_size(pos2(x, row.top()), vec2(68.0, row.height()));
            let field = field.expand2(vec2(0.0, 4.0));
            let now = ends(s, bars);
            if let Some(bar) = self.number(ui, field, which, name, now[which]) {
                let bar = bar.clamp(1, bars);
                // The other end moves along rather than being passed.
                let [first, last] = match which {
                    0 => [bar, now[1].max(bar)],
                    _ => [now[0].min(bar), bar],
                };
                choose(s, first, last, bars);
                self.anchor = None;
            }
            x = field.right() + 24.0;
        }
        let place = |button: &Button, x: f32| {
            Rect::from_min_size(pos2(x, row.top()), vec2(button.size(ui).x, row.height()))
        };
        let button = Button::new("Repeat these bars").lamp(*repeat);
        let at = place(&button, x);
        if button.at(ui, at).clicked() {
            *repeat = !*repeat;
        }
        let whole = ends(s, bars) == [1, bars];
        let button = Button::new("Whole song").enabled(!whole);
        let wide = button.size(ui).x;
        let at = place(&button, row.right() + Button::AIR - wide);
        if button.at(ui, at).clicked() {
            choose(s, 1, bars, bars);
            self.anchor = None;
        }
    }

    /// A field for a number. What was typed counts once the cursor leaves it, or with Enter; Escape takes it back.
    fn number(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        which: usize,
        name: &str,
        value: u32,
    ) -> Option<u32> {
        let id = Id::unique(("play a song: bar", which));
        if self.again == Some(which) {
            self.again = None;
            ui.memory_mut(|m| m.request_focus(id));
        }
        let wrote = self.writing == Some(which);
        let typed = &mut self.typed[which];
        if !wrote {
            *typed = value.to_string();
        }
        let response = text_field(ui, rect, id, typed, theme::label(size::VIEW));
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_label(name);
            node.set_description("Type a number, then press Enter");
        });
        typed.retain(|c| c.is_ascii_digit());
        typed.truncate(5);
        if response.has_focus() {
            self.writing = Some(which);
            return None;
        }
        if !wrote {
            return None;
        }
        self.writing = None;
        let (back, enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if enter {
            self.again = Some(which);
            ui.ctx().request_repaint();
        }
        typed.parse().ok().filter(|bar| !back && *bar != value)
    }

    fn strip(&mut self, ui: &Ui, rect: Rect, s: &mut Settings, song: &Song, bars: u32) {
        let id = ui.unique_id().with("the bars of the song");
        // The keys choose bars in the two fields, so this is no stop for them.
        let response = ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
        self.choose_by_hand(ui, rect, &response, s, bars);
        let chosen = ends(s, bars);
        response.widget_info(|| WidgetInfo::labeled(Role::Group, true, "Bars"));
        let words = match chosen {
            [first, last] if first == last => format!("Bar {first} of {bars}"),
            [first, last] => format!("Bars {first} to {last} of {bars}"),
        };
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_value(words));
        if ui.is_rect_visible(rect) {
            draw(ui, rect, &response, chosen, song, s.part);
        }
    }

    fn choose_by_hand(
        &mut self,
        ui: &Ui,
        rect: Rect,
        response: &Response,
        s: &mut Settings,
        bars: u32,
    ) {
        let bar = |x: f32| {
            let share = ((x - rect.left()) / rect.width()).clamp(0.0, 0.999_999);
            (share * bars as f32) as u32 + 1
        };
        let Some(at) = response.interact_pointer_pos() else {
            return;
        };
        let to = bar(at.x);
        let from = if response.clicked() {
            match self.anchor.take() {
                Some(first) if first != to => first,
                _ => {
                    self.anchor = Some(to);
                    to
                }
            }
        } else if response.dragged() || response.drag_stopped() {
            self.anchor = None;
            let begun = ui.input(|i| i.pointer.press_origin());
            begun.map_or(to, |begun| bar(begun.x))
        } else {
            return;
        };
        if response.drag_stopped() {
            return;
        }
        choose(s, from.min(to), from.max(to), bars);
    }
}

fn draw(ui: &Ui, rect: Rect, response: &Response, chosen: [u32; 2], song: &Song, part: usize) {
    let painter = ui.painter();
    let bars = song.bars();
    let wide = rect.width() / bars as f32;
    let x = |bar: u32| rect.left() + wide * (bar - 1) as f32;
    let body = rect.with_min_y(rect.top() + Bars::HEAD);
    let passage = body
        .with_min_x(x(chosen[0]))
        .with_max_x(x(chosen[1] + 1).max(x(chosen[0]) + 3.0));
    painter.rect_filled(body, size::REGION, theme::LOW);
    painter.rect_filled(passage, size::REGION, theme::TOUCH);
    if response.hovered() && !ui.input(|i| i.any_touches()) {
        paint::across(
            painter,
            passage.x_range(),
            body.bottom() - 1.0,
            2.0,
            theme::QUIET,
        );
    }

    let font = theme::label(size::SMALL);
    let widest = line_width(painter, &bars.to_string(), &font) + 14.0;
    let step = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512]
        .into_iter()
        .find(|step| *step as f32 * wide >= widest.max(NUMBERS.min(widest * 1.5)))
        .unwrap_or(1024);
    let mut lines = paint::Lines::new(painter);
    for bar in 1..=bars {
        let numbered = (bar - 1) % step == 0;
        // Lines that stand closer than this would be a grey field.
        if bar > 1 && (numbered || wide >= 6.0) {
            lines.down(x(bar), body.y_range(), 1.0, theme::HAIR);
        }
        if numbered {
            let is_in = (chosen[0]..=chosen[1]).contains(&bar);
            let ink = if is_in { theme::IVORY } else { theme::QUIET };
            let at = pos2(x(bar) + 2.0, rect.top() + Bars::HEAD / 2.0 - 1.0);
            let room = rect.right() - at.x;
            line(
                painter,
                at,
                Align2::LEFT_CENTER,
                &bar.to_string(),
                &font,
                ink,
                room,
            );
        }
    }
    lines.paint(painter);
    notes(ui, body, passage, song, part);
}

/// The part as it looks in the arrangement: where there is something to play, and whether it goes up or down.
fn notes(ui: &Ui, body: Rect, passage: Rect, song: &Song, part: usize) {
    /// Notes that stand closer than this are one mark.
    const COLUMN: f32 = 3.0;
    let Some(part) = song.parts.get(part) else {
        return;
    };
    let keys = || part.notes.iter().flat_map(|note| &note.keys);
    let (Some(low), Some(high)) = (keys().min(), keys().max()) else {
        return;
    };
    let length = f64::from(song.bars()) * f64::from(song.beats) * 60.0 / f64::from(song.bpm);
    let inner = body.shrink2(vec2(1.0, 7.0));
    let y = |key: u8| {
        let share = f32::from(key - low) / f32::from(high - low).max(1.0);
        inner.bottom() - share * inner.height()
    };
    let painter = ui.painter();
    let mark = |column: i32, top: f32, bottom: f32| {
        let left = body.left() + column as f32 * COLUMN;
        let at = Rect::from_min_max(
            pos2(left + 1.0, top - 1.5),
            pos2(left + COLUMN, bottom + 1.5),
        );
        let is_in = passage.x_range().contains(at.center().x);
        let ink = if is_in {
            theme::CHOICE
        } else {
            theme::ENGRAVED
        };
        painter.rect_filled(at, 0, ink);
    };
    let mut open: Option<(i32, f32, f32)> = None;
    for note in &part.notes {
        let (Some(least), Some(most)) = (note.keys.iter().min(), note.keys.iter().max()) else {
            continue;
        };
        let share = ((note.time - song.offset) / length) as f32;
        if !(0.0..1.0).contains(&share) {
            continue;
        }
        let column = (share * body.width() / COLUMN) as i32;
        let (top, bottom) = (y(*most), y(*least));
        open = Some(match open {
            Some((at, a, b)) if at == column => (at, a.min(top), b.max(bottom)),
            before => {
                if let Some((at, a, b)) = before {
                    mark(at, a, b);
                }
                (column, top, bottom)
            }
        });
    }
    if let Some((at, a, b)) = open {
        mark(at, a, b);
    }
}
