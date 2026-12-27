//! One track: layered voices, then the pedalboard between an instrument and the listener.
//!
//! ```text
//! voices, audio input -> gate -> leveler -> dirt -> [pre echo + room] -> amp + cab + EQ -> width
//!                     -> motion -> [post echo + room]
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
        amp::Front,
        cab::Cab,
        dirt::Dirt,
        echo::Echo,
        eq::Bands,
        motion::Motion,
        parts::{ease, flush, gain_of, loudest, sane},
        room::Room,
        smooth::Smooth,
        squash::Squash,
        swap::{Swap, Switch},
        width::Width,
    },
    voices::{live, make_bank},
    MAX_BLOCK,
};
use rh_model::{Bypass, Macros, NoteId, Patch, VoiceParams, MACRO_COUNT};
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
    input_gate: InputGate,
    leveler: (Switch, Swap<Squash>),
    dirt: (Switch, Swap<Dirt>),
    amp: (Switch, Swap<Front>, Bands),
    /// Cabinet and microphone stage running inside the amplifier switch after the head.
    cab: Swap<Cab>,
    /// The patch's loudness trim. It comes after the amplifier, so it changes nothing else.
    trim: Smooth,
    width: Option<Width>,
    motion: (Switch, Swap<Motion>),
    /// Pre and post slots let each side fade independently when the routing changes.
    echo: [Swap<Echo>; 2],
    room: [Swap<Box<Room>>; 2],
    bpm: f32,
    shared: bool,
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

/// Linked detector with a 6 dB dead band, separate from the track kill envelope.
struct InputGate {
    threshold: f32,
    peak: f32,
    gain: f32,
    open: bool,
    decay: f32,
    attack: f32,
    release: f32,
}

impl InputGate {
    /// Prepare the logarithmic threshold and time constants outside playback.
    fn new(rate: f32, amount: f32) -> Self {
        // Zero is a true bypass, including quiet pickup noise.
        let amount = unit(amount);
        Self {
            threshold: if amount == 0.0 {
                0.0
            } else {
                gain_of(-80.0 + 60.0 * amount)
            },
            peak: 0.0,
            gain: (amount == 0.0) as u8 as f32,
            open: amount == 0.0,
            decay: 1.0 - ease(rate, 0.020),
            attack: ease(rate, 0.0003),
            release: ease(rate, 0.008),
        }
    }

    /// Reset the latch in silence so the next attack must cross the opening threshold.
    fn clear(&mut self) {
        self.open = self.threshold == 0.0;
        self.gain = self.open as u8 as f32;
        self.peak = 0.0;
    }

