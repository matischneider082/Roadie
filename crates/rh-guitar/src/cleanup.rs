//! Telling notes from the ghosts a MIDI guitar invents, at the moment they arrive.
//!
//! Every decision uses only what is already known, so clean-up never delays a note. The price is that
//! it must be sure: a ghost let through is a blemish, a real note swallowed is a broken instrument.
//!
//! "Soft" always means soft for this player on this string: `share` is a note's velocity compared with
//! an ordinary one ([`Picking::usual`](crate::picking::Picking::usual)). At [`Cleanup::Light`]
//! anything picked at [`Limits::sure`] of that or more passes, whatever else is going on. Softer notes
//! are looked at more closely, because softness alone proves nothing. These are music:
//!
//! * a **slide**, hammer-on or pull-off. The guitar reports one as a new note that starts before the
//!   old one ends, with hardly any velocity, and it may ring on for bars;
//! * a **diminuendo**, no softer than half the note before it.
//!
//! And these are not: a string that shakes because its neighbour was plucked, an open string under a
//! hand that is busy further up, the squeak of a finger leaving, the guitar losing count and starting
//! the same note again, or hearing it an octave off.

use rh_model::Cleanup;

/// A pluck that was accepted, or one being judged.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pluck {
    pub channel: u8,
    /// 1..=6, or 0 when the guitar does not say (single-channel mode, keyboards).
    pub string: u8,
    /// The key of that string when open.
    pub open: Option<u8>,
    pub key: u8,
    pub vel: u8,
    pub at: f64,
    /// Infinity while it rings.
    pub ended: f64,
}

impl Pluck {
    fn rings(&self) -> bool {
        self.ended == f64::INFINITY
    }

    fn fret(&self) -> Option<u8> {
        self.key.checked_sub(self.open?)
    }

    /// On the same string, or at least on the same channel when strings are unknown.
    fn shares_string_with(&self, other: &Self) -> bool {
        self.channel == other.channel && self.string == other.string
    }

