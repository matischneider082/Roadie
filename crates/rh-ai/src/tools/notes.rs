//! The tools for notes: read what was played, put it on time, repair it, write a new part.
//!
//! A model thinks in bars, beats, note names and milliseconds, the session in ticks. [`Clock`] stands between
//! them. What the model reads and what it sends have the same names and units, so that it can change a line it
//! was shown and send it back.

use super::{inputs, tool, Args, Does, Tool};
use rh_guitar::chord_name;
use rh_model::*;
use rh_session::{heard, nearest_line, HeardNote, MAX_TICK};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// Grid lines by name, the usual ones first.
const GRIDS: [(&str, Tick); 5] = [
    ("quarter", PPQ),
    ("eighth", PPQ / 2),
    ("sixteenth", PPQ / 4),
    ("eighth-triplet", PPQ / 3),
    ("sixteenth-triplet", PPQ / 6),
];
/// What `read_notes` takes when no grid is given.
const FINEST: Tick = PPQ / 4;
/// Bars and notes in one answer of `read_notes`. More would only fill the model's memory.
const FEW_BARS: u32 = 8;
const MOST_BARS_READ: u32 = 32;
const MOST_NOTES_READ: usize = 400;
/// Notes in one call.
const MOST_CHANGES: usize = 500;
const MOST_WRITTEN: usize = 1000;
/// Bars are counted up to here; where a song really ends depends on its time signature.
const LAST_BAR: f64 = 16_000.0;
/// The longest note, in beats.
const LONGEST: f64 = 64.0;
/// How far a single note may be from its beat, and a whole player behind it, in milliseconds.
const OFF_BEAT: f64 = 250.0;
const BEHIND: f64 = 100.0;

/// Bars from 1, both included. `None`: from the first note, or to the last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bars {
    pub from: Option<u32>,
    pub to: Option<u32>,
}

/// A call of `tidy_timing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TidyTiming {
    pub bars: Bars,
    pub grid: Tick,
    /// 0..=1, both.
    pub strength: f32,
    pub swing: f32,
    /// In milliseconds, both.
    pub behind: f32,
    pub roll: f32,
    pub drop_touches: bool,
    pub copy: bool,
}

/// Where a note is: `ms` later than a beat of a bar, both counted from 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub bar: u32,
    pub beat: f32,
    pub ms: f32,
}

/// What `change_notes` does to one note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteChange {
    pub id: NoteId,
    pub place: Option<Place>,
    /// In beats.
    pub length: Option<f32>,
    pub key: Option<u8>,
    pub velocity: Option<u8>,
    pub delete: bool,
}

/// One note of `write_part`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartNote {
    pub place: Place,
    pub length: f32,
    pub key: u8,
    pub velocity: u8,
}

/// Which sound a written part gets.
#[derive(Clone, Debug, PartialEq)]
pub enum PartSound {
    /// Of the track it replaces, or of the one the player is on.
    Same,
    Track(TrackId),
    /// An id of `list_sounds`.
    Id(String),
}

// ---------------------------------------------------------------- the list

