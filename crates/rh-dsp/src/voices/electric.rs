//! Electric piano: a struck tine or reed swinging in front of a pickup.
//!
//! The tine is a thin rod joined to a heavy bar tuned to the same note. The two trade energy: the
//! note settles in its first half second, comes back a little, and then rings for a long time. Bent
//! rods have overtones far apart and out of tune, which make the short bell and glint of the attack.
//!
//! The rest of the character comes from the pickup. It senses magnetic flux,
//! `1 / (1 + distance^2)`, and puts out how fast that flux changes. A small swing stays on a nearly
//! straight part of that curve and sounds round; a big swing reaches the bends of the curve and
//! growls. Because the swing shrinks while a note rings, every note mellows by itself.
//!
//! No two keys are quite alike: each has its own fixed small error in tuning, level, pickup distance
//! and bell. A key struck while its tine still moves adds to that movement or works against it. The
//! mechanism itself, heard through the wood it is screwed to, is [`Case`].
//!
//! The pickup creates new harmonics, so that part runs at twice the sample rate and is filtered
//! back down.

use super::grand::{
    flush, pitch_range, ring_scale, rotation, sane, smoothstep, LowPass, Noise, Puff, SILENCE,
};
use crate::bank::{key_hz, Body, VoiceCore, VoiceMods};
use crate::body::{quirk, Blow, Mode, Modes};
use rh_model::ElectricParams;
use std::f32::consts::{PI, TAU};

/// Frames between control updates.
const CHUNK: usize = 8;
/// Peak of the loudest single note.
const LEVEL: f32 = 0.22;
/// Octaves of loudness gained per octave upwards: 0.7 dB. High notes ring for a shorter time, and
/// a melody on top has to stay on top of the chord below it.
const TILT: f32 = 0.12;
const LN_60_DB: f32 = 6.908;
/// The reed's mid-range resonance: centre, width, and how much it thins out what lies below.
const NASAL_HZ: f32 = 1150.0;
const NASAL_WIDTH: f32 = 0.9;
const NASAL_THINNING: f32 = 0.35;
/// Overtones above this are left out.
const TOP_HZ: f32 = 14_000.0;

/// Everything that moves: the tine; the bar it trades energy with; the tine swinging sideways, a
/// fraction of a hertz apart, which gives a held note slow inner movement; its first overtone, also
/// in two planes; the bar's own overtone; and two more of the tine, heard only in the attack.
const MODES: usize = 8;
const TINE: usize = 0;
const BAR: usize = 1;
const SIDEWAYS: usize = 2;
const BELL: usize = 3;
const BELL_SIDEWAYS: usize = 4;
const CLUNK: usize = 5;
const GLINT: usize = 6;
const SPARK: usize = 7;
type Set = [f32; MODES];

/// What the fixed quirks of a key are about.
mod quirks {
    pub const TUNING: u32 = 11;
    pub const TRADE: u32 = 12;
    pub const BELL: u32 = 13;
    pub const BELL_LEVEL: u32 = 14;
    pub const LEVEL: u32 = 15;
    pub const OFFSET: u32 = 16;
    pub const RING: u32 = 17;
}

/// Two-to-one rate reduction with a half-band filter made of two all-pass chains (about 80 dB).
#[derive(Clone, Copy, Default)]
struct Halver {
    x: [[f32; 3]; 2],
    y: [[f32; 3]; 2],
}

impl Halver {
    const COEFS: [[f32; 3]; 2] = [
        [0.060_297_4, 0.412_590_7, 0.772_715_6],
        [0.215_971_45, 0.604_358_6, 0.923_886_1],
    ];

    #[inline]
    fn chain(&mut self, side: usize, mut v: f32) -> f32 {
        for i in 0..3 {
            let out = Self::COEFS[side][i] * (v - self.y[side][i]) + self.x[side][i];
            self.x[side][i] = v;
            self.y[side][i] = out;
            v = out;
        }
        v
    }
    #[inline]
    fn tick(&mut self, older: f32, newer: f32) -> f32 {
        0.5 * (self.chain(0, newer) + self.chain(1, older))
    }
}

/// Turns swing and speed into voltage.
#[derive(Clone, Copy, Default)]
struct Pickup {
    /// How far the tine swings, in units of the pickup's width.
    swing: f32,
    /// Resting distance from the pickup's centre.
    offset: f32,
    /// How close the reed comes to its pickup plate, 0..1.
    reach: f32,
    tine: f32,
    reed: f32,
}

