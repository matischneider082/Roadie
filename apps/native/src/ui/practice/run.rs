//! One run through the chosen bars: the sound that goes with it, the judge, and what became of every note.

use super::{
    bars,
    highway::{Lanes, Neck},
};
use crate::host::practice::{Clock, Player};
use rh_practice::{Chart, Cue, Fit, Judge, Progress, Reach, Settings, Song};
use std::{
    collections::HashMap,
    rc::Rc,
    sync::{atomic::Ordering, Arc},
    time::Instant,
};

/// So long after its time a note is over, whatever arrives late. The judge has decided about it by then.
const OVER: f64 = 0.35;

/// What is asked for in a run.
#[derive(Clone, Copy)]
pub(super) struct Turn {
    pub settings: Settings,
    /// What it is a detour from: some bars of it, slower or in Rhythm.
    pub from: Option<Settings>,
    pub loops: bool,
}

/// Of a passage that repeats: those in which something was played.
pub(super) struct Rounds {
    pub count: u32,
    pub last: Progress,
    pub best: u8,
}

/// How a run came to its end.
pub(super) enum Ended {
    /// Before the first note was due.
    Unplayed,
    /// There were notes to play, and none was heard.
    Silent,
    /// In this bar.
    Stopped(u32),
    Rounds {
        count: u32,
        best: u8,
    },
    Whole {
        best: u8,
        improved: bool,
    },
}

pub(super) struct Finished {
    pub turn: Turn,
    pub ended: Ended,
}

/// What became of a note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fate {
    Coming,
    /// At this second of the run.
    Struck(f64),
    Missed,
}

/// What a worker prepares for a run.
pub(super) struct Prepared {
    pub turn: Turn,
    pub chart: Chart,
    /// The whole part, whichever bars are played.
    pub notes: Vec<Cue>,
    pub beats: u8,
    /// A bar of clicks and then the music. One copy goes to the player, the other waits for a pause.
    pub sounds: [Vec<f32>; 2],
    pub rate: u32,
}

pub(super) struct Run {
    pub clock: Arc<Clock>,
    pub rate: u32,
    /// Its chart is within reach of what there is to play on.
    pub judge: Judge,
    pub turn: Turn,
    pub rounds: Option<Rounds>,
    /// Why it had to pause.
    pub trouble: String,
    /// When the last note arrived.
    pub last_heard: Option<Instant>,
    /// The transport has been at rest since it began, so what moves it now is somebody else.
    pub is_quiet: bool,
    chart: Chart,
    notes: Vec<Cue>,
    beats: u8,
    pcm: Vec<f32>,
    /// The second of the run at which the sound that plays now begins, and the one at which its music sets in after
    /// a bar of counting.
    begins: f64,
    sets_in: f64,
    /// In this round, asked for or not.
    heard: u32,
    hits: u32,
    /// Cue and key, or 0 in Rhythm.
    struck: HashMap<(usize, u8), f64>,
    /// How far it has been judged.
    judged: f64,
    reach: Option<Reach>,
    fit: Fitted,
    lanes: Option<Rc<Lanes>>,
    summed: (usize, String),
}

/// What bringing the part within reach has led to.
#[derive(Default)]
struct Fitted {
    low: u8,
    letters: u8,
    octaves: i8,
    folded: bool,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.clock.stop.store(true, Ordering::Release);
    }
}

impl Run {
    /// Letters play a C and the twelve keys above it.
    pub const LETTERS: u8 = 13;

    pub fn begin(ready: Prepared, player: &mut Player) -> Option<Self> {
        let [sound, pcm] = ready.sounds;
        let clock = player.start(sound, ready.rate)?;
        Some(Self::new(
            ready.turn,
            ready.chart,
            ready.notes,
            ready.beats,
            pcm,
            clock,
            ready.rate,
        ))
    }

