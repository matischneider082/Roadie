//! Works out how the guitar talks: which way its three-way switch points, which string is on the first
//! channel, and how many semitones a full pitch bend stands for.
//!
//! Every way of reading the messages is a [`Layout`]. Each gets a score made of four parts, and the
//! best score is what the app goes by:
//!
//! * **Notes.** Channels a mode never uses, keys a string cannot reach, frets no hand spans, chords on
//!   a channel that should be one string. Kept per [`Wiring`], bounded by a floor, so that a few notes
//!   overturn a mode once the player has moved the switch.
//! * **Bend scale.** A ringing string is never exactly in tune and never quite still. With a range of 2
//!   semitones that shows as bends of hundreds of units that move by a dozen at a time; with 48 the same
//!   string is a few units off and moves by one. Nothing else tells modes II and III apart this fast.
//! * **Envelope.** Mode III streams one for every string.
//! * **Habit.** The high e is on the first channel, modes I and II go with a range of 2 and III with 48.
//!
//! Moving the switch makes the guitar announce itself ([`Detector::announced`]), and that beats any
//! guess. The wiring of a guitar never changes, so what is known about the order of the strings survives
//! the switch and only hardens.

use rh_model::{GuitarMode, ModeSetting, StringOrder, STRINGS};

/// Bend range in semitones of modes I and II.
pub(crate) const NARROW: f32 = 2.0;
/// Bend range in semitones of mode III.
pub(crate) const WIDE: f32 = 48.0;

/// One way of reading what the guitar sends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    pub mode: GuitarMode,
    /// The first string channel is the high e.
    pub high_first: bool,
    /// Semitones a full bend stands for, unless the guitar or the player has said otherwise.
    pub bend_range: f32,
}

/// Mode and string order: the part of a [`Layout`] that notes can tell. An index into the scores.
type Wiring = usize;
const SINGLE: Wiring = 0;
const MULTI: Wiring = 1;
const MULTI_LOW: Wiring = 2;
const MPE: Wiring = 3;
const MPE_LOW: Wiring = 4;
const WIRINGS: usize = 5;
/// In case of a tie the earlier one wins. The string modes go first, and among them the narrow range:
/// the mistake is then a bend that is too shallow for a moment, not one that leaps octaves.
const BY_PREFERENCE: [Wiring; WIRINGS] = [MULTI, MPE, SINGLE, MULTI_LOW, MPE_LOW];

/// Lead over the other modes at which the best one counts as known.
const PROOF: f32 = 5.0;
/// One note on channel 1 may just as well be the high e, so for mode I it takes a second one.
const PROOF_OF_SINGLE: f32 = 6.5;
/// A challenger must lead by this much, so that ties do not flip the reading back and forth.
const HYSTERESIS: f32 = 0.5;
/// How far behind a wiring can fall. This bounds how much new evidence it takes to change our mind.
const FLOOR: f32 = -10.0;
/// The other string order may fall much further, because no switch changes it.
const ORDER_FLOOR: f32 = -30.0;
/// Low string first: what the manual says and the guitar does not do.
const LOW_FIRST: f32 = 3.0;
/// A mode with the bend range of the other.
const ODD_RANGE: f32 = 9.0;

/// Until the mode is known, III needs this much more than II. Bends that come out 24 times too small
/// go unnoticed for a moment; 24 times too large they howl.
const CAUTION: f32 = 0.5;

/// The mode never uses this channel.
const IMPOSSIBLE: f32 = 14.0;
/// The string on this channel cannot make this key.
const OUT_OF_REACH: f32 = 8.0;
/// A step or two under the open string, once the mode is known: tuned down, not another mode.
const TUNED_DOWN: (i16, f32) = (3, 0.5);
/// A note without a pitch in a mode that measures every string, or the other way round.
const UNMEASURED: f32 = 1.5;
/// Two notes ringing on a channel that should be a single string.
const CHORD_ON_STRING: f32 = 6.0;
/// What a note that fits a known mode does to the others, and how far that alone can push them. It
/// keeps a few tracking errors spread over an evening from adding up.
const REASSURANCE: (f32, f32) = (0.4, -7.0);

