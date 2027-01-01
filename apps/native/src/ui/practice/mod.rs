//! The practice screen owns a separate score. Nothing here loads a project into
//! the session or introduces an edit into its undo history. Of its transport it
//! asks one thing: that a song which is playing stops when another one starts here.
mod bars;
mod chooser;
mod corrections;
mod highway;
mod input;
mod kept;
mod keys;
mod measure;
mod pictures;
#[cfg(test)]
pub(in crate::ui) mod player_tests;
mod results;
mod run;
#[cfg(test)]
mod run_tests;
mod said;
mod setup;
mod sound;
mod stage;

use super::{
    ai::parts::{following, link_at},
    typing::Typing,
    widgets::{form, line, paint, Button, Icon},
};
use crate::{studio::Studio, theme};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Context, Event, Key, Mesh, OpenUrl, Painter, Pos2, Rect,
    Response, ScrollArea, TouchPhase, Ui, UiBuilder,
};
use input::Way;
use kept::{Kept, OfSong};
use rh_model::{Action, TransportState};
use rh_practice::{Progress, Settings, Song};
use run::{Ended, Finished, Rounds, Run, Turn};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

const LEVELS: [&str; 4] = ["Rhythm", "Notes", "Groove", "Full part"];
const TITLES: [&str; 3] = ["Blinding Lights", "Uptown Funk", "Seven Nation Army"];
const NO_OUTPUT: &str = "There is no sound output. Connect one, then try again.";
/// The page about all this in the player's guide.
const GUIDE: &str = "https://getroadie.cloud/guide/play-a-song/";

#[derive(Default)]
pub(super) struct Practice {
    song: Option<Song>,
    /// A recording as it was heard, before anything was put right.
    original: Option<Song>,
    artist: String,
    /// What was chosen on the set-up page. A detour from the results leaves it alone.
    settings: Settings,
    repeat: bool,
    choice: chooser::Choice,
    bars: bars::Bars,
    desk: corrections::Desk,
    timing: setup::Timing,
    input: input::Input,
    run: Option<Run>,
    result: Option<(Progress, Finished)>,
    loading: Option<Receiver<Result<Ready, String>>>,
    /// Since when the worker is busy, rather than waiting for the player to find a file.
    working: Option<Instant>,
    /// What came of the last tap, where it did not lead on.
    message: String,
    hands: Hands,
    typing: Typing,
}

/// What a worker has to say.
enum Ready {
    /// The player has found a file, which is being read now.
    Chosen,
    Song(Box<Song>, String),
    Guide(Box<run::Prepared>),
    /// The sound of the run that is paused, for an output with another rate.
    Again(Vec<f32>, u32),
    Cancelled,
}

enum Move {
    Stay,
    Leave,
    Songs,
    Setup,
    /// With these settings, which may be a detour from others.
    Start(Settings, Option<Settings>),
    Pause(String),
    Resume,
    Finish {
        stopped: bool,
    },
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Songs,
    Setup,
    Run,
    Paused,
    Results,
}

/// Whoever came to a page with the keys has them on what matters there, and nobody else does.
#[derive(Default)]
struct Hands {
    by_key: bool,
    /// The cursor was in a field in the last picture, so Escape speaks to that.
    writing: bool,
    page: Option<Page>,
    greets: bool,
}

impl Hands {
    fn follow(&mut self, ctx: &Context, page: Page) {
        if self.page.is_none() {
            self.by_key = ctx.memory(|m| m.focused()).is_some();
        }
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    Event::Key { pressed: true, .. } => self.by_key = true,
                    Event::PointerButton { pressed: true, .. } => self.by_key = false,
                    Event::Touch { phase, .. } if *phase == TouchPhase::Start => {
                        self.by_key = false;
                    }
                    _ => {}
                }
            }
        });
        if self.page != Some(page) {
            self.page = Some(page);
            self.greets = self.by_key;
            ctx.memory_mut(|m| m.focused().into_iter().for_each(|id| m.surrender_focus(id)));
        }
    }

    /// This is what matters most on the page.
    fn greet(&mut self, control: &Response) {
        if std::mem::take(&mut self.greets) {
            control.request_focus();
        }
    }
}

