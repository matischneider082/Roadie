//! Synthesised drums on General MIDI keys, in four kits.
//!
//! Every hit is built from three kinds of ingredient, mixed by a recipe per drum and kit:
//!
//! * [`Skin`]: a sine whose pitch falls, for kicks, toms and snare shells.
//! * [`Metal`]: a set of ringing partials, for cymbals, sticks and jingles.
//! * [`Hiss`]: filtered noise with its own envelope, for wires, brushes, claps and air.
//!
//! A recipe runs once, on the first block, when the macros are known; the rest is plain playback.
//! Notes ignore note-off and end by themselves. To add a kit, extend the recipes in `impl Kitchen`.
//!
//! A drum head has more than one pitch: its patterns lie at 1.59, 2.14, 2.3 and 2.65 times the
//! lowest, and die the sooner the higher they are. The shell adds short tones of its own. And a kit
//! is one instrument: see [`Kitted`] for the snare wires that buzz under a kick, and the toms that hum
//! along.
//!
//! A closed or pedalled hi-hat silences an open one on the same track. Voices cannot see each other
//! through [`VoiceCore`], so they leave word in [`Choke`].

use super::synth::{flush, or, soft_limit, unit, Rng, Svf, SvfCoef};
use crate::bank::{Body, VoiceCore, VoiceMods};
use crate::body::{Mode, Modes};
use rh_model::{DrumParams, Kit};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_SKINS: usize = 2;
/// Partials are computed `LANES` at a time, which the compiler turns into vector instructions.
const LANES: usize = 8;
const GROUPS: usize = 3;
const MAX_HISSES: usize = 3;

pub struct DrumVoice {
    sr: f32,
    key: i32,
    vel: f32,
    rng: Rng,
    hit: Hit,
    /// Set until the first block.
    fresh: bool,
    /// Frames until the hit has rung out.
    left: usize,
    choke: Choke,
    /// Falls from 1 to 0 when an open hi-hat is closed.
    choke_gain: f32,
    tilt: [f32; 2],
    colour: [Svf; 2],
}

impl VoiceCore for DrumVoice {
    type Params = DrumParams;

    fn body(p: &DrumParams, sr: f32) -> Option<Box<dyn Body>> {
        // A machine has neither wires nor shells.
        match p.kit {
            Kit::Machine => None,
            _ => Some(Box::new(Kitted::new(p, sr))),
        }
    }

    fn new(sr: f32) -> Self {
        Self {
            sr,
            key: 36,
            vel: 0.0,
            rng: Rng::new(1),
            hit: Hit::default(),
            fresh: true,
            left: 0,
            choke: Choke::default(),
            choke_gain: 1.0,
            tilt: [0.0; 2],
            colour: Default::default(),
        }
    }

    fn start(&mut self, p: &DrumParams, key: f32, vel: f32, seed: u32) {
        self.key = or(key, 36.0).round() as i32;
        self.vel = unit(vel).max(0.01);
        self.rng = Rng::new(seed);
        self.fresh = true;
        self.choke_gain = 1.0;
        self.tilt = [0.0; 2];
        self.colour = Default::default();
        self.choke = match Piece::on_key(self.key) {
            Piece::HatClosed | Piece::HatPedal => Choke::close(p),
            Piece::HatOpen => Choke::listen(p),
            _ => Choke::default(),
        };
    }

    /// Drums ring until they are done.
    fn release(&mut self, _p: &DrumParams, _m: &VoiceMods) {}

    fn render(&mut self, p: &DrumParams, m: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
        l.fill(0.0);
        r.fill(0.0);
        let frames = l.len().min(r.len());
        if self.fresh {
            self.fresh = false;
            let mut kitchen = Kitchen::new(p, m, self.vel, self.sr, &mut self.rng);
            kitchen.cook(Piece::on_key(self.key));
            self.hit = kitchen.hit;
            self.left = (self.hit.secs * self.sr) as usize;
        }
        self.hit.add(&mut self.rng, l, r);
        self.finish(p.kit, unit(m.tone), l, r);
        self.fade(p, l, r);
        self.left = self.left.saturating_sub(frames);
        if frames > 0 && !(l[frames - 1].is_finite() && r[frames - 1].is_finite()) {
            l.fill(0.0);
            r.fill(0.0);
            return false;
        }
        self.left > 0 && self.choke_gain > 0.0
    }
}

impl DrumVoice {
    /// The Tone macro as a tilt around 2.5 kHz, then whatever the kit was "recorded" through.
    fn finish(&mut self, kit: Kit, tone: f32, l: &mut [f32], r: &mut [f32]) {
        let ease = 1.0 - (-TAU * 2500.0 / self.sr).exp();
        // Soft strokes are darker as well as quieter.
        let high = (3.0 * (tone - 0.5) + 1.3 * (self.vel - 0.8)).exp2();
        let (drive, ceiling, dust) = match kit {
            Kit::Brushes => (1.0, 10_000.0, 0.0),
            Kit::Studio => (1.0, 12_000.0, 0.0),
            Kit::Vinyl => (2.6, 6_000.0, 0.01),
            Kit::Machine => (1.25, 14_000.0, 0.0),
        };
        let coef = SvfCoef::new(ceiling * (0.45 + 0.6 * self.vel), 0.7, self.sr);
        // Crackle: a dozen specks a second, only while something is playing.
        let odds = 12.0 / self.sr;
        for (a, b) in l.iter_mut().zip(r) {
            let speck = if dust > 0.0 && self.rng.unipolar() < odds {
                dust * self.rng.bipolar()
            } else {
                0.0
            };
            for ((x, low), svf) in [a, b].into_iter().zip(&mut self.tilt).zip(&mut self.colour) {
                *low += (*x - *low) * ease;
                let tilted = *low + (*x - *low) * high;
                *x = svf
                    .tick(&coef, soft_limit(tilted * drive) / drive + speck)
                    .low;
            }
        }
    }