pub(super) fn list(track: impl Fn() -> (&'static str, Value)) -> Vec<Tool> {
    let whole = |about: &str| json!({"type": "integer", "description": about});
    let number = |about: &str| json!({"type": "number", "description": about});
    let text = |about: &str| json!({"type": "string", "description": about});
    let yes = |about: &str| json!({"type": "boolean", "description": about});
    let grid =
        |about: &str| json!({"type": "string", "enum": GRIDS.map(|g| g.0), "description": about});
    let bar = || ("bar", whole("bar, from 1"));
    let beat = || {
        (
            "beat",
            number("beat in the bar, from 1: 2.5 is the eighth after beat 2, 2.25 the sixteenth"),
        )
    };
    let ms = || {
        (
            "ms",
            number(
                "so many milliseconds after that beat, or before it when negative; 0 when left out",
            ),
        )
    };
    let note = || ("note", text("name with octave, like Bb3; middle C is C4"));
    let length = |about: &str| ("length", number(about));
    let velocity = |about: &str| ("velocity", whole(about));
    let change = inputs(
        [
            ("id", whole("id from read_notes")),
            bar(),
            beat(),
            ms(),
            note(),
            length("in beats"),
            velocity("1 to 127"),
            ("delete", yes("true takes the note away")),
        ],
        &["id"],
    );
    let written = inputs(
        [
            bar(),
            beat(),
            ms(),
            note(),
            length("in beats; 1 when left out"),
            velocity("1 to 127, 70 when left out; 45 is soft, 100 is loud"),
        ],
        &["bar", "beat", "note"],
    );
    vec![
        tool(
            "read_notes",
            "Read what was played",
            "See the notes of a track as they are heard, bar by bar: the beat each is meant for and how many \
             milliseconds early or late it comes, its name, key, length and velocity, and the chords. Use it \
             before you change timing or notes, and to know the harmony before you write a part. It gives 8 bars \
             unless you ask for others; next says where to go on.",
            inputs(
                [
                    ("from", whole("first bar; the first one with notes when left out")),
                    ("to", whole("last bar, at most 32 at a time")),
                    ("grid", grid("what early and late are measured against; sixteenth when left out")),
                    track(),
                ],
                &[],
            ),
            Does::Reads,
        ),
        tool(
            "tidy_timing",
            "Put a recording on time",
            "Put the notes of a track on the grid, or a little behind it. Call read_notes first and take the \
             grid the player meant, or the coarser one when in doubt: too fine a grid pulls a late chord to the wrong \
             line, while with a coarse one the notes in between only keep their place between the beats. Notes \
             strummed together stay together. To sound relaxed, leave some life in it: strength 70 to 90, \
             swing 10 to 40, behind 15 to 35, roll 20. Every call starts from what is heard now, so undo before \
             you try other values. The original comes back with undo until the song is closed; with copy it stays \
             for good.",
            inputs(
                [
                    ("grid", grid("the lines notes are pulled to")),
                    ("strength", whole("0 to 100, how far they are pulled; 85 when left out, 100 is exact")),
                    ("swing", whole("0 to 100: delays every second line; 100 is a full triplet feel; 0 when left out")),
                    ("behind", whole("milliseconds that everything comes later after that, -100 to 100; 0 when left out")),
                    ("roll", whole("milliseconds a strummed chord may be spread, 0 to 100; 0 brings its notes together")),
                    ("from", whole("first bar; all bars when from and to are left out")),
                    ("to", whole("last bar")),
                    (
                        "dropTouches",
                        yes("also remove very short and soft notes that were hardly meant. Only when the player \
                             wants the recording cleaned"),
                    ),
                    (
                        "copy",
                        yes("leave the track as it is, muted, and put the tidied notes on a new one beside it"),
                    ),
                    track(),
                ],
                &["grid"],
            ),
            Does::Changes,
        ),
        tool(
            "change_notes",
            "Repair single notes",
            "Change notes by their id from read_notes: a slipped fret, a note that is too loud, too long or in the \
             wrong place. Send only what changes, all notes in one call. A new place needs bar and beat. For a \
             whole recording that is out of time use tidy_timing.",
            inputs(
                [
                    (
                        "notes",
                        json!({"type": "array", "description": "up to 500 notes", "items": change}),
                    ),
                    track(),
                ],
                &["notes"],
            ),
            Does::Sets,
        ),
        tool(
            "write_part",
            "Write a part",
            "Write notes onto a new track: the player's chords as a more relaxed player would play them, or a bass \
             line under them. Nothing the player recorded is lost: give its track as mute, and the new part is \
             heard in its place. Read the original with read_notes first and keep its harmony. Write what hands \
             can play, leave room, let velocity breathe between 40 and 100, and use behind for the feel instead of \
             ms on every note. Write your own notes, never the melody of a song that exists.",
            inputs(
                [
                    ("name", text("a plain name for the track, such as Lazy Keys")),
                    (
                        "notes",
                        json!({"type": "array", "description": "up to 1000 notes", "items": written}),
                    ),
                    (
                        "sound",
                        text("id from list_sounds; when left out it sounds like the track in soundOf"),
                    ),
                    (
                        "soundOf",
                        whole("track id whose sound it gets; when left out, that of the track in mute or the one the \
                               player is on"),
                    ),
                    ("mute", whole("track id that the new part replaces; it is muted, not deleted")),
                    ("behind", whole("milliseconds the whole part comes behind the beat, -100 to 100")),
                ],
                &["name", "notes"],
            ),
            Does::Changes,
        ),
        tool(
            "change_track",
            "Mute, level or rename a track",
            "Mute a track or bring it back, let it play alone, set its volume, or give it another name. Send only \
             what changes.",
            inputs(
                [
                    ("mute", yes("true silences it")),
                    ("solo", yes("true plays only this track and others that are solo")),
                    ("volume", whole("0 to 100; 80 is neutral")),
                    ("name", text("the new name")),
                    track(),
                ],
                &[],
            ),
            Does::Sets,
        ),
    ]
}

// ---------------------------------------------------------------- reading calls

impl Args<'_> {
    fn flag(&self, name: &str) -> Result<Option<bool>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(Value::Bool(yes)) => Ok(Some(*yes)),
            Some(Value::String(s)) if s == "true" => Ok(Some(true)),
            Some(Value::String(s)) if s == "false" => Ok(Some(false)),
            Some(other) => Err(format!("{name} must be true or false, not {other}.")),
        }
    }

    pub(super) fn bars(&self) -> Result<Bars, String> {
        let bar = |name| Ok::<_, String>(self.number(name, 1.0..=LAST_BAR)?.map(|n| n as u32));
        let bars = Bars {
            from: bar("from")?,
            to: bar("to")?,
        };
        match (bars.from, bars.to) {
            (Some(from), Some(to)) if from > to => Err(format!(
                "to must not come before from, which is bar {from}."
            )),
            _ => Ok(bars),
        }
    }

    pub(super) fn grid(&self) -> Result<Option<Tick>, String> {
        let Some(name) = self.text("grid")? else {
            return Ok(None);
        };
        let found = GRIDS.iter().find(|g| g.0.eq_ignore_ascii_case(&name));
        found.map(|g| Some(g.1)).ok_or_else(|| {
            let names = GRIDS.map(|g| g.0).join(", ");
            format!("There is no grid {name:?}. Grids: {names}.")
        })
    }

    pub(super) fn tidy_timing(&self) -> Result<TidyTiming, String> {
        let share = |name, usual| {
            let percent = self.number(name, 0.0..=100.0)?.unwrap_or(usual);
            Ok::<_, String>((percent / 100.0) as f32)
        };
        let Some(grid) = self.grid()? else {
            let names = GRIDS.map(|g| g.0).join(", ");
            return Err(format!("tidy_timing needs grid, one of: {names}."));
        };
        Ok(TidyTiming {
            bars: self.bars()?,
            grid,
            strength: share("strength", 85.0)?,
            swing: share("swing", 0.0)?,
            behind: self.number("behind", -BEHIND..=BEHIND)?.unwrap_or(0.0) as f32,
            roll: self.number("roll", 0.0..=100.0)?.unwrap_or(0.0) as f32,
            drop_touches: self.flag("dropTouches")?.unwrap_or(false),
            copy: self.flag("copy")?.unwrap_or(false),
        })
    }

    /// The objects in `notes`, each read by `read`.
    fn each_note<T>(
        &self,
        most: usize,
        names: &[&str],
        read: impl Fn(&Args) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        let list = match self.get("notes") {
            Some(list) => self.unfolded(list)?,
            None => return Err(format!("{} needs notes.", self.tool)),
        };
        let Value::Array(list) = list else {
            return Err("notes must be a list.".into());
        };
        if list.is_empty() || list.len() > most {
            return Err(format!(
                "notes must hold 1 to {most} notes, not {}.",
                list.len()
            ));
        }
        let one = |(i, note): (usize, &Value)| {
            let Value::Object(object) = note else {
                return Err(format!("notes[{i}] must be an object."));
            };
            let note = Args {
                tool: "a note",
                object,
            };
            let read = note.only(names).and_then(&read);
            read.map_err(|e| format!("notes[{i}]: {e}"))
        };
        list.iter().enumerate().map(one).collect()
    }

    fn place(&self) -> Result<Option<Place>, String> {
        let bar = self.number("bar", 1.0..=LAST_BAR)?;
        let beat = self.number("beat", 1.0..=17.0)?;
        let ms = self.number("ms", -OFF_BEAT..=OFF_BEAT)?;
        if bar.is_some_and(|bar| bar.fract() != 0.0) {
            return Err("bar must be a whole number. The place inside it goes into beat.".into());
        }
        match (bar, beat) {
            (Some(bar), Some(beat)) => Ok(Some(Place {
                bar: bar as u32,
                beat: beat as f32,
                ms: ms.unwrap_or(0.0) as f32,
            })),
            (None, None) if ms.is_none() => Ok(None),
            _ => Err("A place needs both bar and beat.".into()),
        }
    }

    /// By name or number, under either of the names that `read_notes` uses.
    fn key(&self) -> Result<Option<u8>, String> {
        let Some(value) = self.get("note").or_else(|| self.get("key")) else {
            return Ok(None);
        };
        let key = match value {
            Value::String(name) => name.trim().parse().ok().or_else(|| key_of(name.trim())),
            other => other.as_f64(),
        };
        match key.filter(|k| k.fract() == 0.0 && (0.0..=127.0).contains(k)) {
            Some(key) => Ok(Some(key as u8)),
            None => Err(format!(
                "note must be a name with its octave like Bb3, or a key from 0 to 127, not {value}. Middle C is C4 \
                 or 60, the guitar's low E is E2 or 40."
            )),
        }
    }

    fn length(&self) -> Result<Option<f32>, String> {
        Ok(self.number("length", 0.02..=LONGEST)?.map(|n| n as f32))
    }

    fn velocity(&self) -> Result<Option<u8>, String> {
        Ok(self.number("velocity", 1.0..=127.0)?.map(|n| n as u8))
    }

    pub(super) fn changes(&self) -> Result<Vec<NoteChange>, String> {
        const NAMES: [&str; 9] = [
            "id", "bar", "beat", "ms", "note", "key", "length", "velocity", "delete",
        ];
        self.each_note(MOST_CHANGES, &NAMES, |n| {
            let change = NoteChange {
                id: n.need_number("id", 0.0..=f64::from(u32::MAX))? as NoteId,
                place: n.place()?,
                length: n.length()?,
                key: n.key()?,
                velocity: n.velocity()?,
                delete: n.flag("delete")?.unwrap_or(false),
            };
            let nothing = NoteChange {
                id: change.id,
                place: None,
                length: None,
                key: None,
                velocity: None,
                delete: false,
            };
            match change == nothing {
                true => {
                    Err("Say what changes: bar and beat, note, length, velocity or delete.".into())
                }
                false => Ok(change),
            }
        })
    }

    pub(super) fn part(&self) -> Result<Vec<PartNote>, String> {
        const NAMES: [&str; 7] = ["bar", "beat", "ms", "note", "key", "length", "velocity"];
        self.each_note(MOST_WRITTEN, &NAMES, |n| {
            Ok(PartNote {
                place: n.place()?.ok_or("A note needs bar and beat.")?,
                length: n.length()?.unwrap_or(1.0),
                key: n.key()?.ok_or("A note needs note, like Bb3.")?,
                velocity: n.velocity()?.unwrap_or(70),
            })
        })
    }

    pub(super) fn behind(&self) -> Result<f32, String> {
        Ok(self.number("behind", -BEHIND..=BEHIND)?.unwrap_or(0.0) as f32)
    }

    pub(super) fn part_sound(&self) -> Result<PartSound, String> {
        let track = self.number("soundOf", 0.0..=f64::from(u32::MAX))?;
        Ok(match (self.text("sound")?, track) {
            (Some(id), _) => PartSound::Id(id),
            (None, Some(track)) => PartSound::Track(track as TrackId),
            (None, None) => PartSound::Same,
        })
    }

    pub(super) fn mix(&self) -> Result<super::TrackChange, String> {
        let change = super::TrackChange {
            name: self.text("name")?,
            mute: self.flag("mute")?,
            solo: self.flag("solo")?,
            volume: self
                .number("volume", 0.0..=100.0)?
                .map(|v| (v / 100.0) as f32),
        };
        match change == super::TrackChange::default() {
            true => Err("change_track needs at least one of mute, solo, volume and name.".into()),
            false => Ok(change),
        }
    }
}

