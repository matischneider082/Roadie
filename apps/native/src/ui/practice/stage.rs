//! The run itself: the notes on their way to the play line, how each one went right above it, and what they are played
//! on. Head, words, way, strip and strings lie below each other and never move.

use super::{highway::Lanes, in_short, input::pressed, run::Run, said, Frame, Move, Practice, Way};
use crate::{
    studio::Studio,
    theme,
    ui::{
        frame::note_name,
        widgets::{balanced, icon_button, line, line_width, paint, Button, Icon},
    },
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align, Align2, Key, Rect, Sense, Ui, WidgetInfo};
use rh_practice::{Progress, Song};
use std::time::Duration;

/// So long after a note has arrived the lamp that says so is lit.
const ARRIVED: Duration = Duration::from_millis(400);

/// Where everything stands.
struct Places {
    /// How much of the song is done.
    done: f32,
    words: Rect,
    way: Rect,
    strip: Rect,
    /// The strings or keys, from one edge of the window to the other as in Play.
    surface: Rect,
}

impl Places {
    fn of(ui: &Ui, frame: &Frame) -> Self {
        let window = ui.max_rect();
        let surface = window
            .with_min_y((window.top() + window.height() * 0.7).round())
            .with_max_y(window.bottom() - 36.0);
        let strip = frame
            .page
            .with_min_y(surface.top() - 60.0)
            .with_max_y(surface.top() - 8.0);
        let done = frame.head.bottom() + 10.0;
        let words = frame.page.with_min_y(done + 8.0).with_max_y(done + 70.0);
        let way = frame
            .page
            .with_max_x(window.right())
            .with_min_y(words.bottom() + 10.0)
            .with_max_y(strip.top() - 10.0);
        Self {
            done,
            words,
            way,
            strip,
            surface,
        }
    }
}

/// What is played, by whom it is, and how.
fn title(ui: &Ui, row: Rect, name: &str, artist: &str, options: &str) {
    let painter = ui.painter();
    let (left, right) = (Align2::LEFT_CENTER, Align2::RIGHT_CENTER);
    let font = theme::label(18.0);
    let room = row.width() * 0.45;
    let end = line(
        painter,
        row.right_center(),
        right,
        options,
        &font,
        theme::IVORY,
        room,
    );
    let room = end.left() - row.left() - 24.0;
    let font = theme::medium(30.0);
    let name_at = line(
        painter,
        row.left_center(),
        left,
        name,
        &font,
        theme::IVORY,
        room,
    );
    let at = pos2(name_at.right() + 20.0, row.center().y + 3.0);
    let (font, room) = (theme::text(17.0), end.left() - at.x - 24.0);
    if room > 40.0 {
        let artist_at = line(painter, at, left, artist, &font, theme::QUIET, room);
        said::aloud(ui, artist_at, "artist", Role::Label, artist);
    }
    said::aloud(ui, name_at, "title", Role::Heading, name);
    said::aloud(ui, end, "options", Role::Label, options);
}