    /// End without a click: at the natural end of the hit, or quickly when choked.
    fn fade(&mut self, p: &DrumParams, l: &mut [f32], r: &mut [f32]) {
        let choked = self.choke.closed(p);
        if !choked && self.left > l.len() + 256 {
            return;
        }
        let step = 1.0 / (0.03 * self.sr);
        for (i, (a, b)) in l.iter_mut().zip(r).enumerate() {
            if choked {
                self.choke_gain = (self.choke_gain - step).max(0.0);
            }
            let end = (self.left.saturating_sub(i) as f32 / 256.0).min(1.0);
            let g = end * self.choke_gain * self.choke_gain;
            *a *= g;
            *b *= g;
        }
    }
}

// ---------------------------------------------------------------- which drum

#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Kick,
    Rim,
    Snare,
    /// Key 40: a brighter snare, or a long sweep with brushes.
    SnareAlt,
    Clap,
    HatClosed,
    HatPedal,
    HatOpen,
    /// Hertz.
    Tom(f32),
    /// Congas and bongos: a smaller, drier skin.
    Hand(f32),
    Crash,
    Ride,
    Bell,
    Tambourine,
    Shaker,
}

impl Piece {
    /// General MIDI, with neighbours filling in for drums the kits do not have, so that every fret
    /// of the guitar plays something.
    fn on_key(key: i32) -> Self {
        match key {
            ..=36 => Self::Kick,
            37 | 75..=77 => Self::Rim,
            38 => Self::Snare,
            40 => Self::SnareAlt,
            39 => Self::Clap,
            42 => Self::HatClosed,
            44 => Self::HatPedal,
            46 => Self::HatOpen,
            41 => Self::Tom(78.0),
            43 => Self::Tom(90.0),
            45 => Self::Tom(106.0),
            47 => Self::Tom(124.0),
            48 => Self::Tom(146.0),
            50 => Self::Tom(170.0),
            49 | 52 | 55 | 57 => Self::Crash,
            51 | 59 => Self::Ride,
            53 | 56 | 67 | 68 | 80 | 81 => Self::Bell,
            54 => Self::Tambourine,
            60 => Self::Hand(330.0),
            61 => Self::Hand(245.0),
            62 | 63 => Self::Hand(225.0),
            64 => Self::Hand(165.0),
            65 | 66 => Self::Hand(200.0),
            58 | 69..=74 | 78 | 79 | 82.. => Self::Shaker,
        }
    }
}

// ---------------------------------------------------------------- recipes

/// Builds a [`Hit`] for one drum from kit, velocity and macros.
struct Kitchen<'a> {
    kit: Kit,
    vel: f32,
    sr: f32,
    /// Pitch factor from `tune`.
    tune: f32,
    /// Ring-time factor from `damp` and the Sustain macro.
    ring: f32,
    rng: &'a mut Rng,
    hit: Hit,
}

impl<'a> Kitchen<'a> {
    fn new(p: &DrumParams, m: &VoiceMods, vel: f32, sr: f32, rng: &'a mut Rng) -> Self {
        // No two strokes land quite alike.
        let human = 1.0 + 0.006 * rng.bipolar();
        Self {
            kit: p.kit,
            vel,
            sr,
            tune: (1.2 * (unit(p.tune) - 0.5)).exp2() * human,
            ring: (2.0 * (0.4 - unit(p.damp)) + 2.0 * (unit(m.sustain) - 0.5)).exp2(),
            rng,
            hit: Hit::default(),
        }
    }

    fn cook(&mut self, piece: Piece) {
        let level = match piece {
            Piece::Kick => self.kick(),
            Piece::Rim => self.rim(),
            Piece::Snare => self.snare(false),
            Piece::SnareAlt => self.snare(true),
            Piece::Clap => self.clap(),
            Piece::HatClosed => self.hat(0.07, 1.0),
            Piece::HatPedal => self.hat(0.09, 0.6),
            Piece::HatOpen => self.hat(0.9, 1.0),
            Piece::Tom(hz) => self.tom(hz),
            Piece::Hand(hz) => self.hand(hz),
            Piece::Crash => self.crash(),
            Piece::Ride => self.ride(),
            Piece::Bell => self.bell(),
            Piece::Tambourine => self.tambourine(),
            Piece::Shaker => self.shaker(),
        };
        // The darker tone of soft strokes already takes some level off the bright instruments.
        let curve = match piece {
            Piece::HatClosed | Piece::HatPedal | Piece::HatOpen => 0.9,
            Piece::Crash | Piece::Ride | Piece::Tambourine | Piece::Shaker => 0.9,
            _ => 1.35,
        };
        self.hit.level = level * self.vel.powf(curve) * (1.0 + 0.05 * self.rng.bipolar());
    }

    // Ingredients. Times are seconds to fall 60 dB; levels are linear.

