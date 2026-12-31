//! A recording says nothing about its beat and its notes, so both are estimates. Here they are compared with it by ear,
//! and put right.

use super::{adjust, bars, make_room, run, said, sound::Sound, Way, NO_OUTPUT};
use crate::{
    files::Corrections,
    studio::Studio,
    ui::{
        frame::note_name,
        widgets::{form, Button, Fader, Icon},
    },
};
use eframe::egui::{accesskit::Role, pos2, vec2, Rect, Ui};
use rh_practice::{Cue, Settings, Song};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

/// So many corrections of notes are kept.
const MOST: usize = 4096;

/// One bar of the recording, with its beat or with its notes over it.
#[derive(Clone, Copy, PartialEq)]
enum What {
    Beat,
    Notes,
}

enum Heard {
    Coming(Receiver<Result<Vec<f32>, String>>, u32),
    Playing(Sound),
}

#[derive(Default)]
pub(super) struct Desk {
    note: usize,
    /// What was dropped last, until something else is put right.
    pub dropped: Option<Corrections>,
    heard: Option<(What, Heard)>,
    trouble: String,
}

/// The notes that were heard in it.
fn heard(song: &Song) -> &[Cue] {
    song.parts.first().map_or(&[], |part| &part.notes)
}

/// What was put right, if anything was.
pub(super) fn changes(song: &Song, original: &Song) -> Option<Corrections> {
    let notes: Vec<_> = heard(song)
        .iter()
        .zip(heard(original))
        .enumerate()
        .filter(|(_, (now, before))| now != before)
        .map(|(i, (cue, _))| (i, cue.time, cue.keys.first().copied()))
        .take(MOST)
        .collect();
    let is_beat = song.bpm != original.bpm || song.offset != original.offset;
    (is_beat || !notes.is_empty()).then(|| Corrections {
        id: song.id.clone(),
        bpm: song.bpm,
        offset: song.offset,
        notes,
    })
}

/// "14 corrections"
fn count(of: &Corrections, original: &Song) -> String {
    let n = of.notes.len()
        + usize::from(of.bpm != original.bpm)
        + usize::from(of.offset != original.offset);
    format!("{n} {}", if n == 1 { "correction" } else { "corrections" })
}

/// Put it right as it was before, as far as that makes sense for this recording.
pub(super) fn restore(song: &mut Song, edits: &Corrections) {
    if (30.0..=300.0).contains(&edits.bpm) && (0.0..song.duration).contains(&edits.offset) {
        song.bpm = edits.bpm;
        song.offset = edits.offset;
    }
    let duration = song.duration;
    let Some(part) = song.parts.first_mut() else {
        return;
    };
    for &(i, time, key) in edits.notes.iter().take(MOST) {
        if key.is_none_or(|k| k < 128) && (0.0..duration).contains(&time) {
            if let Some(note) = part.notes.get_mut(i) {
                note.time = time;
                note.keys = key.into_iter().collect();
            }
        }
    }
    part.notes.sort_by(|a, b| a.time.total_cmp(&b.time));
}

/// The bar in which something lies, and the beat with a decimal.
fn place(song: &Song, time: f64) -> (u32, f64) {
    let beats = (time - song.offset) * f64::from(song.bpm) / 60.0;
    let bar = (beats / f64::from(song.beats) + 1e-6).floor().max(0.0);
    let bar = bar.min(f64::from(song.bars().max(1) - 1));
    (bar as u32 + 1, beats - bar * f64::from(song.beats) + 1.0)
}

impl Desk {
    pub fn new(dropped: Option<Corrections>) -> Self {
        Self {
            dropped,
            ..Self::default()
        }
    }

    pub fn be_quiet(&mut self) {
        self.heard = None;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        song: &mut Song,
        original: &Song,
        settings: &Settings,
    ) {
        said::heading(ui, "Put right what was misheard", true);
        said::note(
            ui,
            "Listen to a bar and compare. Your corrections are kept on this computer for the next time you open this \
             file.",
        );
        self.follow(studio);
        let before = changes(song, original);
        self.listen(ui, studio, song, settings);
        self.beat(ui, song);
        self.notes(ui, song, original);
        if changes(song, original) != before {
            self.dropped = None;
            self.trouble.clear();
            self.be_quiet();
        }
        self.drop_or_bring_back(ui, song, original);
        if self.heard.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }

    fn beat(&mut self, ui: &mut Ui, song: &mut Song) {
        let bpm = format!("{:.1} BPM", song.bpm);
        let open = [song.bpm > 30.0, song.bpm < 300.0];
        adjust(ui, "Tempo", &bpm, open, |by| {
            song.bpm = (song.bpm + by as f32).clamp(30.0, 300.0);
        });
        let at = format!("{:.2} s", song.offset);
        let open = [song.offset > 0.0, song.offset + 0.02 < song.duration];
        adjust(ui, "First beat", &at, open, |by| {
            song.offset = (song.offset + 0.02 * f64::from(by)).max(0.0);
        });
    }

