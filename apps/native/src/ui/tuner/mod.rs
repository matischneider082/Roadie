//! The tuner: something to look at over the neck, from two metres away, with one hand on a peg. It
//! fills the view under the top bar while `studio.tuner_is_open()`.
//!
//! ```text
//! Standard, 440 Hz                                                    Close
//!                  8          A           Tighten
//!              cents low        2
//! E ------------------------| In |--------------------------- Not heard yet
//! B ------------------------|tune|--------------------------- In tune
//! ```
//!
//! The strings lie where they lie in Play, and are the only scale there is. After a strum the marks of all six move at
//! once, so that the whole guitar is seen at a glance, and the note is that of the string that needs it most.

mod cable;
mod dial;
#[cfg(test)]
mod page_tests;
mod settings;
mod strings;
mod words;

pub use cable::at_rest;

use super::{
    ai::parts,
    widgets::{balanced, line, line_width, Button, Icon},
    UiState,
};
use crate::{
    studio::{GuitarLink, Studio},
    theme::{self, size, Measures},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align, Align2, Context, Id, Pos2, Rect, Ui};
use rh_model::{EngineStatus, GuitarMode, InputConfig, ModeSetting, TransportState, STRINGS};
use rh_tuner::{Choice, Hint, Reading, Source, State};
use words::{Offer, Words};

/// Where the pitch comes from, or why it does not.
#[derive(Clone, Debug, PartialEq)]
pub enum Ears {
    Guitar,
    /// Something is connected over MIDI that may have strings or not. Its name.
    Unsure(String),
    /// It sends all of its notes on one channel, as keyboards do. Its name.
    Stringless(String),
    NoGuitar,
    /// Another program holds the guitar.
    Busy(String),
    /// The microphone is about to listen, or Windows is asking.
    Opening,
    /// Its name.
    Microphone(String),
    Trouble {
        words: String,
        permission: bool,
        /// It is open, but not even noise arrives.
        silent: bool,
    },
}

impl Ears {
    fn of(studio: &Studio) -> Self {
        if studio.tuner_source() == Source::Microphone {
            return match (studio.microphone_problem(), studio.microphone()) {
                (Some(words), _) => Self::Trouble {
                    words,
                    permission: studio.microphone_needs_permission(),
                    silent: studio.microphone().is_some(),
                },
                (None, Some(input)) => Self::Microphone(input.name.clone()),
                (None, None) => Self::Opening,
            };
        }
        Self::over_midi(studio.link(), &studio.view().input, studio.status())
    }

    /// What is connected, as far as its name or its notes tell.
    fn over_midi(link: &GuitarLink, input: &InputConfig, status: &EngineStatus) -> Self {
        let (name, is_jamstik) = match link {
            GuitarLink::Connected { name, is_jamstik } => (name, *is_jamstik),
            GuitarLink::Busy { message, .. } => return Self::Busy(message.clone()),
            GuitarLink::None => return Self::NoGuitar,
        };
        // What the player has set counts at once. What Roadie finds out by itself takes a few notes.
        let heard = match input.mode {
            ModeSetting::Auto => status.mode_known.then_some(status.mode),
            ModeSetting::Single => Some(GuitarMode::Single),
            ModeSetting::Multi => Some(GuitarMode::Multi),
            ModeSetting::Mpe => Some(GuitarMode::Mpe),
        };
        let named = is_jamstik || name.to_lowercase().contains("guitar") || input.fret_remote;
        match heard {
            _ if named => Self::Guitar,
            Some(GuitarMode::Multi) => Self::Guitar,
            Some(GuitarMode::Single) => Self::Stringless(name.clone()),
            // Nothing tells an MPE keyboard from an MPE guitar.
            Some(GuitarMode::Mpe) | None => Self::Unsure(name.clone()),
        }
    }

    /// Whether a string that is plucked now can be heard.
    fn listens(&self) -> bool {
        matches!(self, Self::Guitar | Self::Unsure(_) | Self::Microphone(_))
    }
}

/// What pictures and tests show instead of real hardware. Never set while someone plays.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    pub ears: Option<Ears>,
    pub reading: Option<Reading>,
}

/// Show something else than the truth until the next call. For pictures and tests.
pub fn pretend(ctx: &Context, what: Pretend) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("tuner pretends"), what));
}

/// What is remembered from one frame to the next. Gone when the tuner closes.
#[derive(Clone, Default)]
struct Memory {
    /// The frame it was used in.
    frame: u64,
    settings: Option<settings::Panel>,
    marks: [strings::Mark; STRINGS],
    figures: dial::Figures,
    said: Said,
    /// Since when the microphone has been opening.
    opening: Option<f64>,
}