    pub fn new(
        turn: Turn,
        chart: Chart,
        notes: Vec<Cue>,
        beats: u8,
        pcm: Vec<f32>,
        clock: Arc<Clock>,
        rate: u32,
    ) -> Self {
        Self {
            clock,
            rate,
            judge: Judge::new(chart.clone()),
            turn,
            rounds: None,
            trouble: String::new(),
            last_heard: None,
            is_quiet: false,
            sets_in: chart.count_in,
            chart,
            notes,
            beats: beats.max(1),
            pcm,
            begins: 0.0,
            heard: 0,
            hits: 0,
            struck: HashMap::new(),
            judged: 0.0,
            reach: None,
            fit: Fitted::default(),
            lanes: None,
            summed: (0, String::new()),
        }
    }

    pub fn is_paused(&self) -> bool {
        self.clock.paused.load(Ordering::Acquire)
    }

    pub fn pause(&mut self, trouble: String) {
        self.clock.paused.store(true, Ordering::Release);
        self.trouble = trouble;
    }

    /// Seconds since the first count began, by the clock of the loudspeaker.
    pub fn time(&self) -> f64 {
        self.begins + self.clock.seconds(self.rate)
    }

    pub fn beat(&self) -> f64 {
        self.judge.chart.bar / f64::from(self.beats)
    }

    pub fn beats(&self) -> u8 {
        self.beats
    }

    pub fn sets_in(&self) -> f64 {
        self.sets_in
    }

    pub fn is_rhythm(&self) -> bool {
        self.judge.chart.level == 0
    }

    pub fn is_heard(&self) -> bool {
        self.heard > 0
    }

    /// Clicks until the music sets in, and 0 once it has.
    pub fn count(&self) -> u32 {
        ((self.sets_in - self.time()) / self.beat() - 1e-6)
            .ceil()
            .max(0.0) as u32
    }

    /// Nothing has been played yet, not even in another round.
    pub fn is_first_count(&self) -> bool {
        self.count() > 0 && self.rounds.is_none() && self.sets_in <= self.chart.count_in
    }

    /// Bar and beat as they are counted in the song, and how much of the run is done, 0 to 1. During a count it is the
    /// place where the music sets in. `bars` is the length of the song.
    pub fn place(&self, bars: u32) -> (u32, u32, f32) {
        let [first, last] = bars::ends(&self.turn.settings, bars);
        let length = f64::from(last - first + 1);
        let at = (self.time().max(self.sets_in) - self.chart.count_in) / self.chart.bar;
        let at = (at + 1e-6).clamp(0.0, length - 1e-6);
        let beat = (at.fract() * f64::from(self.beats)) as u32 + 1;
        (first + at as u32, beat, (at / length) as f32)
    }

    /// Judge everything up to this second of the run.
    pub fn follow(&mut self, time: f64) {
        self.judged = time;
    }

    pub fn progress(&mut self) -> Progress {
        self.judge.advance(self.judged)
    }

    /// A note of the player.
    pub fn strike(&mut self, at: f64, key: u8) {
        self.heard += 1;
        self.last_heard = Some(Instant::now());
        self.judge.hit(at, key);
        let hits = self.judge.advance(self.judged).hits;
        if hits > self.hits {
            self.mark(at, key);
        }
        self.hits = hits;
    }

    /// The judge counts a hit and does not say of which note, so it is the nearest one that waits for this key.
    fn mark(&mut self, at: f64, key: u8) {
        const WINDOW: f64 = 0.17;
        let rhythm = self.is_rhythm();
        let key = if rhythm { 0 } else { key };
        let cues = &self.judge.chart.cues;
        let waits = |i: &usize| {
            (rhythm || cues[*i].keys.contains(&key)) && !self.struck.contains_key(&(*i, key))
        };
        let from = cues.partition_point(|cue| cue.time < at - WINDOW);
        let nearest = (from..cues.len())
            .take_while(|&i| cues[i].time <= at + WINDOW)
            .filter(waits)
            .min_by(|&a, &b| {
                let away = |i: usize| (cues[i].time - at).abs();
                away(a).total_cmp(&away(b))
            });
        if let Some(i) = nearest {
            self.struck.insert((i, key), self.judged);
        }
    }

