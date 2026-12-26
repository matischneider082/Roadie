//! Where the song is at any moment.

use crate::Ms;
use rh_model::{Cycle, Tick, TimeSig, TransportState, PPQ};
use serde::{Deserialize, Serialize};

/// Enough to know where the song is until the next message: at the time `at` on the host's clock the
/// playhead was at `tick`, and it has been moving at `tempo` since.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct JamTransport {
    pub state: TransportState,
    pub at: Ms,
    pub tick: f64,
    pub tempo: f32,
    pub time_sig: TimeSig,
    pub cycle: Cycle,
    /// Counts starts, stops and jumps. While it stays the same, only small corrections are needed.
    pub run: u32,
}

impl Default for JamTransport {
    fn default() -> Self {
        Self {
            state: TransportState::Stopped,
            at: 0.0,
            tick: 0.0,
            tempo: 120.0,
            time_sig: TimeSig::default(),
            cycle: Cycle::default(),
            run: 0,
        }
    }
}

impl JamTransport {
    /// The playhead is moving through the song. It stands still while counting in or waiting.
    pub fn rolling(&self) -> bool {
        matches!(
            self.state,
            TransportState::Playing | TransportState::Recording
        )
    }

    pub fn ticks_per_ms(&self) -> f64 {
        let tempo = if self.tempo.is_finite() {
            self.tempo.clamp(1.0, 1000.0)
        } else {
            120.0
        };
        tempo as f64 * PPQ as f64 / 60_000.0
    }

    /// First tick and length of the loop the playhead is in. As in the engine, a cycle lasts at
    /// least one beat, and a playhead behind its end plays on.
    fn lap(&self) -> Option<(f64, f64)> {
        let len = (self.cycle.end - self.cycle.start).max(self.time_sig.beat_ticks());
        let inside = self.cycle.on && self.tick < (self.cycle.start + len) as f64;
        (inside && self.rolling()).then_some((self.cycle.start as f64, len as f64))
    }

    /// The length of a round while the song is going round, which is how much later notes sound that
    /// are played one loop later.
    pub fn lap_ms(&self) -> Option<Ms> {
        self.lap().map(|(_, len)| len / self.ticks_per_ms())
    }

    /// The playhead at a time on the host's clock, a little before `at` included.
    pub fn tick_at(&self, host_time: Ms) -> f64 {
        if !self.rolling() || !host_time.is_finite() {
            return self.tick;
        }
        self.moved(self.tick, (host_time - self.at) * self.ticks_per_ms())
    }

    /// `ticks` further on from a position, going round the cycle in either direction.
    pub(crate) fn moved(&self, from: f64, ticks: f64) -> f64 {
        let tick = from + ticks;
        match self.lap() {
            Some((start, len)) if tick >= start + len || (tick < start && from >= start) => {
                start + (tick - start).rem_euclid(len)
            }
            _ => tick.max(0.0),
        }
    }

    /// The next time on the host's clock, not before `after`, at which the playhead is at `tick`.
    /// `None` when it will not come by.
    pub fn time_of(&self, tick: f64, after: Ms) -> Option<Ms> {
        if !self.rolling() || !tick.is_finite() {
            return None;
        }
        let here = self.tick_at(after);
        let ahead = tick - here;
        let ahead = match self.lap() {
            Some((start, len)) if ahead < 0.0 && tick >= start => ahead + len,
            Some((start, len)) if tick >= start + len => return None,
            _ => ahead,
        };
        (ahead >= 0.0).then(|| after + ahead / self.ticks_per_ms())
    }

    /// How far it is from one position to another, the short way round while going round.
    /// Negative when `to` comes first.
    pub fn ms_between(&self, from: f64, to: f64) -> Ms {
        let straight = to - from;
        let ticks = match self.lap() {
            // Behind the end there is no way round: the playhead plays on from there.
            Some((start, len)) if from.min(to) >= start && from.max(to) < start + len => {
                (straight + len / 2.0).rem_euclid(len) - len / 2.0
            }
            _ => straight,
        };
        ticks / self.ticks_per_ms()
    }
}