    fn skin(&mut self, hz: f32, sweep: f32, sweep_ms: f32, ring: f32, level: f32) {
        let (sr, ring) = (self.sr, ring * self.ring);
        self.hit.last(ring);
        if let Some(slot) = self.hit.skins.iter_mut().find(|s| s.env.level == 0.0) {
            *slot = Skin {
                phase: 0.0,
                step: hz * self.tune / sr,
                // Harder strokes stretch the skin more.
                sweep: sweep * (0.55 + 0.6 * self.vel),
                sweep_fall: (-1000.0 / (sweep_ms * sr)).exp(),
                env: Env::new(0.0008, ring, level, sr),
            };
        }
    }

    fn partial(&mut self, hz: f32, ring: f32, level: f32, pan: f32) {
        let (hz, ring) = (hz * self.tune, ring * self.ring);
        if hz < 0.45 * self.sr {
            self.hit.last(ring);
            let phase = self.rng.unipolar();
            self.hit.metal.add(
                hz / self.sr,
                phase,
                (-6.91 / (ring * self.sr)).exp(),
                level,
                pan,
            );
        }
    }

    /// The higher patterns of a head whose lowest is `hz`, each shorter than the one below, and the
    /// first tones of its shell. `level` is that of the second pattern.
    fn head(&mut self, hz: f32, ring: f32, level: f32) {
        // Hitting near the middle favours the round patterns, 1 and 2.3 times the lowest pitch.
        for (ratio, share, secs, pan) in [
            (1.59, 1.0, 0.45, 0.12),
            (2.14, 0.6, 0.34, -0.15),
            (2.3, 0.75, 0.3, 0.05),
            (2.65, 0.4, 0.24, 0.2),
            (2.92, 0.35, 0.2, -0.2),
            (3.6, 0.25, 0.16, 0.1),
        ] {
            let own = 1.0 + 0.3 * self.rng.bipolar();
            // Harder strokes wake the high patterns more.
            let bright = (0.4 + 0.6 * self.vel) * own;
            self.partial(hz * ratio, ring * secs, level * share * bright, pan);
        }
    }

    /// Noise in a `band` around `hz` with sharpness `q`. `width` is stereo: 0 mono ..= 1 fully wide.
    fn hiss(
        &mut self,
        band: Band,
        (hz, q): (f32, f32),
        (attack, ring): (f32, f32),
        level: f32,
        width: f32,
    ) {
        let ring = ring * self.ring;
        self.hit.last(attack + ring);
        if let Some(slot) = self.hit.hisses.iter_mut().find(|h| h.env.level == 0.0) {
            *slot = Hiss {
                band,
                coef: SvfCoef::new(hz, q, self.sr),
                filter: Default::default(),
                env: Env::new(attack, ring, level, self.sr),
                width,
                ..Hiss::default()
            };
        }
    }

    /// Let the noise added last chatter in time with a head at `hz`: wires lift off and slap back.
    fn chatter(&mut self, hz: f32, depth: f32) {
        let step = 2.0 * hz * self.tune / self.sr;
        let last = self.hit.hisses.iter_mut().rev().find(|h| h.env.level > 0.0);
        if let Some(hiss) = last {
            // Keep the snare-wire chatter decay independent of sample rate (~69 ms time constant).
            (hiss.chatter, hiss.step, hiss.chatter_decay) =
                (depth, step, (-1.0 / (0.069 * self.sr)).exp());
        }
    }

    /// Spread `count` partials between two pitches, spaced like a cymbal's: always the same for one
    /// kit, but each stroke excites them a little differently.
    /// `wash` is 0 for clear partials ..= 1 for a dense roar.
    fn cymbal(
        &mut self,
        count: usize,
        (low, high): (f32, f32),
        ring: (f32, f32),
        level: f32,
        wash: f32,
    ) {
        self.hit.metal.shimmer = Shimmer::new(wash, 160.0, low * self.tune, self.sr);
        let mut shape = Rng::new(0x51ED_270B ^ (self.kit as u32 + 1));
        let level = level / (count as f32).sqrt();
        for i in 0..count {
            let at = (i as f32 + 0.5 + 0.42 * shape.bipolar()) / count as f32;
            let hz = low * (high / low).powf(at);
            let strength = level * (0.75 + 0.5 * self.rng.unipolar()) * (0.4 + 0.9 * at);
            let secs = ring.0 * (ring.1 / ring.0).powf(at);
            self.partial(hz, secs, strength, 0.8 * shape.bipolar());
        }
    }

    // Recipes. Each returns the drum's overall level.

