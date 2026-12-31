//! What is played of a song, how hard it is, and on what.

use super::{
    adjust, bars, column, foot, guide, head, highest,
    input::Input,
    make_room,
    measure::{Measure, CLICKS},
    said, words, Frame, Move, Practice, Way, GUIDE, LEVELS,
};
use crate::{
    studio::Studio,
    ui::widgets::{form, Button, Entry, Icon},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Rect, Response, Ui};
use rh_practice::{Part, Settings, Song};

/// What each level asks for.
const HINTS: [&str; 4] = [
    "Tap once on every beat. Any note counts.",
    "The main notes, one at a time.",
    "Quicker notes, and chords of up to three.",
    "Every note, with the tightest timing.",
];

/// Measuring how long a pluck takes to reach Roadie.
#[derive(Default)]
pub(super) struct Timing {
    measure: Option<Measure>,
    /// What came of it, or why nothing did.
    done: String,
    trouble: String,
}

impl Timing {
    pub fn stop(&mut self) {
        self.measure = None;
    }

    fn show(&mut self, ui: &mut Ui, studio: &mut Studio, input: &mut Input) {
        let range = Input::DELAY;
        let open = [input.delay > *range.start(), input.delay < *range.end()];
        let mut by_hand = None;
        let now = format!("{} ms", input.delay);
        adjust(ui, "Input timing", &now, open, |by| by_hand = Some(5 * by));
        if let Some(by) = by_hand {
            input.delay = (input.delay + by).clamp(*range.start(), *range.end());
            *self = Self::default();
        }
        if let Some(measured) = self.measure.as_mut().and_then(|m| m.follow(studio)) {
            self.measure = None;
            match measured {
                Ok((delay, plucks)) => {
                    input.delay = delay;
                    self.done = format!("Set to {delay} ms, from {plucks} plucks.");
                }
                Err(why) => self.trouble = why,
            }
        }
        let row = form::row(ui, 48.0);
        let measure = Button::new("Measure with eight clicks")
            .icon(Icon::Click)
            .left();
        let corner = pos2(row.left() - Button::AIR, row.top());
        let at = Rect::from_min_size(corner, vec2(measure.size(ui).x, 48.0));
        let after = pos2(at.right() + 14.0, row.center().y);
        if let Some(measure) = &self.measure {
            if Button::new("Stop")
                .icon(Icon::Stop)
                .left()
                .at(ui, at)
                .clicked()
            {
                self.stop();
                return;
            }
            let heard = format!("{} of {CLICKS} heard", measure.heard());
            said::news(
                ui,
                Role::Status,
                &format!("Pluck once with each click. {heard}"),
            );
            crate::theme::keep_moving(ui.ctx());
            return;
        }
        guide(
            ui,
            after,
            "More about inputs",
            &format!("{GUIDE}#choose-an-input"),
        );
        if measure.at(ui, at).clicked() {
            *self = Self::default();
            match make_room(studio, Way::Mic) {
                Ok(_) => self.measure = Some(Measure::begin(studio, input.microphone.clone())),
                Err(why) => self.trouble = why,
            }
        }
        if !self.trouble.is_empty() {
            said::news(ui, Role::Alert, &self.trouble);
        } else if !self.done.is_empty() {
            said::news(ui, Role::Status, &self.done);
        }
        said::note(
            ui,
            "This is how long your notes take to reach Roadie. If it still says you are late, raise it a little. If it \
             says you are early, lower it.",
        );
    }
}

impl Practice {
    pub(super) fn set_up(&mut self, ui: &mut Ui, studio: &mut Studio, song: &mut Song) -> Move {
        let frame = Frame::of(ui);
        let mut wish = Move::Stay;
        let mut about = format!("{:.0} BPM · {}", song.bpm, bars::count(song.bars()));
        if song.estimated {
            about += ". Beat and notes are guessed from the recording.";
        }
        if head(ui, frame.head, "Songs", &song.name, &about) {
            wish = Move::Songs;
        }
        let strip = frame
            .body
            .with_min_y(frame.body.bottom() - bars::Bars::HEIGHT);
        let [left, right] = Frame::halves(frame.body.with_max_y(strip.top() - 12.0));
        column(ui, left, "what", |ui| match self.original.take() {
            Some(original) => {
                self.desk.show(ui, studio, song, &original, &self.settings);
                self.original = Some(original);
            }
            None => parts(ui, song, &mut self.settings),
        });
        column(ui, right, "how", |ui| self.how(ui, studio, song));
        self.bars
            .show(ui, strip, &mut self.settings, &mut self.repeat, song);

        let start = Button::new("Start playing").icon(Icon::Play);
        let (start, left) = self.answer_at_the_end(ui, frame.foot, start, &mut wish);
        self.hands.greet(&start);
        if start.clicked() {
            wish = Move::Start(self.settings, None);
        }
        let sentence = "One bar to count you in. Your original song stays as it is.";
        let sentence = self.waiting().unwrap_or(sentence);
        let row = frame.foot.with_max_x(left - 24.0);
        foot(ui, row, sentence, &self.message);
        wish
    }