    pub fn is_over(&self, time: f64) -> bool {
        time + OVER < self.judged
    }

    /// Of one note of a cue; in Rhythm its key is 0.
    pub fn fate(&self, cue: usize, key: u8) -> Fate {
        if let Some(at) = self.struck.get(&(cue, key)) {
            return Fate::Struck(*at);
        }
        let time = self.judge.chart.cues.get(cue).map_or(0.0, |cue| cue.time);
        if self.is_over(time) {
            Fate::Missed
        } else {
            Fate::Coming
        }
    }

    /// How far this one is judged; what was struck lights up from there.
    pub fn since(&self, at: f64) -> f64 {
        self.judged - at
    }

    /// Bring the part within reach of what there is to play on, and again whenever that changes.
    pub fn reach(&mut self, reach: Reach) {
        if self.reach == Some(reach) {
            return;
        }
        self.reach = Some(reach);
        let fit = Fit::new(&self.notes, self.turn.settings.level, reach);
        // What was hit stays hit, although it may lie an octave away now.
        let places = self.struck.drain().map(|((cue, key), at)| {
            let keys = self.judge.chart.cues.get(cue).map(|cue| &cue.keys);
            let place = keys.and_then(|keys| keys.iter().position(|one| *one == key));
            (cue, place, at)
        });
        let places: Vec<_> = places.collect();
        self.judge.fit(&fit);
        for (cue, place, at) in places {
            let keys = self.judge.chart.cues.get(cue).map(|cue| &cue.keys);
            let key = place.and_then(|place| keys?.get(place)).copied();
            self.struck.insert((cue, key.unwrap_or(0)), at);
        }
        let letters = Reach::Keys {
            count: Self::LETTERS,
            low: None,
            only: true,
        };
        self.fit = Fitted {
            low: fit.low,
            letters: Fit::new(&self.judge.chart.cues, 3, letters).low,
            octaves: fit.octaves,
            folded: fit.folded,
        };
        self.lanes = None;
        self.summed = (0, String::new());
    }

    /// Where the keys on the screen begin.
    pub fn low(&self) -> u8 {
        self.fit.low
    }

    /// Where the letters begin to be of most use for the notes that are asked for.
    pub fn letters(&self) -> u8 {
        self.fit.letters
    }

    /// Where the notes lie on the way to the play line.
    pub fn lanes(&mut self) -> Rc<Lanes> {
        let neck = match self.reach {
            _ if self.is_rhythm() => None,
            Some(Reach::Neck { open, frets }) => Some(Neck { open, frets }),
            _ => None,
        };
        let chart = &self.judge.chart;
        let lanes = self
            .lanes
            .get_or_insert_with(|| Rc::new(Lanes::new(chart, neck)));
        lanes.clone()
    }

    /// "Molasses Bass, two octaves up to fit this neck", or nothing while everything lies where it was written.
    pub fn moved(&self, part: &str, goal: &str) -> String {
        const OCTAVES: [&str; 4] = ["one octave", "two octaves", "three octaves", "four octaves"];
        let Fitted {
            octaves, folded, ..
        } = self.fit;
        if self.is_rhythm() {
            String::new()
        } else if octaves != 0 {
            let far = OCTAVES[usize::from(octaves.unsigned_abs() - 1).min(3)];
            let way = if octaves > 0 { "up" } else { "down" };
            let rest = if folded {
                ", and some notes further"
            } else {
                ""
            };
            format!("{part}, {far} {way} to fit {goal}{rest}")
        } else if folded {
            format!("Some notes moved by an octave to fit {goal}")
        } else {
            String::new()
        }
    }