impl Practice {
    /// Draw the page and act on what is touched. The answer is true once it is left.
    pub(super) fn show(&mut self, ui: &mut Ui, studio: &mut Studio) -> bool {
        let (ctx, window) = (ui.ctx().clone(), ui.max_rect());
        self.typing.before(&ctx);
        paint::ground(ui.painter(), window);
        self.poll(&ctx, studio);
        self.hands.follow(&ctx, self.page());
        // The touch keyboard lies over the lower end of the window while a number is typed.
        let free = window.with_max_y(window.bottom() - self.typing.covered());
        let mut page = ui.new_child(UiBuilder::new().max_rect(free).id_salt("practice"));
        let mut wish = self.draw(&mut page, studio);
        if let Some(why) = self.interruption(studio) {
            wish = Move::Pause(why.into());
        }
        let was_writing = std::mem::replace(&mut self.hands.writing, ctx.text_edit_focused());
        if !was_writing && ctx.input(|i| i.key_pressed(Key::Escape)) {
            wish = self.back();
        }
        ui.expand_to_include_rect(window);
        let is_left = self.act(wish, &ctx, studio);
        self.typing.after(&ctx);
        is_left
    }

    fn page(&self) -> Page {
        match (&self.song, &self.run) {
            (None, _) => Page::Songs,
            (_, Some(run)) if run.is_paused() => Page::Paused,
            (_, Some(_)) => Page::Run,
            _ if self.result.is_some() => Page::Results,
            _ => Page::Setup,
        }
    }

    fn draw(&mut self, ui: &mut Ui, studio: &mut Studio) -> Move {
        let Some(mut song) = self.song.take() else {
            return self.choose(ui, studio);
        };
        let wish = if let Some(mut run) = self.run.take() {
            let wish = self.play(ui, studio, &song, &mut run);
            self.run = Some(run);
            wish
        } else if let Some((score, finished)) = self.result.take() {
            let wish = self.show_result(ui, &song, &score, &finished);
            self.result = Some((score, finished));
            wish
        } else {
            self.set_up(ui, studio, &mut song)
        };
        self.song = Some(song);
        wish
    }

    /// What Escape does.
    fn back(&self) -> Move {
        match self.page() {
            _ if self.loading.is_some() => Move::Cancel,
            Page::Songs => Move::Leave,
            Page::Setup | Page::Results => Move::Songs,
            Page::Run => Move::Pause(String::new()),
            Page::Paused => Move::Resume,
        }
    }

    fn act(&mut self, wish: Move, ctx: &Context, studio: &mut Studio) -> bool {
        match wish {
            Move::Stay => return false,
            Move::Leave => {
                self.put_away(ctx, studio);
                return true;
            }
            Move::Songs => self.put_away(ctx, studio),
            Move::Setup => {
                self.input.release(studio);
                (self.run, self.result) = (None, None);
                self.message.clear();
            }
            Move::Start(settings, from) => self.start(settings, from, ctx, studio),
            Move::Pause(trouble) => {
                self.input.release(studio);
                if let Some(run) = &mut self.run {
                    run.pause(trouble);
                }
            }
            Move::Resume => self.resume(ctx, studio),
            Move::Finish { stopped } => self.finish(stopped, studio),
            Move::Cancel => (self.loading, self.working) = (None, None),
        }
        ctx.request_repaint();
        false
    }

    // ------------------------------------------------------------ work beside the picture

    fn work(
        &mut self,
        ctx: &Context,
        work: impl FnOnce(&Sender<Result<Ready, String>>) -> Result<Ready, String> + Send + 'static,
    ) {
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        let thread = std::thread::Builder::new().name("practice".into());
        let job = move || {
            let done = work(&send);
            let _ = send.send(done);
            ctx.request_repaint();
        };
        self.message.clear();
        match thread.spawn(job) {
            Ok(_) => (self.loading, self.working) = (Some(receive), Some(Instant::now())),
            Err(_) => self.message = "The computer is too busy to do that. Try again.".into(),
        }
    }

