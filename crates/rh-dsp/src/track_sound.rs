//! One track: layered voices, then the pedalboard between an instrument and the listener.
//!
//! ```text
//! voices, audio input -> leveler -> dirt -> amplifier, tape or drive, and tone bands -> width
//!                     -> motion -> echo -> room
//!                                         \-> reverb send
//! ```
//!
//! The six macros land in different places. Tone and Sustain go to the voices. Drive pushes the
//! amplifier, or plain saturation in a sound that has none. Motion and Echo go to the effect of the
//! same name, and Space sets how much of the finished sound is sent to the shared
//! [`Reverb`](crate::Reverb). The rest of the chain is part of the sound itself, set by
//! [`Shape`](rh_model::Shape) and [`Dirt`](rh_model::Dirt). Whatever a sound leaves at neutral costs
//! nothing.
//!
//! Every part can be switched off with its footswitch ([`Bypass`]), and everything but the voices
//! can be changed while notes ring: see [`TrackSound::retune`].

use crate::{
    bank::Bank,
    fx::{
        amp::Amp,
        dirt::Dirt,
        drive::Drive,
        echo::Echo,
        eq::Bands,
        motion::Motion,
        parts::{loudest, sane},
        room::Room,
        smooth::Smooth,
        squash::Squash,
        swap::{Part, Swap, Switch},
        tape::Tape,
        width::Width,
    },
    voices::{live, make_bank},
    MAX_BLOCK,
};
use rh_model::{AmpKind, Bypass, Macros, NoteId, Patch, VoiceParams, MACRO_COUNT};
use std::f32::consts::{FRAC_PI_4, SQRT_2};

const TONE: usize = 0;
const DRIVE: usize = 1;
const MOTION: usize = 2;
const SPACE: usize = 3;
const ECHO: usize = 4;
const SUSTAIN: usize = 5;

/// Used until the engine says otherwise.
const DEFAULT_BPM: f32 = 100.0;
/// How long amplifier and motion can ring on after their input has stopped.
const INSERT_TAIL_SECS: f32 = 0.25;
/// `kill` shuts the whole chain this fast, just behind the voices.
const KILL_SECS: f32 = 0.005;

pub struct TrackSound {
    layers: Vec<Layer>,
    velocity_curve: f32,
    macros: Macros,
    bypass: Bypass,
    leveler: (Switch, Squash),
    dirt: (Switch, Swap<Dirt>),
    amp: (Switch, Swap<Front>, Bands),
    /// The patch's loudness trim. It comes after the amplifier, so it changes nothing else.
    trim: Smooth,
    width: Option<Width>,
    motion: (Switch, Swap<Motion>),
    echo: Echo,
    room: Option<Room>,
    room_amount: f32,
    /// The reverb send.
    space: (Switch, Smooth),
    /// Level of everything: 1 except around a kill.
    gate: f32,
    gate_step: f32,
    closing: bool,
    /// Frames since voices and echo last made a sound.
    quiet: usize,
    insert_tail: usize,
    room_tail: usize,
    /// Nothing sounds, and no knob is on its way.
    resting: bool,
}

struct Layer {
    bank: Box<dyn Bank>,
    input: Option<Box<live::Input>>,
    transpose: f32,
    gains: [Smooth; 2],
}

impl Layer {
    /// Mix the next frames into `l` and `r`.
    fn render_add(&mut self, l: &mut [f32], r: &mut [f32]) {
        let [left, right] = &mut self.gains;
        if left.settled() && right.settled() {
            let (left, right) = (left.now(), right.now());
            self.bank.render_add(l, r, left, right);
            if let Some(input) = &mut self.input {
                input.add_to(l, r, left, right);
            }
            return;
        }
        let ([mut a, mut b], n) = ([[0.0; MAX_BLOCK]; 2], l.len());
        self.bank.render_add(&mut a[..n], &mut b[..n], 1.0, 1.0);
        if let Some(input) = &mut self.input {
            input.add_to(&mut a[..n], &mut b[..n], 1.0, 1.0);
        }
        for ((l, r), (a, b)) in l.iter_mut().zip(r).zip(a.iter().zip(&b)) {
            *l += a * left.tick();
            *r += b * right.tick();
        }
    }
}

/// What the instrument is plugged into.
struct Front {
    kind: AmpKind,
    body: Body,
}

enum Body {
    Desk(Box<Drive>),
    Amp(Box<Amp>),
    Tape(Box<Tape>),
}