impl Practice {
    pub(super) fn play(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        song: &Song,
        run: &mut Run,
    ) -> Move {
        let frame = Frame::of(ui);
        let places = Places::of(ui, &frame);
        let bars = song.bars();
        let time = run.time();
        let is_paused = run.is_paused();
        let mut wish = Move::Stay;
        self.input.fit(studio, run, places.surface);
        if !is_paused {
            theme::keep_moving(ui.ctx());
            if let Some(why) = self.input.collect(ui, studio, run, time) {
                wish = Move::Pause(why);
            }
            run.follow(self.input.judged_until(time));
            if time >= run.judge.chart.duration {
                wish = Move::Finish { stopped: false };
            }
        }
        let score = run.progress();

        let options = in_short(&run.turn, bars);
        let button = Button::new("Pause (P)").says("Pause").second();
        let button = button.enabled(!is_paused);
        let at = frame
            .head
            .with_min_x(frame.head.right() - button.size(ui).x);
        let is_tapped = button.at(ui, at).clicked();
        let head = frame.head.with_max_x(at.left() - 28.0);
        title(ui, head, &song.name, &self.artist, &options);
        // On a control that has the focus the space bar presses that one, and in Rhythm it is a beat.
        let is_free = ui.memory(|m| m.focused().is_none());
        let space = is_free && !run.is_rhythm() && pressed(ui, Key::Space);
        if is_tapped || space || pressed(ui, Key::P) {
            wish = if is_paused {
                Move::Resume
            } else {
                Move::Pause(String::new())
            };
        }

        let (bar, beat, share) = run.place(bars);
        let line_at = frame.page.x_range();
        let painter = ui.painter();
        paint::across(painter, line_at, places.done, 3.0, theme::HAIR);
        let done = line_at.min..=line_at.min + line_at.span() * share;
        paint::across(painter, done, places.done, 3.0, theme::IVORY);

        self.words(ui, &places, run, &score, song, studio, [bar, beat]);
        let lanes = run.lanes();
        lanes.draw(ui, places.way, run, time);
        if is_paused {
            self.paused(ui, places.way, studio, run, song, &mut wish);
        } else {
            self.count(ui, places.way, run);
            if run.is_rhythm() {
                self.input.beats(ui, places.way, studio, run, time);
            }
        }
        self.strip(ui, places.strip, run);
        self.input.surface(ui, places.surface, studio, run, time);
        wish
    }

    /// Where it is, how the last note went, and how many went well in a row.
    #[allow(clippy::too_many_arguments)]
    fn words(
        &self,
        ui: &Ui,
        places: &Places,
        run: &mut Run,
        score: &Progress,
        song: &Song,
        studio: &Studio,
        [bar, beat]: [u32; 2],
    ) {
        let (row, painter) = (places.words, ui.painter());
        let (left, right) = (Align2::LEFT_CENTER, Align2::RIGHT_CENTER);
        let place = format!("{bar}.{beat}");
        let font = theme::medium(36.0);
        let at = row.left_center();
        let place = line(painter, at, left, &place, &font, theme::IVORY, 160.0);
        said::aloud(
            ui,
            place,
            "place",
            Role::Label,
            &format!("Bar {bar}, beat {beat}"),
        );

        let part = song.parts.get(run.turn.settings.part);
        let part = part.map_or("", |part| part.name.as_str());
        let moved = run.moved(part, self.input.goal(studio));
        let is_first = run.is_first_count();
        let at_end = row.right_center();
        let end = if is_first {
            let font = theme::text(18.0);
            line(
                painter,
                at_end,
                right,
                &moved,
                &font,
                theme::CHOICE,
                row.width() * 0.42,
            )
        } else {
            let streak = format!("{} in a row", score.streak);
            let font = theme::medium(26.0);
            let up = if run.rounds.is_some() { 12.0 } else { 0.0 };
            let at = at_end - vec2(0.0, up);
            let streak = line(painter, at, right, &streak, &font, theme::IVORY, 260.0);
            match &run.rounds {
                None => streak,
                Some(rounds) => {
                    let words = format!(
                        "Round {}: {}%, best {}%",
                        rounds.count, rounds.last.accuracy, rounds.best
                    );
                    let at = at_end + vec2(0.0, 17.0);
                    let font = theme::text(18.0);
                    streak.union(line(
                        painter,
                        at,
                        right,
                        &words,
                        &font,
                        theme::CHOICE,
                        300.0,
                    ))
                }
            }
        };

        // Right above the place where one looks, large enough for somebody with a guitar in their hands.
        let words = if run.is_paused() {
            "Paused"
        } else if run.count() > 0 {
            "Get ready"
        } else if self.input.is_silent {
            "No input signal"
        } else if score.feedback.is_empty() {
            "Play along"
        } else {
            &score.feedback
        };
        let middle = Lanes::play_line(places.way);
        let room = (middle - place.right() - 24.0).min(end.left() - middle - 24.0) * 2.0;
        let fits = |size: &f32| line_width(painter, words, &theme::medium(*size)) <= room;
        let size = [40.0, 34.0, 30.0, 26.0].into_iter().find(fits);
        let font = theme::medium(size.unwrap_or(26.0));
        let ink = match words {
            "Play along" | "Paused" => theme::QUIET,
            _ => theme::IVORY,
        };
        let at = pos2(middle, row.center().y);
        let verdict = line(painter, at, Align2::CENTER_CENTER, words, &font, ink, room);
        said::aloud(ui, verdict, "verdict", Role::Label, words);

        // Said once in a while, as a voice for every note would be in the way of the music.
        let news = if is_first {
            moved
        } else {
            match (&run.rounds, run.count() > 0) {
                (Some(rounds), true) => format!(
                    "Round {} done, {}%, best {}%",
                    rounds.count, rounds.last.accuracy, rounds.best
                ),
                _ => run.sum().to_owned(),
            }
        };
        said::aloud(ui, end, "news", Role::Status, &news);
    }