impl Pickup {
    /// `x` is displacement, `v` speed, both 1 for a full swing of the fundamental.
    #[inline]
    fn sense(&self, x: f32, v: f32) -> f32 {
        let d = self.offset + self.swing * x;
        let t = 1.0 + d * d;
        // The gap between reed and plate never closes completely. Both pickups get stronger in the
        // same direction, so blending them never cancels harmonics.
        let gap = (1.0 - self.reach * x).max(0.12);
        v * (self.tine * 2.0 * d / (t * t) + self.reed / (gap * gap))
    }

    /// Set the balance so that a full swing is equally loud whatever the other settings are.
    fn calibrate(&mut self, reed: f32) {
        let loudness = |p: Self| {
            const STEPS: usize = 32;
            let (mut power, mut peak) = (0.0f32, 0.0f32);
            for i in 0..STEPS {
                let (s, c) = (TAU * i as f32 / STEPS as f32).sin_cos();
                let y = p.sense(s, c);
                power += y * y;
                peak = peak.max(y.abs());
            }
            // Between loudness and peak: growling notes stay as loud without using up headroom.
            (0.5 * (2.0 * power / STEPS as f32).sqrt() + 0.5 * peak).max(1e-4)
        };
        let tine = loudness(Self {
            tine: 1.0,
            reed: 0.0,
            ..*self
        });
        let plate = loudness(Self {
            tine: 0.0,
            reed: 1.0,
            ..*self
        });
        self.tine = (1.0 - reed) / tine;
        self.reed = reed / plate;
    }
}

/// What the reed resonance does to a tone at `hz`, so that notes near it can be evened out.
fn nasal_gain(level: f32, hz: f32) -> f32 {
    let u = hz / NASAL_HZ;
    let (re, im) = (1.0 - u * u, NASAL_WIDTH * u);
    let square = re * re + im * im;
    // 1 + level * (im * j - thinning) / (re + im * j)
    let real = 1.0 + level * (im * im - NASAL_THINNING * re) / square;
    let imaginary = level * (im * re + NASAL_THINNING * im) / square;
    (real * real + imaginary * imaginary).sqrt()
}

pub struct ElectricVoice {
    sr: f32,
    sin: Set,
    cos: Set,
    turn_cos: Set,
    turn_sin: Set,
    /// Frequency of each mode relative to the note.
    ratio: Set,
    amp: Set,
    /// Decay per second at Sustain 0.5.
    rate: Set,
    pickup: Pickup,
    halver: Halver,
    tone: LowPass,
    /// Mid-range resonance of the reed's enclosure.
    nasal: (f32, f32),
    nasal_level: f32,
    thump: Puff,
    gain: (f32, f32),
    /// Extra octaves the tone filter opens for this note.
    open: f32,
    age: f32,
    attack: f32,
    /// How far off this key is tuned, as a factor.
    detune: f32,
    /// The fundamental, in hertz, that the oscillators are currently set to.
    tuned: f32,
    seed: u32,
    /// 0 lifted ..= 1 resting on the tine.
    damper: f32,
    released: bool,
    /// Amplitudes, attack included, at the end of the previous chunk.
    now: Set,
    /// What was left of an earlier strike when this one landed.
    from: Set,
}

impl ElectricVoice {
    fn retune(&mut self, f0: f32) {
        if self.tuned != f0 {
            self.tuned = f0;
            let mut angle = [0.0; MODES];
            for (a, ratio) in angle.iter_mut().zip(self.ratio) {
                *a = (TAU * f0 * ratio / (2.0 * self.sr)).min(2.6);
            }
            (self.turn_cos, self.turn_sin) = rotation(&angle);
        }
    }

    /// How much each amplitude shrinks in `secs`.
    fn losses(&self, secs: f32, ring: f32, release: f32) -> Set {
        let damping = self.damper * release;
        self.rate.map(|r| (-secs * (r * ring + damping)).exp())
    }

    /// Advance every decay by one chunk and return the amplitudes to glide to.
    fn decay(&mut self, secs: f32, losses: &Set) -> Set {
        for (amp, loss) in self.amp.iter_mut().zip(losses) {
            *amp = flush(*amp * loss);
        }
        let mut target = self.amp;
        if self.age < self.attack {
            self.age += secs * self.sr;
            let swell = smoothstep(self.age / self.attack);
            for (t, from) in target.iter_mut().zip(self.from) {
                *t = from + (*t - from) * swell;
            }
        }
        target
    }

