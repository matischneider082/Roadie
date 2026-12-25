//! Musical time: where the playhead is, what state it is in, and when the next thing is due.
//!
//! Pure arithmetic with no sound in it. [`Clock`] converts between ticks and frames without
//! drifting; [`Transport`] adds the cycle, the metronome grid and the count-in. The engine decides
//! what to do about it.

use rh_model::{Cycle, Metronome, Tick, TimeSig, TransportState, PPQ};

/// Notes this close to the end of the count-in were meant for the downbeat.
const EARLY_SECS: f64 = 0.12;
/// Hides floating point dust when asking whether a frame has reached a tick.
const EPS_FRAMES: f64 = 1e-6;

/// Changes of tempo that are remembered. A tempo can be dragged for longer than that, but nobody hears
/// the song so late that more of them lie in between.
const PACES: usize = 64;

/// So many frames at one tempo.
#[derive(Clone, Copy, Default)]
struct Pace {
    frames: u64,
    ticks_per_frame: f64,
}

/// Ticks against frames. The position is always `anchor + frames * rate`, never a running sum, so
/// hours of looping stay exact.
pub struct Clock {
    sample_rate: f64,
    anchor: f64,
    frames: u64,
    ticks_per_frame: f64,
    /// The tempos before this one, since the clock was last set. The latest comes last.
    before: [Pace; PACES],
    paces: usize,
}

impl Clock {
    pub fn new(sample_rate: f32, bpm: f32) -> Self {
        let mut clock = Self {
            sample_rate: sample_rate as f64,
            anchor: 0.0,
            frames: 0,
            ticks_per_frame: 0.0,
            before: [Pace::default(); PACES],
            paces: 0,
        };
        clock.set_tempo(bpm);
        clock
    }

    /// Change speed without moving.
    pub fn set_tempo(&mut self, bpm: f32) {
        self.remember_pace();
        (self.anchor, self.frames) = (self.tick(), 0);
        self.ticks_per_frame = bpm as f64 * PPQ as f64 / (60.0 * self.sample_rate);
    }

    /// Go on from another place. What was before has nothing to do with it.
    pub fn set(&mut self, tick: f64) {
        (self.anchor, self.frames) = (tick, 0);
        self.paces = 0;
    }

    fn remember_pace(&mut self) {
        if self.frames == 0 {
            return;
        }
        if self.paces == PACES {
            // The oldest two become one that took as long and got as far.
            let (a, b) = (self.before[0], self.before[1]);
            let ticks = |p: Pace| p.frames as f64 * p.ticks_per_frame;
            let frames = a.frames + b.frames;
            self.before.copy_within(1.., 0);
            self.before[0] = Pace {
                frames,
                ticks_per_frame: (ticks(a) + ticks(b)) / frames as f64,
            };
            self.paces -= 1;
        }
        self.before[self.paces] = Pace {
            frames: self.frames,
            ticks_per_frame: self.ticks_per_frame,
        };
        self.paces += 1;
    }

    /// Where the clock was so many frames ago, on a line without the jumps back of a cycle. Before the
    /// moment it was set, that is where it would have come from.
    fn back(&self, frames: f64) -> f64 {
        let (mut tick, mut left) = (self.tick(), frames);
        let mut pace = Pace {
            frames: self.frames,
            ticks_per_frame: self.ticks_per_frame,
        };
        for before in self.before[..self.paces].iter().rev() {
            if left <= pace.frames as f64 {
                break;
            }
            tick -= pace.frames as f64 * pace.ticks_per_frame;
            left -= pace.frames as f64;
            pace = *before;
        }
        tick - left * pace.ticks_per_frame
    }

    /// Jump back by a whole number of ticks, keeping the fraction of a frame past the seam.
    pub fn rewind(&mut self, ticks: Tick) {
        self.anchor -= ticks as f64;
    }

    pub fn advance(&mut self, frames: usize) {
        self.frames += frames as u64;
    }

    pub fn tick(&self) -> f64 {
        self.anchor + self.frames as f64 * self.ticks_per_frame
    }

    /// The last whole tick that the current frame has reached.
    pub fn due(&self) -> Tick {
        let frames = self.frames as f64 + EPS_FRAMES;
        (self.anchor + frames * self.ticks_per_frame).floor() as Tick
    }

