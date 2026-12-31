//! What a song is played on: an instrument over MIDI, the strings or keys on the screen, the letters of the computer, or
//! a microphone. Only the number, the pitch and the time of a pluck come from the microphone, which is closed on a pause,
//! at the end of a run and when the page is left.

use super::{
    highway::{on_strings, Neck},
    kept::Kept,
    keys::Keys,
    run::Run,
};
use crate::{
    host::ear::{self, Ear, Report},
    studio::{guitar::InputState, GuitarLink, Studio},
    theme,
    ui::{
        frame::note_names,
        touch::{Finger, Fingers},
        widgets::{Fretboard, Sounding, Swings},
    },
};
use eframe::egui::{pos2, vec2, Align2, Event, Key, Rect, Ui};
use rh_practice::{Mic, Reach};
use std::{
    sync::mpsc::{self, Receiver},
    time::Instant,
};

const LETTERS: [(Key, &str); Run::LETTERS as usize] = [
    (Key::A, "A"),
    (Key::W, "W"),
    (Key::S, "S"),
    (Key::E, "E"),
    (Key::D, "D"),
    (Key::F, "F"),
    (Key::T, "T"),
    (Key::G, "G"),
    (Key::Y, "Y"),
    (Key::H, "H"),
    (Key::U, "U"),
    (Key::J, "J"),
    (Key::K, "K"),
];
/// Of a guitar of one's own, which reaches further than the drawn one.
const OWN_FRETS: u8 = 19;
/// So long a note of the screen, the letters or an instrument sounds.
const SOUNDS: f32 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Way {
    #[default]
    Instrument,
    Typing,
    Mic,
}

impl Way {
    pub const ALL: [Self; 3] = [Self::Instrument, Self::Typing, Self::Mic];

    pub fn name(self) -> &'static str {
        match self {
            Self::Instrument => "MIDI or touch",
            Self::Typing => "Computer keyboard",
            Self::Mic => "Microphone or line input",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Instrument => "A guitar or keyboard over MIDI, or the instrument on the screen.",
            Self::Typing => "The letters play the keys. Z and X change the octave.",
            Self::Mic => "Use headphones and play one note at a time.",
        }
    }
}

struct Voice {
    id: u32,
    key: u8,
    /// The string and the fret where it lies on the neck.
    place: Option<(u8, u8)>,
    from: Instant,
}

#[derive(Default)]
pub(super) struct Input {
    pub way: Way,
    /// The keys are shown rather than the strings.
    pub keys: bool,
    /// Milliseconds from a pluck until Roadie knows about it.
    pub delay: i32,
    /// The chosen input, or that of the system.
    pub microphone: Option<String>,
    /// The input is open, and nothing at all comes in.
    pub is_silent: bool,
    /// Where the keys begin, once the player has moved them. Until then the part decides.
    low: Option<u8>,
    octaves: u8,
    ear: Option<Ear>,
    mic: Mic,
    devices: Vec<ear::Input>,
    /// The system has been asked for them, though it may have none.
    asked: bool,
    scan: Option<Receiver<Vec<ear::Input>>>,
    fingers: Fingers,
    beats: Fingers,
    voices: Vec<Voice>,
    swings: Swings,
}

/// The guitar has the audio input already.
pub(super) fn monitoring(studio: &Studio) -> bool {
    matches!(
        studio.guitar_input().state,
        InputState::Opening | InputState::Listening { .. }
    )
}

fn open_strings(studio: &Studio) -> [u8; 6] {
    let input = &studio.view().input;
    let capo = input.transpose;
    input
        .tuning
        .map(|key| key.saturating_add_signed(capo).min(127))
}

/// Closing it waits for its thread, which the page must not.
pub(super) fn close(ear: Option<Ear>) {
    if let Some(ear) = ear {
        let _ = std::thread::Builder::new()
            .name("close-practice-input".into())
            .spawn(move || drop(ear));
    }
}

impl Input {
    pub const DELAY: std::ops::RangeInclusive<i32> = -200..=300;

    pub fn recall(&mut self, kept: &Kept) {
        (self.way, self.keys, self.delay) = (kept.way, kept.keys, kept.delay);
        self.microphone.clone_from(&kept.microphone);
    }

    pub fn note(&self, kept: &mut Kept) {
        (kept.way, kept.keys, kept.delay) = (self.way, self.keys, self.delay);
        kept.microphone.clone_from(&self.microphone);
    }