    /// Render one chunk of the pickup's raw signal.
    #[inline]
    fn swing(&mut self, target: &Set, out: &mut [f32]) {
        let per_step = 0.5 / out.len() as f32;
        let mut step = [0.0; MODES];
        for i in 0..MODES {
            step[i] = (target[i] - self.now[i]) * per_step;
        }
        let (mut s, mut c, mut amp) = (self.sin, self.cos, self.now);
        let mut pair = [0.0; 2];
        for y in out {
            for sample in &mut pair {
                let (mut x, mut v) = ([0.0; MODES], [0.0; MODES]);
                for i in 0..MODES {
                    let next = s[i] * self.turn_cos[i] + c[i] * self.turn_sin[i];
                    c[i] = c[i] * self.turn_cos[i] - s[i] * self.turn_sin[i];
                    s[i] = next;
                    amp[i] += step[i];
                    x[i] = amp[i] * next;
                    v[i] = amp[i] * c[i] * self.ratio[i];
                }
                // Added as a tree, which the processor can do half of at once.
                let sum =
                    |x: &Set| ((x[0] + x[1]) + (x[2] + x[3])) + ((x[4] + x[5]) + (x[6] + x[7]));
                *sample = self.pickup.sense(sum(&x), sum(&v));
            }
            *y = self.halver.tick(pair[0], pair[1]);
        }
        // Pull the oscillators back to unit length so they never drift.
        for i in 0..MODES {
            let fix = 1.5 - 0.5 * (s[i] * s[i] + c[i] * c[i]);
            self.sin[i] = s[i] * fix;
            self.cos[i] = c[i] * fix;
        }
        self.now = *target;
    }