    /// Whether the worker takes long enough to speak about it.
    fn is_slow(&self) -> bool {
        let is_long = |since: Instant| since.elapsed() > Duration::from_millis(300);
        self.loading.is_some() && self.working.is_some_and(is_long)
    }

    fn poll(&mut self, ctx: &Context, studio: &mut Studio) {
        while let Some(job) = &self.loading {
            let ready = match job.try_recv() {
                Ok(Ok(Ready::Chosen)) => {
                    self.working = Some(Instant::now());
                    continue;
                }
                Ok(done) => done,
                Err(mpsc::TryRecvError::Empty) => {
                    return ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(_) => Err("That did not work. Try again, or choose another song.".into()),
            };
            (self.loading, self.working) = (None, None);
            match ready {
                Err(message) => match &mut self.run {
                    Some(run) => run.trouble = message,
                    None => self.message = message,
                },
                Ok(Ready::Chosen | Ready::Cancelled) => {}
                Ok(Ready::Song(song, artist)) => self.take_up(*song, artist, ctx, studio),
                Ok(Ready::Guide(ready)) => self.begin(*ready, studio),
                Ok(Ready::Again(pcm, rate)) => {
                    if let Some(run) = &mut self.run {
                        run.replace(pcm, rate);
                    }
                    self.go_on(studio);
                }
            }
        }
    }

    // ------------------------------------------------------------ a song

    /// Have it before one, with what was put right and chosen for it before.
    fn take_up(&mut self, mut song: Song, artist: String, ctx: &Context, studio: &Studio) {
        self.original = None;
        self.message.clear();
        if song.estimated {
            self.original = Some(song.clone());
            if let Some(edits) = studio.practice_edits(&song.id) {
                corrections::restore(&mut song, edits);
            }
        }
        let kept = Kept::load(ctx);
        self.input.recall(&kept);
        let of_song = kept.song(&song).unwrap_or(OfSong {
            settings: Settings {
                level: 1,
                guide: 0.65,
                ..Settings::default()
            },
            repeat: false,
            dropped: None,
        });
        (self.settings, self.repeat) = (of_song.settings, of_song.repeat);
        self.desk = corrections::Desk::new(of_song.dropped);
        (self.song, self.artist) = (Some(song), artist);
    }

    /// Keep what was put right in a recording.
    fn remember(&self, studio: &mut Studio) {
        if let (Some(song), Some(original)) = (&self.song, &self.original) {
            studio.save_practice_edits(&song.id, corrections::changes(song, original));
        }
    }

    fn put_away(&mut self, ctx: &Context, studio: &mut Studio) {
        self.remember(studio);
        self.input.release(studio);
        if let Some(song) = &self.song {
            let mut kept = Kept::load(ctx);
            self.input.note(&mut kept);
            let of_song = OfSong {
                settings: self.settings,
                repeat: self.repeat,
                dropped: self.desk.dropped.take(),
            };
            kept.keep(&song.id, of_song);
            kept.save(ctx);
        }
        *self = Self {
            hands: std::mem::take(&mut self.hands),
            typing: std::mem::take(&mut self.typing),
            ..Self::default()
        };
    }

    // ------------------------------------------------------------ a run

    fn start(
        &mut self,
        settings: Settings,
        from: Option<Settings>,
        ctx: &Context,
        studio: &mut Studio,
    ) {
        if self.loading.is_some() {
            return;
        }
        self.remember(studio);
        self.desk.be_quiet();
        self.timing.stop();
        let rate = match make_room(studio, self.input.way) {
            Ok(rate) => rate,
            Err(why) => return self.message = why,
        };
        let Some(song) = self.song.clone() else {
            return;
        };
        let from = from.filter(|from| *from != settings);
        let turn = Turn {
            settings: playable(settings, &song, self.input.way),
            from,
            loops: self.repeat && from.is_none(),
        };
        self.work(ctx, move |_| {
            Ok(Ready::Guide(Box::new(run::prepare(song, turn, rate)?)))
        });
    }

    fn begin(&mut self, ready: run::Prepared, studio: &mut Studio) {
        let run = (studio.practice_rate() == Some(ready.rate))
            .then(|| Run::begin(ready, studio.practice_player()));
        let Some(run) = run.flatten() else {
            self.message = "The sound output changed. Try again.".into();
            return;
        };
        self.input.begin();
        (self.run, self.result) = (Some(run), None);
    }

    fn resume(&mut self, ctx: &Context, studio: &mut Studio) {
        if self.loading.is_some() {
            return;
        }
        let rate = make_room(studio, self.input.way);
        let (Some(run), Some(song)) = (&mut self.run, &self.song) else {
            return;
        };
        match rate {
            Err(why) => run.trouble = why,
            Ok(rate) if rate == run.rate => self.go_on(studio),
            Ok(rate) => {
                let (song, settings) = (song.clone(), run.turn.settings);
                self.work(ctx, move |_| {
                    Ok(Ready::Again(run::render(song, &settings, rate)?, rate))
                });
            }
        }
    }

    fn go_on(&mut self, studio: &mut Studio) {
        let Some(run) = &mut self.run else {
            return;
        };
        if run.resume(studio.practice_player()) {
            run.is_quiet = false;
            self.input.listen_anew();
        } else {
            run.trouble = NO_OUTPUT.into();
        }
    }

    /// Why the run cannot go on, in one sentence for each reason.
    fn interruption(&mut self, studio: &Studio) -> Option<&'static str> {
        let run = self.run.as_mut().filter(|run| !run.is_paused())?;
        let state = studio.status().state;
        run.is_quiet |= state == TransportState::Stopped;
        let is_mic = self.input.way == Way::Mic;
        Some(match studio.practice_rate() {
            None => "There is no sound output, so the song is paused. Connect one, then go on.",
            Some(rate) if rate != run.rate => "The sound output changed, so the song is paused.",
            _ if studio.jam().is_live() => {
                "A session started, so the song is paused. End the session to go on."
            }
            _ if studio.tuner_is_open() => "The tuner was opened, so the song is paused.",
            _ if studio.clip_remaining().is_some() => {
                "A clip is being recorded, so the song is paused. Go on when it is done."
            }
            _ if is_mic && input::monitoring(studio) => {
                "Your guitar took the audio input, so the song is paused. Turn it off on the \
                 pedalboard to go on."
            }
            _ if !run.is_quiet || state == TransportState::Stopped => return None,
            _ if state == TransportState::Playing => {
                "The song in Arrange started to play, so this one is paused."
            }
            _ => {
                "Something in Roadie started to record, so the song is paused. Go on when the \
                 recording is done."
            }
        })
    }