/// `Bb3`, `f#4`, `C-1`.
fn key_of(name: &str) -> Option<f64> {
    let mut rest = name.chars();
    let step = match rest.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = rest.as_str();
    let octave = rest.trim_start_matches(['#', '\u{266f}', 'b', '\u{266d}']);
    let signs = &rest[..rest.len() - octave.len()];
    let shift: i32 = signs
        .chars()
        .map(|c| if matches!(c, '#' | '\u{266f}') { 1 } else { -1 })
        .sum();
    let octave: i32 = octave.parse().ok().filter(|o| (-1..=9).contains(o))?;
    (signs.chars().count() <= 2).then(|| f64::from((octave + 1) * 12 + step + shift))
}

/// `E2`, spelled the way the chords are.
fn name_of(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i32::from(key / 12) - 1
    )
}

// ---------------------------------------------------------------- between model and session

/// Turns bars, beats and milliseconds into ticks and back.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub tempo: f32,
    pub sig: TimeSig,
}

impl Clock {
    pub fn of(p: &Project) -> Self {
        Self {
            tempo: p.tempo,
            sig: p.time_sig,
        }
    }

    fn ticks(self, ms: f32) -> Tick {
        secs_to_ticks(f64::from(ms) / 1000.0, self.tempo).round() as Tick
    }