    /// Set the tine up for a strike, as if it had been still.
    fn strike(&mut self, p: &ElectricParams, key: f32, vel: f32, seed: u32) {
        let key = sane(key, 0.0, 127.0);
        let vel = sane(vel, 0.0, 1.0);
        let (felt, reed) = (sane(p.felt, 0.0, 1.0), sane(p.reed, 0.0, 1.0));
        let (bell, bark) = (sane(p.bell, 0.0, 1.0), sane(p.bark, 0.0, 1.0));
        let hard = 1.0 - felt;
        let f0 = key_hz(key);
        let octaves = (key - 57.0) / 12.0;
        let mut vary = Noise::new(seed);

        self.detune = (2.4 / 1200.0 * quirk(key, quirks::TUNING)).exp2();
        // The bar is a fraction of a hertz off, so what it borrows comes back after about a second.
        let trade = quirk(key, quirks::TRADE);
        let trade_hz = (0.4 + 0.45 * trade.abs()).copysign(trade) * (0.35 * octaves).exp2();
        // Overtones of a bar clamped at one end; the tuning spring pulls them down in the treble.
        let bell_ratio = 6.35 - 0.16 * octaves + 0.09 * quirk(key, quirks::BELL);
        self.ratio = [
            1.0,
            1.0 + trade_hz / f0,
            1.0 + (0.42 / f0).min(0.0018),
            bell_ratio,
            bell_ratio * 1.0065,
            2.93,
            17.6 - 0.7 * octaves,
            34.3 - 1.5 * octaves,
        ];
        let strike = (0.3 + 0.7 * vel.powf(1.3)) * (1.0 - 0.62 * felt) * (1.0 - 0.75 * reed);
        let ding = bell * strike * (0.25 * quirk(key, quirks::BELL_LEVEL)).exp2();
        // Overtone levels are what comes out of the pickup, which favours fast movement.
        let overtone = [
            (BELL, 0.5 * ding * (1.0 + 0.12 * vary.next())),
            (BELL_SIDEWAYS, 0.2 * ding * (1.0 + 0.3 * vary.next())),
            (CLUNK, 0.11 * strike),
            (
                GLINT,
                0.3 * ding * (0.2 + 0.8 * vel) * hard * (1.0 + 0.2 * vary.next()),
            ),
            (SPARK, 0.2 * ding * vel * hard * (1.0 + 0.3 * vary.next())),
        ];
        for (i, level) in overtone {
            let ratio = self.ratio[i];
            self.amp[i] = if ratio * f0 < TOP_HZ {
                level / ratio
            } else {
                0.0
            };
        }
        self.amp[SIDEWAYS] = 0.05 + 0.015 * vary.next();
        self.amp[BAR] = 0.1 + 0.2 * hard;
        self.amp[TINE] = 1.0 - self.amp[BAR];

        let own = 1.0 + 0.06 * quirk(key, quirks::RING);
        let secs = sane(p.decay_secs, 0.3, 60.0) * (-octaves * 0.62).exp2() * (1.0 - 0.35 * reed);
        let slow = LN_60_DB / (secs * own);
        let bell_rate = LN_60_DB / (1.4 * (-octaves * 0.8).exp2());
        self.rate = [
            slow,
            3.0 * slow + 1.0,
            slow,
            bell_rate,
            1.3 * bell_rate,
            LN_60_DB / (0.2 * (-octaves * 0.5).exp2()),
            3.4 * bell_rate,
            7.0 * bell_rate,
        ];

        // Bass tines swing much further than treble ones. Even a gentle touch moves them enough to
        // hear the pickup.
        let throw = (-octaves * 0.5).exp2().clamp(0.35, 1.75);
        let push = 0.2 + 0.8 * vel.powf(1.0 + 0.5 * bark);
        let offset = sane(p.offset, 0.0, 1.0) + 0.05 * quirk(key, quirks::OFFSET);
        self.pickup = Pickup {
            swing: ((0.26 + 1.1 * bark) * push * throw * (1.0 - 0.3 * felt)).clamp(0.01, 1.6),
            // At the far end the flux curve is straightest, so the sound is purest.
            offset: 0.04 + 0.52 * offset.clamp(0.0, 1.0).powf(1.35),
            reach: ((0.52 + 0.4 * bark)
                * (0.5 + 0.5 * push)
                * throw.min(1.12)
                * (1.0 - 0.15 * felt))
                .clamp(0.0, 0.82),
            tine: 0.0,
            reed: 0.0,
        };
        self.pickup.calibrate(reed);

        self.nasal_level = 0.75 * reed;
        let tilt = (TILT * (key - 62.0) / 12.0 + 0.11 * quirk(key, quirks::LEVEL)).exp2();
        let loud = LEVEL * tilt * vel.powf(1.2) / nasal_gain(self.nasal_level, f0);
        let pan = ((key - 62.0) / 40.0).clamp(-1.0, 1.0) * 0.08;
        self.gain = (loud * (1.0 - pan), loud * (1.0 + pan));
        self.open = (vel - 0.7) * (1.4 - 0.9 * felt) + (key - 60.0) / 40.0;
        let softness = (1.3 + 6.0 * felt) * (-octaves * 0.3).exp2() * (1.35 - 0.45 * vel);
        self.attack = softness.clamp(1.0, 12.0) * 0.001 * self.sr;
        self.thump.fire(
            self.sr,
            seed,
            0.5 + 0.25 * felt,
            190.0 + 520.0 * hard,
            0.014,
        );
        self.age = 0.0;
        self.tuned = f32::NAN;
        self.seed = seed;
        self.damper = 0.0;
        self.released = false;
    }
}

impl VoiceCore for ElectricVoice {
    type Params = ElectricParams;

    fn body(p: &ElectricParams, sr: f32) -> Option<Box<dyn Body>> {
        Some(Box::new(Case::new(p, sr)))
    }

    fn new(sr: f32) -> Self {
        Self {
            sr,
            sin: [0.0; MODES],
            cos: [1.0; MODES],
            turn_cos: [1.0; MODES],
            turn_sin: [0.0; MODES],
            ratio: [1.0; MODES],
            amp: [0.0; MODES],
            rate: [1.0; MODES],
            pickup: Pickup::default(),
            halver: Halver::default(),
            tone: LowPass::default(),
            nasal: (0.0, 0.0),
            nasal_level: 0.0,
            thump: Puff::new(),
            gain: (0.0, 0.0),
            open: 0.0,
            age: 0.0,
            attack: 1.0,
            detune: 1.0,
            tuned: f32::NAN,
            seed: 1,
            damper: 0.0,
            released: false,
            now: [0.0; MODES],
            from: [0.0; MODES],
        }
    }