    /// Frames until `tick` is due: 0 when it already is. A tick sounds on the first frame at or
    /// after its exact time.
    pub fn frames_until(&self, tick: Tick) -> u64 {
        let at = (tick as f64 - self.anchor) / self.ticks_per_frame - EPS_FRAMES;
        (at.ceil().max(0.0) as u64).saturating_sub(self.frames)
    }

    pub fn ticks_in(&self, secs: f64) -> Tick {
        (secs * self.sample_rate * self.ticks_per_frame) as Tick
    }
}

/// First grid line at or after `tick`; positions before the start of the song count too.
fn grid_at_or_after(tick: Tick, grid: Tick) -> Tick {
    grid_at_or_before(tick + grid - 1, grid)
}

fn grid_at_or_before(tick: Tick, grid: Tick) -> Tick {
    tick.div_euclid(grid) * grid
}

/// Where the song was in somebody's ears. Sound takes a while from the engine to the ear, so that is a
/// little before the place the engine is at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    /// Before the place the song set off from, if it had not set off yet.
    pub tick: f64,
    /// How often the song has jumped back to the start of the cycle since.
    pub rounds: u32,
}

pub struct Transport {
    pub clock: Clock,
    pub state: TransportState,
    pub time_sig: TimeSig,
    pub cycle: Cycle,
    pub metronome: Metronome,
    /// Where recording will begin; shown as the position while counting in or waiting.
    pub start: Tick,
    /// The first tick the sequencer has not played yet.
    pub from: Tick,
    /// The cycle end, when the playhead is on its way to it.
    wrap: Option<Tick>,
    next_click: Tick,
    /// The first place of the song that is heard since it last started or jumped.
    first: f64,
    /// It started with a count-in.
    counted_in: bool,
    /// How often it has gone round since then, and the cycle in which it last did: start and length.
    rounds: u32,
    last_round: (Tick, Tick),
}

impl Transport {
    pub fn new(sample_rate: f32, bpm: f32) -> Self {
        Self {
            clock: Clock::new(sample_rate, bpm),
            state: TransportState::Stopped,
            time_sig: TimeSig::default(),
            cycle: Cycle::default(),
            metronome: Metronome::default(),
            start: 0,
            from: 0,
            wrap: None,
            next_click: 0,
            first: 0.0,
            counted_in: false,
            rounds: 0,
            last_round: (0, 0),
        }
    }

    /// The song itself is moving, not just the click.
    pub fn rolling(&self) -> bool {
        matches!(
            self.state,
            TransportState::Playing | TransportState::Recording
        )
    }

    pub fn recording(&self) -> bool {
        self.state == TransportState::Recording
    }

    /// Counting in or waiting for a note: the click may run but the song stands still.
    pub fn holding(&self) -> bool {
        matches!(
            self.state,
            TransportState::CountIn | TransportState::Waiting
        )
    }

    /// The position to show and to stamp on live notes.
    pub fn tick(&self) -> f64 {
        if self.holding() {
            return self.start as f64;
        }
        let tick = self.clock.tick();
        match self.wrap {
            // The jump back happens when the next frame is made, but the cycle end is exclusive.
            Some(end) if self.rolling() && tick >= end as f64 => tick - self.cycle_len() as f64,
            _ => tick,
        }
    }

    /// Where the song was so many frames ago.
    pub fn heard(&self, frames: f64) -> Heard {
        let mut tick = self.clock.back(frames);
        let (start, len) = self.last_round;
        let mut rounds = 0;
        while rounds < self.rounds && tick < start as f64 {
            tick += len as f64;
            rounds += 1;
        }
        Heard { tick, rounds }
    }

    /// The same as a position to show or remember: one that the song has been at.
    pub fn place_heard(&self, heard: Heard) -> f64 {
        if !self.rolling() || heard.tick >= self.clock.tick() && heard.rounds == 0 {
            return self.tick();
        }
        if self.rounds == 0 {
            heard.tick.max(self.first)
        } else {
            heard.tick
        }
    }

    /// The document layer has one position for both: a whole round is added for every time that the song
    /// has gone round since.
    pub fn counted_on(&self, tick: f64, rounds: u32) -> f64 {
        tick + f64::from(rounds) * self.last_round.1 as f64
    }

