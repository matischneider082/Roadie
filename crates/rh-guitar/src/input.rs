//! [`GuitarInput`]: the state machine that ties the other modules together.

use crate::channel::{self, Channel, MANAGER};
use crate::cleanup::{Cleaner, Pluck, Verdict};
use crate::detect::{Detector, Layout};
use crate::feel;
use crate::fingering;
use crate::held::{Bend, Envelope, Held, HeldNotes, Misread};
use crate::intonation::{Intonation, Steadiness};
use crate::midi::{self, Message, Param};
use crate::neck::{self, Hand};
use crate::picking::Picking;
use crate::remote::{self, FretRemote};
use rh_model::*;

/// What one MIDI message amounted to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputEvent {
    Play(PerfEvent),
    /// Sustain pedal (CC64), unless [`InputConfig::sustain_pedal`] is off. Every message of one also
    /// arrives as `Control`, so that a footswitch can be learned.
    Pedal(bool),
    Control {
        trigger: Trigger,
        value: f32,
    },
    Remote(RemoteCommand),
    ModeChanged(GuitarMode),
}

/// Where events go.
type Out<'a> = dyn FnMut(InputEvent) + 'a;

/// Envelope steps smaller than one MIDI step are not worth an event.
const EXPR_STEP: f32 = 1.0 / 127.0 - 1e-4;

/// A gap this long between notes is long enough to move the guitar's switch.
const PAUSE_SECS: f64 = 0.7;
/// A flipped switch is noticed within this many notes.
const FLIP_NOTES: u32 = 8;
/// Notes older than this when a flip is noticed belong to the old mode and will never be released.
const FLIP_SECS: f64 = 0.5;
/// The guitar calls a string by another key in one breath: the new note and the end of the old one
/// are no further apart than this.
const BREATH_SECS: f64 = 0.005;

/// Turns MIDI messages into notes, and knows what every string is doing.
pub struct GuitarInput {
    config: InputConfig,
    /// How messages are read: as configured, or the detector's best idea.
    layout: Layout,
    known: bool,
    announced: Option<GuitarMode>,
    detector: Detector,
    channels: [Channel; 16],
    held: HeldNotes,
    cleaner: Cleaner,
    remote: FretRemote,
    hand: Hand,
    picking: Picking,
    intonation: Intonation,
    /// The tuner is open: hear every pluck, however soft.
    tuner: bool,
    /// Every Single-mode channel has an independent wheel, even on a shared port.
    shared_bends: [SharedBends; 16],
    pedal: bool,
    next_note: NoteId,
    now: f64,
    /// Notes received so far, and how many of them came before the last pause.
    plucks: u32,
    plucks_before_pause: u32,
    last_pluck_at: f64,
}

impl Default for GuitarInput {
    fn default() -> Self {
        Self::new()
    }
}

impl GuitarInput {
    /// Live note ids start here so they never collide with sequenced ones.
    pub const FIRST_NOTE_ID: NoteId = 0x4000_0000;
    /// After this one, ids start over.
    const LAST_NOTE_ID: NoteId = 0x7fff_ffff;

    /// Prepare all channel and note storage before MIDI starts arriving.
    pub fn new() -> Self {
        // Give the detector the same wiring and tuning as the player.
        let config = InputConfig::default();
        let detector = Detector::new(config.first_channel, config.tuning);
        Self {
            config,
            layout: detector.layout(),
            known: false,
            announced: None,
            detector,
            channels: [Channel::NEW; 16],
            held: HeldNotes::new(),
            cleaner: Cleaner::new(),
            remote: FretRemote::new(),
            hand: Hand::new(),
            picking: Picking::new(),
            intonation: Intonation::NEW,
            tuner: false,
            shared_bends: [SharedBends::NEW; 16],
            pedal: false,
            next_note: Self::FIRST_NOTE_ID,
            now: 0.0,
            plucks: 0,
            plucks_before_pause: 0,
            last_pluck_at: f64::NEG_INFINITY,
        }
    }