/// Below this share of an ordinary note a note may be a ghost, and proves nothing about a known mode.
const TRUSTED: f32 = 0.7;
/// The guitar ends a string's old note in the same breath as it starts the new one. Two notes on one
/// channel for longer than this are a chord.
const OVERLAP_SECS: f64 = 0.03;
const PAUSE_SECS: f64 = 0.5;
/// By now a string envelope would have shown up.
const ENVELOPE_SECS: f64 = 0.08;
/// An envelope value this long before a note belongs to it.
const LEAD_IN_SECS: f64 = 0.05;
/// Envelope evidence: for a note that has one, for a note that has none, and at most in all. Guitars
/// can be told to send envelopes in mode II, so this must not outweigh the bends.
const ENVELOPE: (f32, f32, f32) = (3.0, 1.5, 4.5);

/// Bend evidence at most in all, from the pitch a note starts at, and from the steps bends move in.
const SCALE_LIMIT: f32 = 8.0;
const REST: f32 = 2.5;
const STEPS: f32 = 3.0;
/// While the mode is unknown, this many of the bends that follow are judged like the first.
const EARLY_BENDS: u8 = 3;
/// A bend this fresh when a note starts is that note's true pitch.
const FRESH_SECS: f64 = 0.03;
/// Steps up to this size are the wobble of a string at a range of 48, ...
const FINE_STEP: u16 = 2;
/// ... and from this size on at a range of 2. In between they say nothing.
const COARSE_STEP: u16 = 5;
const STEP_WEIGHT: f32 = 0.5;
/// In a known mode only the start of a note is judged, before the player can bend it.
const START_SECS: f64 = 0.12;
/// The same announcement twice within this time is one, heard through two ports.
const ECHO_SECS: f64 = 0.015;

/// What one channel has been doing.
#[derive(Clone, Copy)]
struct Ear {
    /// Trusted keys held, one bit each.
    held: u128,
    on_at: f64,
    sounding: bool,
    chord_judged: bool,
    envelope_at: f64,
    envelope_judged: bool,
    bend: i16,
    bend_at: f64,
    /// How much this note's bends may still say.
    steps_left: f32,
    early_left: u8,
}

impl Ear {
    const NEW: Self = Self {
        held: 0,
        on_at: f64::NEG_INFINITY,
        sounding: false,
        chord_judged: false,
        envelope_at: f64::NEG_INFINITY,
        envelope_judged: false,
        bend: 0,
        bend_at: f64::NEG_INFINITY,
        steps_left: STEPS,
        early_left: EARLY_BENDS,
    };
}

pub(crate) struct Detector {
    /// What the notes say about each wiring; the best is 0.
    notes: [f32; WIRINGS],
    /// Positive speaks for a range of 48, negative for 2.
    scale: f32,
    /// Positive speaks for mode III.
    envelope: f32,
    best: Wiring,
    wide: bool,
    known: bool,
    /// By how much high-first led when strings last had channels of their own; negative for low-first.
    order: f32,

    mode_setting: ModeSetting,
    order_setting: StringOrder,
    /// 0-based first channel of Multi, and the channel of Single.
    first: u8,
    tuning: [u8; STRINGS],

    ears: [Ear; 16],
    last_channel: Option<u8>,
    last_note_at: f64,
    /// Where each wiring puts the fretting hand, and when.
    hands: [(i16, f64); WIRINGS],
    announced: Option<(u8, f64)>,
}

impl Detector {
    pub fn new(first_channel: u8, tuning: [u8; STRINGS]) -> Self {
        let mut new = Self {
            notes: [0.0, -0.5, -0.5 - LOW_FIRST, -0.5, -0.5 - LOW_FIRST],
            scale: 0.0,
            envelope: 0.0,
            best: SINGLE,
            wide: false,
            known: false,
            order: LOW_FIRST,
            mode_setting: ModeSetting::Auto,
            order_setting: StringOrder::Auto,
            first: 0,
            tuning,
            ears: [Ear::NEW; 16],
            last_channel: None,
            last_note_at: f64::NEG_INFINITY,
            hands: [(0, f64::NEG_INFINITY); WIRINGS],
            announced: None,
        };
        new.first = first_channel.clamp(1, 16) - 1;
        new
    }