    /// The clicks that are still to come, in the room that the first notes leave.
    fn count(&self, ui: &Ui, way: Rect, run: &Run) {
        let count = run.count();
        if count == 0 {
            return;
        }
        let play_line = Lanes::play_line(way);
        let at = pos2((way.left() + 50.0 + play_line) / 2.0, way.center().y + 6.0);
        let font = theme::medium(96.0);
        let (middle, count) = (Align2::CENTER_CENTER, count.to_string());
        let ground = paint::ground_at(ui.painter(), at.y);
        ui.painter()
            .circle_filled(at, 62.0, ground.gamma_multiply(0.85));
        let at = line(ui.painter(), at, middle, &count, &font, theme::IVORY, 200.0);
        said::aloud(ui, at, "count", Role::Label, &format!("Count-in {count}"));
    }

    fn paused(
        &mut self,
        ui: &mut Ui,
        way: Rect,
        studio: &Studio,
        run: &Run,
        song: &Song,
        wish: &mut Move,
    ) {
        let painter = ui.painter();
        super::veil(painter, way.expand2(vec2(0.0, 10.0)), 0.95);
        said::aloud(ui, way, "paused", Role::Group, "Paused");
        let page = way.with_max_x(way.right() - theme::measures(ui.ctx()).right);
        let middle = page.center();

        let (font, room) = (theme::text(20.0), page.width().min(760.0));
        let trouble = balanced(
            painter,
            &run.trouble,
            &font,
            theme::IVORY,
            room,
            Align::Center,
        );
        let high = trouble.size().y;
        let top = middle.y - 40.0 - high;
        let at = Rect::from_min_size(pos2(middle.x - room / 2.0, top), vec2(room, high));
        painter.galley(pos2(middle.x, top), trouble, theme::IVORY);
        let has_trouble = !run.trouble.is_empty();
        if has_trouble {
            // The keys lead to the reason and not to the button: the next beat of the space bar would press it away.
            let sense = Sense::focusable_noninteractive();
            let response = ui.interact(at, ui.unique_id().with("trouble"), sense);
            response.widget_info(|| WidgetInfo::labeled(Role::Alert, true, &run.trouble));
            self.hands.greet(&response);
        }

        const APART: f32 = 16.0;
        let is_free = self.loading.is_none();
        let buttons = [
            Button::new("Finish this run"),
            Button::new("Change settings and start over").second(),
            Button::new("Resume").icon(Icon::Play).answer(),
        ]
        .map(|button| button.enabled(is_free));
        let all: f32 = buttons.iter().map(|button| button.size(ui).x + APART).sum();
        let mut x = middle.x - (all - APART) / 2.0;
        for (i, button) in buttons.into_iter().enumerate() {
            let size = vec2(button.size(ui).x, 52.0);
            let at = Rect::from_min_size(pos2(x, middle.y - 22.0), size);
            x = at.right() + APART;
            let response = button.at(ui, at);
            if i == 2 && !has_trouble {
                self.hands.greet(&response);
            }
            if response.clicked() {
                *wish = match i {
                    0 => Move::Finish { stopped: true },
                    1 => Move::Setup,
                    _ => Move::Resume,
                };
            }
        }

        let part = song.parts.get(run.turn.settings.part);
        let part = part.map_or("", |part| part.name.as_str());
        let next = match run.is_rhythm() {
            true => String::new(),
            false => run.next_notes(note_name),
        };
        let moved = run.moved(part, self.input.goal(studio));
        let waiting = self.waiting().unwrap_or_default().to_owned();
        let below = [waiting, next, moved];
        let mut y = middle.y + 58.0;
        for (i, words) in below.iter().filter(|words| !words.is_empty()).enumerate() {
            let at = pos2(middle.x, y);
            let font = theme::text(18.0);
            let ink = if i == 0 { theme::CHOICE } else { theme::QUIET };
            let room = page.width();
            let at = line(
                ui.painter(),
                at,
                Align2::CENTER_CENTER,
                words,
                &font,
                ink,
                room,
            );
            said::aloud(ui, at, &format!("below {i}"), Role::Label, words);
            y += 28.0;
        }
    }