    /// What waits to be played next, from the first note that can still be hit: its keys, and the strings and frets
    /// they lie on.
    pub fn due(&mut self) -> Vec<(u8, Option<(u8, u8)>)> {
        let Some((next, _)) = self.open_cues(self.judged - 0.1).next() else {
            return Vec::new();
        };
        let lanes = self.lanes();
        let from = lanes.notes.partition_point(|note| note.cue < next);
        lanes.notes[from..]
            .iter()
            .take_while(|note| note.cue == next)
            .filter(|note| self.fate(note.cue, note.key) == Fate::Coming)
            .map(|note| (note.key, note.place))
            .collect()
    }

    fn open_cues(&self, from: f64) -> impl Iterator<Item = (usize, &Cue)> {
        let cues = &self.judge.chart.cues;
        let first = cues.partition_point(|cue| cue.time < from);
        let waits = |(i, cue): &(usize, &Cue)| {
            cue.keys
                .iter()
                .any(|key| !self.struck.contains_key(&(*i, *key)))
        };
        cues.iter().enumerate().skip(first).filter(waits)
    }

    fn bar_of(&self, time: f64) -> u32 {
        let at = (time - self.chart.count_in) / self.chart.bar + 1e-6;
        self.chart.first + at.max(0.0) as u32
    }

    /// "Next, from bar 2: C4, D4 …": the notes that come after a pause, to read in peace.
    pub fn next_notes(&self, name: impl Fn(u8) -> String) -> String {
        const MOST: usize = 8;
        let mut open = self.open_cues(self.judged - OVER).peekable();
        let Some((_, first)) = open.peek() else {
            return String::new();
        };
        let bar = self.bar_of(first.time);
        let names = |cue: &Cue| {
            let names: Vec<String> = cue.keys.iter().map(|key| name(*key)).collect();
            names.join(" ")
        };
        let shown: Vec<String> = open
            .by_ref()
            .take(MOST)
            .map(|(_, cue)| names(cue))
            .collect();
        let more = if open.next().is_some() { " …" } else { "" };
        format!("Next, from bar {bar}: {}{more}", shown.join(", "))
    }

    /// "Bar 3, 4 of 5" about the last bar that is over, and nothing before the first one is.
    pub fn sum(&mut self) -> &str {
        let cues = &self.judge.chart.cues;
        let over = cues.partition_point(|cue| self.is_over(cue.time));
        if over != self.summed.0 {
            let next = cues.get(over).map_or(u32::MAX, |cue| self.bar_of(cue.time));
            let whole = |cue: &&Cue| self.bar_of(cue.time) < next;
            if let Some(last) = cues[..over].iter().rev().find(whole) {
                let bar = self.bar_of(last.time);
                let (mut all, mut hit) = (0, 0);
                for (i, cue) in cues[..over].iter().enumerate().rev() {
                    if self.bar_of(cue.time) < bar {
                        break;
                    }
                    if self.bar_of(cue.time) == bar {
                        let rhythm: &[u8] = &[0];
                        let keys = if self.is_rhythm() { rhythm } else { &cue.keys };
                        all += keys.len();
                        let struck = |key: &&u8| self.struck.contains_key(&(i, **key));
                        hit += keys.iter().filter(struck).count();
                    }
                }
                self.summed.1 = format!("Bar {bar}, {hit} of {all}");
            }
            self.summed.0 = over;
        }
        &self.summed.1
    }

    /// Whether any note has been due.
    pub fn is_due(&self) -> bool {
        let first = self.judge.chart.cues.first();
        self.hits > 0 || first.is_none_or(|cue| self.is_over(cue.time))
    }

    /// What was reached so far, or with everything that is still open.
    pub fn close(&mut self, stopped: bool) -> Progress {
        if !stopped {
            self.judged = self.judge.chart.duration + 1.0;
        }
        self.progress()
    }