    fn kick(&mut self) -> f32 {
        let v = self.vel;
        match self.kit {
            // The felt beater of a jazz kick, with an open front head that answers.
            Kit::Brushes => {
                self.skin(52.0, 0.9, 26.0, 0.42, 1.0);
                self.skin(107.0, 0.4, 20.0, 0.16, 0.3);
                self.head(74.0, 0.34, 0.09);
                self.partial(196.0, 0.09, 0.07, 0.0);
                self.hiss(Band::Low, (420.0 + 600.0 * v, 0.6), (0.001, 0.05), 0.8, 0.0);
            }
            // A pillow inside, a hard beater, a microphone in the hole.
            Kit::Studio => {
                self.skin(56.0, 1.7, 17.0, 0.34, 1.0);
                self.skin(121.0, 0.5, 15.0, 0.12, 0.3);
                self.head(92.0, 0.2, 0.1);
                self.partial(243.0, 0.06, 0.1, 0.0);
                self.hiss(
                    Band::Low,
                    (900.0 + 1800.0 * v, 0.7),
                    (0.0004, 0.022),
                    0.3 + 0.4 * v,
                    0.0,
                );
                self.hiss(Band::Mid, (3100.0, 0.9), (0.0003, 0.011), 0.34 * v * v, 0.0);
            }
            Kit::Vinyl => {
                self.skin(60.0, 2.1, 15.0, 0.28, 1.0);
                self.skin(135.0, 0.6, 14.0, 0.09, 0.33);
                self.head(98.0, 0.16, 0.1);
                self.hiss(Band::Low, (1500.0, 0.7), (0.0004, 0.03), 0.8, 0.0);
            }
            Kit::Machine => {
                self.skin(47.0, 3.6, 11.0, 0.85, 1.0);
                self.hiss(Band::Low, (3500.0, 0.7), (0.0003, 0.008), 0.5 * v, 0.0);
            }
        }
        match self.kit {
            Kit::Studio => 0.265,
            Kit::Brushes => 0.3,
            Kit::Vinyl => 0.42,
            // It rings three times as long as the others, and length is loudness.
            Kit::Machine => 0.25,
        }
    }

    fn rim(&mut self) -> f32 {
        let v = self.vel;
        let (body, stick, ring) = match self.kit {
            Kit::Brushes => (430.0, 1480.0, 0.09),
            Kit::Studio => (510.0, 1720.0, 0.075),
            Kit::Vinyl => (460.0, 1390.0, 0.07),
            Kit::Machine => (820.0, 1790.0, 0.05),
        };
        self.partial(body, ring, 0.6, 0.0);
        self.partial(stick, ring * 0.8, 0.75, 0.05);
        self.partial(stick * 1.53, ring * 0.5, 0.35 * v, -0.05);
        self.partial(stick * 2.41, ring * 0.35, 0.25 * v, 0.0);
        self.hiss(Band::Mid, (3200.0, 0.7), (0.0003, 0.012), 0.8 * v, 0.1);
        0.24
    }

    fn snare(&mut self, alt: bool) -> f32 {
        let v = self.vel;
        match (self.kit, alt) {
            (Kit::Brushes, true) => {
                // A slow circle on the head.
                self.hiss(
                    Band::Mid,
                    (2400.0 + 900.0 * v, 0.55),
                    (0.09, 0.55),
                    0.75,
                    0.6,
                );
                self.hiss(Band::High, (5200.0, 0.6), (0.12, 0.4), 0.3, 0.8);
                return 0.3;
            }
            (Kit::Brushes, false) => {
                self.skin(188.0, 0.25, 18.0, 0.13, 0.4 * v + 0.06);
                self.head(188.0, 0.2, 0.1 * v);
                // The bristles fan out just after the tap.
                self.hiss(
                    Band::Mid,
                    (2100.0 + 1300.0 * v, 0.5),
                    (0.006, 0.2),
                    0.8,
                    0.4,
                );
                self.hiss(Band::High, (4500.0, 0.6), (0.012, 0.13), 0.35, 0.6);
                return 0.38;
            }
            (Kit::Studio, _) => {
                let hz = if alt { 214.0 } else { 186.0 };
                self.skin(hz, 0.35, 12.0, 0.2, 0.55);
                self.head(hz, 0.34, 0.24);
                // The metal shell and its hoop.
                self.partial(hz * 4.9, 0.12, 0.05 + 0.05 * v, 0.15);
                self.partial(hz * 7.3, 0.08, 0.05 * v, -0.15);
                self.hiss(
                    Band::Mid,
                    (2300.0 + 1500.0 * v, 0.45),
                    (0.0008, 0.2 + 0.05 * v),
                    0.85,
                    0.35,
                );
                self.chatter(hz, 0.45);
                self.hiss(Band::High, (5500.0, 0.6), (0.0004, 0.035), 0.6 * v, 0.2);
                // The stick itself.
                self.hiss(Band::Mid, (1150.0, 1.2), (0.0002, 0.009), 0.5 * v, 0.0);
            }
            (Kit::Vinyl, _) => {
                let hz = if alt { 192.0 } else { 164.0 };
                self.skin(hz, 0.45, 14.0, 0.17, 0.75);
                self.head(hz, 0.24, 0.22);
                self.hiss(
                    Band::Mid,
                    (1700.0 + 900.0 * v, 0.5),
                    (0.0006, 0.18),
                    1.3,
                    0.15,
                );
                self.chatter(hz, 0.4);
                return 0.33;
            }
            (Kit::Machine, _) => {
                let hz = if alt { 220.0 } else { 178.0 };
                self.skin(hz, 0.9, 7.0, 0.14, 0.6);
                self.skin(hz * 1.84, 0.4, 7.0, 0.1, 0.35);
                self.hiss(Band::High, (1700.0, 0.7), (0.0004, 0.2), 0.55, 0.1);
                return 0.34;
            }
        }
        0.27
    }

    fn clap(&mut self) -> f32 {
        let (hz, ring) = match self.kit {
            Kit::Brushes => (1000.0, 0.1),
            Kit::Studio => (1250.0, 0.14),
            Kit::Vinyl => (1050.0, 0.12),
            Kit::Machine => (1150.0, 0.22),
        };
        // Several hands, never quite together.
        self.hiss(Band::Mid, (hz, 1.1), (0.0005, ring), 1.0, 0.3);
        self.hiss(Band::Mid, (hz * 2.3, 0.8), (0.0005, ring * 0.6), 0.45, 0.6);
        let gap = 0.0095 + 0.002 * self.rng.unipolar();
        for (hiss, stagger) in self.hit.hisses.iter_mut().zip([1.0, 1.15]) {
            hiss.repeats = 3;
            hiss.gap = (gap * stagger * self.sr) as usize;
            hiss.wait = hiss.gap;
        }
        0.62
    }