    fn start(&mut self, p: &ElectricParams, key: f32, vel: f32, seed: u32) {
        self.sin = [0.0; MODES];
        self.cos = [1.0; MODES];
        self.now = [0.0; MODES];
        self.from = [0.0; MODES];
        self.halver = Halver::default();
        self.tone.clear();
        self.nasal = (0.0, 0.0);
        self.thump.clear();
        self.strike(p, key, vel, seed);
    }

    /// The hammer meets a tine that is already moving. It takes some of that movement away and adds
    /// its own; whether the two add up or cancel depends on where in its swing the tine is caught,
    /// which is why no two quick repeats sound the same.
    fn strike_again(&mut self, p: &ElectricParams, key: f32, vel: f32, seed: u32) -> bool {
        const KEPT: f32 = 0.3;
        let (before, loud) = (self.now, self.gain.0);
        self.strike(p, key, vel, seed);
        let scale = (loud / self.gain.0.max(1e-6)).min(4.0);
        for i in 0..MODES {
            self.now[i] = before[i] * scale;
            let left = KEPT * self.now[i];
            let (x, v) = (left * self.sin[i], left * self.cos[i] + self.amp[i]);
            self.amp[i] = (x * x + v * v).sqrt();
        }
        self.from = self.now;
        true
    }

    fn release(&mut self, _p: &ElectricParams, _m: &VoiceMods) {
        self.released = true;
        // Damper felt landing: only audible in a quiet room. Louder after a louder note.
        self.thump
            .fire(self.sr, self.seed ^ 0x5bd1_e995, 0.06, 500.0, 0.018);
    }

    fn render(&mut self, _p: &ElectricParams, m: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
        let frames = l.len().min(r.len());
        if frames == 0 {
            return true;
        }
        let (from, to) = pitch_range(m);
        let sustain = sane(m.sustain, 0.0, 1.0);
        let ring = 1.0 / ring_scale(sustain);
        // About 80 ms at the shortest, 250 ms at the longest.
        let release = 3.5 / (0.08 + 0.17 * sustain);
        let (from, to) = (from * self.detune, to * self.detune);
        self.tone.set(
            700.0 * (4.6 * sane(m.tone, 0.0, 1.0) + self.open).exp2(),
            self.sr,
        );
        // A state-variable band-pass, mixed in for the reed.
        let g = (PI * NASAL_HZ / self.sr).tan();
        let k = NASAL_WIDTH;
        let norm = 1.0 / (1.0 + g * (g + k));

        let mut raw = [0.0; CHUNK];
        let mut losses = self.losses(CHUNK as f32 / self.sr, ring, release);
        for start in (0..frames).step_by(CHUNK) {
            let n = CHUNK.min(frames - start);
            let middle = (start as f32 + 0.5 * n as f32) / frames as f32;
            self.retune(from + (to - from) * middle);
            let secs = n as f32 / self.sr;
            let landing = self.released && self.damper < 1.0;
            if landing {
                self.damper = (self.damper + secs / 0.02).min(1.0);
            }
            if landing || n < CHUNK {
                losses = self.losses(secs, ring, release);
            }
            let target = self.decay(secs, &losses);
            self.swing(&target, &mut raw[..n]);
            for (i, x) in raw[..n].iter().enumerate() {
                let mut y = *x;
                if self.nasal_level > 0.0 {
                    let v3 = y - self.nasal.1;
                    let band = norm * (self.nasal.0 + g * v3);
                    let low = self.nasal.1 + g * band;
                    self.nasal = (2.0 * band - self.nasal.0, 2.0 * low - self.nasal.1);
                    y += self.nasal_level * (k * band - NASAL_THINNING * low);
                }
                if !self.thump.is_silent() {
                    y += self.thump.tick();
                }
                y = self.tone.tick(y);
                l[start + i] = y * self.gain.0;
                r[start + i] = y * self.gain.1;
            }
        }
        self.thump.settle();
        self.nasal = (flush(self.nasal.0), flush(self.nasal.1));
        // Not `now`, which is still close to zero at the very start of the attack.
        let loudest = self.amp.iter().fold(0.0f32, |m, a| m.max(*a)) * self.gain.0.max(self.gain.1);
        loudest > SILENCE || !self.thump.is_silent()
    }
}

/// The wooden harp and lid the mechanism is screwed to. Every key that lands, every damper and the
/// pedal knock on it. One can hardly hear it in a chord, but a sound without it floats in the air.
struct Case {
    wood: Modes,
    blow: Blow,
    /// Size of a hard blow.
    level: f32,
    /// The felt bar of the dampers, moved by the pedal.
    felt: Puff,
    sr: f32,
    ringing: bool,
}