    fn finish(&mut self, stopped: bool, studio: &mut Studio) {
        let (Some(mut run), Some(song)) = (self.run.take(), &self.song) else {
            return;
        };
        // Whoever stops is asked nothing about what was still to come.
        let bar = run.place(song.bars()).0;
        let is_due = !stopped || run.is_due();
        let score = run.close(stopped);
        let is_heard = run.is_heard();
        let mut best = 0;
        if is_heard && !stopped {
            let id = best_of(song, &run.turn.settings);
            best = studio.practice_best(&id, score.accuracy, score.best).0;
        }
        if run.turn.loops && !stopped {
            if is_heard {
                let count = run.rounds.as_ref().map_or(0, |rounds| rounds.count) + 1;
                run.rounds = Some(Rounds {
                    count,
                    best: best.max(score.accuracy),
                    last: score.clone(),
                });
            }
            if run.again(studio.practice_player()) {
                self.input.listen_anew();
                self.run = Some(run);
                return;
            }
        }
        self.input.release(studio);
        let turn = run.turn;
        let (score, ended) = match run.rounds.take() {
            Some(Rounds { count, best, last }) => (last, Ended::Rounds { count, best }),
            None if !is_due => (score, Ended::Unplayed),
            None if !is_heard => (score, Ended::Silent),
            None if stopped => (score, Ended::Stopped(bar)),
            None => {
                let improved = score.accuracy > best;
                let best = best.max(score.accuracy);
                (score, Ended::Whole { best, improved })
            }
        };
        self.result = Some((score, Finished { turn, ended }));
    }
}

/// Under which name the best of these bars is kept.
fn best_of(song: &Song, s: &Settings) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}:{}",
        song.id, s.part, s.level, s.speed, s.first, s.last, song.bpm, song.offset
    )
}