    // ------------------------------------------------------------ choosing a microphone

    /// Ask the system which ones there are, which takes a moment. `anew` asks it once more.
    pub fn look_for_inputs(&mut self, ui: &Ui, anew: bool) {
        if self.scan.is_some() || (self.asked && !anew) {
            return;
        }
        self.asked = true;
        let (send, receive) = mpsc::channel();
        let ctx = ui.ctx().clone();
        let thread = std::thread::Builder::new().name("practice-inputs".into());
        let look = move || {
            let _ = send.send(ear::inputs());
            ctx.request_repaint();
        };
        if thread.spawn(look).is_ok() {
            self.scan = Some(receive);
        }
    }

    #[cfg(test)]
    pub fn is_looking(&self) -> bool {
        self.scan.is_some()
    }

    /// The name of the chosen input, and whether there are others before and after it.
    pub fn chosen_input(&mut self) -> (&str, [bool; 2]) {
        if let Some(Ok(inputs)) = self.scan.as_ref().map(Receiver::try_recv) {
            (self.devices, self.scan) = (inputs, None);
            if self.place_of_input() == 0 {
                self.microphone = None;
            }
        }
        let at = self.place_of_input();
        let name = match at.checked_sub(1) {
            Some(i) => self.devices[i].name.as_str(),
            None => "System input",
        };
        (name, [at > 0, at < self.devices.len()])
    }

    /// 0 for that of the system, which stands before all others.
    fn place_of_input(&self) -> usize {
        let is_chosen = |input: &ear::Input| Some(&input.id) == self.microphone.as_ref();
        self.devices.iter().position(is_chosen).map_or(0, |i| i + 1)
    }

    pub fn next_input(&mut self, by: i32) {
        let next = self.place_of_input().saturating_add_signed(by as isize);
        let device = next.checked_sub(1).and_then(|i| self.devices.get(i));
        self.microphone = device.map(|input| input.id.clone());
    }

    // ------------------------------------------------------------ during a run

    /// For a run through something new. Its part may lie elsewhere on the keys.
    pub fn begin(&mut self) {
        self.low = None;
        if self.way == Way::Typing {
            self.keys = true;
        }
        self.listen_anew();
    }

    pub fn listen_anew(&mut self) {
        self.is_silent = false;
        self.mic = Mic::default();
    }

    pub fn release(&mut self, studio: &mut Studio) {
        self.fingers.release_all();
        self.beats.release_all();
        for voice in self.voices.drain(..) {
            studio.touch_off(voice.id);
        }
        close(self.ear.take());
    }

    /// Something of one's own, which has more notes than the screen.
    fn is_own(&self, studio: &Studio) -> bool {
        match self.way {
            Way::Instrument => matches!(studio.link(), GuitarLink::Connected { .. }),
            Way::Typing => false,
            Way::Mic => true,
        }
    }