    fn ms(self, ticks: Tick) -> i64 {
        (ticks_to_secs(ticks as f64, self.tempo) * 1000.0).round() as i64
    }

    /// Counted from 1.
    fn bar(self, tick: Tick) -> u32 {
        (tick.max(0) / self.sig.bar_ticks()) as u32 + 1
    }

    fn start_of(self, bar: u32) -> Tick {
        (Tick::from(bar.max(1)) - 1) * self.sig.bar_ticks()
    }

    fn beat(self, tick: Tick) -> f64 {
        let beat = (tick.max(0) % self.sig.bar_ticks()) as f64 / self.sig.beat_ticks() as f64;
        rounded(beat + 1.0, 1000.0)
    }

    fn place(self, p: Place) -> Result<Tick, String> {
        let beats = f32::from(self.sig.num) + 1.0;
        if p.beat >= beats {
            return Err(format!(
                "A bar of this song has {} beats, so beat must be below {beats}.",
                self.sig.num
            ));
        }
        let last = self.bar(MAX_TICK - self.sig.bar_ticks());
        if p.bar > last {
            return Err(format!("A song ends at bar {last}."));
        }
        let beat = (f64::from(p.beat - 1.0) * self.sig.beat_ticks() as f64).round() as Tick;
        // Thirds of a beat arrive as 1.33.
        let line = |grid: Tick| (beat + grid / 2) / grid * grid;
        let near = [PPQ / 6, PPQ / 8].map(line);
        let beat = near
            .into_iter()
            .find(|l| (l - beat).abs() <= 7)
            .unwrap_or(beat);
        Ok((self.start_of(p.bar) + beat + self.ticks(p.ms)).max(0))
    }