    /// On what it is played, and at the right the names of what comes next.
    fn strip(&mut self, ui: &Ui, row: Rect, run: &mut Run) {
        let painter = ui.painter();
        let mut x = row.left() - Button::AIR;
        let mut place = |button: &Button| {
            let at = Rect::from_min_size(pos2(x, row.top()), vec2(button.size(ui).x, row.height()));
            x = at.right() + 8.0;
            at
        };
        for (name, keys) in [("Neck", false), ("Keys", true)] {
            let button = Button::new(name).open(self.input.keys == keys);
            let at = place(&button);
            if button.at(ui, at).clicked() {
                self.input.keys = keys;
                ui.ctx().request_repaint();
            }
        }
        let is_mic = self.input.way == Way::Mic;
        if self.input.keys && !is_mic {
            for (icon, name, by) in [
                (Icon::Minus, "Lower octave", -1),
                (Icon::Plus, "Higher octave", 1),
            ] {
                let button = icon_button(icon, name).enabled(self.input.can_move(run, by));
                let at = place(&button);
                if button.at(ui, at).clicked() {
                    self.input.move_keys(run, by);
                    ui.ctx().request_repaint();
                }
            }
        }
        // Lit for a moment whenever a note arrives, and never otherwise.
        let arrived = run
            .last_heard
            .map(|at| at.elapsed())
            .filter(|since| *since < ARRIVED);
        if let Some(since) = arrived {
            ui.ctx().request_repaint_after(ARRIVED - since);
        }
        let at = pos2(x + 22.0, row.center().y);
        paint::lamp(painter, at, arrived.is_some(), 1.0);
        let words = if is_mic && run.is_paused() {
            "The microphone is off during a pause"
        } else if is_mic {
            "Listening to the microphone"
        } else if run.is_rhythm() {
            "Tap any note, or the space bar"
        } else if self.input.keys {
            "Z and X change the octave"
        } else {
            "MIDI or touch"
        };
        let due: Vec<String> = run
            .due()
            .iter()
            .take(8)
            .map(|(key, _)| note_name(*key))
            .collect();
        let due = due.join("  ");
        let font = theme::medium(30.0);
        let room = row.width() * 0.4;
        let end = row.right_center();
        let next = line(
            painter,
            end,
            Align2::RIGHT_CENTER,
            &due,
            &font,
            theme::IVORY,
            room,
        );
        let at = at + vec2(14.0, 0.0);
        let room = next.left() - at.x - 24.0;
        let font = theme::text(18.0);
        let words_at = line(
            painter,
            at,
            Align2::LEFT_CENTER,
            words,
            &font,
            theme::CHOICE,
            room,
        );
        said::aloud(ui, words_at, "played on", Role::Label, words);
        said::aloud(ui, next, "next", Role::Label, &due);
    }
}