/// What the host's engine shows at one moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sight {
    pub state: TransportState,
    pub tick: f64,
    pub tempo: f32,
    pub time_sig: TimeSig,
    pub cycle: Cycle,
}

/// A run of the transport that is over: where the song was at its end, and when that was.
#[derive(Clone, Copy, Debug)]
struct Past {
    song: JamTransport,
    ended: Ms,
}

/// Where in the song a note belongs that names a run of the transport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    /// In the run that is on.
    Now,
    /// In the one that ended not long ago. With this, its last moment is as good as the present.
    Before(JamTransport),
    /// Its player heard something else, or nothing.
    Apart,
}

/// Follows the host's playhead and says when guests need to hear about it.
///
/// A status snapshot is up to one audio block old, so single readings are off by some milliseconds.
/// While the song runs on, the average of many readings corrects the announced position; only a
/// real jump replaces it.
#[derive(Default)]
pub(crate) struct Follower {
    now: Option<JamTransport>,
    /// Average distance from the announced position to the readings since, and their number.
    error: Ms,
    readings: u32,
    /// Readings in a row that are somewhere else altogether.
    astray: u8,
    said_at: Ms,
    said: u32,
    /// The run before this one, and the last one in which the song was moving.
    before: Option<Past>,
    moved: Option<Past>,
}

/// A note that is on its way when the song stops arrives within this time, or never.
const LATE_MS: Ms = 5_000.0;
/// The first beat of a recording, played by somebody in the room, comes from a page that has not heard
/// yet that the song has started.
const DOWNBEAT_MS: Ms = 250.0;
/// Further off than any audio block, but not yet noticeable.
const JUMP_MS: Ms = 45.0;
/// A computer that is too busy for a moment makes its sound stumble this far at most. Nobody has moved the playhead
/// then, so the run goes on, and with it the notes that are on their way.
const STUMBLE_MS: Ms = 250.0;
/// A playhead being dragged is announced at most this often.
const DRAG_MS: Ms = 50.0;

impl Follower {
    pub fn now(&self) -> JamTransport {
        self.now.unwrap_or_default()
    }

    /// Where a note belongs whose player was hearing this run. Who does not say is up to date.
    pub fn place_of(&self, run: Option<u32>, time: Ms) -> Place {
        let now = self.now();
        let is = |past: &&Past| run == Some(past.song.run);
        let since = |past: &Past| time - past.ended;
        if run.is_none_or(|run| run == now.run) {
            // Nobody plays along with a song that stands still, unless it is about to begin.
            return match now.state {
                TransportState::Stopped => Place::Apart,
                _ => Place::Now,
            };
        }
        if let Some(past) = self.moved.as_ref().filter(is) {
            return match since(past) <= LATE_MS {
                true => Place::Before(past.song),
                false => Place::Apart,
            };
        }
        let about_to_begin = self.before.as_ref().filter(is).is_some_and(|past| {
            past.song.state != TransportState::Stopped && since(past) <= DOWNBEAT_MS
        });
        match about_to_begin && now.rolling() {
            true => Place::Now,
            false => Place::Apart,
        }
    }

    /// True when guests should be told [`Follower::now`].
    pub fn observe(&mut self, time: Ms, sight: Sight) -> bool {
        if !sight.tick.is_finite() || !sight.tempo.is_finite() || !time.is_finite() {
            return false;
        }
        let Some(before) = self.now else {
            self.start_from(time, sight, sight.tick, 0);
            return true;
        };
        let seen = JamTransport {
            state: sight.state,
            ..before
        };
        if seen.rolling() != before.rolling() {
            self.start_from(time, sight, sight.tick, before.run.wrapping_add(1));
            return true;
        }
        if self.settings_differ(&before, &sight) {
            // The song runs on, so the position we know is better than one reading.
            let tick = if before.rolling() {
                before.tick_at(time)
            } else {
                sight.tick
            };
            self.start_from(time, sight, tick, before.run);
            return true;
        }
        if before.rolling() {
            self.correct(time, sight, &before)
        } else {
            self.dragged(time, sight, &before)
        }
    }