    /// Change settings, at any time. Sounding notes carry on; their bends follow a new range.
    pub fn set_config(&mut self, config: InputConfig, out: &mut dyn FnMut(InputEvent)) {
        let old = self.config;
        self.config = InputConfig {
            first_channel: config.first_channel.clamp(1, 16),
            ..config
        };
        let relaid = old.first_channel != self.config.first_channel || old.tuning != config.tuning;
        if relaid {
            self.detector
                .set_layout(self.config.first_channel, config.tuning);
        }
        self.detector.obey(config.mode, config.string_order);
        if !config.fret_remote {
            self.remote.forget();
        }
        self.follow_layout(out);
        if relaid {
            self.assign_strings(out);
        }
        self.update_bends(None, out);
        if old.envelope && !config.envelope {
            for note in self.held.iter_mut().filter(|note| note.expr != 1.0) {
                note.expr = 1.0;
                out(InputEvent::Play(PerfEvent::Expr {
                    note: note.id,
                    value: 1.0,
                }));
            }
        }
        if !config.sustain_pedal {
            self.lift_pedal(out);
        }
    }

    /// Feed one complete MIDI message. `time` is seconds on a steady clock.
    /// Poly pressure addresses the original key, even on a single-channel keyboard. CC74 is
    /// reserved for timbre on MPE strings (2..=7) and envelope-enabled Multi strings. Everywhere
    /// else, including the manager and Single mode, CC74 is available to MIDI learn.
    pub fn feed(&mut self, bytes: &[u8], time: f64, out: &mut dyn FnMut(InputEvent)) {
        // Reject malformed input before advancing the clock or touching channel state.
        let Some(message) = midi::parse(bytes) else {
            return;
        };
        if time.is_finite() {
            self.now = self.now.max(time);
        }
        match message {
            Message::NoteOn { channel, key, vel } => self.note_on(channel, key, vel, out),
            Message::NoteOff { channel, key } => self.note_off(channel, key, out),
            Message::Bend { channel, raw } => self.bend(channel, raw, out),
            Message::Pressure { channel, value } => {
                self.envelope(channel, value, out);
            }
            Message::PolyPressure {
                channel,
                key,
                value,
            } => {
                self.poly_pressure(channel, key, value, out);
            }
            Message::Control {
                channel,
                number,
                value,
            } => self.control(channel, number, value, out),
            Message::Program { channel, number } => out(InputEvent::Control {
                trigger: Trigger::Program {
                    channel: channel + 1,
                    number,
                },
                value: 1.0,
            }),
        }
    }

    /// End every sounding note, e.g. when the guitar is unplugged. Also lifts the pedal.
    pub fn release_all(&mut self, out: &mut dyn FnMut(InputEvent)) {
        self.end_notes(|_| true, out);
        self.lift_pedal(out);
        for channel in &mut self.channels {
            *channel = Channel {
                range: channel.range,
                ..Channel::NEW
            };
        }
        self.cleaner = Cleaner::new();
        self.remote = FretRemote::new();
        self.shared_bends = [SharedBends::NEW; 16];
        self.detector.doubt();
    }

    /// The tuner opens or closes. While it is open every pluck counts, however soft, and teaches
    /// nothing about how the player picks.
    pub fn set_tuner(&mut self, open: bool) {
        if self.tuner != open {
            self.tuner = open;
            self.intonation.doubt();
        }
    }

    /// The guitar's mode: as configured, or the most plausible one so far.
    pub fn mode(&self) -> GuitarMode {
        self.layout.mode
    }

    /// True when the first string channel is the high e.
    pub fn high_first(&self) -> bool {
        self.layout.high_first
    }