    /// Where a take ends that was stopped by somebody who heard this: after everything played, never past
    /// the cycle.
    pub fn stop_tick(&self, heard: Heard) -> Tick {
        if self.holding() {
            return self.start;
        }
        let tick = (heard.tick - EPS_FRAMES).ceil() as Tick;
        let end = match heard.rounds {
            0 => self.wrap,
            _ => Some(self.last_round.0 + self.last_round.1),
        };
        end.map_or(tick, |end| tick.min(end))
    }

    /// Move to a whole tick that has not been played yet.
    pub fn place(&mut self, tick: Tick) {
        self.set_off_from(tick as f64);
        self.from = tick;
        self.start = tick;
    }

    /// The song starts from where it stands.
    pub fn set_off(&mut self) {
        self.set_off_from(self.clock.tick());
    }

    fn set_off_from(&mut self, tick: f64) {
        self.clock.set(tick);
        self.first = tick;
        self.counted_in = false;
        self.rounds = 0;
    }

    /// Aim at the cycle end and the next click from the current position. Call after a jump and
    /// after changing the cycle or time signature.
    pub fn align(&mut self) {
        let end = self.cycle.start + self.cycle_len();
        self.wrap = (self.cycle.on && self.from < end).then_some(end);
        let from = if self.state == TransportState::CountIn {
            self.clock.due()
        } else {
            self.from
        };
        self.next_click = grid_at_or_after(from, self.time_sig.beat_ticks());
    }

    /// Cycles shorter than a beat are held to one beat.
    pub fn cycle_len(&self) -> Tick {
        (self.cycle.end - self.cycle.start).max(self.time_sig.beat_ticks())
    }

    /// Where the round begins that the playhead is on, and how long it is. `None` unless the song is
    /// going round the cycle.
    pub fn round(&self) -> Option<(Tick, Tick)> {
        let len = self.cycle_len();
        let end = self.wrap.filter(|_| self.rolling())?;
        Some((end - len, len))
    }

    /// Begin counting towards `start`. The click stays on the song's own beat grid, so nothing
    /// shifts when recording begins, even from the middle of a bar.
    pub fn begin_count_in(&mut self) {
        self.state = TransportState::CountIn;
        self.set_off_from((self.start - self.count_in_ticks()) as f64);
        self.first = self.start as f64;
        self.counted_in = true;
        self.align();
    }

    fn count_in_ticks(&self) -> Tick {
        self.metronome.count_in_bars as Tick * self.time_sig.bar_ticks()
    }

    pub fn count_in_done(&self) -> bool {
        self.state == TransportState::CountIn && self.clock.due() >= self.start
    }

    /// Beats left including the one sounding now, so the last beat before recording shows 1.
    pub fn count_in(&self) -> u8 {
        if self.state != TransportState::CountIn {
            return 0;
        }
        let beat = self.time_sig.beat_ticks();
        let left =
            grid_at_or_after(self.start - grid_at_or_before(self.clock.due(), beat), beat) / beat;
        left.clamp(1, (self.count_in_ticks() / beat).max(1)) as u8
    }

    /// True in the last moments of the count-in, when a note is meant for the downbeat. Asks for somebody
    /// who hears what was made so many frames ago.
    pub fn nearly_recording(&self, frames: f64) -> bool {
        self.state == TransportState::CountIn
            && self.clock.back(frames) >= self.earliest(self.start)
    }

    /// The first place at which a note counts for a recording that begins at `start`. What is played long
    /// before the downbeat of a count-in is not meant for it. Without a count-in there was nothing to
    /// wait for, so everything counts.
    pub fn earliest(&self, start: Tick) -> f64 {
        if self.counted_in {
            (start - self.clock.ticks_in(EARLY_SECS)) as f64
        } else {
            f64::MIN
        }
    }

    /// Jump back if the cycle end has been reached. The caller moves the sequencer to `from`.
    pub fn wrap_if_due(&mut self) -> bool {
        let due = self
            .wrap
            .is_some_and(|end| self.rolling() && self.clock.due() >= end);
        if due {
            self.last_round = (self.cycle.start, self.cycle_len());
            self.rounds += 1;
            self.clock.rewind(self.cycle_len());
            self.from = self.cycle.start;
            self.align();
        }
        due
    }