    /// The part of the song these bars cover.
    fn span(self, bars: Bars) -> Range<Tick> {
        let from = bars.from.map_or(0, |bar| self.start_of(bar));
        let to = bars.to.map_or(MAX_TICK, |bar| self.start_of(bar + 1));
        from..to.min(MAX_TICK)
    }

    fn length(self, beats: f32) -> Tick {
        (f64::from(beats) * self.sig.beat_ticks() as f64).round() as Tick
    }
}

fn rounded(value: f64, parts: f64) -> f64 {
    (value * parts).round() / parts
}

impl TidyTiming {
    fn quantize(&self) -> Quantize {
        Quantize {
            grid: self.grid,
            strength: self.strength,
            swing: self.swing,
        }
    }

    pub fn action(&self, track: TrackId, clock: Clock) -> Action {
        let place = clock.span(self.bars);
        Action::TidyTrack {
            track,
            from: place.start,
            to: place.end,
            tidy: Tidy {
                quantize: self.quantize(),
                roll: clock.ticks(self.roll),
                behind: clock.ticks(self.behind),
                drop_touches: self.drop_touches,
            },
            copy: self.copy,
        }
    }

    /// What it did, for the model. `after` is the new track when it was a copy.
    pub fn outcome(&self, before: &Track, after: &Track, clock: Clock) -> String {
        let place = clock.span(self.bars);
        let was = Timing::of(before, clock, &self.quantize(), &place, 0);
        let is = Timing::of(
            after,
            clock,
            &self.quantize(),
            &place,
            clock.ticks(self.behind),
        );
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        let mut text = format!(
            "{} tidied now. They were {} ms away from the grid on average and {} at most; now it is {} on average \
             and {} at most.",
            count(is.notes, "note is", "notes are"),
            was.distance,
            was.furthest,
            is.distance,
            is.furthest
        );
        if self.behind != 0.0 {
            let way = match self.behind > 0.0 {
                true => "behind",
                false => "ahead of",
            };
            text += &format!(
                " That includes the {} ms {way} the beat that you asked for.",
                self.behind.abs()
            );
        }
        if self.drop_touches && was.notes > is.notes {
            let gone = was.notes - is.notes;
            text += &format!(" {} removed.", count(gone, "touch was", "touches were"));
        }
        if self.copy {
            text += &format!(
                " They are on the new track {}, {}. {} is muted; its notes are untouched.",
                after.id, after.name, before.name
            );
        }
        text
    }
}