    fn settings_differ(&self, before: &JamTransport, sight: &Sight) -> bool {
        before.state != sight.state
            || before.tempo != sight.tempo
            || before.time_sig != sight.time_sig
            || before.cycle != sight.cycle
    }

    fn start_from(&mut self, time: Ms, sight: Sight, tick: f64, run: u32) {
        if let Some(song) = self.now.filter(|song| song.run != run) {
            let (at, tick) = (time, song.tick_at(time));
            let past = Past {
                song: JamTransport { at, tick, ..song },
                ended: time,
            };
            self.before = Some(past);
            if song.rolling() {
                self.moved = Some(past);
            }
        }
        self.now = Some(JamTransport {
            state: sight.state,
            at: time,
            tick: tick.max(0.0),
            tempo: sight.tempo,
            time_sig: sight.time_sig,
            cycle: sight.cycle,
            run,
        });
        (self.error, self.readings, self.astray) = (0.0, 0, 0);
        (self.said_at, self.said) = (time, 0);
    }

    fn dragged(&mut self, time: Ms, sight: Sight, before: &JamTransport) -> bool {
        let moved = (sight.tick - before.tick).abs() > 0.5;
        if !moved || time - self.said_at < DRAG_MS {
            return false;
        }
        self.start_from(time, sight, sight.tick, before.run.wrapping_add(1));
        true
    }

    fn correct(&mut self, time: Ms, sight: Sight, before: &JamTransport) -> bool {
        let error = before.ms_between(before.tick_at(time), sight.tick);
        if error.abs() > JUMP_MS {
            self.astray += 1;
            if self.astray < 2 {
                return false;
            }
            let run = match error.abs() > STUMBLE_MS {
                true => before.run.wrapping_add(1),
                false => before.run,
            };
            self.start_from(time, sight, sight.tick, run);
            return true;
        }
        self.astray = 0;
        self.readings += 1;
        self.error += (error - self.error) / self.readings.min(60) as f64;
        // Soon after a start to settle, then only against clocks drifting apart.
        let pause = [400.0, 800.0, 2000.0][self.said.min(2) as usize];
        if time - self.said_at < pause {
            return false;
        }
        self.now = Some(JamTransport {
            at: time,
            tick: before.moved(before.tick_at(time), self.error * before.ticks_per_ms()),
            ..*before
        });
        (self.error, self.readings) = (0.0, 0);
        (self.said_at, self.said) = (time, self.said + 1);
        true
    }
}