    /// `Some(accent)` if a click sounds on this frame.
    pub fn take_click(&mut self) -> Option<bool> {
        let due = self.clock.due();
        if self.next_click > due {
            return None;
        }
        let accent = self.next_click.rem_euclid(self.time_sig.bar_ticks()) == 0;
        self.next_click = grid_at_or_after(due + 1, self.time_sig.beat_ticks());
        self.click_audible().then_some(accent)
    }

    pub fn click_audible(&self) -> bool {
        match self.state {
            TransportState::Stopped => false,
            TransportState::CountIn => true,
            TransportState::Playing | TransportState::Waiting => self.metronome.on,
            TransportState::Recording => self.metronome.on || self.metronome.on_while_recording,
        }
    }

    /// The next tick that needs a block boundary of its own, sequenced notes aside.
    pub fn next_stop(&self) -> Tick {
        let click = if self.click_audible() {
            self.next_click
        } else {
            Tick::MAX
        };
        match (self.state, self.wrap) {
            (TransportState::CountIn, _) => click.min(self.start),
            (TransportState::Playing | TransportState::Recording, Some(end)) => click.min(end),
            _ => click,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tick_is_due_on_the_first_frame_that_reaches_it() {
        for bpm in [33.3f32, 61.0, 86.0, 97.31, 119.999, 173.7, 299.0] {
            let mut clock = Clock::new(48_000.0, bpm);
            for tick in [1, 7, 240, 961, 12_345, 999_983] {
                clock.set(0.0);
                let frames = clock.frames_until(tick);
                let exact = tick as f64 * 60.0 * 48_000.0 / (bpm as f64 * 960.0);
                assert_eq!(frames, exact.ceil() as u64, "tick {tick} at {bpm}");
                clock.advance(frames as usize - 1);
                assert!(clock.due() < tick);
                clock.advance(1);
                assert!(clock.due() >= tick && clock.frames_until(tick) == 0);
            }
        }
    }

    #[test]
    fn looping_for_hours_does_not_drift() {
        let bpm = 97.3f32;
        let mut t = Transport::new(44_100.0, bpm);
        t.cycle = Cycle {
            on: true,
            start: 960,
            end: 960 + 3840,
        };
        t.state = TransportState::Playing;
        t.place(960);
        t.align();
        let frames_per_loop = 3840.0 * 60.0 * 44_100.0 / (bpm as f64 * 960.0);
        let mut frames = 0u64;
        for lap in 1..=20_000u64 {
            let hop = t.clock.frames_until(t.next_stop());
            t.clock.advance(hop as usize);
            frames += hop;
            assert!(t.wrap_if_due());
            let late = frames as f64 - lap as f64 * frames_per_loop;
            assert!(
                (-1e-3..1.001).contains(&late),
                "lap {lap} is {late} frames late"
            );
        }
    }

    #[test]
    fn count_in_shows_the_beats_left_and_keeps_the_song_grid() {
        let mut t = Transport::new(48_000.0, 120.0);
        t.metronome.count_in_bars = 1;
        t.time_sig = TimeSig { num: 3, den: 4 };
        t.place(0);
        t.begin_count_in();
        let mut seen = vec![];
        while !t.count_in_done() {
            let click = t.take_click();
            seen.push((t.count_in(), click));
            t.clock
                .advance(t.clock.frames_until(t.next_stop()) as usize);
        }
        assert_eq!(seen, [(3, Some(true)), (2, Some(false)), (1, Some(false))]);

        // From halfway through beat two the clicks still fall on the beats.
        t.place(960 + 480);
        t.begin_count_in();
        let mut clicks = 0;
        while !t.count_in_done() {
            let position = t.clock.due();
            if t.take_click().is_some() {
                assert_eq!(position.rem_euclid(960), 0);
                clicks += 1;
            }
            assert!((1..=3).contains(&t.count_in()));
            t.clock
                .advance(t.clock.frames_until(t.next_stop()) as usize);
        }
        assert_eq!(clicks, 3);
    }

    #[test]
    fn short_cycles_last_a_beat_and_a_playhead_past_the_end_plays_on() {
        let mut t = Transport::new(48_000.0, 120.0);
        t.state = TransportState::Playing;
        t.cycle = Cycle {
            on: true,
            start: 960,
            end: 970,
        };
        t.place(0);
        t.align();
        assert_eq!(t.next_stop(), 1920);
        t.place(1920);
        t.align();
        assert_eq!(t.next_stop(), Tick::MAX);
    }
}