/// End what would sound along with the song or listen to it, but never a recording. The answer is the rate of the sound
/// output.
fn make_room(studio: &mut Studio, way: Way) -> Result<u32, String> {
    let is_busy = match studio.status().state {
        TransportState::Stopped => "",
        TransportState::Playing => {
            studio.dispatch(Action::PlayStop);
            ""
        }
        _ => "You are recording. Go back and stop the recording first, then start the song.",
    };
    let is_taken = way == Way::Mic && input::monitoring(studio);
    let why = match is_busy {
        "" if studio.clip_remaining().is_some() => {
            "A clip is being recorded. Wait until it is done, then start the song."
        }
        "" if studio.jam().is_live() => "A session is on. End it first, then start the song.",
        "" if is_taken => {
            "Your guitar uses the audio input. Turn it off on the pedalboard first, then start \
             the song."
        }
        why => why,
    };
    if !why.is_empty() {
        return Err(why.into());
    }
    if studio.tuner_is_open() {
        studio.close_tuner();
    }
    studio.practice_rate().ok_or_else(|| NO_OUTPUT.into())
}

/// The highest level that can be asked for, and why it is not the last one.
fn highest(song: &Song, part: usize, way: Way) -> (u8, &'static str) {
    let mut notes = song
        .parts
        .get(part)
        .into_iter()
        .flat_map(|part| &part.notes);
    if notes.all(|cue| cue.keys.is_empty()) {
        return (
            0,
            "There are no clear notes here. Tap once on every beat, with any note.",
        );
    }
    match way {
        Way::Mic => (
            1,
            "The microphone follows one note at a time, so Groove and Full part need MIDI.",
        ),
        _ => (3, ""),
    }
}

fn playable(settings: Settings, song: &Song, way: Way) -> Settings {
    let (most, _) = highest(song, settings.part, way);
    Settings {
        level: settings.level.min(most),
        ..settings
    }
}

/// "Notes · 80% · bars 3–5, repeating"
fn in_short(turn: &Turn, bars: u32) -> String {
    let s = &turn.settings;
    let mut words = format!("{} · {}%", LEVELS[usize::from(s.level.min(3))], s.speed);
    let passage = bars::words(s, bars);
    if !passage.is_empty() {
        words += &format!(" · {passage}");
    }
    if turn.loops {
        words += if passage.is_empty() { " · " } else { ", " };
        words += "repeating";
    }
    words
}

// ---------------------------------------------------------------- what every page is made of

/// Where things stand on a page: everything begins at the text edge of the other views.
struct Frame {
    page: Rect,
    head: Rect,
    body: Rect,
    foot: Rect,
}

impl Frame {
    fn of(ui: &Ui) -> Self {
        let (window, look) = (ui.max_rect(), theme::measures(ui.ctx()));
        let page = window
            .with_min_x(window.left() + look.left)
            .with_max_x(window.right() - look.right);
        let row =
            |middle: f32| Rect::from_x_y_ranges(page.x_range(), middle - 26.0..=middle + 26.0);
        let head = row(page.top() + look.first_line);
        let foot = row(page.bottom() - 42.0);
        Self {
            page,
            head,
            body: page
                .with_min_y(head.bottom() + 12.0)
                .with_max_y(foot.top() - 8.0),
            foot,
        }
    }

    /// Two columns, with room between them for a lamp in the margin of the second one.
    fn halves(rect: Rect) -> [Rect; 2] {
        const APART: f32 = 24.0;
        let middle = rect.center().x;
        [
            rect.with_max_x(middle - APART),
            rect.with_min_x(middle + APART),
        ]
    }
}