    /// Semitones a full pitch bend stands for: as set, as announced by the guitar, or worked out.
    pub fn bend_range(&self) -> f32 {
        let string_channel = match self.layout.mode {
            GuitarMode::Mpe => MANAGER + 1,
            _ => self.config.first_channel - 1,
        };
        channel::range_of(&self.channels, &self.config, self.layout, string_channel)
    }

    /// True once real MIDI has proved the mode, or has arrived at all when the mode is configured.
    /// Briefly false again when the player moves the guitar's switch.
    pub fn mode_known(&self) -> bool {
        self.known && (self.config.mode == ModeSetting::Auto || self.plucks > 0)
    }

    /// Per-string display state; index 0 is string 1. Keys, frets and velocities are what the
    /// hands did, before transpose and pick feel, and bends are the string's true pitch, before any
    /// correction. The tuner relies on that.
    pub fn strings(&self) -> [StringLive; STRINGS] {
        let mut strings = [StringLive::default(); STRINGS];
        for note in self.held.iter().filter(|note| note.string != 0) {
            strings[usize::from(note.string) - 1] = StringLive {
                on: true,
                key: note.key,
                fret: note.fret,
                vel: note.vel,
                bend: note.bend.semis,
                level: note.env.level,
            };
        }
        strings
    }

    /// Sounding keys as a 128-bit set, before transpose; lowest key in bit 0 of word 0. A bent note
    /// counts as the key it is nearest to.
    pub fn keys(&self) -> [u32; 4] {
        let mut keys = [0; 4];
        for note in self.held.iter() {
            keys[usize::from(note.nearest / 32)] |= 1 << (note.nearest % 32);
        }
        keys
    }

    // ------------------------------------------------------------------------------- notes

    /// Classify the pluck immediately so cleanup never holds back an attack.
    fn note_on(&mut self, channel: u8, key: u8, vel: u8, out: &mut Out) {
        if self.now - self.last_pluck_at > PAUSE_SECS {
            self.plucks_before_pause = self.plucks;
        }
        self.last_pluck_at = self.now;
        // Give deliberate notes more weight in mode detection.
        let trust = f32::from(vel) / self.picking.usual(0);
        self.detector.note_on(channel, key, trust, self.now);
        self.follow_layout(out);
        self.plucks = self.plucks.saturating_add(1);

        // Resolve the string after detection, since this pluck may have changed the layout.
        let string = self.string_of(channel);
        if self.regains_its_name(channel, key, vel) {
            return;
        }
        // Check the fret remote before cleanup so command notes never sound.
        let pluck = Pluck {
            channel,
            string: string.unwrap_or(0),
            open: string.map(|string| neck::open_key(string, &self.config.tuning)),
            key,
            vel,
            at: self.now,
            ended: f64::INFINITY,
        };
        if self.is_for_the_remote(&pluck, out) {
            return;
        }
        // Judge this attack against the player's ordinary pluck on this string.
        let usual = self.picking.usual(pluck.string);
        let verdict = self
            .cleaner
            .judge(self.config.cleanup, self.tuner, &pluck, usual);
        // Whatever it is: somebody who plays softly has company for a pluck as well.
        let audible = !matches!(verdict, Verdict::Ghost | Verdict::Misread);
        if audible || self.remote.would_hear(f32::from(vel) / usual) {
            self.remote.played(self.now);
        }
        match verdict {
            Verdict::Ghost => return self.ignore(channel, key),
            Verdict::Misread => return self.misread(channel, key),
            Verdict::Note if !self.tuner => self.picking.learn(vel, pluck.string),
            Verdict::Note | Verdict::Slide => {}
        }
        // A legato transition needs the old loudness before we end the note.
        let loud = self.loudness(verdict, channel, vel, pluck.string);

        // Real notes regain expression even after a rejected attack.
        let state = &mut self.channels[usize::from(channel)];
        state.muted &= !(1 << key);
        state.muffled = false;
        self.end_notes(
            |old| old.channel == channel && (string.is_some() || old.key == key),
            out,
        );
        if self.held.is_full() {
            self.end_oldest(|_| true, out);
        }
        // Ending a repeated key releases every matching pluck, so record its replacement last.
        self.cleaner.remember(pluck);
        self.start(channel, key, (vel, loud), string, out);
    }