    /// What is said at the foot of a page while the next run is being prepared.
    pub(super) fn waiting(&self) -> Option<&'static str> {
        self.is_slow().then_some("Getting ready…")
    }

    /// The answer at the end of the foot, and while that is being followed a way back. Where they begin comes with it.
    pub(super) fn answer_at_the_end(
        &self,
        ui: &Ui,
        row: Rect,
        answer: Button,
        wish: &mut Move,
    ) -> (Response, f32) {
        let answer = answer.answer().enabled(self.loading.is_none());
        let at = row.with_min_x(row.right() - answer.size(ui).x);
        let response = answer.at(ui, at);
        if !self.is_slow() {
            return (response, at.left());
        }
        let cancel = Button::new("Cancel").second();
        let beside = row.with_max_x(at.left() - 16.0);
        let beside = beside.with_min_x(beside.right() - cancel.size(ui).x);
        if cancel.at(ui, beside).clicked() {
            *wish = Move::Cancel;
        }
        (response, beside.left())
    }

    fn how(&mut self, ui: &mut Ui, studio: &mut Studio, song: &Song) {
        let s = &mut self.settings;
        let (most, why_not_more) = highest(song, s.part, self.input.way);
        said::heading(ui, "Difficulty", true);
        let level = usize::from(s.level.min(most));
        if let Some(level) = words(ui, &LEVELS, level, |level| level <= usize::from(most)) {
            s.level = level as u8;
        }
        let hint = if most == 0 { "" } else { HINTS[level] };
        said::note(ui, [hint, why_not_more].join(" ").trim());
        adjust(
            ui,
            "Speed",
            &format!("{}%", s.speed),
            [s.speed > 50, s.speed < 110],
            |by| {
                s.speed = (i32::from(s.speed) + by * 5).clamp(50, 110) as u8;
            },
        );
        let volume = (s.guide * 100.0).round() as i32;
        adjust(
            ui,
            "Guide volume",
            &format!("{volume}%"),
            [volume > 0, volume < 100],
            |by| {
                // To the next full ten, wherever it stands.
                let tens = if by > 0 {
                    volume.div_euclid(10)
                } else {
                    (volume + 9).div_euclid(10)
                };
                s.guide = ((tens + by) * 10).clamp(0, 100) as f32 / 100.0;
            },
        );
        let from = ui.cursor().top();
        said::heading(ui, "Play with", false);
        let ways = Way::ALL.map(Way::name);
        let way = Way::ALL.iter().position(|way| *way == self.input.way);
        let chosen = words(ui, &ways, way.unwrap_or(0), |_| true);
        if let Some(way) = chosen {
            self.input.way = Way::ALL[way];
            self.timing = Timing::default();
        }
        said::note(ui, self.input.way.about());
        if self.input.way == Way::Mic {
            self.input.look_for_inputs(ui, chosen.is_some());
            self.microphone(ui, studio);
        }
        if chosen.is_some() {
            // What belongs to it lies outside of a small window.
            ui.scroll_to_rect(ui.min_rect().with_min_y(from), None);
        }
    }

    fn microphone(&mut self, ui: &mut Ui, studio: &mut Studio) {
        if super::input::monitoring(studio) {
            said::news(
                ui,
                Role::Status,
                "Your guitar uses the audio input now. Turn it off on the pedalboard first, then start the song.",
            );
        }
        let (name, open) = self.input.chosen_input();
        let mut next = 0;
        adjust(ui, "Audio input", name, open, |by| next = by);
        if next != 0 {
            self.input.next_input(next);
            self.timing = Timing::default();
        }
        self.timing.show(ui, studio, &mut self.input);
    }
}

/// Every part with the number of its notes, so that what they are does not have to be found out one by one.
fn parts(ui: &mut Ui, song: &Song, s: &mut Settings) {
    said::heading(ui, "Part", true);
    s.part = s.part.min(song.parts.len().saturating_sub(1));
    for (i, part) in song.parts.iter().enumerate() {
        let notes = notes_of(part);
        let entry = Entry::choice(&part.name, i == s.part).word(&notes).tag(i);
        let response = entry.show(ui);
        said::describe(ui, &response, &notes);
        if response.clicked() {
            s.part = i;
        }
    }
}

/// "32 notes"
fn notes_of(part: &Part) -> String {
    match part.notes.iter().map(|cue| cue.keys.len()).sum::<usize>() {
        0 => "No notes".into(),
        1 => "1 note".into(),
        n => format!("{n} notes"),
    }
}