impl Front {
    fn new(sample_rate: f32, kind: AmpKind, push: f32) -> Self {
        let body = match Amp::new(sample_rate, kind, push) {
            Some(amp) => Body::Amp(Box::new(amp)),
            None if kind == AmpKind::Tape => Body::Tape(Box::new(Tape::new(sample_rate, push))),
            None => Body::Desk(Box::new(Drive::new(sample_rate, push))),
        };
        Self { kind, body }
    }

    fn set(&mut self, push: f32) {
        match &mut self.body {
            Body::Desk(x) => x.set(push),
            Body::Amp(x) => x.set(push),
            Body::Tape(x) => x.set(push),
        }
    }
}

impl Part for Front {
    fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
        match &mut self.body {
            Body::Desk(x) => x.process(l, r),
            Body::Amp(x) => x.process(l, r),
            Body::Tape(x) => x.process(l, r),
        }
    }

    /// How hard it is pushed is a macro, and those are set separately.
    fn follow(&mut self, other: &Self) -> bool {
        self.kind == other.kind
    }

    fn settle(&mut self) {
        match &mut self.body {
            Body::Desk(x) => x.settle(),
            Body::Amp(x) => x.settle(),
            Body::Tape(x) => x.settle(),
        }
    }

    fn clear(&mut self) {
        match &mut self.body {
            Body::Desk(x) => x.clear(),
            Body::Amp(x) => x.clear(),
            Body::Tape(x) => x.clear(),
        }
    }
}

impl TrackSound {
    /// Allocates; call off the audio thread.
    pub fn new(sample_rate: f32, patch: &Patch) -> Self {
        let or = |x: f32, neutral: f32| if x.is_finite() { x } else { neutral };
        let layers = patch
            .layers
            .iter()
            .take(2)
            .map(|l| {
                let (left, right) = pan_gains(l.pan);
                let level = l.level.clamp(0.0, 1.0);
                Layer {
                    bank: make_bank(sample_rate, &l.voice, patch.play),
                    input: match &l.voice {
                        VoiceParams::Live(p) => Some(Box::new(live::Input::new(sample_rate, p))),
                        _ => None,
                    },
                    transpose: l.transpose as f32,
                    gains: [left, right].map(|x| Smooth::new(sample_rate, 0.01, level * x)),
                }
            })
            .collect();
        let macros = patch.macros.map(unit);
        let (shape, dirt, bypass) = (&patch.shape, &patch.dirt, patch.bypass);
        let trim = 10f32.powf(or(patch.gain_db, 0.0).clamp(-60.0, 24.0) / 20.0);
        let switch = |off: bool| Switch::new(sample_rate, !off);
        let mut sound = Self {
            layers,
            velocity_curve: patch.play.velocity_curve.clamp(0.2, 3.0),
            macros,
            bypass,
            leveler: (
                switch(bypass.leveler),
                Squash::new(sample_rate, or(shape.squash, 0.0)),
            ),
            dirt: (
                switch(bypass.dirt),
                Swap::new(
                    sample_rate,
                    Dirt::new(
                        sample_rate,
                        dirt.kind,
                        or(dirt.amount, 0.5),
                        or(dirt.tone, 0.5),
                    ),
                ),
            ),
            amp: (
                switch(bypass.amp),
                Swap::new(
                    sample_rate,
                    Some(Front::new(sample_rate, shape.amp, macros[DRIVE])),
                ),
                Bands::new(sample_rate, shape),
            ),
            trim: Smooth::new(sample_rate, 0.01, trim),
            width: Width::new(sample_rate, or(shape.width, 0.5)),
            motion: (
                switch(bypass.motion),
                Swap::new(
                    sample_rate,
                    Motion::new(sample_rate, patch.motion, macros[MOTION]),
                ),
            ),
            echo: Echo::new(sample_rate, macros[ECHO], DEFAULT_BPM),
            room: Room::new(sample_rate, or(shape.room, 0.0)),
            room_amount: or(shape.room, 0.0).clamp(0.0, 1.0),
            space: (switch(bypass.space), Smooth::new(sample_rate, 0.04, 0.0)),
            gate: 1.0,
            gate_step: 1.0 / (KILL_SECS * sample_rate),
            closing: false,
            quiet: usize::MAX,
            insert_tail: (INSERT_TAIL_SECS * sample_rate) as usize,
            room_tail: (Room::TAIL_SECS * sample_rate) as usize,
            resting: false,
        };
        sound.press_switches(bypass);
        sound.set_macros(macros);
        sound.settle();
        sound
    }