    /// The velocity a sound should play, given what the pick did.
    fn loudness(&self, verdict: Verdict, channel: u8, vel: u8, string: u8) -> u8 {
        let loud = feel::shape(vel, string, self.config.feel, &self.picking);
        let slid_from = (verdict == Verdict::Slide && string != 0)
            .then(|| self.held.iter().find(|note| note.channel == channel))
            .flatten();
        match slid_from {
            Some(old) if self.config.feel == PickFeel::Auto => {
                feel::carried_on(loud, old.loud, self.now - old.since)
            }
            _ => loud,
        }
    }

    /// Swallow a ghost and everything that will belong to it.
    fn ignore(&mut self, channel: u8, key: u8) {
        // A ghost of a note that still sounds shares its release, so there is nothing to mute.
        let repeats = |note: &Held| note.channel == channel && note.key == key;
        if !self.held.iter().any(repeats) {
            self.mute(channel, key);
        }
    }

    /// Has the guitar seen that it called a ringing string by a wrong key, and gone back to the
    /// right one? The string was not plucked again unless it got louder.
    fn regains_its_name(&mut self, channel: u8, key: u8, vel: u8) -> bool {
        let misread =
            |note: &&mut Held| note.channel == channel && note.key == key && note.misread.is_some();
        let note = self.held.iter_mut().find(misread);
        note.filter(|note| vel < note.vel)
            .map(|note| note.misread = None)
            .is_some()
    }

    /// The guitar calls the ringing string by a wrong key from now on.
    fn misread(&mut self, channel: u8, key: u8) {
        self.mute(channel, key);
        let on_channel = |note: &&mut Held| note.channel == channel;
        if let Some(note) = self.held.iter_mut().filter(on_channel).last() {
            note.misread = Some(Misread {
                key,
                at: self.now,
                renamed: false,
            });
        }
    }

    /// Give a note its place, sound it, and apply the bend its channel already has.
    fn start(
        &mut self,
        channel: u8,
        key: u8,
        (vel, loud): (u8, u8),
        string: Option<u8>,
        out: &mut Out,
    ) {
        let id = self.take_id();
        let offset = self.intonation.offset(string.unwrap_or(0));
        self.held.push(Held {
            id,
            channel,
            key,
            vel,
            string: 0,
            fret: 0,
            told: 0,
            since: self.now,
            loud,
            bend: Bend::on_a_string_off_by(offset),
            steadiness: Steadiness::NEW,
            env: Envelope::NEW,
            expr: 1.0,
            nearest: key,
            misread: None,
        });
        let string = match string {
            Some(string) => {
                if let Some(note) = self.held.newest_mut() {
                    note.put_on(string, &self.config.tuning);
                    self.hand.reach(note.fret);
                }
                string
            }
            None if self.layout.mode == GuitarMode::Single => {
                fingering::finger(&mut self.held, &self.config.tuning, &mut self.hand)
            }
            None => 0,
        };
        if let Some(note) = self.held.newest_mut() {
            note.told = string;
        }
        out(InputEvent::Play(PerfEvent::On {
            note: id,
            key: transposed(key, self.config.transpose),
            vel: loud,
            string,
        }));
        self.update_bends(Some(channel), out);
    }

    fn note_off(&mut self, channel: u8, key: u8, out: &mut Out) {
        self.detector.note_off(channel, key, self.now);
        self.follow_layout(out);
        let state = &mut self.channels[usize::from(channel)];
        if state.muted & (1 << key) != 0 {
            state.muted &= !(1 << key);
            state.muffled &= state.muted != 0;
        }
        if let Some(key) = self.key_released(channel, key) {
            self.end_notes(|note| note.channel == channel && note.key == key, out);
        }
    }