    pub fn layout(&self) -> Layout {
        Layout {
            mode: mode_of(self.best),
            high_first: high_first(self.best).unwrap_or(match self.order_setting {
                StringOrder::HighFirst => true,
                StringOrder::LowFirst => false,
                StringOrder::Auto => self.order > 0.0,
            }),
            bend_range: if self.wide { WIDE } else { NARROW },
        }
    }

    /// True once the notes have proved the mode, or the player has set it.
    pub fn known(&self) -> bool {
        self.known || self.mode_setting != ModeSetting::Auto
    }

    pub fn set_layout(&mut self, first_channel: u8, tuning: [u8; STRINGS]) {
        self.first = first_channel.clamp(1, 16) - 1;
        self.tuning = tuning;
        self.doubt();
    }

    /// Let the player's own settings overrule the evidence, which is still collected.
    pub fn obey(&mut self, mode: ModeSetting, order: StringOrder) {
        (self.mode_setting, self.order_setting) = (mode, order);
        self.settle();
    }

    /// Something happened that may go with a flipped switch, such as unplugging. Keep the reading but
    /// let the first contradiction overturn it.
    pub fn doubt(&mut self) {
        for (wiring, score) in self.notes.iter_mut().enumerate() {
            if high_first(wiring) != Some(self.order < 0.0) {
                *score = score.max(-PROOF);
            }
        }
        self.scale = self.scale.clamp(-2.0, 2.0);
        self.envelope = self.envelope.clamp(-1.0, 1.0);
        self.ears = [Ear::NEW; 16];
    }

    // -------------------------------------------------------------------------------- notes

    /// `trust` compares the note's strength with an ordinary one of this player.
    pub fn note_on(&mut self, channel: u8, key: u8, trust: f32, now: f64) {
        if self.is_foreign(channel) && self.last_channel.is_some_and(|c| !self.is_foreign(c)) {
            // Drum pads on channel 10 next to the keys on channel 1, say. No news of the guitar.
            return;
        }
        self.review(now);

        let solid = trust >= TRUSTED;
        let weight = match (solid, self.known) {
            (true, _) => 1.0,
            (false, true) => 0.0,
            (false, false) => trust.max(0.1),
        };
        let mut cost = [0.0; WIRINGS];
        cost[SINGLE] = self.single_cost(channel, now);
        for wiring in [MULTI, MULTI_LOW, MPE, MPE_LOW] {
            cost[wiring] = self.string_cost(wiring, channel, key, solid, now) * weight;
        }
        // Where strings have channels of their own, the guitar measures the pitch before it sends the
        // note. In mode I it resets the shared channel instead.
        let ear = &self.ears[usize::from(channel)];
        let pitch = (now - ear.bend_at <= FRESH_SECS && ear.bend != 0).then_some(ear.bend);
        if pitch.is_none() {
            for wiring in [MULTI, MULTI_LOW, MPE, MPE_LOW] {
                cost[wiring] += UNMEASURED;
            }
        } else if channel == self.first {
            cost[SINGLE] += UNMEASURED;
        }
        if self.known && self.best == SINGLE {
            // Notes on one channel say nothing about the order of six.
            for (a, b) in [(MULTI, MULTI_LOW), (MPE, MPE_LOW)] {
                let least = cost[a].min(cost[b]);
                (cost[a], cost[b]) = (least, least);
            }
        }
        let fits = self.known && solid && cost[self.best] == 0.0;
        for (wiring, score) in self.notes.iter_mut().enumerate() {
            *score -= cost[wiring];
            if fits && wiring != self.best && *score > REASSURANCE.1 {
                *score = (*score - REASSURANCE.0).max(REASSURANCE.1);
            }
        }

        let ear = &mut self.ears[usize::from(channel)];
        if now - ear.on_at > PAUSE_SECS {
            // A chord is struck together. Older keys may be left over from before the switch moved,
            // when the guitar forgets to release them.
            ear.held = 0;
        }
        let others = (ear.held & !(1 << key)).count_ones();
        if solid {
            ear.held |= 1 << key;
        }
        let led_in = now - ear.envelope_at <= LEAD_IN_SECS;
        *ear = Ear {
            on_at: now,
            sounding: true,
            chord_judged: others == 0,
            envelope_judged: false,
            steps_left: STEPS,
            early_left: EARLY_BENDS,
            ..*ear
        };
        if others >= 2 {
            self.chord_on_channel(channel);
        }
        if led_in {
            self.envelope_present(channel);
        }
        if let Some(raw) = pitch {
            self.lean(rest_evidence(raw).clamp(-REST, REST));
        }
        self.last_channel = Some(channel);
        self.last_note_at = now;
        self.settle();
    }