/// The line that is shown, and one that may replace it. A string right at the edge of being in tune
/// would otherwise make the words flicker.
#[derive(Clone, Default)]
struct Said {
    words: Words,
    string: u8,
    next: Option<(Words, f64)>,
}

impl Said {
    /// Seconds that new words about the same string must hold.
    const PATIENCE: f64 = 0.12;

    fn settle(&mut self, words: Words, string: u8, now: f64) -> &Words {
        // The first words come at once, and so do those about something else.
        let first = self.words.line.is_empty();
        let another = first || string != self.string || words.note != self.words.note;
        if another || words.line == self.words.line || words.line == "In tune" {
            (self.words, self.string, self.next) = (words, string, None);
            return &self.words;
        }
        match &self.next {
            Some((next, since)) if next.line == words.line => {
                if now - since >= Self::PATIENCE {
                    (self.words, self.next) = (words, None);
                }
            }
            _ => self.next = Some((words, now)),
        }
        &self.words
    }
}

/// Where everything goes, from the lower edge of the view up: the strings always have their full height.
struct Layout {
    look: &'static Measures,
    /// Between the text edges, as high as a button.
    top: Rect,
    /// The note with what stands beside it, or a page.
    note: Rect,
    strings: Rect,
    /// The line under them, where the numbers of the frets are in Play.
    caption: Pos2,
}

impl Layout {
    fn new(area: Rect, look: &'static Measures) -> Self {
        // As in Play, so that the strings stay where they are when the tuner opens.
        let foot = if look.wide { 36.0 } else { 26.0 };
        let row = (area.height() * 0.0676).round().clamp(size::TOUCH, 64.0);
        let bottom = area.bottom() - foot;
        let strings = area
            .with_min_y(bottom - row * STRINGS as f32)
            .with_max_y(bottom);
        let text = area
            .with_min_x(area.left() + look.left)
            .with_max_x(area.right() - look.right);
        let first = area.top() + if look.wide { 12.0 } else { 6.0 };
        Self {
            look,
            top: text.with_min_y(first).with_max_y(first + 50.0),
            // Its middle is the middle of the view, over the band, although the margins are not the same.
            note: area
                .shrink2(vec2(look.left, 0.0))
                .with_min_y(area.top() + 4.0)
                .with_max_y(strings.top() - if look.wide { 38.0 } else { 32.0 }),
            strings,
            caption: pos2(text.left(), bottom + foot * 0.5),
        }
    }
}

/// Draw the tuner into all of `ui`. Call it instead of the view while `studio.tuner_is_open()`; it closes
/// itself through `studio.close_tuner()`.
pub fn show(ui: &mut Ui, studio: &mut Studio, _state: &mut UiState) {
    let ctx = ui.ctx().clone();
    let id = Id::unique("tuner");
    let mut memory: Memory = ctx.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
    let frame = ctx.cumulative_frame_nr();
    if memory.frame + 1 < frame {
        // A pedal or another button closed the tuner in between.
        memory = Memory::default();
    }
    memory.frame = frame;
    let pretend: Pretend = ctx
        .data(|d| d.get_temp(Id::unique("tuner pretends")))
        .unwrap_or_default();
    if pretend.ears.is_none() {
        cable::follow(&ctx, studio);
    }
    let by_cable = cable::is_heard(studio);
    let ears = pretend.ears.unwrap_or_else(|| Ears::of(studio));
    // Opened during this very frame: the first reading comes with the next one.
    let Some(reading) = pretend.reading.or_else(|| studio.tuner_reading().copied()) else {
        return ctx.request_repaint();
    };
    let choice = studio.tuner_choice();
    let layout = Layout::new(ui.max_rect(), theme::measures(&ctx));
    let now = ui.input(|i| i.time);

    let shown = if reading.state == State::Waiting && choice == Choice::Auto {
        0
    } else {
        reading.string
    };
    let mut words = words::say(&reading, &ears, choice);
    if ears == Ears::Opening {
        // Usually over in a blink, so not worth a word at once.
        if now - *memory.opening.get_or_insert(now) < 0.5 {
            words = Words::default();
        }
    } else {
        memory.opening = None;
    }
    let song = studio.status().state != TransportState::Stopped && !by_cable;
    if song && matches!(ears, Ears::Microphone(_)) && words.detail.is_empty() {
        words.detail = words::QUIET_PLEASE.into();
    }
    let words = memory.said.settle(words, shown, now).clone();
    tell(ui, layout.note, &reading, &words);
    // A fretted note or another string says nothing about the one to be tuned.
    let elsewhere = matches!(reading.hint, Hint::Fretted(_) | Hint::OtherString(_));
    let awake = words.note && !elsewhere;
    let scale = strings::Scale::new(layout.strings, layout.look);
    if words.note {
        memory.figures.follow(&reading, now);
        let figures = awake.then_some(memory.figures);
        dial::show(ui, layout.note, &reading, choice, &words, figures);
    } else if let Some(offer) = page(ui, layout.note, &words) {
        accept(studio, offer);
    }
    let marks = &mut memory.marks;
    let state = strings::Now {
        listens: ears.listens(),
        awake,
        done: words.done,
    };
    if let Some(string) = strings::show(ui, &scale, &reading, choice, state, marks) {
        let held = choice == Choice::String(string);
        studio.set_tuner_choice(if held {
            Choice::Auto
        } else {
            Choice::String(string)
        });
    }
    if ears.listens() {
        let silent = by_cable || !matches!(ears, Ears::Microphone(_));
        let taken = if silent {
            sound_is_off(ui, pos2(layout.top.right(), layout.caption.y)) + 24.0
        } else {
            0.0
        };
        caption(ui, layout.caption, layout.top.width() - taken, choice);
    }

    let source = settings::button(ui, layout.top, studio, &ears, choice, reading.level);
    if source.clicked() {
        memory.settings = Some(settings::Panel::default());
    }
    if let Some(panel) = &mut memory.settings {
        if panel.show(&ctx, source.rect, studio) {
            memory.settings = None;
        }
    }
    if close(
        ui,
        layout.top,
        reading.all_in_tune && choice == Choice::Auto,
    ) {
        return studio.close_tuner();
    }
    ctx.data_mut(|d| d.insert_temp(id, memory));
    theme::keep_moving(&ctx);
}