    /// `ring` near zero is a closed hat; `edge` is how much stick there is.
    fn hat(&mut self, ring: f32, edge: f32) -> f32 {
        let v = self.vel;
        // Loose hats wash; the drummer's foot is never perfectly still.
        let ring = ring * (0.75 + 0.35 * v) * (1.0 + 0.15 * self.rng.bipolar());
        let (low, high, air, metal, noise) = match self.kit {
            Kit::Brushes => (2600.0, 9000.0, 6200.0, 0.28, 0.6),
            Kit::Studio => (3000.0, 11_000.0, 7200.0, 0.5, 0.6),
            Kit::Vinyl => (2300.0, 7000.0, 5000.0, 0.5, 0.75),
            Kit::Machine => (3400.0, 10_500.0, 8000.0, 0.65, 0.45),
        };
        self.cymbal(12, (low, high), (ring * 0.9, ring * 0.7), metal, 0.7);
        self.hiss(
            Band::High,
            (air - 900.0 * (1.0 - v), 0.7),
            (0.0008, ring),
            noise,
            0.5,
        );
        self.hiss(
            Band::Mid,
            (3900.0, 0.8),
            (0.0003, 0.014),
            0.7 * edge * v,
            0.1,
        );
        self.hit.pan = 0.18;
        let level = match self.kit {
            Kit::Brushes => 0.36,
            Kit::Vinyl => 0.4,
            _ => 0.25,
        };
        if ring > 0.3 {
            level * 0.8
        } else {
            level
        }
    }

    fn tom(&mut self, hz: f32) -> f32 {
        let v = self.vel;
        let (sweep, ring, stick) = match self.kit {
            Kit::Brushes => (0.22, 0.55, 0.12),
            Kit::Studio => (0.4, 0.6, 0.4),
            Kit::Vinyl => (0.45, 0.42, 0.4),
            Kit::Machine => (0.8, 0.55, 0.15),
        };
        self.skin(hz, sweep, 45.0, ring * (100.0 / hz).powf(0.35), 1.0);
        if self.kit == Kit::Machine {
            self.partial(hz * 1.59, ring * 0.3, 0.2, 0.1);
        } else {
            self.head(hz, ring * 0.75, 0.2);
            // The wooden shell answers in short.
            self.partial(hz * 4.3, 0.07, 0.07 * v, 0.0);
        }
        self.hiss(
            Band::Low,
            (700.0 + 1500.0 * v, 0.6),
            (0.0006, 0.04),
            stick,
            0.1,
        );
        // From the drummer's stool: high toms left, floor tom right.
        self.hit.pan = (0.45 - (hz - 78.0) / 105.0).clamp(-0.4, 0.4);
        0.34
    }

    fn hand(&mut self, hz: f32) -> f32 {
        let v = self.vel;
        self.skin(hz, 0.12 + 0.2 * v, 12.0, 0.22, 1.0);
        self.partial(hz * 1.51, 0.08, 0.3, 0.0);
        self.partial(hz * 2.9, 0.035, 0.3 * v, 0.0);
        self.hiss(Band::Mid, (1900.0, 0.6), (0.0004, 0.018), 0.5 * v, 0.1);
        self.hit.pan = if hz > 210.0 { -0.2 } else { -0.05 };
        0.27
    }

    fn crash(&mut self) -> f32 {
        let v = self.vel;
        let (bright, ring) = match self.kit {
            Kit::Brushes => (0.6, 2.0),
            Kit::Studio => (1.0, 2.3),
            Kit::Vinyl => (0.8, 1.3),
            Kit::Machine => (0.9, 1.6),
        };
        self.cymbal(24, (420.0, 9500.0), (ring, ring * 0.5), 0.55, 0.85);
        // The wash blooms a moment after the stick lands: it takes the bronze some hundredths of a
        // second to pass the blow on to its highest patterns.
        self.hiss(
            Band::High,
            (3400.0, 0.6),
            (0.02, ring * 0.55),
            0.55 * bright,
            0.9,
        );
        self.hiss(Band::Mid, (2600.0, 0.5), (0.002, 0.25), 0.5 * v, 0.6);
        self.hit.pan = -0.2;
        if self.kit == Kit::Brushes {
            0.16
        } else {
            0.22
        }
    }

    fn ride(&mut self) -> f32 {
        let v = self.vel;
        let ring = if self.kit == Kit::Vinyl { 0.9 } else { 1.9 };
        self.cymbal(20, (480.0, 8200.0), (ring, ring * 0.45), 0.42, 0.6);
        // The stick's clear ping over the wash.
        self.partial(2950.0, 0.3, 0.14 + 0.1 * v, -0.1);
        self.partial(4120.0, 0.2, 0.12 * v, 0.1);
        self.partial(560.0, 0.9, 0.05, 0.0);
        self.hiss(Band::High, (6000.0, 0.7), (0.001, ring * 0.35), 0.18, 0.8);
        self.hiss(Band::Mid, (4800.0, 0.8), (0.0003, 0.012), 0.5 * v, 0.1);
        self.hit.pan = 0.28;
        0.26
    }

