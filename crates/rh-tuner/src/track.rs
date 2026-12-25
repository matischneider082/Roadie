//! One string as the guitar reports it.
//!
//! What a Jamstik Core was seen to do, and what the made-up file in `tests/data` does as well: about 40
//! pitches a second, steady to half a cent or so,
//! with now and then a wild one. The first after a pluck still belongs to the previous note, the
//! last two or three before a note ends are nonsense, and in between the pitch glides down by 5 to
//! 25 cents, most of it within a second.
//!
//! A bend of exactly zero is never taken for a perfectly tuned string. It means that there was no
//! bend message, because the guitar was told not to send them, or that the note is over.

use rh_model::StringLive;

/// Seconds after a pluck before the pitch can be believed.
const STALE: f64 = 0.06;
/// Seconds of pitches that vote on the current one.
const VOTE: f64 = 0.13;
/// Seconds over which the glide is judged, and semitones it may move in that time to count as
/// settled.
const GLIDE: f64 = 0.25;
const SETTLED: f64 = 0.025;
/// The end of a note is unreliable, so what is remembered of a string is this old.
const HINDSIGHT: f64 = 0.1;
/// Points closer together than this carry nothing new.
const APART: f64 = 0.008;

/// The last second of a pitch.
#[derive(Clone, Copy, Debug)]
pub struct Trail {
    /// Time and pitch, newest first.
    points: [(f64, f64); Self::LEN],
    len: usize,
}

impl Default for Trail {
    fn default() -> Self {
        Self {
            points: [(0.0, 0.0); Self::LEN],
            len: 0,
        }
    }
}

impl Trail {
    const LEN: usize = 64;

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn push(&mut self, now: f64, pitch: f64) {
        if self.len > 0 && now - self.points[0].0 < APART {
            self.points[0].1 = pitch;
            return;
        }
        self.points.rotate_right(1);
        self.points[0] = (now, pitch);
        self.len = (self.len + 1).min(Self::LEN);
    }

    pub fn last(&self) -> Option<f64> {
        (self.len > 0).then(|| self.points[0].1)
    }

    /// The middle one of the pitches heard between two times, which wild ones cannot move.
    fn median(&self, from: f64, to: f64) -> Option<f64> {
        let mut votes = [0.0; Self::LEN];
        let mut count = 0;
        for (time, pitch) in &self.points[..self.len] {
            if (from..=to).contains(time) {
                votes[count] = *pitch;
                count += 1;
            }
        }
        let votes = &mut votes[..count];
        votes.sort_unstable_by(f64::total_cmp);
        match count {
            0 => None,
            _ if count % 2 == 1 => Some(votes[count / 2]),
            _ => Some((votes[count / 2 - 1] + votes[count / 2]) / 2.0),
        }
    }

    /// The pitch now, or at the end of what was heard.
    pub fn pitch(&self) -> Option<f64> {
        let end = self.points[..self.len].first()?.0;
        self.median(end - VOTE, end)
    }

    /// The pitch a moment ago, before anything that may have been the end of the note.
    pub fn settled_pitch(&self) -> Option<f64> {
        let end = self.points[..self.len].first()?.0 - HINDSIGHT;
        self.median(end - VOTE, end)
    }