/// The way out, which is the answer once there is nothing left to do.
fn close(ui: &Ui, row: Rect, done: bool) -> bool {
    let button = Button::new("Close").icon(Icon::Close).icon_size(20.0);
    // The word ends at the margin, or the pill does.
    let (button, air) = if done {
        (button.answer(), 0.0)
    } else {
        (button, Button::AIR)
    };
    let right = row.right() + air;
    let place = row.with_min_x(right - button.size(ui).x).with_max_x(right);
    button.at(ui, place).clicked()
}

/// For screen readers: the note and what to do, without the numbers that never rest, and what there is to know about it.
fn tell(ui: &Ui, rect: Rect, reading: &Reading, words: &Words) {
    let says = if words.note {
        format!("{}: {}", reading.note, words.line)
    } else {
        words.line.clone()
    };
    let (line, detail) = rect.split_top_bottom_at_fraction(0.5);
    parts::aloud(ui, line, "line", Role::Status, &says);
    parts::aloud(ui, detail, "detail", Role::Status, &words.detail);
}

/// A line that stands alone, with an explanation and the buttons that help, the one that helps most at the right.
/// Returns the one tapped.
fn page(ui: &Ui, rect: Rect, words: &Words) -> Option<Offer> {
    let painter = ui.painter();
    let look = theme::measures(ui.ctx());
    let helps = !words.offers.is_empty();
    // The corners belong to the buttons there.
    let room = (rect.width() - 80.0).min(1000.0);
    // Trouble is read up close, and needs no shouting.
    let largest = match (helps, look.wide) {
        (false, true) => 64.0,
        (false, false) => 56.0,
        (true, true) => 46.0,
        (true, false) => 38.0,
    };
    let fits = |s: &f32| line_width(painter, &words.line, &theme::medium(*s)) <= room;
    let mut sizes = [64.0, 56.0, 46.0, 38.0, 32.0].into_iter();
    let size = sizes.find(|s| *s <= largest && fits(s)).unwrap_or(28.0);
    let ink = if words.done {
        theme::LAMP
    } else {
        theme::IVORY
    };
    let detail = (!words.detail.is_empty()).then(|| {
        let (font, room) = (theme::text(look.about), room.min(640.0));
        balanced(
            painter,
            &words.detail,
            &font,
            theme::QUIET,
            room,
            Align::Center,
        )
    });
    const ANSWER: f32 = 52.0;
    let below = detail.as_ref().map_or(0.0, |d| d.size().y + size * 0.3);
    let buttons = if helps { 24.0 + ANSWER } else { 0.0 };
    // Its capitals, not its rows, are what has to stand in the middle.
    let height = size * 0.7 + below + buttons;
    let mut y = rect.center().y - height / 2.0;
    let at = pos2(rect.center().x, y + size * 0.35);
    line(
        painter,
        at,
        Align2::CENTER_CENTER,
        &words.line,
        &theme::medium(size),
        ink,
        room,
    );
    y += size;
    if let Some(detail) = detail {
        let high = detail.size().y;
        painter.galley(pos2(rect.center().x, y), detail, theme::QUIET);
        y += high;
    }
    y += 24.0;
    let buttons: Vec<Button> = words
        .offers
        .iter()
        .map(|offer| {
            let button = Button::new(offer.label());
            if words.offers.last() == Some(offer) {
                button.answer()
            } else {
                button.second()
            }
        })
        .collect();
    let wide: Vec<f32> = buttons.iter().map(|b| b.size(ui).x + 8.0).collect();
    let gap = 12.0;
    let total: f32 = wide.iter().sum::<f32>() + gap * (wide.len() as f32 - 1.0);
    let mut x = rect.center().x - total / 2.0;
    let mut tapped = None;
    for ((button, wide), offer) in buttons.into_iter().zip(wide).zip(&words.offers) {
        let at = Rect::from_min_size(pos2(x, y), vec2(wide, ANSWER));
        if button.at(ui, at).clicked() {
            tapped = Some(*offer);
        }
        x += wide + gap;
    }
    tapped
}