/// The way back, the title and something about it.
fn head(ui: &Ui, row: Rect, back: &str, title: &str, about: &str) -> bool {
    let button = Button::new(back).icon(Icon::ChevronLeft).left();
    let corner = pos2(row.left() - Button::AIR, row.center().y - 24.0);
    let at = Rect::from_min_size(corner, vec2(button.size(ui).x, 48.0));
    let is_tapped = button.at(ui, at).clicked();
    let about_width = super::widgets::line_width(ui.painter(), about, &theme::text(17.0));
    let left = pos2(at.right() + 10.0, row.center().y);
    let room = (row.right() - left.x - about_width.min(row.width() * 0.4) - 24.0).max(80.0);
    let (middle, font) = (Align2::LEFT_CENTER, theme::medium(30.0));
    let title_at = line(ui.painter(), left, middle, title, &font, theme::IVORY, room);
    said::aloud(ui, title_at, "title", Role::Heading, title);
    let at = pos2(title_at.right() + 20.0, row.center().y + 3.0);
    let (font, room) = (theme::text(17.0), row.right() - at.x);
    let about_at = line(ui.painter(), at, middle, about, &font, theme::QUIET, room);
    said::aloud(ui, about_at, "about", Role::Label, about);
    is_tapped
}

/// A part of a page that scrolls when there is more to it. The lamps hang in the margin before it.
fn column(ui: &mut Ui, rect: Rect, tag: &str, add: impl FnOnce(&mut Ui)) {
    let mut inner = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(tag));
    inner.set_clip_rect(rect.expand2(vec2(28.0, 0.0)).intersect(ui.clip_rect()));
    let out = ScrollArea::vertical()
        .id_salt(tag)
        .auto_shrink(false)
        .show(&mut inner, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            following(ui, add);
        });
    paint::fade_scrolled(ui.painter(), &out);
}

/// Let what lies here step back into the ground by so much, from 0 to 1.
fn veil(painter: &Painter, rect: Rect, share: f32) {
    let ground = |y: f32| paint::ground_at(painter, y).gamma_multiply(share);
    let mut mesh = Mesh::default();
    paint::gradient(&mut mesh, rect, ground(rect.top()), ground(rect.bottom()));
    painter.add(mesh);
}

/// The way to a page of the guide. Its words begin here.
fn guide(ui: &Ui, left: Pos2, words: &str, address: &str) -> Rect {
    let (at, is_tapped) = link_at(ui, left, words, words);
    if is_tapped {
        ui.ctx().open_url(OpenUrl::new_tab(address));
    }
    at
}

/// A few words to choose from, side by side from the text edge on, with a line under the chosen one.
fn words(
    ui: &mut Ui,
    names: &[&str],
    chosen: usize,
    is_open: impl Fn(usize) -> bool,
) -> Option<usize> {
    const APART: f32 = 8.0;
    let row = form::row(ui, 48.0);
    let button = |i: usize, size: f32| {
        Button::new(names[i])
            .font(theme::label(size))
            .open(i == chosen)
            .enabled(is_open(i))
    };
    let widths = |size: f32| -> Vec<f32> {
        (0..names.len())
            .map(|i| button(i, size).size(ui).x)
            .collect()
    };
    let room = row.width() + 2.0 * Button::AIR;
    let fits = |size: &f32| {
        let widths = widths(*size);
        widths.iter().sum::<f32>() + APART * (names.len() as f32 - 1.0) <= room
    };
    let size = [18.0, 17.0, 16.0].into_iter().find(fits).unwrap_or(16.0);
    let mut x = row.left() - Button::AIR;
    let mut tapped = None;
    for (i, wide) in widths(size).into_iter().enumerate() {
        let at = Rect::from_min_size(pos2(x, row.top()), vec2(wide, row.height()));
        if button(i, size).at(ui, at).clicked() {
            tapped = Some(i);
        }
        x += wide + APART;
    }
    tapped
}

/// A name, and a value that goes up and down.
fn adjust(ui: &mut Ui, name: &str, value: &str, [less, more]: [bool; 2], change: impl FnOnce(i32)) {
    let row = form::row(ui, 48.0);
    let middle = row.left() + row.width() * 0.4;
    line(
        ui.painter(),
        row.left_center(),
        Align2::LEFT_CENTER,
        name,
        &theme::text(19.0),
        theme::CHOICE,
        middle - row.left() - 8.0,
    );
    let step = form::stepper(ui, row.with_min_x(middle), name, value, less, more);
    if step != 0 {
        change(step);
    }
}