    fn bell(&mut self) -> f32 {
        for (ratio, ring, level) in [
            (1.0, 0.9, 0.7),
            (1.51, 0.7, 0.45),
            (2.67, 0.45, 0.3),
            (4.1, 0.25, 0.15),
        ] {
            self.partial(780.0 * ratio, ring, level, 0.1 * ratio - 0.2);
        }
        self.hiss(
            Band::Mid,
            (5200.0, 0.8),
            (0.0003, 0.012),
            0.4 * self.vel,
            0.1,
        );
        self.hit.pan = 0.25;
        0.2
    }

    fn tambourine(&mut self) -> f32 {
        let ring = if self.kit == Kit::Vinyl { 0.13 } else { 0.2 };
        self.cymbal(10, (5200.0, 11_000.0), (ring, ring * 0.7), 0.5, 0.4);
        self.hiss(Band::High, (7000.0, 0.8), (0.0008, ring * 0.7), 0.7, 0.4);
        self.hit.hisses[0].repeats = 1;
        self.hit.hisses[0].gap = (0.021 * self.sr) as usize;
        self.hit.hisses[0].wait = self.hit.hisses[0].gap;
        self.hit.pan = -0.25;
        match self.kit {
            Kit::Vinyl => 0.6,
            Kit::Brushes => 0.3,
            _ => 0.24,
        }
    }

    fn shaker(&mut self) -> f32 {
        let v = self.vel;
        let slow = 1.0 - 0.5 * v;
        self.hiss(
            Band::Mid,
            (5600.0 + 1500.0 * v, 0.9),
            (0.045 * slow, 0.09),
            1.0,
            0.3,
        );
        self.hiss(Band::High, (8000.0, 0.7), (0.05 * slow, 0.06), 0.35, 0.5);
        self.hit.pan = -0.3;
        if self.kit == Kit::Vinyl {
            0.5
        } else {
            0.32
        }
    }
}

// ---------------------------------------------------------------- playback

/// One drum stroke, ready to play.
#[derive(Clone, Copy, Default)]
struct Hit {
    skins: [Skin; MAX_SKINS],
    metal: Metal,
    hisses: [Hiss; MAX_HISSES],
    level: f32,
    pan: f32,
    /// How long until everything has rung out.
    secs: f32,
}

impl Hit {
    fn last(&mut self, ring: f32) {
        // 1.4 times the 60 dB time is -84 dB.
        self.secs = self.secs.max(0.01 + 1.4 * ring);
    }

    fn add(&mut self, rng: &mut Rng, l: &mut [f32], r: &mut [f32]) {
        let gl = self.level * (1.0 - 0.7 * self.pan.max(0.0));
        let gr = self.level * (1.0 + 0.7 * self.pan.min(0.0));
        self.skins.iter_mut().for_each(|s| s.add(l, r, gl, gr));
        self.metal.add_to(rng, l, r, gl, gr);
        self.hisses
            .iter_mut()
            .for_each(|h| h.add(rng, l, r, gl, gr));
    }
}

/// Rises smoothly to `level`, then falls exponentially.
#[derive(Clone, Copy, Default)]
struct Env {
    level: f32,
    fall: f32,
    rise: f32,
    step: f32,
}

impl Env {
    fn new(attack: f32, ring: f32, level: f32, sr: f32) -> Self {
        Self {
            level,
            fall: (-6.91 / (ring * sr)).exp(),
            rise: 0.0,
            step: 1.0 / (attack * sr).max(1.0),
        }
    }

    #[inline]
    fn tick(&mut self) -> f32 {
        if self.rise < 1.0 {
            self.rise = (self.rise + self.step).min(1.0);
            return self.level * self.rise * self.rise * (3.0 - 2.0 * self.rise);
        }
        self.level *= self.fall;
        self.level
    }

    /// Checked once per block, long before values get small enough to slow the CPU.
    fn silent(&mut self) -> bool {
        if self.level < 1e-6 {
            self.level = 0.0;
        }
        self.level == 0.0
    }
}

#[derive(Clone, Copy, Default)]
struct Skin {
    phase: f32,
    step: f32,
    sweep: f32,
    sweep_fall: f32,
    env: Env,
}

impl Skin {
    fn add(&mut self, l: &mut [f32], r: &mut [f32], gl: f32, gr: f32) {
        if self.env.silent() {
            return;
        }
        for (a, b) in l.iter_mut().zip(r) {
            let x = (TAU * self.phase).sin() * self.env.tick();
            self.phase += self.step * (1.0 + self.sweep);
            self.phase -= self.phase.floor();
            self.sweep *= self.sweep_fall;
            *a += x * gl;
            *b += x * gr;
        }
        if self.sweep < 1e-6 {
            self.sweep = 0.0;
        }
    }
}

type Lanes = [f32; LANES];

/// Up to `LANES * GROUPS` ringing partials, each a decaying rotation.
#[derive(Clone, Copy, Default)]
struct Metal {
    count: usize,
    shimmer: Shimmer,
    groups: [Partials; GROUPS],
}

#[derive(Clone, Copy, Default)]
struct Partials {
    re: Lanes,
    im: Lanes,
    cos: Lanes,
    sin: Lanes,
    left: Lanes,
    right: Lanes,
}