    /// The key a release is really about, or `None` when it only means that the guitar has changed
    /// its mind about the name of a ringing string.
    fn key_released(&mut self, channel: u8, key: u8) -> Option<u8> {
        let now = self.now;
        let on_channel = |note: &&mut Held| note.channel == channel;
        for note in self.held.iter_mut().filter(on_channel) {
            let Some(misread) = &mut note.misread else {
                continue;
            };
            if note.key == key && !misread.renamed && now - misread.at <= BREATH_SECS {
                misread.renamed = true;
                // From here on the string's bends and envelope arrive under the wrong key.
                self.channels[usize::from(channel)].muffled = false;
                return None;
            }
            if misread.key == key {
                let real_key = misread.renamed.then_some(note.key);
                note.misread = None;
                return real_key;
            }
        }
        Some(key)
    }

    /// Ids rise until the range runs out, then start over, skipping any still in use.
    fn take_id(&mut self) -> NoteId {
        loop {
            let id = self.next_note;
            self.next_note = if id >= Self::LAST_NOTE_ID {
                Self::FIRST_NOTE_ID
            } else {
                id + 1
            };
            if !self.held.iter().any(|note| note.id == id) {
                return id;
            }
        }
    }

    fn mute(&mut self, channel: u8, key: u8) {
        let state = &mut self.channels[usize::from(channel)];
        state.muted |= 1 << key;
        state.muffled = true;
    }

    fn end_notes(&mut self, which: impl Fn(&Held) -> bool, out: &mut Out) {
        while self.end_oldest(&which, out) {}
    }

    /// End the oldest note that matches. False if there is none.
    fn end_oldest(&mut self, which: impl Fn(&Held) -> bool, out: &mut Out) -> bool {
        let Some(mut note) = self.held.take(which) else {
            return false;
        };
        if let Some(semis) = note.bend.before_reset(self.now) {
            out(InputEvent::Play(PerfEvent::Bend {
                note: note.id,
                semis,
            }));
        }
        let taught = channel::string_of(self.layout, &self.config, note.channel);
        self.intonation.learn(taught.unwrap_or(0), &note.steadiness);
        self.cleaner.ended(note.channel, note.key, self.now);
        out(InputEvent::Play(PerfEvent::Off { note: note.id }));
        true
    }

    /// Handle a note that belongs to the fret remote. True if it did. The tuner hears everything, and somebody
    /// who tunes by overtones plucks what looks like the same high fret again and again.
    fn is_for_the_remote(&mut self, pluck: &Pluck, out: &mut Out) -> bool {
        let Pluck {
            channel,
            string,
            key,
            vel,
            ..
        } = *pluck;
        if !self.config.fret_remote || self.tuner || string == 0 {
            return false;
        }
        let fret = neck::fret_on(string, key, &self.config.tuning);
        let Some(fret) = fret.filter(|fret| remote::command(string, *fret).is_some()) else {
            return false;
        };
        if self.cleaner.is_an_overtone(pluck) {
            // The string goes on ringing under its real name.
            self.misread(channel, key);
            return true;
        }
        self.end_notes(|note| note.channel == channel, out);
        self.mute(channel, key);
        let pluck = remote::Pluck {
            string,
            fret,
            share: f32::from(vel) / self.picking.usual(string),
            at: self.now,
        };
        if let Some(command) = self.remote.pluck(pluck) {
            out(InputEvent::Remote(command));
        }
        true
    }

    // ------------------------------------------------------------------ bends and envelopes