    /// A short, damped stroke followed by distinct silence can be picked softly on the next beat.
    fn muted_repeat(&self, new: &Self) -> bool {
        // Require both a gap and separate attacks so a bouncing pickup still counts only once.
        const MAX_RING: f64 = 0.080;
        const MIN_GAP: f64 = 0.015;
        const MIN_SPACING: f64 = 0.055;
        self.key == new.key
            && self.shares_string_with(new)
            && self.ended - self.at <= MAX_RING
            && new.at - self.ended >= MIN_GAP
            && new.at - self.at >= MIN_SPACING
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Note,
    /// The string was ringing and a finger moved it here.
    Slide,
    Ghost,
    /// The guitar mistook the note that is ringing for one an octave or so away. If it now drops the
    /// right name, the string still rings all the same.
    Misread,
}

/// How strict one clean-up level is. Shares are of an ordinary note of this player, ratios of the
/// louder note a ghost would come from.
struct Limits {
    /// Below this share nothing is a note, unless it is a slide or a diminuendo.
    floor: f32,
    /// The same for an open string, which needs no finger to sound.
    open_floor: f32,
    /// From this share up a note is deliberate, whatever is ringing.
    sure: f32,
    /// Slides softer than this share are noise.
    slide: f32,
    /// Seconds a string may fall silent in the middle of a slide.
    slide_gap: f64,
    /// Reject notes under the open string even when loud. Off for `Light`, so that a guitar tuned
    /// down without telling the app still plays.
    strict_pitch: bool,
    /// The same string again right after a pluck.
    retrigger: Rule,
    /// The same note again right after the guitar has ended it.
    revived: Rule,
    /// An octave, twelfth or double octave away on a string that is ringing.
    harmonic: Rule,
    /// Suspect those overtones on other strings as well.
    resonance: bool,
    /// Next to a string that was just plucked.
    sympathetic: Rule,
    /// An open string just as others are plucked by a hand further up the neck.
    unfretted: Rule,
    /// A string's own note has just ended: the finger leaving. The second ratio is for a whole chord
    /// being let go.
    lifted: Rule,
    lifted_chord: f32,
}

struct Rule {
    secs: f64,
    ratio: f32,
}

const fn within(secs: f64, ratio: f32) -> Rule {
    Rule { secs, ratio }
}

const LIGHT: Limits = Limits {
    floor: 0.2,
    open_floor: 0.3,
    sure: 0.6,
    slide: 0.0,
    slide_gap: 0.020,
    strict_pitch: false,
    retrigger: within(0.060, 0.35),
    revived: within(0.060, 0.37),
    harmonic: within(1.5, 0.35),
    resonance: false,
    sympathetic: within(0.020, 0.2),
    unfretted: within(0.030, 0.4),
    lifted: within(0.020, 0.3),
    lifted_chord: 0.5,
};
const MEDIUM: Limits = Limits {
    floor: 0.35,
    open_floor: 0.45,
    sure: 0.9,
    slide: 0.15,
    slide_gap: 0.0,
    strict_pitch: true,
    retrigger: within(0.070, 0.45),
    revived: within(0.080, 0.4),
    harmonic: within(2.0, 0.45),
    resonance: false,
    sympathetic: within(0.030, 0.3),
    unfretted: within(0.040, 0.6),
    lifted: within(0.030, 0.5),
    lifted_chord: 0.7,
};
const STRONG: Limits = Limits {
    floor: 0.5,
    open_floor: 0.6,
    sure: 1.3,
    slide: 0.3,
    slide_gap: 0.0,
    strict_pitch: true,
    retrigger: within(0.080, 0.55),
    revived: within(0.100, 0.45),
    harmonic: within(3.0, 0.55),
    resonance: true,
    sympathetic: within(0.040, 0.4),
    unfretted: within(0.050, 0.8),
    lifted: within(0.040, 0.7),
    lifted_chord: 0.9,
};
/// For the tuner: one string is plucked, ever so gently, and only what it shakes along is a ghost.
const TUNING: Limits = Limits {
    floor: 0.1,
    open_floor: 0.1,
    sure: 0.6,
    slide: 0.0,
    slide_gap: 0.0,
    strict_pitch: false,
    retrigger: within(0.0, 0.0),
    revived: within(0.0, 0.0),
    harmonic: within(1.5, 0.35),
    resonance: false,
    sympathetic: within(0.050, 0.4),
    unfretted: within(0.050, 0.4),
    lifted: within(0.0, 0.0),
    lifted_chord: 0.0,
};

/// How an overtone that is taken for a high fret compares with the note it belongs to.
const TOO_HIGH: Rule = within(3.0, 0.5);

/// Semitones above a string where its loudest overtones sit.
const OVERTONES: [u8; 3] = [12, 19, 24];
/// A finger reaches this far in one slide or hammer-on.
const SLIDE_FRETS: u8 = 5;
/// Allow reversed note-off/on order within one burst for a hammer-on or pull-off.
const LEGATO_GAP: f64 = 0.005;
/// Without string identity or after a longer gap only a step is convincing.
const SLIDE_STEP: u8 = 2;
/// Two notes closer than this were plucked together, so neither is a slide from the other.
const TOGETHER: f64 = 0.03;
/// A diminuendo: at least this much of the note before, no longer ago than this.
const DIMINUENDO: Rule = within(2.0, 0.5);
/// Chords are let go within this time, and shake loose sounds softer than this for a while.
const LET_GO_SECS: f64 = 0.06;
const SCATTER: Rule = within(0.12, 0.4);
/// From this fret up, open strings have no part in what the hand is doing.
const UP_THE_NECK: u8 = 3;
/// The hand is where the last few notes were.
const HAND_NOTES: usize = 4;
/// A string mode ends the old note just before the ghost starts; it still counts as ringing.
const STILL_RINGING: f64 = 0.04;
const REMEMBERED: usize = 16;

pub(crate) struct Cleaner {
    /// Accepted plucks, a ring buffer.
    recent: [Option<Pluck>; REMEMBERED],
    next: usize,
}

impl Cleaner {
    pub const fn new() -> Self {
        Self {
            recent: [None; REMEMBERED],
            next: 0,
        }
    }