impl Partials {
    /// Advance one sample and add each lane to `left` and `right`.
    #[inline]
    fn tick(&mut self, left: &mut Lanes, right: &mut Lanes) {
        for i in 0..LANES {
            let (re, im) = (self.re[i], self.im[i]);
            self.re[i] = re * self.cos[i] - im * self.sin[i];
            self.im[i] = re * self.sin[i] + im * self.cos[i];
            left[i] += im * self.left[i];
            right[i] += im * self.right[i];
        }
    }

    /// Checked once per block, long before values get small enough to slow the CPU.
    fn rest(&mut self) {
        for i in 0..LANES {
            if self.re[i].abs() + self.im[i].abs() < 1e-6 {
                (self.re[i], self.im[i]) = (0.0, 0.0);
            }
        }
    }
}

impl Metal {
    /// `step` is cycles per frame, `fall` the gain per frame.
    fn add(&mut self, step: f32, phase: f32, fall: f32, level: f32, pan: f32) {
        let (group, i) = (self.count / LANES, self.count % LANES);
        let Some(g) = self.groups.get_mut(group) else {
            return;
        };
        self.count += 1;
        // Start near a zero crossing so the stroke does not click, whichever way it swings.
        let sign = if phase < 0.5 { 1.0 } else { -1.0 };
        let (im, re) = (TAU * 0.06 * phase).sin_cos();
        (g.re[i], g.im[i]) = (re * sign, im * sign);
        let (sin, cos) = (TAU * step).sin_cos();
        (g.cos[i], g.sin[i]) = (cos * fall, sin * fall);
        (g.left[i], g.right[i]) = (level * (1.0 - pan.max(0.0)), level * (1.0 + pan.min(0.0)));
    }

    fn add_to(&mut self, rng: &mut Rng, l: &mut [f32], r: &mut [f32], gl: f32, gr: f32) {
        if self.count == 0 {
            return;
        }
        let groups = &mut self.groups[..self.count.div_ceil(LANES)];
        groups.iter_mut().for_each(Partials::rest);
        for (a, b) in l.iter_mut().zip(r) {
            let (mut left, mut right) = ([0.0; LANES], [0.0; LANES]);
            groups
                .iter_mut()
                .for_each(|g| g.tick(&mut left, &mut right));
            let (left, right) = self
                .shimmer
                .tick(rng, left.iter().sum(), right.iter().sum());
            *a += left * gl;
            *b += right * gr;
        }
    }
}

/// Wobbles the partials with slow noise. Each line widens into a narrow band, so a few dozen of them
/// melt into the wash of a cymbal instead of ringing like a chord.
#[derive(Clone, Copy, Default)]
struct Shimmer {
    depth: f32,
    /// Keeps the widened lines from rumbling below the lowest partial.
    floor: SvfCoef,
    filter: [Svf; 2],
    low: f32,
    ease: f32,
    scale: f32,
}

impl Shimmer {
    fn new(depth: f32, hz: f32, lowest: f32, sr: f32) -> Self {
        let ease = 1.0 - (-TAU * hz / sr).exp();
        // Brings the filtered noise back to unit rms.
        let scale = (3.0 * (2.0 - ease) / ease).sqrt();
        Self {
            depth,
            floor: SvfCoef::new(0.9 * lowest, 0.7, sr),
            filter: Default::default(),
            low: 0.0,
            ease,
            scale,
        }
    }

    #[inline]
    fn tick(&mut self, rng: &mut Rng, left: f32, right: f32) -> (f32, f32) {
        if self.depth == 0.0 {
            return (left, right);
        }
        self.low += (rng.bipolar() - self.low) * self.ease;
        let g = 1.0 - self.depth + self.depth * self.low * self.scale;
        let [l, r] = &mut self.filter;
        (
            l.tick(&self.floor, left * g).high,
            r.tick(&self.floor, right * g).high,
        )
    }
}

#[derive(Clone, Copy, Default)]
enum Band {
    Low,
    #[default]
    Mid,
    High,
}

#[derive(Clone, Copy, Default)]
struct Hiss {
    band: Band,
    coef: SvfCoef,
    filter: [Svf; 2],
    env: Env,
    width: f32,
    /// Extra strokes still to come, frames between them, and frames until the next.
    repeats: u32,
    gap: usize,
    wait: usize,
    /// How much the noise comes and goes with the head under it, 0..1, and how often.
    chatter: f32,
    chatter_decay: f32,
    step: f32,
    phase: f32,
}

impl Hiss {
    fn add(&mut self, rng: &mut Rng, l: &mut [f32], r: &mut [f32], gl: f32, gr: f32) {
        if self.env.silent() {
            return;
        }
        let peak = self.env.level;
        for (a, b) in l.iter_mut().zip(r) {
            let mut e = self.env.tick();
            if self.repeats > 0 {
                // Each early stroke is cut short by the next.
                e *= self.wait as f32 / self.gap.max(1) as f32;
                self.wait = self.wait.saturating_sub(1);
                if self.wait == 0 {
                    self.repeats -= 1;
                    self.wait = self.gap;
                    self.env.level = self.env.level.max(peak);
                    self.env.rise = 0.0;
                }
            }
            if self.chatter > 0.0 {
                self.phase += self.step;
                self.phase -= self.phase.floor();
                // Slaps back quickly, lifts off slowly; settles as the head comes to rest.
                e *= 1.0 + self.chatter * (0.9 - 1.8 * self.phase);
                self.chatter *= self.chatter_decay;
            }
            let centre = rng.bipolar();
            let side = rng.bipolar() * self.width;
            let [fl, fr] = &mut self.filter;
            let (x, y) = (
                fl.tick(&self.coef, centre + side),
                fr.tick(&self.coef, centre - side),
            );
            let (x, y) = match self.band {
                Band::Low => (x.low, y.low),
                Band::Mid => (x.band, y.band),
                Band::High => (x.high, y.high),
            };
            *a += x * e * gl;
            *b += y * e * gr;
        }
    }
}