    /// True if [`retune`](Self::retune) can turn a sound made from `old` into one made from `new`: the
    /// same instruments played the same way, and only the pedalboard, the levels, the macros or the
    /// settings of the audio input differ. Whether the same recordings are loaded is for the caller to
    /// check.
    pub fn can_retune(old: &Patch, new: &Patch) -> bool {
        old.play == new.play
            && old.layers.len() == new.layers.len()
            && old.layers.iter().zip(&new.layers).all(|(a, b)| {
                a.transpose == b.transpose
                    && match (&a.voice, &b.voice) {
                        (VoiceParams::Live(_), VoiceParams::Live(_)) => true,
                        (a, b) => a == b,
                    }
            })
    }

    /// Everything below is safe on the audio thread.
    ///
    /// Take over all of `new` except its voices: pedals, amplifier, effects, levels and macros. Notes
    /// ring on, knobs glide, and switched or exchanged parts fade over within about 10 ms. Echo and
    /// room ring out when they are switched off. `new` is a sound built off the audio thread from the
    /// changed patch; afterwards it holds what is no longer needed and must be disposed of off the
    /// audio thread. Only after [`can_retune`](Self::can_retune).
    ///
    /// The voices of `new` are never used, so whoever knows that this will be called can save the work
    /// and build it with any cheap ones in their place. Its layers must match in number and level.
    pub fn retune(&mut self, new: &mut TrackSound) {
        for (layer, new) in self.layers.iter_mut().zip(&new.layers) {
            for (gain, new) in layer.gains.iter_mut().zip(&new.gains) {
                gain.set(new.target());
            }
            if let (Some(input), Some(new)) = (&mut layer.input, &new.input) {
                input.set(new.params());
            }
        }
        self.leveler.1.set(new.leveler.1.amount());
        self.dirt.1.take(&mut new.dirt.1, self.dirt.0.heard());
        self.amp.1.take(&mut new.amp.1, self.amp.0.heard());
        self.amp.2.follow(&new.amp.2);
        self.motion.1.take(&mut new.motion.1, self.motion.0.heard());
        self.trim.set(new.trim.target());
        match (&mut self.width, &mut new.width) {
            (Some(width), new) => width.set(new.as_ref().map_or(0.5, Width::width)),
            (width @ None, new @ Some(_)) => {
                std::mem::swap(width, new);
                width.iter_mut().for_each(Width::enter);
            }
            (None, None) => {}
        }
        if self.room.is_none() {
            std::mem::swap(&mut self.room, &mut new.room);
            self.room.iter_mut().for_each(Room::enter);
        }
        self.room_amount = new.room_amount;
        self.press_switches(new.bypass);
        self.set_macros(new.macros);
    }

    fn press_switches(&mut self, bypass: Bypass) {
        self.resting = false;
        self.bypass = bypass;
        self.leveler.0.set(!bypass.leveler);
        self.dirt.0.set(!bypass.dirt);
        self.amp.0.set(!bypass.amp);
        self.motion.0.set(!bypass.motion);
        self.echo.switch(!bypass.echo);
        self.space.0.set(!bypass.space);
        if let Some(room) = &mut self.room {
            room.set(self.room_amount, !bypass.space);
        }
    }

    /// True if this sound listens to the audio input ([`VoiceParams::Live`]).
    pub fn wants_input(&self) -> bool {
        self.layers.iter().any(|l| l.input.is_some())
    }

    /// What arrived at the audio input, to be heard in the next [`render`](Self::render), which must
    /// ask for the same number of frames. Call it before every render, silent or not, while
    /// [`wants_input`](Self::wants_input). For a mono input pass the same slice twice.
    /// [`active_voices`](Self::active_voices) counts one more while something gets through the gate.
    pub fn input(&mut self, l: &[f32], r: &[f32]) {
        for input in self.layers.iter_mut().filter_map(|l| l.input.as_mut()) {
            input.hear(l, r);
        }
    }