/// The lowest row of a page: a sentence with the way to the guide, or what came of the last tap.
fn foot(ui: &Ui, row: Rect, sentence: &str, message: &str) {
    let painter = ui.painter();
    if message.is_empty() {
        let (left, middle) = (row.left_center(), Align2::LEFT_CENTER);
        let (font, room) = (theme::text(17.0), row.width() - 170.0);
        let at = line(painter, left, middle, sentence, &font, theme::QUIET, room);
        said::aloud(ui, at, "sentence", Role::Label, sentence);
        guide(
            ui,
            pos2(at.right() + 24.0, row.center().y),
            "How this works",
            GUIDE,
        );
        return;
    }
    let font = theme::text(17.0);
    let galley = painter.layout(message.into(), font, theme::IVORY, row.width());
    let at = Align2::LEFT_CENTER.anchor_size(row.left_center(), galley.size());
    painter.galley(at.min, galley, theme::IVORY);
    said::aloud(ui, at, "message", Role::Alert, message);
}

#[cfg(test)]
mod tests {
    use super::{chooser::matches_title, *};
    use crate::ui::{tests::Stage, OpenSheet};
    use eframe::egui::Modifiers;
    use rh_model::Template;

    fn wait_for_job(stage: &mut Stage) {
        let start = std::time::Instant::now();
        while stage
            .ui
            .practice
            .as_ref()
            .is_some_and(|p| p.loading.is_some())
        {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "worker took too long"
            );
            std::thread::sleep(Duration::from_millis(10));
            stage.rest(1);
        }
        stage.rest(2);
    }

    #[test]
    fn a_suggestion_only_labels_a_matching_song() {
        assert!(matches_title("02. BLINDING_lights (my mix)", TITLES[0]));
        assert!(!matches_title("An unrelated recording", TITLES[0]));
        assert!(!matches_title(TITLES[2], TITLES[1]));
    }

    #[test]
    fn practice_leaves_the_song_and_capture_alone() {
        let mut stage = Stage::new("practice");
        stage.screen = vec2(1140.0, 660.0);
        stage.studio().new_song(Template::SlowSoul);
        let original = stage.studio().view().project.clone();
        let revision = stage.studio().view().revision;
        stage.ui.state.sheet = Some(OpenSheet::Songs);
        stage.rest(4);
        stage.tap(Role::Button, "Play a song");
        for title in TITLES {
            assert!(stage.has(title), "{title}");
        }
        stage.tap(Role::Button, "Slow soul");
        wait_for_job(&mut stage);
        stage.ui.practice.as_mut().unwrap().settings.level = 0;
        stage.ui.practice.as_mut().unwrap().settings.last = 1;
        stage.tap(Role::Button, "Start playing");
        wait_for_job(&mut stage);
        stage.tap(Role::Button, "Pause");
        stage.key(Modifiers::NONE, Key::R);
        assert_eq!(stage.state(), TransportState::Stopped);
        stage.tap(Role::Button, "Resume");
        stage.tap(Role::Button, "Keys");
        let mut left = [0.0; 4096];
        let mut right = left;
        let run = stage.ui.practice.as_ref().unwrap().run.as_ref().unwrap();
        let downbeat = run.judge.chart.count_in;
        for _ in 0..50 {
            if run.clock.seconds(run.rate) >= downbeat {
                break;
            }
            stage.end.render(&mut stage.rig, &mut left, &mut right);
        }
        stage.key(Modifiers::NONE, Key::Space);
        assert_eq!(stage.state(), TransportState::Stopped);
        for _ in 0..45 {
            stage.end.render(&mut stage.rig, &mut left, &mut right);
        }
        stage.rest(4);
        let score = &stage
            .ui
            .practice
            .as_ref()
            .unwrap()
            .result
            .as_ref()
            .unwrap()
            .0;
        assert_eq!(score.total, 4);
        assert_eq!(score.hits, 1);
        stage.tap(Role::Button, "Songs");
        stage.tap(Role::Button, "Back");
        assert!(stage.ui.practice.is_none());
        assert_eq!(stage.studio().view().project, original);
        assert_eq!(stage.studio().view().revision, revision);
        assert!(!stage.studio().view().can_capture);
    }
}