// ---------------------------------------------------------------- the kit as one instrument

/// What the drums do to each other. The wires under the snare buzz when a kick or a tom shakes them,
/// and the heads of the toms hum along with everything low.
struct Kitted {
    rng: Rng,
    /// The lows that reach the wires, and how strongly they shake.
    low: [f32; 2],
    low_ease: f32,
    shake: f32,
    up: f32,
    down: f32,
    wires: [Svf; 2],
    band: SvfCoef,
    buzz: f32,
    toms: Modes,
    ringing: bool,
}

impl Kitted {
    fn new(p: &DrumParams, sr: f32) -> Self {
        let ease = |secs: f32| 1.0 - (-1.0 / (secs * sr)).exp();
        let tune = (1.2 * (unit(p.tune) - 0.5)).exp2();
        let ring = (2.0 * (0.4 - unit(p.damp))).exp2();
        let toms = [(78.0, 0.55, 0.3), (106.0, 0.5, 0.1), (146.0, 0.42, -0.35)];
        Self {
            rng: Rng::new(0x3A7),
            low: [0.0; 2],
            low_ease: 1.0 - (-TAU * 230.0 / sr).exp(),
            shake: 0.0,
            up: ease(0.002),
            down: ease(0.045 * ring),
            wires: Default::default(),
            band: SvfCoef::new(3_600.0, 0.55, sr),
            // -32 dB below the kick for a snare left on, less for brushes and for a dead old kit.
            buzz: match p.kit {
                Kit::Studio => 0.05,
                Kit::Brushes => 0.035,
                _ => 0.025,
            },
            toms: Modes::new(
                sr,
                toms.map(|(hz, secs, pan)| Mode {
                    hz: hz * tune,
                    secs: secs * ring,
                    gain: 0.05,
                    pan,
                }),
            ),
            ringing: false,
        }
    }
}

impl Body for Kitted {
    fn strike(&mut self, _key: f32, _vel: f32, _seed: u32) {
        self.ringing = true;
    }

    fn process(&mut self, _tone: f32, _sustain: f32, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r) {
            let x = 0.5 * (*a + *b);
            self.low[0] = flush(self.low[0] + (x - self.low[0]) * self.low_ease);
            self.low[1] = flush(self.low[1] + (self.low[0] - self.low[1]) * self.low_ease);
            let push = self.low[1].abs();
            let k = if push > self.shake {
                self.up
            } else {
                self.down
            };
            self.shake = flush(self.shake + (push - self.shake) * k);
            let (centre, side) = (self.rng.bipolar(), 0.4 * self.rng.bipolar());
            let level = self.buzz * self.shake * 6.0;
            let [wl, wr] = &mut self.wires;
            let toms = self.toms.tick(x);
            *a += wl.tick(&self.band, (centre + side) * level).band + toms[0];
            *b += wr.tick(&self.band, (centre - side) * level).band + toms[1];
        }
        self.ringing = self.toms.rest() || self.shake > 1e-5;
    }

    fn silent(&self) -> bool {
        !self.ringing
    }

    fn clear(&mut self) {
        self.low = [0.0; 2];
        self.shake = 0.0;
        self.wires = Default::default();
        self.toms.clear();
        self.ringing = false;
    }
}

// ---------------------------------------------------------------- hi-hat choke

/// How a closing hi-hat reaches the open one ringing in another voice of the same track.
///
/// All voices of a track are handed the same `&DrumParams`, so its address identifies the track.
/// Each entry of a small shared table holds the last address that closed its hats, plus a counter.
/// Two tracks landing on one entry can at worst miss a choke, never cause a wrong one. A single
/// relaxed atomic access, so it is safe on the audio thread.
#[derive(Clone, Copy, Default)]
struct Choke {
    /// Table contents when an open hat began; `None` for every other drum.
    before: Option<u64>,
}

static CLOSED_HATS: [AtomicU64; 128] = [const { AtomicU64::new(0) }; 128];

impl Choke {
    fn entry(p: &DrumParams) -> (&'static AtomicU64, u64) {
        let address = p as *const DrumParams as usize as u64;
        let slot = address.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 57;
        (&CLOSED_HATS[slot as usize], address << 16)
    }

    fn close(p: &DrumParams) -> Self {
        let (entry, tag) = Self::entry(p);
        let count = entry.load(Ordering::Relaxed).wrapping_add(1) & 0xFFFF;
        entry.store(tag | count, Ordering::Relaxed);
        Self::default()
    }

    fn listen(p: &DrumParams) -> Self {
        Self {
            before: Some(Self::entry(p).0.load(Ordering::Relaxed)),
        }
    }

    fn closed(&self, p: &DrumParams) -> bool {
        let Some(before) = self.before else {
            return false;
        };
        let (entry, tag) = Self::entry(p);
        let now = entry.load(Ordering::Relaxed);
        now != before && now & !0xFFFF == tag
    }
}