    /// Only chords on a shared channel need to separate wheel movement from string wobble.
    fn bend(&mut self, channel: u8, raw: i16, out: &mut Out) {
        self.detector.bend(channel, raw, self.now);
        self.follow_layout(out);
        // Keep history during solos so adding a note preserves wheel movement.
        let single = self.layout.mode == GuitarMode::Single;
        let index = usize::from(channel);
        let common = if single {
            self.shared_bends[index].common(raw)
        } else {
            raw
        };
        let sounding = self.held.iter().filter(|note| note.channel == channel);
        let chord = single && sounding.count() > 1;
        // Retain pitch for the next note even if the current one is muffled.
        let state = &mut self.channels[index];
        state.bend = if chord { common } else { raw };
        let muffled = state.muffled;
        if channel == MANAGER && self.layout.mode == GuitarMode::Mpe {
            self.update_bends(None, out);
        } else if !(muffled && self.string_of(channel).is_some()) {
            self.update_bends(Some(channel), out);
            if !chord {
                self.watch_pitch(channel);
            }
        }
    }

    /// Let the note on a channel show whether it holds still.
    fn watch_pitch(&mut self, channel: u8) {
        let now = self.now;
        let on_channel = |note: &&mut Held| note.channel == channel;
        if let Some(note) = self.held.iter_mut().filter(on_channel).last() {
            note.steadiness.hear(note.bend.semis, now - note.since);
        }
    }

    /// Send new bends to the notes of one channel, or to all of them.
    fn update_bends(&mut self, channel: Option<u8>, out: &mut Out) {
        let Self {
            held,
            channels,
            config,
            layout,
            now,
            ..
        } = self;
        for note in held.iter_mut() {
            if channel.is_some_and(|channel| channel != note.channel) {
                continue;
            }
            let semis = channel::bend_of(channels, config, *layout, note.channel);
            let sent = note.bend.follow(semis, *now);
            note.track_pitch();
            if let Some(semis) = sent {
                out(InputEvent::Play(PerfEvent::Bend {
                    note: note.id,
                    semis,
                }));
            }
        }
    }

    /// A value from one of the messages that can carry the string envelope. Returns false if it is
    /// not an envelope, because the channel is not a string.
    fn envelope(&mut self, channel: u8, value: u8, out: &mut Out) -> bool {
        self.detector.envelope(channel, self.now);
        self.follow_layout(out);
        if self.string_of(channel).is_none() {
            return false;
        }
        if self.channels[usize::from(channel)].muffled {
            return true;
        }
        for note in self.held.iter_mut().filter(|note| note.channel == channel) {
            // Keep the meter moving even when envelope playback is disabled.
            note.env.follow(value, self.now - note.since);
            if self.config.envelope {
                send_expression(note, out);
            }
        }
        true
    }

    /// Key pressure is absolute, independent of the pickup's measured attack peak.
    fn poly_pressure(&mut self, channel: u8, key: u8, value: u8, out: &mut Out) {
        if !self.config.envelope || self.channels[usize::from(channel)].muffled {
            return;
        }
        for note in self.held.iter_mut() {
            if note.channel == channel && note.key == key {
                note.env.level = f32::from(value) / 127.0;
                send_expression(note, out);
            }
        }
    }

    // ------------------------------------------------------------------------- controllers

    /// Keep performance data and parameter selection out of controller learning.
    fn control(&mut self, channel: u8, number: u8, value: u8, out: &mut Out) {
        match number {
            64 => {
                // Always expose the footswitch to learn, even when sustain is disabled.
                let down = value >= 64;
                out(control_event(channel, number, value));
                if self.config.sustain_pedal && down != self.pedal {
                    self.pedal = down;
                    out(InputEvent::Pedal(down));
                }
                return;
            }
            7 | 11 | 71 => {
                if self.envelope(channel, value, out) || self.may_be_string(channel) {
                    return;
                }
            }
            // Expr is gain only. Consume slide without overwriting pressure or its peak.
            74 if self.string_of(channel).is_some() => {
                if self.layout.mode == GuitarMode::Mpe || self.config.envelope {
                    return;
                }
            }
            120..=127 => return self.channel_mode(channel, number, out),
            _ => {}
        }
        match self.channels[usize::from(channel)]
            .params
            .control(number, value)
        {
            Param::Ordinary => out(control_event(channel, number, value)),
            Param::Consumed => {}
            Param::BendRange(semis) => {
                self.channels[usize::from(channel)].range = Some((semis, self.plucks));
                self.detector.bend_range(channel, semis);
                self.follow_layout(out);
                self.update_bends(None, out);
            }
            Param::MpeMembers(members) => self.switch_announced(channel, members, out),
        }
    }