    pub fn note_off(&mut self, channel: u8, key: u8, now: f64) {
        self.review(now);
        let ear = &mut self.ears[usize::from(channel)];
        ear.held &= !(1 << key);
        ear.sounding &= ear.held != 0;
        self.settle();
    }

    /// Cost of a note for a mode with one string per channel.
    fn string_cost(&mut self, wiring: Wiring, channel: u8, key: u8, solid: bool, now: f64) -> f32 {
        let is_multi = mode_of(wiring) == GuitarMode::Multi;
        let first = if is_multi { self.first } else { 1 };
        let Some(place) = channel
            .checked_sub(first)
            .map(usize::from)
            .filter(|place| *place < STRINGS)
        else {
            return IMPOSSIBLE;
        };
        let string = match high_first(wiring) {
            Some(false) => STRINGS - 1 - place,
            _ => place,
        };
        let fret = i16::from(key) - i16::from(self.tuning[string]);
        let miss = (-fret).max(fret - 24).max(0);
        if miss > 0 {
            if self.known && wiring == self.best && miss <= TUNED_DOWN.0 {
                return TUNED_DOWN.1;
            }
            // Four semitones out is proof. One or two may just be a guitar tuned down.
            return OUT_OF_REACH + 1.25 * f32::from(miss.min(6) - 4);
        }
        let stretch = self.stretch(wiring, fret, solid, now);
        if self.known {
            // All of a tune on the first string alone, high up, is more likely one channel for all.
            let alone = is_multi && channel == first && self.last_channel == Some(first);
            return if alone && fret > 12 { 1.5 } else { 0.0 };
        }
        let height = match fret {
            0..=12 => 0.02 * f32::from(fret),
            13..=17 => 0.6,
            18..=22 => 1.2,
            _ => 2.5,
        };
        height + stretch
    }

    /// How far this fret is from where the wiring had the hand a moment ago. Keeps track of the hand.
    fn stretch(&mut self, wiring: Wiring, fret: i16, solid: bool, now: f64) -> f32 {
        if fret == 0 {
            return 0.0;
        }
        let (before, at) = self.hands[wiring];
        if solid {
            self.hands[wiring] = (fret, now);
        }
        let shift = (fret - before).abs() - 4;
        if now - at < PAUSE_SECS && shift > 0 {
            0.25 * f32::from(shift.min(8))
        } else {
            0.0
        }
    }

    /// Cost of a note for "everything on one channel".
    fn single_cost(&mut self, channel: u8, now: f64) -> f32 {
        let home = channel == self.first;
        let foreign_before = |last: &u8| self.is_foreign(*last) && *last != channel;
        match self.last_channel.filter(|last| !foreign_before(last)) {
            Some(last) if last == channel && home => {
                if !self.known {
                    self.notes[MULTI] -= 1.2;
                    self.notes[MULTI_LOW] -= 1.2;
                }
                0.0
            }
            Some(last) if last == channel => 2.0,
            None if home => 0.0,
            None => 6.0,
            // Back to channel 1 after a pause: perhaps the switch moved to I.
            Some(_) if home && self.best != SINGLE && now - self.last_note_at > PAUSE_SECS => 3.0,
            Some(_) => IMPOSSIBLE,
        }
    }