    /// What the part was moved for.
    pub fn goal(&self, studio: &Studio) -> &'static str {
        let is_guitar = matches!(
            studio.link(),
            GuitarLink::Connected {
                is_jamstik: true,
                ..
            }
        );
        match self.way {
            _ if self.keys => "these keys",
            Way::Mic => "your guitar",
            Way::Instrument if is_guitar => "your guitar",
            _ => "this neck",
        }
    }

    /// Ask only for notes that there are on what is played.
    pub fn fit(&mut self, studio: &Studio, run: &mut Run, surface: Rect) {
        self.octaves = match self.way {
            Way::Typing => 1,
            _ if surface.width() >= 1300.0 => 3,
            _ => 2,
        };
        let is_own = self.is_own(studio);
        run.reach(if self.keys {
            Reach::Keys {
                count: Keys::count(self.octaves),
                low: self.low,
                only: !is_own,
            }
        } else {
            Reach::Neck {
                open: open_strings(studio),
                frets: if is_own {
                    OWN_FRETS
                } else {
                    board(surface).frets
                },
            }
        });
    }

    /// The key of the first letter.
    fn letters(&self, run: &Run) -> u8 {
        match self.low {
            Some(low) => low,
            None if self.keys => {
                let more = Keys::count(self.octaves.max(1)) - Run::LETTERS;
                run.letters().clamp(run.low(), run.low() + more)
            }
            None => run.letters(),
        }
    }

    /// Whether the keys can move by so many octaves, 1 up or 1 down.
    pub fn can_move(&self, run: &Run, by: i8) -> bool {
        self.moved(run, by).is_some()
    }

    pub fn move_keys(&mut self, run: &Run, by: i8) {
        self.low = self.moved(run, by).or(self.low);
    }

    fn moved(&self, run: &Run, by: i8) -> Option<u8> {
        let from = if self.keys {
            run.low()
        } else {
            self.letters(run)
        };
        let to = from.checked_add_signed(12 * by)?;
        (24..=84).contains(&to).then_some(to)
    }

    /// A pluck is heard so much later than it was played, so the judge waits for it.
    pub fn judged_until(&self, time: f64) -> f64 {
        if self.way == Way::Mic {
            time - f64::from(self.delay.max(0)) / 1000.0
        } else {
            time
        }
    }

    fn play(
        &mut self,
        studio: &mut Studio,
        run: &mut Run,
        time: f64,
        key: u8,
        place: Option<(u8, u8)>,
    ) {
        run.strike(time, key);
        // As with editor previews, these notes cannot enter Capture or a take.
        let id = 0xE100_0000 + u32::from(key);
        studio.touch_off(id);
        self.voices.retain(|voice| voice.id != id);
        studio.touch_on(id, key, 92, 0);
        self.voices.push(Voice {
            id,
            key,
            place,
            from: Instant::now(),
        });
    }

    /// What has been played since the last picture. The answer says why nothing can be heard any more.
    pub fn collect(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        run: &mut Run,
        time: f64,
    ) -> Option<String> {
        let now = Instant::now();
        self.voices.retain(|voice| {
            let sounds = now.duration_since(voice.from).as_secs_f32() < SOUNDS;
            if !sounds {
                studio.touch_off(voice.id);
            }
            sounds
        });
        let when = |at| time - now.saturating_duration_since(at).as_secs_f64();
        while let Ok((at, key)) = studio.practice_player().notes.pop() {
            if self.way != Way::Mic {
                let capo = studio.view().input.transpose;
                let key = key.saturating_add_signed(capo).min(127);
                self.play(studio, run, when(at), key, None);
            }
        }
        if self.way == Way::Mic {
            return self.hear(studio, run, when);
        }
        if ui.ctx().text_edit_focused() {
            return None;
        }
        if pressed(ui, Key::Z) {
            self.move_keys(run, -1);
        }
        if pressed(ui, Key::X) {
            self.move_keys(run, 1);
        }
        let first = self.letters(run);
        // On a control that has the focus the space bar presses that one.
        let is_free = ui.memory(|m| m.focused().is_none());
        if run.is_rhythm() && is_free && pressed(ui, Key::Space) {
            self.play(studio, run, time, first, None);
        }
        for (i, (key, _)) in (0..).zip(LETTERS) {
            if pressed(ui, key) {
                self.play(studio, run, time, first + i, None);
            }
        }
        None
    }

    fn hear(
        &mut self,
        studio: &Studio,
        run: &mut Run,
        when: impl Fn(Instant) -> f64,
    ) -> Option<String> {
        let open = || studio.practice_ear(self.microphone.clone());
        let ear = self.ear.get_or_insert_with(open);
        while let Some(report) = ear.next_report() {
            match report {
                Report::Inputs(devices) => self.devices = devices,
                Report::Listening(_) => self.is_silent = false,
                Report::Silent(is_silent) => self.is_silent = is_silent,
                Report::Failed(trouble) => return Some(trouble.explain()),
            }
        }
        while let Some((sound, at)) = ear.next_heard() {
            let time = when(at) - f64::from(self.delay) / 1000.0;
            let hit = self.mic.hear(time, sound.pluck, sound.hz, sound.clarity);
            if let Some((time, key)) = hit {
                run.strike(time, key);
            }
        }
        None
    }

    /// In Rhythm the way of the notes takes a beat as well.
    pub fn beats(&mut self, ui: &Ui, rect: Rect, studio: &mut Studio, run: &mut Run, time: f64) {
        if self.way == Way::Mic {
            return;
        }
        for finger in self.beats.track(ui, rect) {
            if let Finger::Down { .. } = finger {
                let key = self.letters(run);
                self.play(studio, run, time, key, None);
            }
        }
    }

    // ------------------------------------------------------------ strings and keys

    /// What can be played on the screen, with the notes that are due next.
    pub fn surface(&mut self, ui: &Ui, rect: Rect, studio: &mut Studio, run: &mut Run, time: f64) {
        let is_mic = self.way == Way::Mic;
        let is_open = !run.is_paused() && !is_mic;
        let names: Vec<&str> = LETTERS.iter().map(|(_, name)| *name).collect();
        let board = board(rect);
        let keys = Keys {
            rect,
            first: run.low(),
            octaves: self.octaves,
            letters: (!is_mic).then(|| (self.letters(run), names.as_slice())),
        };
        let open = open_strings(studio);
        if is_open {
            for finger in self.fingers.track(ui, rect) {
                let Finger::Down { pos, .. } = finger else {
                    continue;
                };
                if self.keys {
                    self.play(studio, run, time, keys.at(pos), None);
                } else {
                    let (string, fret) = (board.string_at(pos.y), board.fret_at(pos.x));
                    let key = open[usize::from(string) - 1].saturating_add(fret).min(127);
                    self.play(studio, run, time, key, Some((string, fret)));
                }
            }
        }
        if !ui.is_rect_visible(rect) {
            return;
        }
        // Behind a microphone it shows where the notes are, and is nothing to play on.
        let veil = |ui: &Ui| {
            if is_mic {
                super::veil(ui.painter(), rect.expand2(vec2(0.0, 2.0)), 0.55);
            }
        };
        let due = run.due();
        if self.keys {
            keys.draw(ui, |key| self.voices.iter().any(|voice| voice.key == key));
            veil(ui);
            let due: Vec<u8> = due.iter().map(|(key, _)| *key).collect();
            keys.draw_due(ui, &due);
            return;
        }
        let neck = Neck {
            open,
            frets: board.frets,
        };
        let mut sounding: [Option<Sounding>; 6] = [None; 6];
        for voice in &self.voices {
            let place = || on_strings(&[voice.key], neck).first().copied().flatten();
            if let Some((string, fret)) = voice.place.or_else(place) {
                sounding[usize::from(string) - 1] = Some(Sounding {
                    fret,
                    bend: 0.0,
                    loudness: 0.5,
                });
            }
        }
        let lit = self.swings.follow(ui, &sounding, 0.0);
        let look = theme::measures(ui.ctx());
        let due: Vec<(u8, u8, u8)> = due
            .into_iter()
            .filter_map(|(key, place)| place.map(|(string, fret)| (key, string, fret)))
            .collect();
        let taken: Vec<(u8, u8)> = due
            .iter()
            .map(|&(_, string, fret)| (fret, string))
            .collect();
        let painter = ui.painter();
        board.paint_board(painter, &taken);
        board.paint_numbers(painter, rect.bottom() + if look.wide { 17.0 } else { 13.0 });
        board.paint_letters(painter, rect.left() + look.left + 2.0, open.map(note_names));
        for string in (1..=6).rev() {
            let lit = lit[usize::from(string) - 1];
            let fret = lit.map_or(0, |lit| lit.note.fret);
            let key = open[usize::from(string) - 1].saturating_add(fret);
            board.paint_lit(ui, string, lit, note_names(key));
        }
        veil(ui);
        for (key, string, fret) in due {
            let at = pos2(board.spot(fret), board.string_y(string));
            let radius = board.radius();
            painter.circle_filled(at, radius, theme::string_color(string));
            let font = theme::sounding((radius * 1.04).clamp(theme::size::SMALL, 17.0));
            let (name, middle) = (note_names(key), Align2::CENTER_CENTER);
            crate::ui::widgets::line(painter, at, middle, name, &font, theme::LOW, 40.0);
        }
    }
}

/// Six strings from one edge of the window to the other, as in Play.
fn board(surface: Rect) -> Fretboard {
    let nut = if surface.width() >= 1400.0 {
        100.0
    } else {
        84.0
    };
    Fretboard::new(surface, surface.left() + nut)
}

/// This key went down, and nobody holds a key that makes it a command.
pub(super) fn pressed(ui: &Ui, wanted: Key) -> bool {
    let is_it = |event: &Event| {
        matches!(event, Event::Key { key, pressed: true, repeat: false, modifiers, .. }
            if *key == wanted && !modifiers.command && !modifiers.ctrl && !modifiers.alt)
    };
    ui.input(|i| i.events.iter().any(is_it))
}