    fn notes(&mut self, ui: &mut Ui, song: &mut Song, original: &Song) {
        let duration = song.duration;
        let Some(part) = song.parts.first() else {
            return;
        };
        let n = part.notes.len();
        if n == 0 {
            return;
        }
        self.note = self.note.min(n - 1);
        let (bar, beat) = place(song, part.notes[self.note].time);
        let chosen = format!("{} of {n}", self.note + 1);
        adjust(
            ui,
            "Note",
            &chosen,
            [self.note > 0, self.note + 1 < n],
            |by| {
                self.note = self.note.saturating_add_signed(by as isize);
            },
        );
        said::note(ui, &format!("Bar {bar}, beat {beat:.1}"));
        if n > 12 {
            let row = form::row(ui, 48.0);
            let mut position = self.note as f32;
            let fader = Fader::horizontal("Jump to note").range(0.0..=(n - 1) as f32);
            if fader.at(ui, row, &mut position).changed {
                self.note = (position.round() as usize).min(n - 1);
            }
        }
        let index = self.note;
        let Some(part) = song.parts.first_mut() else {
            return;
        };
        let least = index
            .checked_sub(1)
            .map_or(0.0, |i| part.notes[i].time + 0.001);
        let most = part
            .notes
            .get(index + 1)
            .map_or(duration, |cue| cue.time - 0.001);
        let cue = &mut part.notes[index];
        if cue.keys.is_empty() {
            let button = Button::new("Restore this note").icon(Icon::Undo);
            if button.under(ui).clicked() {
                if let Some(part) = original.parts.first() {
                    cue.keys.clone_from(&part.notes[index].keys);
                }
            }
            return;
        }
        if let Some(key) = cue.keys.first_mut() {
            let open = [*key > 0, *key < 127];
            adjust(ui, "Pitch", &note_name(*key), open, |by| {
                *key = key.saturating_add_signed(by as i8);
            });
        }
        let open = [cue.time - 0.02 >= least, cue.time + 0.02 <= most];
        adjust(ui, "Time", &format!("{:.2} s", cue.time), open, |by| {
            cue.time += f64::from(by) * 0.02;
        });
        let button = Button::new("Remove this note").icon(Icon::Trash);
        if button.under(ui).clicked() {
            cue.keys.clear();
        }
    }

    /// Everything at once, and back again: nobody has to put the same right twice because of one tap.
    fn drop_or_bring_back(&mut self, ui: &mut Ui, song: &mut Song, original: &Song) {
        if let Some(now) = changes(song, original) {
            let words = format!("Drop {}", count(&now, original));
            if Button::new(&words).icon(Icon::Reset).under(ui).clicked() {
                *song = original.clone();
                self.dropped = Some(now);
                self.be_quiet();
            }
        } else if let Some(dropped) = &self.dropped {
            let words = format!("Bring back {}", count(dropped, original));
            if Button::new(&words).icon(Icon::Undo).under(ui).clicked() {
                restore(song, dropped);
                self.dropped = None;
                self.be_quiet();
            }
        }
    }

    // ------------------------------------------------------------ listening

    /// The bar that is heard: that of the chosen note, or the first one that is played.
    fn bar(&self, song: &Song, settings: &Settings) -> u32 {
        match heard(song).get(self.note) {
            Some(note) => place(song, note.time).0,
            None => bars::ends(settings, song.bars())[0],
        }
    }

    fn listen(&mut self, ui: &mut Ui, studio: &mut Studio, song: &Song, settings: &Settings) {
        let row = form::row(ui, 48.0);
        let mut x = row.left() - Button::AIR;
        for (what, name) in [
            (What::Beat, "Hear the beat"),
            (What::Notes, "Hear the notes"),
        ] {
            let is_on = self.heard.as_ref().is_some_and(|(now, _)| *now == what);
            // It is as wide either way, so nothing moves under the finger.
            let button = Button::new(name).icon(Icon::Play).left();
            let at = Rect::from_min_size(pos2(x, row.top()), vec2(button.size(ui).x, 48.0));
            x = at.right() + 8.0;
            let button = if is_on {
                Button::new("Stop").icon(Icon::Stop).left().tag(name)
            } else {
                button
            };
            if button.at(ui, at).clicked() {
                self.be_quiet();
                self.trouble.clear();
                if !is_on {
                    self.hear(ui, studio, song, settings, what);
                }
            }
        }
        if !self.trouble.is_empty() {
            said::news(ui, Role::Alert, &self.trouble);
        }
    }

    fn hear(&mut self, ui: &Ui, studio: &mut Studio, song: &Song, settings: &Settings, what: What) {
        let bar = self.bar(song, settings);
        let in_it = |time: f64| place(song, time).0 == bar;
        let is_note = |cue: &Cue| in_it(cue.time) && !cue.keys.is_empty();
        if what == What::Notes && !heard(song).iter().any(is_note) {
            self.trouble = "Roadie heard no notes in this bar.".into();
            return;
        }
        let rate = match make_room(studio, Way::Instrument) {
            Ok(rate) => rate,
            Err(why) => return self.trouble = why,
        };
        let one = Settings {
            part: 0,
            level: if what == What::Beat { 0 } else { 3 },
            guide: 1.0,
            first: bar,
            last: if bar == song.bars() { 0 } else { bar },
            ..*settings
        };
        let (song, ctx) = (song.clone(), ui.ctx().clone());
        let (send, receive) = mpsc::channel();
        let job = move || {
            let _ = send.send(run::bar(song, &one, rate));
            ctx.request_repaint();
        };
        let thread = std::thread::Builder::new().name("practice-bar".into());
        if thread.spawn(job).is_ok() {
            self.heard = Some((what, Heard::Coming(receive, rate)));
        }
    }

    fn follow(&mut self, studio: &mut Studio) {
        let Some((what, heard)) = self.heard.take() else {
            return;
        };
        let heard = match heard {
            Heard::Playing(sound) if sound.is_over() => return,
            Heard::Playing(sound) => Heard::Playing(sound),
            Heard::Coming(job, rate) => match job.try_recv() {
                Err(TryRecvError::Empty) => Heard::Coming(job, rate),
                Err(TryRecvError::Disconnected) => return,
                Ok(Err(why)) => return self.trouble = why,
                Ok(Ok(pcm)) => match Sound::start(studio.practice_player(), pcm, rate) {
                    Some(sound) => Heard::Playing(sound),
                    None => return self.trouble = NO_OUTPUT.into(),
                },
            },
        };
        self.heard = Some((what, heard));
    }
}