    /// What is this pluck? `usual` is the velocity of an ordinary note on its string.
    pub fn judge(&self, level: Cleanup, tuning: bool, new: &Pluck, usual: f32) -> Verdict {
        let own = self.newest_first().find(|old| old.shares_string_with(new));
        let limits = match level {
            _ if tuning => &TUNING,
            Cleanup::Off | Cleanup::Light => &LIGHT,
            Cleanup::Medium => &MEDIUM,
            Cleanup::Strong => &STRONG,
        };
        let share = f32::from(new.vel) / usual.max(1.0);
        let deliberate = share >= limits.sure;
        let skipped = |old: &Pluck| is_broken_slide(limits.slide_gap, old, new);
        let slide = self.is_slide(own, new) || (!deliberate && own.is_some_and(skipped));
        let as_played = if slide { Verdict::Slide } else { Verdict::Note };
        if level == Cleanup::Off && !tuning {
            return as_played;
        }
        let below_string = new.open.is_some_and(|open| new.key < open);
        if below_string && (limits.strict_pitch || !deliberate) {
            return Verdict::Ghost;
        }
        if deliberate || (slide && share >= limits.slide) {
            return as_played;
        }
        let too_soft = share < self.floor(limits, new) && !self.is_diminuendo(own, new);
        if self.is_misread(limits, new, too_soft) {
            return Verdict::Misread;
        }
        if too_soft
            || self.is_finger_noise(limits, own, new, share)
            || self.newest_first().any(|old| explains(limits, old, new))
            || self.is_unfretted(limits, new)
        {
            return Verdict::Ghost;
        }
        as_played
    }

    /// Is this the guitar hearing a ringing string an octave or more too high, at any level of clean-up? For the
    /// fret remote, whose frets are where the overtones of the lowest ones lie.
    pub fn is_an_overtone(&self, new: &Pluck) -> bool {
        self.newest_first().any(|old| {
            old.shares_string_with(new)
                && new.key > old.key
                && is_overtone(old, new)
                && new.at - old.ended <= STILL_RINGING
                && weak(&TOO_HIGH, old, new)
        })
    }

    pub fn remember(&mut self, pluck: Pluck) {
        self.recent[self.next] = Some(pluck);
        self.next = (self.next + 1) % REMEMBERED;
    }

    pub fn ended(&mut self, channel: u8, key: u8, now: f64) {
        for old in self.recent.iter_mut().flatten() {
            if old.channel == channel && old.key == key && old.rings() {
                old.ended = now;
            }
        }
    }

    fn newest_first(&self) -> impl Iterator<Item = &Pluck> {
        let (after, before) = self.recent.split_at(self.next);
        after.iter().rev().chain(before.iter().rev()).flatten()
    }

    fn floor(&self, limits: &Limits, new: &Pluck) -> f32 {
        if new.open == Some(new.key) {
            limits.open_floor
        } else {
            limits.floor
        }
    }

    /// Did the string ring until this very moment, a few frets away?
    fn is_slide(&self, own: Option<&Pluck>, new: &Pluck) -> bool {
        if new.string != 0 {
            return own.is_some_and(|old| {
                old.rings() && (1..=SLIDE_FRETS).contains(&old.key.abs_diff(new.key))
            });
        }
        self.newest_first().any(|old| {
            old.rings()
                && old.shares_string_with(new)
                && (1..=SLIDE_STEP).contains(&old.key.abs_diff(new.key))
                && new.at - old.at > TOGETHER
        })
    }

    fn is_diminuendo(&self, own: Option<&Pluck>, new: &Pluck) -> bool {
        own.is_some_and(|old| {
            new.at - old.at <= DIMINUENDO.secs
                && !is_overtone(old, new)
                && f32::from(new.vel) >= f32::from(old.vel) * DIMINUENDO.ratio
        })
    }

    fn is_misread(&self, limits: &Limits, new: &Pluck, too_soft: bool) -> bool {
        self.newest_first().any(|old| {
            old.rings()
                && old.shares_string_with(new)
                && is_overtone(old, new)
                // Without strings this could be a second one, unless nobody plucks that softly.
                && (new.string != 0 || too_soft)
                && weak(&limits.harmonic, old, new)
        })
    }