    /// A channel that no position of the switch uses.
    fn is_foreign(&self, channel: u8) -> bool {
        let multi = self.first..self.first + STRINGS as u8;
        !multi.contains(&channel) && !is_mpe_string(channel)
    }

    fn chord_on_channel(&mut self, channel: u8) {
        self.ears[usize::from(channel)].chord_judged = true;
        for wiring in [MULTI, MULTI_LOW, MPE, MPE_LOW] {
            self.notes[wiring] -= CHORD_ON_STRING;
        }
    }

    // ------------------------------------------------------------------- bends and envelopes

    pub fn bend(&mut self, channel: u8, raw: i16, now: f64) {
        self.review(now);
        let known = self.known;
        let ear = &mut self.ears[usize::from(channel)];
        let (before, at) = (ear.bend, ear.bend_at);
        (ear.bend, ear.bend_at) = (raw, now);
        // Zero is the guitar resetting a channel, not a pitch.
        if raw == 0 {
            return;
        }
        if !known && ear.early_left > 0 && now - ear.on_at <= START_SECS {
            ear.early_left -= 1;
            self.lean(rest_evidence(raw).clamp(-REST, REST));
            self.settle();
        }
        if before == 0 || now - at > PAUSE_SECS {
            return;
        }
        let ear = &mut self.ears[usize::from(channel)];
        if known && now - ear.on_at > START_SECS {
            return;
        }
        let evidence = match raw.abs_diff(before) {
            0..=FINE_STEP => STEP_WEIGHT,
            COARSE_STEP.. => -STEP_WEIGHT,
            _ => 0.0,
        };
        if ear.steps_left > 0.0 && evidence != 0.0 {
            ear.steps_left -= STEP_WEIGHT;
            self.lean(evidence);
            self.settle();
        }
    }

    fn lean(&mut self, evidence: f32) {
        self.scale = (self.scale + evidence).clamp(-SCALE_LIMIT, SCALE_LIMIT);
    }

    /// A string envelope value: CC11, CC7, CC71 or channel pressure.
    pub fn envelope(&mut self, channel: u8, now: f64) {
        let ear = &mut self.ears[usize::from(channel)];
        ear.envelope_at = now;
        if ear.sounding && !ear.envelope_judged {
            self.envelope_present(channel);
            self.settle();
        }
    }

    fn envelope_present(&mut self, channel: u8) {
        self.ears[usize::from(channel)].envelope_judged = true;
        // MPE keeps its strings off channel 1, so there this is an ordinary volume pedal.
        if is_mpe_string(channel) {
            let (some, _, most) = ENVELOPE;
            self.envelope = (self.envelope + some).min(most);
        }
    }

    /// RPN 0 arrived on a channel.
    pub fn bend_range(&mut self, channel: u8, semis: f32) {
        if !is_mpe_string(channel) {
            return;
        }
        if semis >= 24.0 {
            self.scale = SCALE_LIMIT;
            self.notes[SINGLE] -= 2.0;
        } else if semis <= 12.0 && !self.known {
            self.lean(-3.0);
        }
        self.settle();
    }

    // -------------------------------------------------------------------------- announcements

    /// RPN 6 arrived on the MPE manager channel: the guitar's switch was moved, and the guitar says
    /// whether it is now in mode III. The switch has three positions in a row and announces every one
    /// it passes, so the position before tells I from II. Returns false for an echo.
    pub fn announced(&mut self, members: u8, now: f64) -> bool {
        let echo = self
            .announced
            .is_some_and(|(same, at)| same == members && now - at < ECHO_SECS);
        self.announced = Some((members, now));
        if echo {
            return false;
        }
        let before = self.known.then_some(mode_of(self.best));
        let of_mode = |mode: GuitarMode| match (mode, before) {
            (GuitarMode::Mpe, _) if members > 0 => 0.0,
            (GuitarMode::Mpe, _) => FLOOR,
            _ if members > 0 => FLOOR,
            (GuitarMode::Single, Some(GuitarMode::Multi)) => 0.0,
            (GuitarMode::Multi, Some(GuitarMode::Single | GuitarMode::Mpe)) => 0.0,
            // Likely, but the first note may say otherwise.
            (_, Some(_)) => -PROOF_OF_SINGLE - 0.5,
            (_, None) => 0.0,
        };
        for (wiring, score) in self.notes.iter_mut().enumerate() {
            *score = of_mode(mode_of(wiring));
        }
        let sign = if members > 0 { 1.0 } else { -1.0 };
        self.scale = SCALE_LIMIT * sign;
        self.envelope = ENVELOPE.2 * sign;
        self.ears = [Ear::NEW; 16];
        self.last_channel = None;
        self.known = false;
        self.recall_order();
        self.settle();
        true
    }