    /// Macro changes are smoothed.
    pub fn set_macros(&mut self, macros: Macros) {
        self.resting = false;
        for (now, new) in self.macros.iter_mut().zip(macros) {
            if new.is_finite() {
                *now = unit(new);
            }
        }
        let m = &self.macros;
        for layer in &mut self.layers {
            layer.bank.set_macros(m[TONE], m[SUSTAIN]);
        }
        self.amp.1.each(|x| x.set(m[DRIVE]));
        self.motion.1.each(|x| x.set(m[MOTION]));
        self.echo.set(m[ECHO]);
        self.space.1.set(send_level(m[SPACE]));
    }

    pub fn set_macro(&mut self, index: usize, value: f32) {
        if index < MACRO_COUNT {
            let mut macros = self.macros;
            macros[index] = value;
            self.set_macros(macros);
        }
    }

    /// Keeps the echo in time.
    pub fn set_tempo(&mut self, bpm: f32) {
        self.echo.set_tempo(bpm);
    }

    pub fn note_on(&mut self, note: NoteId, key: u8, vel: u8) {
        self.closing = false;
        let vel = (vel.min(127) as f32 / 127.0).powf(self.velocity_curve);
        for layer in &mut self.layers {
            layer.bank.note_on(note, key as f32 + layer.transpose, vel);
        }
    }

    pub fn note_off(&mut self, note: NoteId) {
        self.layers.iter_mut().for_each(|l| l.bank.note_off(note));
    }

    pub fn bend(&mut self, note: NoteId, semis: f32) {
        if semis.is_finite() {
            self.layers
                .iter_mut()
                .for_each(|l| l.bank.bend(note, semis));
        }
    }

    pub fn expression(&mut self, note: NoteId, value: f32) {
        if value.is_finite() {
            self.layers
                .iter_mut()
                .for_each(|l| l.bank.expression(note, value));
        }
    }

    pub fn pedal(&mut self, down: bool) {
        self.layers.iter_mut().for_each(|l| l.bank.pedal(down));
    }

    pub fn release_all(&mut self) {
        self.layers.iter_mut().for_each(|l| l.bank.release_all());
    }

    /// Stop all sound quickly, echo tails included.
    pub fn kill(&mut self) {
        self.layers.iter_mut().for_each(|l| l.bank.kill());
        self.echo.kill();
        self.closing = true;
    }

    pub fn active_voices(&self) -> usize {
        self.layers
            .iter()
            .map(|l| {
                l.bank.active_voices() + l.input.as_ref().is_some_and(|i| i.audible()) as usize
            })
            .sum()
    }