fn accept(studio: &mut Studio, offer: Offer) {
    match offer {
        Offer::UseInput => studio.set_tuner_source(Source::Microphone),
        Offer::UseGuitar => studio.set_tuner_source(Source::Guitar),
        Offer::Permission => studio.open_microphone_settings(),
        Offer::TryAgain => studio.retry_microphone(),
    }
}

/// For whoever plays through Roadie. A pedal opens the tuner too, and who then hears nothing looks for the fault in the
/// cable. Returns how wide it is.
fn sound_is_off(ui: &Ui, at: Pos2) -> f32 {
    const WORDS: &str = "Your sound is off while you tune";
    let (from, font) = (Align2::RIGHT_CENTER, theme::text(size::SMALL));
    let place = line(ui.painter(), at, from, WORDS, &font, theme::QUIET, 400.0);
    parts::aloud(ui, place, "sound is off", Role::Label, WORDS);
    place.width()
}

fn caption(ui: &Ui, at: Pos2, room: f32, choice: Choice) {
    let words = match choice {
        Choice::Auto => "Tap a string to stay with it",
        Choice::String(_) => "Staying with this string. Tap it again to let the tuner choose.",
        Choice::Chromatic => "Listening for any note. Tap a string to tune the guitar.",
    };
    let (from, font) = (Align2::LEFT_CENTER, theme::text(size::SMALL));
    line(ui.painter(), at, from, words, &font, theme::QUIET, room);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_its_place_at_every_size() {
        for (w, h) in [
            (1140.0, 660.0),
            (1180.0, 720.0),
            (780.0, 720.0),
            (1536.0, 864.0),
            (1536.0, 960.0),
            (1920.0, 1200.0),
        ] {
            let look = theme::measures_at(if w < 1000.0 { 1180.0 } else { w });
            let area = Rect::from_min_max(pos2(0.0, look.content), pos2(w, h));
            let l = Layout::new(area, look);
            assert!(area.contains_rect(l.strings), "{w}x{h}: {:?}", l.strings);
            assert!(l.strings.height() / 6.0 >= size::TOUCH, "{w}x{h}");
            assert!(l.note.bottom() < l.strings.top() - 24.0, "{w}x{h}");
            // Enough for a line, an explanation of two lines, and a button.
            assert!(l.note.height() >= 180.0, "{w}x{h}: {:?}", l.note);
            assert!(l.top.height() >= size::TOUCH && area.contains_rect(l.top));
            assert!(l.caption.y > l.strings.bottom() && l.caption.y < h);
        }
    }

    #[test]
    fn words_do_not_flicker_at_the_edge_of_being_in_tune() {
        let words = |line: &str| Words {
            note: true,
            line: line.into(),
            ..Words::default()
        };
        let mut said = Said::default();
        said.settle(words("Tighten"), 5, 0.0);
        for frame in 1..60 {
            let line = if frame % 4 == 0 { "Almost" } else { "Tighten" };
            let shown = said.settle(words(line), 5, frame as f64 / 60.0);
            assert_eq!(shown.line, "Tighten");
        }
        for frame in 60..75 {
            said.settle(words("Almost"), 5, frame as f64 / 60.0);
        }
        assert_eq!(said.words.line, "Almost", "but they do change");
        assert_eq!(said.settle(words("In tune"), 5, 1.3).line, "In tune");
        let shown = said.settle(words("Loosen"), 4, 1.31);
        assert_eq!(shown.line, "Loosen", "another string answers at once");
    }
}