    /// A finger leaving its string, or a hand letting go of a chord.
    fn is_finger_noise(
        &self,
        limits: &Limits,
        own: Option<&Pluck>,
        new: &Pluck,
        share: f32,
    ) -> bool {
        // Nearby releases on other strings make a whole-hand lift more likely.
        let ended_within = |secs: f64| {
            self.newest_first()
                .filter(|old| !old.rings() && old.string != new.string)
                .filter(|old| new.at - old.ended <= secs)
                .count()
        };
        // Separate a soft repeat after deliberate damping from a false restart.
        let left = own.filter(|old| !old.rings()).is_some_and(|old| {
            // Compare only with the previous note on this string.
            let gap = new.at - old.ended;
            let same_key = old.key == new.key;
            let ratio = f32::from(new.vel) / f32::from(old.vel.max(1));
            let limit = match ended_within(LET_GO_SECS) {
                0 => limits.lifted.ratio,
                _ => limits.lifted_chord,
            };
            if same_key {
                gap <= limits.revived.secs && ratio < limits.revived.ratio && !old.muted_repeat(new)
            } else {
                gap <= limits.lifted.secs && ratio < limit
            }
        });
        // Even a different string can sound as a chord is let go.
        let silence = !self.newest_first().any(Pluck::rings);
        let scattered = limits.lifted_chord > 0.0
            && new.string != 0
            && silence
            && share < SCATTER.ratio
            && ended_within(SCATTER.secs) >= 2;
        left || scattered
    }

    /// An open string that sounds because others are plucked higher up.
    fn is_unfretted(&self, limits: &Limits, new: &Pluck) -> bool {
        if new.open != Some(new.key) {
            return false;
        }
        let frets = self.newest_first().filter_map(Pluck::fret);
        let hand = frets.filter(|fret| *fret > 0).take(HAND_NOTES).min();
        hand.is_some_and(|fret| fret >= UP_THE_NECK)
            && self
                .newest_first()
                .any(|old| old.string != new.string && weak(&limits.unfretted, old, new))
    }
}

/// Within a burst, reversed message order still allows a full legato reach. Longer gaps need a step.
fn is_broken_slide(gap: f64, old: &Pluck, new: &Pluck) -> bool {
    // Open strings can ring as a finger leaves, so require two fretted notes.
    let fretted = |pluck: &Pluck| pluck.fret().is_some_and(|fret| fret > 0);
    let silence = new.at - old.ended;
    let reach = if silence <= LEGATO_GAP {
        SLIDE_FRETS
    } else {
        SLIDE_STEP
    };
    silence <= gap
        && !old.rings()
        && (1..=reach).contains(&old.key.abs_diff(new.key))
        && fretted(old)
        && fretted(new)
}

/// Is `new` this much softer than `old`, and this close behind it?
fn weak(rule: &Rule, old: &Pluck, new: &Pluck) -> bool {
    new.at - old.at <= rule.secs && f32::from(new.vel) < f32::from(old.vel) * rule.ratio
}

fn is_overtone(old: &Pluck, new: &Pluck) -> bool {
    OVERTONES.contains(&old.key.abs_diff(new.key))
}

/// Would the louder `old` note account for the weak `new` one?
fn explains(limits: &Limits, old: &Pluck, new: &Pluck) -> bool {
    // A repeated pitch only identifies the same string when its channel agrees.
    let strings_known = old.string != 0 && new.string != 0;
    let same_string = strings_known && old.string == new.string;
    let same_key = old.channel == new.channel && old.key == new.key;

    // Keep retrigger and neighboring-string checks independent.
    let again = same_string || (!strings_known && same_key);
    let beside = !strings_known || old.string.abs_diff(new.string) == 1;

    // Only a recently sounding lower note can account for an overtone.
    let overtone = is_overtone(old, new) && new.key > old.key;
    let rings = new.at - old.ended <= STILL_RINGING;
    // Where strings are unknown, a note that stops as another starts is one string jumping.
    let jumped = same_string || (!strings_known && old.ended <= new.at);
    // Fingerstyle is full of soft octaves over a loud bass, so other strings are only suspect at
    // the strictest level, and then only if they are free to resonate.
    let resonates = limits.resonance && new.open.is_none_or(|open| new.key == open);

    (again && weak(&limits.retrigger, old, new) && !old.muted_repeat(new))
        || (overtone && rings && (jumped || resonates) && weak(&limits.harmonic, old, new))
        || (beside && !again && weak(&limits.sympathetic, old, new))
}