/// How well notes sit on a grid, in milliseconds.
#[derive(Debug, Default)]
struct Timing {
    notes: usize,
    /// Positive is late.
    average: i64,
    distance: i64,
    furthest: i64,
}

impl Timing {
    /// `behind`: how much later than their lines they are meant to be.
    fn of(track: &Track, clock: Clock, q: &Quantize, place: &Range<Tick>, behind: Tick) -> Self {
        let around = q.grid + behind.abs();
        let notes = heard(track, clock.tempo, place.start - around, place.end + around);
        let offs = notes.iter().filter_map(|n| {
            let line = nearest_line(n.chord - behind, q);
            place.contains(&line).then_some(n.start - line)
        });
        Self::from_offs(offs.collect(), clock)
    }

    fn from_offs(offs: Vec<Tick>, clock: Clock) -> Self {
        let count = offs.len().max(1) as Tick;
        Self {
            notes: offs.len(),
            average: clock.ms(offs.iter().sum::<Tick>() / count),
            distance: clock.ms(offs.iter().map(|o| o.abs()).sum::<Tick>() / count),
            furthest: clock.ms(offs.iter().map(|o| o.abs()).max().unwrap_or(0)),
        }
    }
}

/// `change_notes` as the session wants it. Says which note is wrong before anything is touched.
pub fn edits(changes: &[NoteChange], track: &Track, clock: Clock) -> Result<Vec<NoteEdit>, String> {
    let mut homes: HashMap<NoteId, &Region> = HashMap::new();
    for region in &track.regions {
        homes.extend(region.notes.iter().map(|n| (n.id, region)));
    }
    let one = |change: &NoteChange| {
        let Some(home) = homes.get(&change.id) else {
            return Err(format!(
                "There is no note {} on {}. Call read_notes to see the ids; they change when a song is reopened or \
                 a track is copied.",
                change.id, track.name
            ));
        };
        let start = change.place.map(|p| clock.place(p)).transpose()?;
        let end = home.start + home.len;
        if start.is_some_and(|at| !(home.start..end).contains(&at)) {
            return Err(format!(
                "Note {} can only move within its region, bars {} to {}. To have it elsewhere, delete it and write \
                 a new one with write_part.",
                change.id,
                clock.bar(home.start),
                clock.bar(end - 1)
            ));
        }
        Ok(NoteEdit {
            id: change.id,
            start,
            len: change.length.map(|beats| clock.length(beats)),
            key: change.key,
            vel: change.velocity,
            delete: change.delete,
        })
    };
    let mut named = HashSet::new();
    if let Some(twice) = changes.iter().find(|c| !named.insert(c.id)) {
        return Err(format!(
            "Note {} is there twice. Put everything that changes about a note into one entry.",
            twice.id
        ));
    }
    changes.iter().map(one).collect()
}