    /// Rank the two string orders of each mode as they were when last known.
    fn recall_order(&mut self) {
        for (high, low) in [(MULTI, MULTI_LOW), (MPE, MPE_LOW)] {
            let better = self.notes[high].max(self.notes[low]);
            self.notes[high] = better + self.order.min(0.0);
            self.notes[low] = better - self.order.max(0.0);
        }
    }

    fn note_order(&mut self) {
        let high = self.notes[MULTI].max(self.notes[MPE]);
        let low = self.notes[MULTI_LOW].max(self.notes[MPE_LOW]);
        self.order = high - low;
    }

    // -------------------------------------------------------------------------------- verdict

    /// Judge what only time can tell about the notes that are ringing.
    fn review(&mut self, now: f64) {
        for channel in 0..self.ears.len() as u8 {
            let ear = &mut self.ears[usize::from(channel)];
            if !ear.sounding {
                continue;
            }
            let age = now - ear.on_at;
            let chord = !ear.chord_judged && ear.held.count_ones() >= 2 && age >= OVERLAP_SECS;
            if is_mpe_string(channel) && !ear.envelope_judged && age >= ENVELOPE_SECS {
                ear.envelope_judged = true;
                let (_, none, most) = ENVELOPE;
                self.envelope = (self.envelope - none).max(-most);
            }
            if chord {
                self.chord_on_channel(channel);
            }
        }
    }

    fn score(&self, wiring: Wiring, wide: bool) -> f32 {
        let is_mpe = mode_of(wiring) == GuitarMode::Mpe;
        let sign = |yes: bool| if yes { 0.5 } else { -0.5 };
        let habit = if wide == is_mpe { 0.0 } else { -ODD_RANGE };
        let caution = if is_mpe && !self.known { -CAUTION } else { 0.0 };
        self.notes_of(wiring)
            + habit
            + caution
            + self.scale * sign(wide)
            + self.envelope * sign(is_mpe)
    }

    /// The evidence of the notes. Who sets the string order by hand has a reason to, so notes that
    /// only fit the other order still speak for the mode.
    fn notes_of(&self, wiring: Wiring) -> f32 {
        let own = self.notes[wiring];
        let other = match wiring {
            _ if self.order_setting == StringOrder::Auto => return own,
            MULTI => MULTI_LOW,
            MULTI_LOW => MULTI,
            MPE => MPE_LOW,
            MPE_LOW => MPE,
            _ => return own,
        };
        own.max(self.notes[other])
    }

    fn allowed(&self, wiring: Wiring) -> bool {
        let mode = match self.mode_setting {
            ModeSetting::Auto => true,
            ModeSetting::Single => wiring == SINGLE,
            ModeSetting::Multi => mode_of(wiring) == GuitarMode::Multi,
            ModeSetting::Mpe => mode_of(wiring) == GuitarMode::Mpe,
        };
        let order = match self.order_setting {
            StringOrder::Auto => true,
            StringOrder::HighFirst => high_first(wiring) != Some(false),
            StringOrder::LowFirst => high_first(wiring) != Some(true),
        };
        mode && order
    }