    fn lift_pedal(&mut self, out: &mut Out) {
        if std::mem::take(&mut self.pedal) {
            out(InputEvent::Pedal(false));
        }
    }

    /// While the mode is still open, an envelope-like controller on a string's channel is most
    /// likely the guitar warming up. Reporting it would trip up "learn".
    fn may_be_string(&self, channel: u8) -> bool {
        self.config.mode == ModeSetting::Auto
            && !self.known
            && (1..=STRINGS as u8).contains(&channel)
    }

    /// CC 120 to 127 are instructions, not controllers.
    fn channel_mode(&mut self, channel: u8, number: u8, out: &mut Out) {
        match number {
            121 => {
                self.shared_bends[usize::from(channel)] = SharedBends::NEW;
                self.channels[usize::from(channel)].bend = 0;
                self.update_bends(None, out);
                self.lift_pedal(out);
            }
            122 => {}
            _ => self.end_notes(|note| note.channel == channel, out),
        }
    }

    /// RPN 6: the guitar's switch has just been moved. Everything starts afresh: the guitar has
    /// ended its notes, or will do so on channels that mean something else by then, and gives the
    /// bend ranges that hold from now on right after this.
    fn switch_announced(&mut self, channel: u8, members: u8, out: &mut Out) {
        // The Jamstik uses the lower zone, whose manager is channel 1. Ignore an upper zone.
        if channel != MANAGER || !self.detector.announced(members, self.now) {
            return;
        }
        self.end_notes(|_| true, out);
        for state in &mut self.channels {
            *state = Channel {
                params: state.params,
                ..Channel::NEW
            };
        }
        self.shared_bends = [SharedBends::NEW; 16];
        self.follow_layout(out);
    }

    // -------------------------------------------------------------------- modes and strings

    /// Adopt the reading that the settings or the detector now call for.
    fn follow_layout(&mut self, out: &mut Out) {
        // Compare the layouts before reassigning notes so old wheel history cannot leak.
        let (layout, known) = (self.detector.layout(), self.detector.known());
        let old = self.layout;
        if layout != old {
            self.layout = layout;
            if layout.mode != old.mode {
                self.shared_bends = [SharedBends::NEW; 16];
                if self.config.mode == ModeSetting::Auto && self.known {
                    self.forget_old_mode(out);
                }
            }
            if layout.high_first != old.high_first {
                self.intonation = Intonation::NEW;
            }
            self.assign_strings(out);
            self.update_bends(None, out);
        }
        self.known = known;
        if known && self.announced != Some(layout.mode) {
            self.announced = Some(layout.mode);
            out(InputEvent::ModeChanged(layout.mode));
        }
    }

    /// The guitar's switch was moved: drop what belongs to its previous mode.
    fn forget_old_mode(&mut self, out: &mut Out) {
        let now = self.now;
        self.end_notes(|note| now - note.since > FLIP_SECS, out);
        let (plucks, before_pause) = (self.plucks, self.plucks_before_pause);
        for channel in &mut self.channels {
            channel.range = channel
                .range
                .filter(|(_, told_at)| *told_at >= before_pause && plucks - told_at <= FLIP_NOTES);
        }
    }