/// The notes of `write_part` as the session wants them.
pub fn part_notes(notes: &[PartNote], behind: f32, clock: Clock) -> Result<Vec<NewNote>, String> {
    let one = |(i, n): (usize, &PartNote)| {
        let place = Place {
            ms: n.place.ms + behind,
            ..n.place
        };
        Ok(NewNote {
            start: clock.place(place).map_err(|e| format!("notes[{i}]: {e}"))?,
            len: clock.length(n.length),
            key: n.key,
            vel: n.velocity,
            string: 0,
        })
    };
    notes.iter().enumerate().map(one).collect()
}

// ---------------------------------------------------------------- writing answers

/// The bars in which a track has notes that are heard, and how many notes were written for them.
pub(super) fn extent(track: &Track, clock: Clock) -> Option<(u32, u32, usize)> {
    let mut found: Option<(Tick, Tick, usize)> = None;
    for region in track.regions.iter().filter(|r| !r.muted) {
        let seen = region.notes.iter().filter(|n| n.start < region.len);
        let Some(first) = seen.clone().map(|n| n.start).min() else {
            continue;
        };
        let last = match region.len > region.content_len {
            true => region.len - 1,
            false => seen.clone().map(|n| n.start).max().unwrap_or(first),
        };
        let (from, to, count) = found.unwrap_or((Tick::MAX, 0, 0));
        found = Some((
            from.min(region.start + first),
            to.max(region.start + last),
            count + seen.count(),
        ));
    }
    found.map(|(from, to, count)| (clock.bar(from), clock.bar(to), count))
}