    /// True once the glide after the pluck is over.
    pub fn steady(&self) -> bool {
        let Some((end, _)) = self.points[..self.len].first() else {
            return false;
        };
        let before = self.median(end - GLIDE - VOTE, end - GLIDE);
        let now = self.median(end - VOTE, *end);
        before
            .zip(now)
            .is_some_and(|(before, now)| (now - before).abs() < SETTLED)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Track {
    pub trail: Trail,
    pub live: bool,
    /// When it was last plucked.
    pub since: f64,
    pub vel: u8,
    key: u8,
    level: f32,
    /// The bend left over from the note before.
    old_bend: f32,
}

impl Track {
    /// Take one snapshot of the string. True when it has just been plucked.
    pub fn hear(&mut self, string: &StringLive, now: f64) -> bool {
        if !string.on {
            self.live = false;
            return false;
        }
        // Off and on again may both have happened since the last snapshot.
        let louder = string.level > 1.5 * self.level + 0.05 && now - self.since > STALE;
        let plucked = !self.live || string.vel != self.vel || louder || self.jumped_to(string);
        if plucked {
            *self = Self {
                trail: Trail::default(),
                live: true,
                since: now,
                vel: string.vel,
                key: string.key,
                level: string.level,
                old_bend: string.bend,
            };
        }
        self.level = string.level;
        let age = now - self.since;
        let fresh = string.bend != self.old_bend && age > 0.0;
        if string.bend.is_finite() && string.bend != 0.0 && (fresh || age >= STALE) {
            self.old_bend = f32::NAN;
            self.trail
                .push(now, f64::from(string.key) + f64::from(string.bend));
        }
        self.key = string.key;
        plucked
    }

    /// A string being tuned may cross into the next note, and then the bend makes up for it.
    /// Anything else is a new note.
    fn jumped_to(&self, string: &StringLive) -> bool {
        if string.key == self.key {
            return false;
        }
        let pitch = f64::from(string.key) + f64::from(string.bend);
        self.trail
            .last()
            .is_none_or(|last| (pitch - last).abs() > 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(key: u8, vel: u8, bend: f32) -> StringLive {
        StringLive {
            on: true,
            key,
            fret: 0,
            vel,
            bend,
            level: 0.5,
        }
    }

    #[test]
    fn a_leftover_bend_is_not_believed() {
        let mut track = Track::default();
        assert!(track.hear(&string(40, 30, 0.4), 1.0));
        track.hear(&string(40, 30, 0.4), 1.02);
        assert_eq!(track.trail.pitch(), None);
        track.hear(&string(40, 30, -0.02), 1.04);
        assert!((track.trail.pitch().unwrap() - 39.98).abs() < 1e-6);
    }

    #[test]
    fn a_louder_string_was_plucked_again() {
        let mut track = Track::default();
        let at = |level: f32| StringLive {
            level,
            ..string(40, 30, 0.0)
        };
        assert!(track.hear(&at(0.05), 0.0));
        assert!(!track.hear(&at(0.25), 0.02), "still the same attack");
        assert!(!track.hear(&at(0.1), 0.5));
        assert!(!track.hear(&at(0.13), 0.6), "strings do swell a little");
        assert!(track.hear(&at(0.25), 0.7));
    }

    #[test]
    fn a_bend_that_does_not_change_is_believed_after_a_moment() {
        let mut track = Track::default();
        track.hear(&string(45, 30, 0.25), 1.0);
        track.hear(&string(45, 30, 0.25), 1.07);
        assert_eq!(track.trail.pitch(), Some(45.25));
    }

    #[test]
    fn a_note_without_bends_has_no_pitch() {
        let mut track = Track::default();
        for i in 0..60 {
            track.hear(&string(45, 30, 0.0), f64::from(i) * 0.016);
        }
        assert_eq!(track.trail.pitch(), None);
    }

    #[test]
    fn single_wild_pitches_do_not_show() {
        let mut trail = Trail::default();
        for i in 0..20 {
            let wild = if i % 5 == 4 { 0.3 } else { 0.0 };
            trail.push(i as f64 * 0.025, 40.05 + wild);
            if i >= 5 {
                assert!((trail.pitch().unwrap() - 40.05).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn turning_the_peg_into_the_next_note_is_the_same_pluck() {
        let mut track = Track::default();
        track.hear(&string(40, 30, 0.1), 0.0);
        track.hear(&string(40, 30, 0.45), 0.1);
        assert!(!track.hear(&string(41, 30, -0.5), 0.12));
        assert!(track.hear(&string(43, 30, 0.0), 0.14), "another fret");
        assert!(track.hear(&string(43, 31, 0.0), 0.16), "another pluck");
    }

    #[test]
    fn a_glide_is_not_steady_until_it_ends() {
        let mut trail = Trail::default();
        let mut steady_at = None;
        for i in 0..80 {
            let t = i as f64 * 0.025;
            trail.push(t, 40.0 + 0.2 * (-t / 0.3f64).exp());
            if trail.steady() {
                steady_at.get_or_insert(t);
            }
        }
        let at = steady_at.expect("it settles");
        assert!((0.5..1.2).contains(&at), "{at}");
    }
}