    /// Work out again which string every sounding note is on.
    fn assign_strings(&mut self, out: &mut Out) {
        if self.layout.mode == GuitarMode::Single {
            fingering::finger(&mut self.held, &self.config.tuning, &mut self.hand);
            return;
        }
        let (layout, config) = (self.layout, self.config);
        for note in self.held.iter_mut() {
            let string = channel::string_of(layout, &config, note.channel);
            note.put_on(string.unwrap_or(0), &config.tuning);
        }
        // One note per string: the newest.
        for string in 1..=STRINGS as u8 {
            let on_string = |note: &Held| note.string == string;
            while self.held.iter().filter(|note| on_string(note)).count() > 1 {
                self.end_oldest(on_string, out);
            }
        }
    }

    fn string_of(&self, channel: u8) -> Option<u8> {
        channel::string_of(self.layout, &self.config, channel)
    }
}

/// In mode I all strings send their bends on one channel, taking turns. Applied as they come, a
/// chord would warble between the cents its strings are off by.
#[derive(Clone, Copy)]
struct SharedBends([i16; STRINGS]);

impl SharedBends {
    const NEW: Self = Self([0; STRINGS]);
    /// No wheel gets this far from rest in its first message; a string struck hard does.
    const STRIDE: u16 = 1024;

    /// Take the newest bend and return what a whole chord should follow: a wheel that moves in one
    /// direction as it is, and otherwise what the last few have in common, which is one from every
    /// string: the least of them, or nothing when some are sharp and some flat.
    fn common(&mut self, raw: i16) -> i16 {
        self.0.rotate_left(1);
        self.0[STRINGS - 1] = raw;
        let last = &self.0[STRINGS - 4..];
        let rising = last.windows(2).all(|pair| pair[0] <= pair[1]);
        let falling = last.windows(2).all(|pair| pair[0] >= pair[1]);
        let leaps = last[2] == 0 && raw.unsigned_abs() > Self::STRIDE;
        if (rising || falling) && !leaps {
            return raw;
        }
        let lowest = self.0.iter().copied().min().unwrap_or(raw);
        let highest = self.0.iter().copied().max().unwrap_or(raw);
        match (lowest > 0, highest < 0) {
            (true, _) => lowest,
            (_, true) => highest,
            _ => 0,
        }
    }
}

/// Thin both pressure sources against the last audible value, preserving the endpoints.
fn send_expression(note: &mut Held, out: &mut Out) {
    // A fraction of a step can still be the end of a measured decay.
    let value = note.env.level;
    let reached_end = (value == 0.0 || value == 1.0) && value != note.expr;
    if (value - note.expr).abs() >= EXPR_STEP || reached_end {
        note.expr = value;
        out(InputEvent::Play(PerfEvent::Expr {
            note: note.id,
            value,
        }));
    }
}

/// Translate a MIDI knob to the public channel numbering and normalized learn value.
fn control_event(channel: u8, number: u8, value: u8) -> InputEvent {
    InputEvent::Control {
        trigger: Trigger::Cc {
            channel: channel + 1,
            number,
        },
        value: f32::from(value) / 127.0,
    }
}

/// Transposed key, folded by octaves when it would leave the MIDI range.
fn transposed(key: u8, semitones: i8) -> u8 {
    let mut key = i16::from(key) + i16::from(semitones);
    while key < 0 {
        key += 12;
    }
    while key > 127 {
        key -= 12;
    }
    key as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_ids_start_over_without_reusing_one_that_sounds() {
        let mut input = GuitarInput::new();
        let mut ids = Vec::new();
        let mut play = |input: &mut GuitarInput, key| {
            input.feed(&[0x90, key, 90], 0.0, &mut |event| {
                if let InputEvent::Play(PerfEvent::On { note, .. }) = event {
                    ids.push(note);
                }
            });
        };
        play(&mut input, 60);
        input.next_note = GuitarInput::LAST_NOTE_ID;
        play(&mut input, 64);
        play(&mut input, 67);
        let first = GuitarInput::FIRST_NOTE_ID;
        assert_eq!(ids, [first, GuitarInput::LAST_NOTE_ID, first + 1]);
    }
}