/// Result of `read_notes`.
pub fn describe_notes(track: &Track, clock: Clock, bars: Bars, grid: Option<Tick>) -> Value {
    let grid = Quantize {
        grid: grid.unwrap_or(FINEST),
        strength: 1.0,
        swing: 0.0,
    };
    let drums = track.patch.category == Category::Drums;
    let mut out = json!({
        "track": track.id,
        "name": track.name,
        "sound": track.patch.name,
        "tempo": rounded(f64::from(clock.tempo), 10.0),
        "timeSignature": format!("{}/{}", clock.sig.num, clock.sig.den),
    });
    let muted = track.regions.iter().filter(|r| r.muted).count();
    if muted > 0 {
        out["mutedRegions"] = json!(muted);
    }
    let Some((first, last, _)) = extent(track, clock) else {
        out["bars"] = json!([]);
        out["note"] = json!("There are no notes on this track.");
        return out;
    };
    let from = bars.from.unwrap_or(first.min(bars.to.unwrap_or(first)));
    let to = bars.to.unwrap_or(from.saturating_add(FEW_BARS - 1));
    let to = to.min(from.saturating_add(MOST_BARS_READ - 1));
    let place = clock.span(Bars {
        from: Some(from),
        to: Some(to),
    });

    let mut by_bar: Vec<Vec<(Tick, HeardNote)>> = vec![vec![]; (to - from + 1) as usize];
    for note in heard(
        track,
        clock.tempo,
        place.start - grid.grid,
        place.end + grid.grid,
    ) {
        let line = nearest_line(note.chord, &grid);
        if place.contains(&line) {
            by_bar[(clock.bar(line) - from) as usize].push((line, note));
        }
    }
    let mut listed = vec![];
    let mut told: HashMap<String, u32> = HashMap::new();
    let (mut count, mut offs, mut touches) = (0, vec![], vec![]);
    let mut next = (to < last).then_some(to + 1);
    for (bar, notes) in (from..).zip(by_bar).filter(|(_, notes)| !notes.is_empty()) {
        let rows: Vec<Value> = notes
            .iter()
            .take(MOST_NOTES_READ)
            .map(|(line, n)| row(clock, *line, n))
            .collect();
        let mut entry = json!({ "notes": rows });
        if notes.len() > rows.len() {
            entry["more"] = json!(notes.len() - rows.len());
        }
        if let Some(chords) = chords(clock, &notes).filter(|_| !drums) {
            entry["chords"] = json!(chords);
        }
        // The repeats of a loop, to the letter.
        if let Some(same) = told.get(&entry.to_string()) {
            listed.push(json!({"bar": bar, "sameAs": same}));
            continue;
        }
        if count > 0 && count + rows.len() > MOST_NOTES_READ {
            next = Some(bar);
            break;
        }
        count += rows.len();
        offs.extend(notes.iter().map(|(line, n)| n.start - line));
        touches.extend(notes.iter().filter(|n| n.1.touch).map(|n| n.1.id));
        told.insert(entry.to_string(), bar);
        let mut whole = json!({ "bar": bar });
        for part in ["chords", "notes", "more"] {
            if let Some(value) = entry.get(part) {
                whole[part] = value.clone();
            }
        }
        listed.push(whole);
    }
    let timing = Timing::from_offs(offs, clock);
    out["columns"] = json!(["id", "beat", "ms", "note", "key", "length", "velocity"]);
    out["bars"] = json!(listed);
    out["timing"] = json!({
        "averageMs": timing.average,
        "averageDistanceMs": timing.distance,
        "furthestMs": timing.furthest,
    });
    if !touches.is_empty() {
        out["touches"] = json!(touches);
    }
    out["lastBar"] = json!(last);
    if let Some(next) = next {
        out["next"] = json!(next);
    }
    let mut note =
        "ms is how much later than its beat a note comes; negative is early. Length is in beats, \
        velocity from 1 to 127. Bars without notes are left out."
            .to_owned();
    if track.regions.iter().any(|r| r.len > r.content_len) {
        note += " Part of this is a loop: the same id comes again, and a change there is heard in every repeat.";
    }
    if !touches.is_empty() {
        note += " touches are ids of very short and soft notes, perhaps not meant.";
    }
    if drums {
        note += " Every key is a drum: 36 kick, 38 snare, 42 closed hat, 46 open hat.";
    }
    out["note"] = json!(note);
    out
}

fn row(clock: Clock, line: Tick, n: &HeardNote) -> Value {
    let length = (n.end - n.start) as f64 / clock.sig.beat_ticks() as f64;
    json!([
        n.id,
        clock.beat(line),
        clock.ms(n.start - line),
        name_of(n.key),
        n.key,
        rounded(length, 100.0),
        n.vel
    ])
}

/// `Am7 on 1, D9 on 3`; or, when nothing is played together, the chord that the notes of the bar make.
fn chords(clock: Clock, notes: &[(Tick, HeardNote)]) -> Option<String> {
    let mut groups: Vec<(Tick, Tick, Vec<u8>)> = vec![];
    for (line, n) in notes.iter().filter(|(_, n)| !n.touch) {
        match groups.iter_mut().find(|g| g.0 == n.chord) {
            Some(group) => group.2.push(n.key),
            None => groups.push((n.chord, *line, vec![n.key])),
        }
    }
    let together: Vec<String> = groups
        .iter()
        .filter(|(_, _, keys)| keys.len() > 2)
        .filter_map(|(_, line, keys)| {
            Some(format!("{} on {}", chord_name(keys)?, clock.beat(*line)))
        })
        .collect();
    if !together.is_empty() {
        return Some(together.join(", "));
    }
    let all: Vec<u8> = groups.into_iter().flat_map(|g| g.2).collect();
    let name = (all.len() > 2).then(|| chord_name(&all))??;
    Some(format!("{name}, one note after the other"))
}

#[cfg(test)]
mod tests;