impl Case {
    fn new(p: &ElectricParams, sr: f32) -> Self {
        // Hertz, seconds, level, side.
        const WOOD: [(f32, f32, f32, f32); 8] = [
            (84.0, 0.17, 1.0, 0.0),
            (131.0, 0.14, 0.85, -0.25),
            (213.0, 0.11, 0.7, 0.3),
            (347.0, 0.08, 0.5, -0.35),
            (560.0, 0.06, 0.36, 0.35),
            (910.0, 0.045, 0.25, -0.15),
            (1_480.0, 0.03, 0.17, 0.25),
            (2_300.0, 0.02, 0.1, -0.3),
        ];
        let modes = WOOD.map(|(hz, secs, gain, pan)| Mode {
            hz,
            secs,
            gain,
            pan,
        });
        Self {
            wood: Modes::struck(sr, modes),
            blow: Blow::new(sr, 0.0009),
            level: LEVEL * (0.045 + 0.02 * (1.0 - sane(p.felt, 0.0, 1.0))),
            felt: Puff::new(),
            sr,
            ringing: false,
        }
    }
}

impl Body for Case {
    fn strike(&mut self, _key: f32, vel: f32, seed: u32) {
        let own = 1.0 + 0.25 * Noise::new(seed).next();
        self.blow.land(self.level * own * vel.powf(1.3));
        self.ringing = true;
    }

    fn lift(&mut self, key: f32) {
        self.blow
            .land(-0.16 * self.level * (1.0 + 0.4 * quirk(key, quirks::LEVEL)));
        self.ringing = true;
    }

    fn pedal(&mut self, down: bool) {
        self.blow.land(if down { 0.3 } else { -0.45 } * self.level);
        self.felt
            .fire(self.sr, 77 + down as u32, 0.03 * LEVEL, 700.0, 0.045);
        self.ringing = true;
    }

    fn process(&mut self, _tone: f32, _sustain: f32, l: &mut [f32], r: &mut [f32]) {
        if !self.ringing {
            return;
        }
        for (a, b) in l.iter_mut().zip(r) {
            let felt = if self.felt.is_silent() {
                0.0
            } else {
                self.felt.tick()
            };
            let [x, y] = self.wood.tick(self.blow.tick());
            *a += x + felt;
            *b += y + felt;
        }
        self.felt.settle();
        let rings = [self.wood.rest(), self.blow.rest(), !self.felt.is_silent()];
        self.ringing = rings.contains(&true);
    }

    fn silent(&self) -> bool {
        !self.ringing
    }

    fn clear(&mut self) {
        self.wood.clear();
        self.blow.clear();
        self.felt.clear();
        self.ringing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halver_keeps_music_and_removes_what_would_alias() {
        let gain = |hz: f64| {
            let mut h = Halver::default();
            let at = |i: usize| (std::f64::consts::TAU * hz * i as f64 / 96000.0).sin() as f32;
            (0..4800)
                .map(|i| h.tick(at(2 * i), at(2 * i + 1)))
                .skip(2400)
                .fold(0.0f32, |m, x| m.max(x.abs()))
        };
        assert!((gain(1000.0) - 1.0).abs() < 0.01);
        assert!((gain(15000.0) - 1.0).abs() < 0.03);
        assert!(gain(30000.0) < 2e-4, "{}", gain(30000.0));
        assert!(gain(43000.0) < 2e-4, "{}", gain(43000.0));
    }

    #[test]
    fn a_full_swing_is_equally_loud_at_every_setting() {
        for (swing, offset, reed) in [
            (0.05, 0.6, 0.0),
            (1.2, 0.1, 0.0),
            (0.6, 0.4, 0.5),
            (0.6, 0.4, 1.0),
        ] {
            let mut p = Pickup {
                swing,
                offset,
                reach: 0.6,
                ..Pickup::default()
            };
            p.calibrate(reed);
            let power: f32 = (0..256)
                .map(|i| {
                    let (s, c) = (TAU * i as f32 / 256.0).sin_cos();
                    p.sense(s, c).powi(2) / 128.0
                })
                .sum();
            assert!(
                (0.7..1.05).contains(&power.sqrt()),
                "{swing} {offset} {reed}: {}",
                power.sqrt()
            );
        }
    }
}