    /// Weigh everything again after new evidence.
    fn settle(&mut self) {
        let top = self.notes.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for (wiring, score) in self.notes.iter_mut().enumerate() {
            let against_order = high_first(wiring) == Some(self.order < 0.0);
            let floor = if against_order { ORDER_FLOOR } else { FLOOR };
            *score = (*score - top).max(floor);
        }

        let mut best = None;
        for wiring in BY_PREFERENCE.into_iter().filter(|w| self.allowed(*w)) {
            for wide in [false, true] {
                if wiring == SINGLE && wide {
                    continue;
                }
                let score = self.score(wiring, wide);
                if best.is_none_or(|(_, _, most)| score > most) {
                    best = Some((wiring, wide, score));
                }
            }
        }
        let Some((wiring, wide, score)) = best else {
            return;
        };
        let now = self.score(self.best, self.wide);
        let changed = (wiring, wide) != (self.best, self.wide);
        if changed && (score > now + HYSTERESIS || !self.allowed(self.best)) {
            if mode_of(wiring) != mode_of(self.best) {
                if self.known {
                    // The switch has moved: what the notes before it said no longer counts.
                    self.notes[wiring] = 0.0;
                }
                self.known = false;
                // Keys held in the old mode may never be released.
                self.ears.iter_mut().for_each(|ear| ear.held = 0);
            }
            (self.best, self.wide) = (wiring, wide);
        }
        let was_known = self.known;
        let proof = if self.best == SINGLE {
            PROOF_OF_SINGLE
        } else {
            PROOF
        };
        self.known |= self.lead() >= proof;
        if self.known && self.best != SINGLE {
            self.note_order();
        } else if self.known && !was_known {
            self.recall_order();
        }
    }

    /// How far the current reading is ahead of every other mode, whatever the settings say.
    fn lead(&self) -> f32 {
        let mode = mode_of(self.best);
        let rival = (0..WIRINGS)
            .filter(|wiring| mode_of(*wiring) != mode)
            .flat_map(|wiring| [self.score(wiring, false), self.score(wiring, true)])
            .fold(f32::NEG_INFINITY, f32::max);
        self.score(self.best, self.wide) - rival
    }
}

fn mode_of(wiring: Wiring) -> GuitarMode {
    match wiring {
        MULTI | MULTI_LOW => GuitarMode::Multi,
        MPE | MPE_LOW => GuitarMode::Mpe,
        _ => GuitarMode::Single,
    }
}

/// `None` where everything is on one channel.
fn high_first(wiring: Wiring) -> Option<bool> {
    match wiring {
        MULTI | MPE => Some(true),
        MULTI_LOW | MPE_LOW => Some(false),
        _ => None,
    }
}

/// MPE strings are always on channels 2..=7.
fn is_mpe_string(channel: u8) -> bool {
    (1..=STRINGS as u8).contains(&channel)
}

/// What the pitch a note starts at says about the bend range: positive for 48 semitones, negative
/// for 2. The logarithm of how much likelier this value is at one range than at the other, when
/// strings are usually within a few cents of the fret.
fn rest_evidence(raw: i16) -> f32 {
    /// Semitones a string is typically off.
    const TYPICAL: f32 = 0.1;
    /// Share of notes that start somewhere else, bent or badly tracked, up to this far away.
    const ELSEWHERE: (f32, f32) = (0.07, 2.0);
    let likelihood = |range: f32| {
        let units = 8192.0 / range;
        let (typical, reach) = (TYPICAL * units, ELSEWHERE.1 * units);
        let off = f32::from(raw.unsigned_abs());
        let near = (1.0 - ELSEWHERE.0) / (2.0 * typical) * (-off / typical).exp();
        let far = if off <= reach {
            ELSEWHERE.0 / (2.0 * reach)
        } else {
            0.0
        };
        near + far + 1e-7
    };
    (likelihood(WIDE) / likelihood(NARROW)).ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, of the size that a Jamstik sends with a wide and with a narrow range.
    #[test]
    fn the_pitch_a_note_starts_at_tells_the_range() {
        for raw in [-210, 740, 290, 150, 480, -530] {
            assert!(rest_evidence(raw) < -1.0, "{raw}: {}", rest_evidence(raw));
        }
        for raw in [34, 16, 9, 27, -20, 3] {
            assert!(rest_evidence(raw) > 0.8, "{raw}: {}", rest_evidence(raw));
        }
        for raw in [i16::MIN, i16::MAX, 0, 1] {
            assert!(rest_evidence(raw).is_finite());
        }
    }
}