    /// Smooth both edges while allowing notes to sustain below the opening threshold.
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.threshold == 0.0 && self.gain == 1.0 {
            return;
        }
        for (a, b) in l.iter_mut().zip(r) {
            self.peak = flush((self.peak * self.decay).max(a.abs()).max(b.abs()));
            self.open = self.peak >= self.threshold * if self.open { 0.5 } else { 1.0 };
            // Snap the last inaudible fraction so disabling the gate restores exact unity.
            let target = self.open as u8 as f32;
            let step = if self.open { self.attack } else { self.release };
            self.gain += (target - self.gain) * step;
            if (target - self.gain).abs() < 1e-5 {
                self.gain = target;
            }
            *a *= self.gain;
            *b *= self.gain;
        }
    }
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
        // Reserve only the selected route, leaving the opposite slot free for seamless swaps.
        let macros = patch.macros.map(unit);
        let (shape, dirt, bypass) = (&patch.shape, &patch.dirt, patch.bypass);
        let trim = 10f32.powf(or(patch.gain_db, 0.0).clamp(-60.0, 24.0) / 20.0);
        let switch = |off: bool| Switch::new(sample_rate, !off);
        let room_amount = unit(shape.room);
        let mut sound = Self {
            layers,
            velocity_curve: patch.play.velocity_curve.clamp(0.2, 3.0),
            macros,
            bypass,
            input_gate: InputGate::new(sample_rate, shape.gate),
            leveler: (
                switch(bypass.leveler),
                Swap::new(
                    sample_rate,
                    Some(Squash::with_kind(
                        sample_rate,
                        unit(shape.squash),
                        shape.comp,
                    )),
                ),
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
                    Some(Front::with_mod(
                        sample_rate,
                        shape.amp,
                        macros[DRIVE],
                        shape.amp_mod,
                    )),
                ),
                Bands::new(sample_rate, shape),
            ),
            cab: Swap::new(
                sample_rate,
                Cab::new(sample_rate, shape.amp, shape.cab, shape.mic, macros[DRIVE]),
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
            echo: [true, false].map(|pre| {
                Swap::new(
                    sample_rate,
                    (shape.pre_echo == pre).then(|| {
                        Echo::with_kind(sample_rate, macros[ECHO], DEFAULT_BPM, shape.echo_kind)
                    }),
                )
            }),
            room: [true, false].map(|pre| {
                Swap::new(
                    sample_rate,
                    if shape.pre_echo == pre {
                        Room::with_kind(sample_rate, room_amount, shape.space_kind, pre)
                            .map(Box::new)
                    } else {
                        None
                    },
                )
            }),
            room_amount,
            bpm: DEFAULT_BPM,
            shared: !shape.pre_echo && shape.space_kind == rh_model::SpaceKind::Studio,
            space: (switch(bypass.space), Smooth::new(sample_rate, 0.04, 0.0)),
            gate: 1.0,
            gate_step: 1.0 / (KILL_SECS * sample_rate),
            closing: false,
            quiet: usize::MAX,
            insert_tail: (INSERT_TAIL_SECS * sample_rate) as usize,
            room_tail: (Room::tail_secs(shape.space_kind, shape.pre_echo) * sample_rate) as usize,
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
        // Start detection at the opening threshold after bypass, preserving the live gain ramp.
        if self.input_gate.threshold == 0.0 {
            self.input_gate.open = false;
            self.input_gate.peak = 0.0;
        }
        self.input_gate.threshold = new.input_gate.threshold;
        self.leveler
            .1
            .take(&mut new.leveler.1, self.leveler.0.heard());
        self.dirt.1.take(&mut new.dirt.1, self.dirt.0.heard());
        let amp_heard = self.amp.0.heard();
        // Capture current front drive before swapping so a newly selected cab starts on the same ramp.
        let mut front_drive = None;
        if amp_heard {
            self.amp.1.each(|f| {
                if front_drive.is_none() {
                    front_drive = Some(f.current_drive());
                }
            });
        }
        if let Some(drive) = front_drive {
            new.cab.each(|c| c.start_drive_at(drive));
        }
        self.amp.1.take(&mut new.amp.1, amp_heard);
        self.cab.take(&mut new.cab, amp_heard);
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
        // Exchange prepared storage so neither route allocates or frees on the audio thread.
        new.set_tempo(self.bpm);
        for i in 0..2 {
            self.echo[i].take(&mut new.echo[i], true);
            self.room[i].take(&mut new.room[i], true);
        }
        self.shared = new.shared;
        self.room_tail = new.room_tail;
        self.room_amount = new.room_amount;
        self.press_switches(new.bypass);
        self.set_macros(new.macros);
    }

    /// Update the switch targets together so delayed returns retain their tails.
    fn press_switches(&mut self, bypass: Bypass) {
        self.resting = false;
        self.bypass = bypass;
        self.leveler.0.set(!bypass.leveler);
        self.dirt.0.set(!bypass.dirt);
        self.amp.0.set(!bypass.amp);
        self.motion.0.set(!bypass.motion);
        for echo in &mut self.echo {
            echo.each(|e| e.switch(!bypass.echo));
        }
        self.space.0.set(!bypass.space);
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
        self.cab.each(|x| x.set(m[DRIVE]));
        self.motion.1.each(|x| x.set(m[MOTION]));
        for echo in &mut self.echo {
            echo.each(|e| e.set(m[ECHO]));
        }
        for room in &mut self.room {
            room.each(|r| r.space(m[SPACE], self.room_amount, !self.bypass.space));
        }
        self.space.1.set(if self.shared {
            send_level(m[SPACE])
        } else {
            0.0
        });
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
        if bpm.is_finite() && bpm > 0.0 {
            self.bpm = bpm;
            for echo in &mut self.echo {
                echo.each(|e| e.set_tempo(bpm));
            }
        }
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
        for echo in &mut self.echo {
            echo.each(Echo::kill);
        }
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

    /// Run the selected route and any fading predecessor without interrupting the voices.
    fn pedalboard(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.input_gate.process(l, r);
        // Save the hand envelope before gain changes for the wah detector.
        let mut pluck = [0.0; MAX_BLOCK];
        let pluck = &mut pluck[..l.len()];
        if self.motion.1.any(Motion::listens) {
            let trim = 0.5 * self.trim.now();
            for (to, (l, r)) in pluck.iter_mut().zip(l.iter().zip(r.iter())) {
                *to = trim * (l + r);
            }
        }

        let (switch, squash) = &mut self.leveler;
        switch.through(l, r, |l, r, fresh| {
            if fresh {
                squash.each(Squash::wake);
            }
            squash.play(l, r, pluck);
        });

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

        self.echo[0].play(l, r, pluck);
        self.room[0].play(l, r, pluck);

        // Keep the chosen cabinet and tone bands inside the amp footswitch.
        let (switch, front, bands) = &mut self.amp;
        let cab = &mut self.cab;
        switch.through(l, r, |l, r, fresh| {
            if fresh {
                front.clear();
                cab.clear();
                bands.clear();
            }
            front.play(l, r, pluck);
            cab.play(l, r, pluck);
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

        self.echo[1].play(l, r, pluck);
        self.room[1].play(l, r, pluck);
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
            self.cab.clear();
            self.amp.2.clear();
            self.motion.1.clear();
            if let Some(width) = &mut self.width {
                width.clear();
            }
            self.input_gate.clear();
            self.room.iter_mut().for_each(Swap::clear);
            self.echo.iter_mut().for_each(Swap::clear);
        }
    }

    /// Clean up what the voices made, and tell whether the whole chain has gone quiet.
    fn idle(&mut self, l: &mut [f32], r: &mut [f32]) -> bool {
        // A misbehaving voice must not poison the echo or the shared reverb.
        l.iter_mut().chain(r.iter_mut()).for_each(|x| *x = sane(*x));
        let sounding = loudest(l).max(loudest(r)) > 1e-7
            || self.echo.iter().any(|slot| slot.any(|e| !e.silent()));
        self.quiet = if sounding {
            0
        } else {
            self.quiet.saturating_add(l.len())
        };
        // Allow local tanks to drain even after both delays have gone quiet.
        let room = self.room.iter().any(|slot| slot.any(|r| r.sounds()));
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
        self.cab.settle();
        self.amp.2.settle();
        self.trim.snap();
        if let Some(width) = &mut self.width {
            width.settle();
        }
        self.motion.1.settle();
        self.input_gate.clear();
        self.echo.iter_mut().for_each(Swap::settle);
        self.room.iter_mut().for_each(Swap::settle);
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