/// The end of the longest song, 2000 bars.
pub(crate) const MAX_TICK: Tick = PPQ * 4 * 2000;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::Dice;

    fn rolling(tick: f64, cycle: Cycle) -> JamTransport {
        JamTransport {
            state: TransportState::Playing,
            at: 1000.0,
            tick,
            tempo: 120.0,
            cycle,
            ..Default::default()
        }
    }

    /// Two bars at 120 bpm: 4 seconds.
    const LOOP: Cycle = Cycle {
        on: true,
        start: 3840,
        end: 3840 + 7680,
    };

    #[test]
    fn the_playhead_goes_round_the_cycle_both_ways() {
        let t = rolling(3840.0, LOOP);
        // 1.92 ticks per millisecond.
        assert_eq!(t.tick_at(1000.0), 3840.0);
        assert_eq!(t.tick_at(1500.0), 4800.0);
        assert_eq!(t.tick_at(5000.0), 3840.0);
        assert_eq!(t.tick_at(5500.0 + 40.0 * 4000.0), 4800.0);
        assert_eq!(t.tick_at(500.0), 3840.0 + 6720.0);
        assert_eq!(t.lap_ms(), Some(4000.0));
    }

    #[test]
    fn a_playhead_behind_the_cycle_plays_on() {
        let t = rolling(20_000.0, LOOP);
        assert_eq!(t.tick_at(11_000.0), 20_000.0 + 19_200.0);
        assert_eq!(t.lap_ms(), None);
        assert_eq!(t.time_of(3840.0, 1000.0), None);
    }

    #[test]
    fn a_stopped_song_stands_still() {
        let t = JamTransport {
            state: TransportState::CountIn,
            ..rolling(960.0, LOOP)
        };
        assert_eq!(t.tick_at(99_999.0), 960.0);
        assert_eq!(t.time_of(960.0, 0.0), None);
    }

    #[test]
    fn times_and_positions_are_two_views_of_the_same() {
        let mut dice = Dice::new(3);
        for _ in 0..2000 {
            let mut t = rolling(3840.0 + dice.unit() * 7679.0, LOOP);
            t.tempo = 30.0 + dice.below(270) as f32;
            let after = 1000.0 + dice.unit() * 60_000.0;
            let tick = 3840.0 + dice.unit() * 7679.0;
            let time = t.time_of(tick, after).unwrap();
            assert!(time >= after && time < after + t.lap_ms().unwrap() + 1e-6);
            assert!(t.ms_between(t.tick_at(time), tick).abs() < 1e-6);
        }
    }

    #[test]
    fn distances_take_the_short_way_round() {
        let t = rolling(3840.0, LOOP);
        let (first, last) = (3840.0 + 19.2, 3840.0 + 7680.0 - 19.2);
        assert!((t.ms_between(last, first) - 20.0).abs() < 1e-9);
        assert!((t.ms_between(first, last) + 20.0).abs() < 1e-9);
    }

    fn sight(t: &JamTransport, time: Ms, late: Ms) -> Sight {
        Sight {
            state: t.state,
            tick: t.tick_at(time - late),
            tempo: t.tempo,
            time_sig: t.time_sig,
            cycle: t.cycle,
        }
    }

    #[test]
    fn announcements_are_rare_and_better_than_single_readings() {
        let mut dice = Dice::new(5);
        let truth = rolling(3840.0, LOOP);
        let mut follower = Follower::default();
        let mut said = 0;
        for frame in 0..3600 {
            let time = 1000.0 + frame as f64 * 16.7;
            // The snapshot is up to one block of 10 ms old.
            said += follower.observe(time, sight(&truth, time, dice.unit() * 10.0)) as u32;
            if frame > 100 {
                let error = truth.ms_between(truth.tick_at(time), follower.now().tick_at(time));
                assert!((-6.5..-3.5).contains(&error), "off by {error} ms");
            }
        }
        assert!(said < 36, "{said} announcements in a minute");
        assert_eq!(follower.now().run, 0);
    }

    #[test]
    fn a_jump_out_of_the_loop_by_one_loop_is_a_jump() {
        let inside = rolling(4800.0, LOOP);
        let behind = rolling(4800.0 + 7680.0, LOOP);
        let mut follower = Follower::default();
        assert!(follower.observe(1000.0, sight(&inside, 1000.0, 0.0)));
        assert!(!follower.observe(1016.0, sight(&behind, 1016.0, 0.0)));
        assert!(follower.observe(1032.0, sight(&behind, 1032.0, 0.0)));
        assert_eq!(follower.now().run, 1);
        assert_eq!(follower.now().tick, behind.tick_at(1032.0));
    }

    #[test]
    fn a_jump_is_announced_at_once_and_counted() {
        let mut follower = Follower::default();
        let t = rolling(0.0, Cycle::default());
        assert!(follower.observe(1000.0, sight(&t, 1000.0, 0.0)));
        assert!(!follower.observe(1016.0, sight(&t, 1016.0, 0.0)));
        let there = rolling(9600.0, Cycle::default());
        assert!(!follower.observe(1033.0, sight(&there, 1033.0, 0.0)));
        assert!(follower.observe(1050.0, sight(&there, 1050.0, 0.0)));
        assert_eq!(follower.now().run, 1);
        assert!((follower.now().tick_at(2000.0) - there.tick_at(2000.0)).abs() < 1.0);
    }

    #[test]
    fn sound_that_stumbles_is_announced_at_once_and_does_not_end_the_run() {
        for stumble in [60.0, 200.0, -60.0, -200.0] {
            let mut follower = Follower::default();
            let t = rolling(3840.0, LOOP);
            follower.observe(2000.0, sight(&t, 2000.0, 0.0));
            assert!(!follower.observe(2500.0, sight(&t, 2500.0, stumble)));
            assert!(follower.observe(2516.0, sight(&t, 2516.0, stumble)));
            assert_eq!(follower.now().tick, t.tick_at(2516.0 - stumble));
            assert_eq!(follower.now().run, 0);
            assert_eq!(follower.place_of(Some(0), 2520.0), Place::Now);
        }
    }

    #[test]
    fn a_new_tempo_bends_the_line_without_a_jump() {
        let mut follower = Follower::default();
        let mut t = rolling(0.0, Cycle::default());
        follower.observe(1000.0, sight(&t, 1000.0, 0.0));
        let mut there = sight(&t, 2000.0, 0.0);
        there.tempo = 60.0;
        assert!(follower.observe(2000.0, there));
        assert_eq!(follower.now().run, 0);
        t = follower.now();
        assert_eq!(t.tick_at(3000.0) - t.tick_at(2000.0), 960.0);
    }

    #[test]
    fn a_jump_ends_a_run_and_dragging_afterwards_does_not_hide_it() {
        let mut follower = Follower::default();
        let t = rolling(0.0, Cycle::default());
        follower.observe(1000.0, sight(&t, 1000.0, 0.0));
        let first = follower.now().run;
        let there = rolling(96_000.0, Cycle::default());
        follower.observe(1500.0, sight(&there, 1500.0, 0.0));
        follower.observe(1516.0, sight(&there, 1516.0, 0.0));
        let Place::Before(song) = follower.place_of(Some(first), 1600.0) else {
            panic!("the jump was not noticed")
        };
        assert!((song.tick - t.tick_at(1516.0)).abs() < 1e-6);
        let second = follower.now().run;
        assert_eq!(follower.place_of(Some(second), 1600.0), Place::Now);
        for frame in 0..40 {
            let still = JamTransport {
                tick: 1000.0 * frame as f64,
                ..JamTransport::default()
            };
            let time = 2000.0 + 60.0 * frame as f64;
            follower.observe(time, sight(&still, time, 0.0));
        }
        assert!(follower.now().run > second + 10);
        assert_eq!(follower.place_of(Some(first), 4500.0), Place::Apart);
        assert!(matches!(
            follower.place_of(Some(second), 4500.0),
            Place::Before(_)
        ));
        for (run, time) in [
            (Some(second), 9000.0),
            (Some(second + 1), 4500.0),
            (None, 4500.0),
        ] {
            assert_eq!(follower.place_of(run, time), Place::Apart);
        }
    }

    #[test]
    fn dragging_the_playhead_is_announced_now_and_then() {
        let mut follower = Follower::default();
        let mut said = 0;
        for frame in 0..60 {
            let time = frame as f64 * 16.0;
            let t = JamTransport {
                tick: frame as f64 * 100.0,
                ..JamTransport::default()
            };
            said += follower.observe(time, sight(&t, time, 0.0)) as u32;
        }
        assert!((10..=20).contains(&said), "{said}");
    }
}