    /// Overwrite `l`/`r` with the dry-plus-inserts signal (before the track fader) and
    /// `send_l`/`send_r` with the reverb send. At most [`MAX_BLOCK`] frames, all slices equal.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32], send_l: &mut [f32], send_r: &mut [f32]) {
        debug_assert!(l.len() <= MAX_BLOCK);
        debug_assert!(l.len() == r.len() && l.len() == send_l.len() && l.len() == send_r.len());
        let mut inputs = self.layers.iter().filter_map(|l| l.input.as_ref());
        if self.gate == 0.0 && inputs.any(|i| i.audible()) {
            // The chain is empty by now. No note will open it again for a guitar at the input.
            self.closing = false;
        }
        l.fill(0.0);
        r.fill(0.0);
        for layer in &mut self.layers {
            layer.render_add(l, r);
        }
        if self.idle(l, r) {
            self.rest(l.len());
            send_l.fill(0.0);
            send_r.fill(0.0);
            return;
        }
        self.resting = false;
        self.pedalboard(l, r);
        if self.closing || self.gate < 1.0 {
            self.pass_gate(l, r);
        }
        send_l.fill(0.0);
        send_r.fill(0.0);
        let (switch, space) = &mut self.space;
        switch.through(send_l, send_r, |send_l, send_r, _| {
            let dry = l.iter().zip(r.iter());
            for ((a, b), (x, y)) in send_l.iter_mut().zip(send_r).zip(dry) {
                let space = space.tick();
                *a = x * space;
                *b = y * space;
            }
        });
    }

    fn pedalboard(&mut self, l: &mut [f32], r: &mut [f32]) {
        let mut pluck = [0.0; MAX_BLOCK];
        let pluck = &mut pluck[..l.len()];
        if self.motion.1.any(Motion::listens) {
            let trim = 0.5 * self.trim.now();
            for (to, (l, r)) in pluck.iter_mut().zip(l.iter().zip(r.iter())) {
                *to = trim * (l + r);
            }
        }

        let (switch, squash) = &mut self.leveler;
        if squash.idle() {
            switch.snap();
        } else {
            switch.through(l, r, |l, r, fresh| {
                if fresh {
                    squash.wake();
                }
                squash.process(l, r);
            });
        }

        let (switch, dirt) = &mut self.dirt;
        if dirt.is_empty() {
            switch.snap();
        } else {
            switch.through(l, r, |l, r, fresh| {
                if fresh {
                    dirt.clear();
                }
                dirt.play(l, r, pluck);
            });
        }

        let (switch, front, bands) = &mut self.amp;
        switch.through(l, r, |l, r, fresh| {
            if fresh {
                front.clear();
                bands.clear();
            }
            front.play(l, r, pluck);
            bands.process(l, r);
        });

        if self.trim.settled() {
            let trim = self.trim.now();
            l.iter_mut().chain(r.iter_mut()).for_each(|x| *x *= trim);
        } else {
            for (l, r) in l.iter_mut().zip(r.iter_mut()) {
                let trim = self.trim.tick();
                *l *= trim;
                *r *= trim;
            }
        }
        if let Some(width) = &mut self.width {
            width.process(l, r);
        }

        let (switch, motion) = &mut self.motion;
        if motion.is_empty() {
            switch.snap();
        } else {
            switch.through(l, r, |l, r, fresh| {
                if fresh {
                    motion.clear();
                }
                motion.play(l, r, pluck);
            });
        }

        self.echo.process(l, r);
        if let Some(room) = &mut self.room {
            room.process(l, r);
        }
    }

    /// Shut the chain after a kill, and open it again as soon as a new note arrives.
    fn pass_gate(&mut self, l: &mut [f32], r: &mut [f32]) {
        let was_open = self.gate > 0.0;
        let step = if self.closing {
            -self.gate_step
        } else {
            self.gate_step
        };
        for (a, b) in l.iter_mut().zip(r) {
            self.gate = (self.gate + step).clamp(0.0, 1.0);
            *a *= self.gate;
            *b *= self.gate;
        }
        if was_open && self.gate == 0.0 {
            self.leveler.1.clear();
            self.dirt.1.clear();
            self.amp.1.clear();
            self.amp.2.clear();
            self.motion.1.clear();
            if let Some(width) = &mut self.width {
                width.clear();
            }
            if let Some(room) = &mut self.room {
                room.clear();
            }
        }
    }

    /// Clean up what the voices made, and tell whether the whole chain has gone quiet.
    fn idle(&mut self, l: &mut [f32], r: &mut [f32]) -> bool {
        // A misbehaving voice must not poison the echo or the shared reverb.
        l.iter_mut().chain(r.iter_mut()).for_each(|x| *x = sane(*x));
        let sounding = loudest(l).max(loudest(r)) > 1e-7 || !self.echo.silent();
        self.quiet = if sounding {
            0
        } else {
            self.quiet.saturating_add(l.len())
        };
        let room = self.room.as_ref().is_some_and(Room::sounds);
        self.quiet > self.insert_tail + if room { self.room_tail } else { 0 }
    }

    /// Cheap stand-in for the effects while nothing sounds. Knobs may jump: nobody can hear it.
    fn rest(&mut self, frames: usize) {
        if !self.resting {
            self.settle();
            self.resting = true;
        }
        self.motion.1.each(|m| m.skip(frames));
    }

    /// Finish every glide and fade at once. Only for use in silence.
    fn settle(&mut self) {
        for layer in &mut self.layers {
            layer.gains.iter_mut().for_each(Smooth::snap);
        }
        for switch in [&mut self.leveler.0, &mut self.dirt.0, &mut self.amp.0] {
            switch.snap();
        }
        self.motion.0.snap();
        self.leveler.1.settle();
        self.dirt.1.settle();
        self.amp.1.settle();
        self.amp.2.settle();
        self.trim.snap();
        if let Some(width) = &mut self.width {
            width.settle();
        }
        self.motion.1.settle();
        self.echo.settle();
        if let Some(room) = &mut self.room {
            room.settle();
        }
        self.space.0.snap();
        self.space.1.snap();
    }
}

fn unit(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Constant-power pan, unity in the centre.
fn pan_gains(pan: f32) -> (f32, f32) {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    (SQRT_2 * angle.cos(), SQRT_2 * angle.sin())
}

/// Space macro to reverb send: gentle at first, as loud as the dry sound at the top.
fn send_level(space: f32) -> f32 {
    space * space.sqrt().sqrt()
}