    /// Go on after a pause, with a bar to count in. False when the sound could not start; then nothing has changed.
    pub fn resume(&mut self, player: &mut Player) -> bool {
        let from = self.judge.resume(self.beats).max(self.chart.count_in);
        if !self.sound_from(from, player) {
            return false;
        }
        self.trouble.clear();
        true
    }

    /// The same bars once more, after another count.
    pub fn again(&mut self, player: &mut Player) -> bool {
        if self.begins == 0.0 {
            self.clock.rewind();
        } else if !self.sound_from(self.chart.count_in, player) {
            return false;
        }
        self.judge = Judge::new(self.chart.clone());
        self.struck.clear();
        (self.heard, self.hits, self.judged) = (0, 0, 0.0);
        if let Some(reach) = self.reach.take() {
            self.reach(reach);
        }
        true
    }

    /// For pictures: be at this second, as if it had come there by playing.
    pub fn jump(&mut self, to: f64) {
        self.begins = to;
    }

    /// Another device plays at another rate, so the sound has been made anew for it.
    pub fn replace(&mut self, pcm: Vec<f32>, rate: u32) {
        (self.pcm, self.rate) = (pcm, rate);
    }

    /// The count, and then the music from this second of the run on.
    fn sound_from(&mut self, from: f64, player: &mut Player) -> bool {
        let frame =
            |time: f64| ((time * f64::from(self.rate)).round() as usize).min(self.pcm.len());
        let count = frame(self.chart.count_in);
        let mut samples = self.pcm[..count].to_vec();
        samples.extend_from_slice(&self.pcm[frame(from)..]);
        // It does not begin at silence here.
        let fade = (self.rate / 200).max(1) as usize;
        for (i, sample) in samples[count..].iter_mut().take(fade).enumerate() {
            *sample *= i as f32 / fade as f32;
        }
        let Some(clock) = player.start(samples, self.rate) else {
            return false;
        };
        self.clock.stop.store(true, Ordering::Release);
        self.clock = clock;
        self.sets_in = from;
        self.begins = from - self.chart.count_in;
        true
    }
}

/// Notes that were taken out of a recording are no notes any more, and those that were moved may have passed others.
fn clean(song: &mut Song) {
    if !song.estimated {
        return;
    }
    if let Some(part) = song.parts.first_mut() {
        part.notes.retain(|cue| !cue.keys.is_empty());
        part.notes.sort_by(|a, b| a.time.total_cmp(&b.time));
    }
}

/// Everything a run needs but its sound.
pub(super) fn silent(song: &mut Song, turn: Turn, rate: u32) -> Result<Prepared, String> {
    clean(song);
    let part = song.parts.get(turn.settings.part);
    Ok(Prepared {
        chart: song.chart(&turn.settings)?,
        notes: part.map(|part| part.notes.clone()).unwrap_or_default(),
        beats: song.beats,
        sounds: Default::default(),
        turn,
        rate,
    })
}

/// With its sound, which takes a moment.
pub(super) fn prepare(mut song: Song, turn: Turn, rate: u32) -> Result<Prepared, String> {
    let ready = silent(&mut song, turn, rate)?;
    let sound = song.render(&turn.settings, rate)?;
    Ok(Prepared {
        sounds: [sound.clone(), sound],
        ..ready
    })
}

/// Its sound alone, for an output with another rate.
pub(super) fn render(mut song: Song, settings: &Settings, rate: u32) -> Result<Vec<f32>, String> {
    clean(&mut song);
    song.render(settings, rate)
}

/// One bar of a recording to listen to, without the clicks that would count it in.
pub(super) fn bar(mut song: Song, settings: &Settings, rate: u32) -> Result<Vec<f32>, String> {
    clean(&mut song);
    let count_in = song.chart(settings)?.count_in;
    let mut samples = song.render(settings, rate)?;
    let from = (count_in * f64::from(rate)).round() as usize;
    samples.drain(..from.min(samples.len()));
    Ok(samples)
}
