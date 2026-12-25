//! Amplifier and loudspeaker, between the voices and the tone bands.
//!
//! ```text
//! tone stack -> (boost) -> first valve -> coupling -> power valves <- sagging supply
//!            -> (gate) -> cone -> cabinet curve -> edges of the cabinet -> make-up
//! ```
//!
//! What makes an amplifier sound alive is that it reacts. The first valve leans to one side, which
//! adds the octave, and leans further the harder it is played. The power supply gives way under a
//! loud chord and recovers slowly, so notes bloom. The cone stiffens at the end of its travel and
//! holds the bass together. The Drive macro sets how hard all of this is pushed, and the loudness
//! is matched, so turning it adds colour rather than volume.
//!
//! The loud ones ([`CHIME`], [`STACK`], [`MODERN`]) have one more valve ahead of the others, a
//! [`Boost`]. It gives them more gain than two stages can without turning to mud, because lows are
//! held back and fizz is rounded off in between. All that gain makes harmonics far beyond hearing, so
//! their valves run at four times the sample rate instead of twice.
//!
//! The cabinet curves are drawn after published responses of the loudspeakers in question: the
//! resonance of the cone, a dip where front and back meet, the uneven peaks where the paper breaks
//! up, and the steep fall above. See [`Voicing`] for the numbers.

use super::eq::{Curve, Eq};
use super::parts::{
    between_steps, eases, firm, flush, gain_of, loudest, soft, Eases, Edge, Gate, Glide, Line,
    OnePole, Quad, Twice, PART,
};
use super::smooth::Smooth;
use rh_model::AmpKind;

/// Everything that sets one amplifier apart from another.
struct Voicing {
    /// Tone controls ahead of the valves.
    front: &'static [Eq],
    /// One more valve before the first.
    boost: Option<Boost>,
    /// Gain into the first valve at Drive 0 and 1, in decibels.
    gain: [f32; 2],
    /// How far off centre the first valve idles, and how much further loud playing pushes it.
    lean: f32,
    drift: f32,
    /// Lows below this do not reach the power valves.
    coupling_hz: f32,
    /// Gain into the power valves at Drive 0 and 1, in decibels.
    power: [f32; 2],
    /// Share of its headroom the supply loses under a loud chord.
    sag: f32,
    /// Seconds it takes to recover.
    bounce: f32,
    /// How much the cone holds back loud lows.
    cone: f32,
    speaker: &'static [Eq],
    /// Second arrivals from the edges of the cabinet and the floor: ms to the left and to the right
    /// microphone, and level.
    edges: &'static [(f32, f32, f32)],
    /// Decibels that keep the loudness, for evenly spaced Drive settings. Measured; the tests print a
    /// new row when something above has changed.
    level: [f32; STEPS],
}

const STEPS: usize = 9;
/// The loud ones lose the very top on the way to the power valves. A corner that is sharp already
/// would otherwise be sharpened once more, too quickly for any sample rate.
const ROUND_HZ: f32 = 8_500.0;

/// What a loud amplifier has ahead of the first valve.
struct Boost {
    /// Gain at Drive 0 and 1, in decibels.
    gain: [f32; 2],
    lean: f32,
    /// What it passes on: lows below the first and fizz above the second stay behind.
    keeps: (f32, f32),
    /// How firmly it closes on damped notes at Drive 1. See [`Gate`].
    tight: f32,
}

/// Four twelve-inch speakers in a closed box under a stage piano, driven by transistors.
/// dB: 60 Hz 0, 100 +3, 400 -3, 1 k 0, 2.2 k +4, 4 k 0, 5 k -3, 8 k -15, 10 k -25.
const SUITCASE: Voicing = Voicing {
    front: &[Eq::LowShelf(140.0, 1.5), Eq::HighShelf(2_600.0, 1.5)],
    boost: None,
    gain: [0.0, 21.0],
    lean: 0.2,
    drift: 0.22,
    coupling_hz: 32.0,
    power: [-6.0, 5.0],
    sag: 0.22,
    bounce: 0.16,
    cone: 0.55,
    speaker: &[
        Eq::LowCut(56.0, 0.85),
        Eq::Bell(98.0, 1.2, 3.0),
        Eq::Bell(390.0, 0.9, -2.8),
        Eq::Bell(820.0, 3.5, 1.2),
        Eq::Bell(1_180.0, 4.0, -1.6),
        Eq::Bell(2_150.0, 1.3, 3.2),
        Eq::Bell(3_050.0, 4.5, 1.8),
        Eq::Bell(3_700.0, 5.0, -2.0),
        Eq::HighCut(4_700.0, 0.85),
        Eq::HighCut(6_200.0, 0.7),
    ],
    edges: &[(0.62, 0.71, -0.13), (1.37, 1.21, 0.09), (2.9, 3.3, 0.07)],
    level: [8.7, 4.9, 1.2, -2.4, -5.7, -8.5, -10.9, -12.8, -14.2],
};

/// One twelve-inch speaker in a small open box, tubes all the way.
/// dB: 60 Hz -6.5, 110 +0.5, 420 -4, 1 k 0, 2.4 k +3, 3.4 k +3.5, 5 k -4, 8 k -22, 10 k -29.
const TWEED: Voicing = Voicing {
    front: &[Eq::Bell(750.0, 0.6, 2.0)],
    boost: None,
    gain: [1.0, 29.0],
    lean: 0.3,
    drift: 0.6,
    coupling_hz: 58.0,
    power: [-3.0, 9.0],
    sag: 0.42,
    bounce: 0.16,
    cone: 0.4,
    speaker: &[
        Eq::LowCut(74.0, 1.15),
        Eq::Bell(112.0, 1.1, 3.6),
        Eq::Bell(420.0, 1.0, -2.6),
        Eq::Bell(640.0, 5.0, 1.5),
        Eq::Bell(870.0, 5.0, -2.0),
        Eq::Bell(1_550.0, 2.5, 1.5),
        Eq::Bell(1_920.0, 6.0, -2.2),
        Eq::Bell(2_450.0, 1.4, 5.0),
        Eq::Bell(3_400.0, 3.5, 2.8),
        Eq::HighCut(4_800.0, 1.0),
        Eq::HighCut(6_100.0, 0.75),
        Eq::Bell(7_200.0, 3.0, -6.0),
    ],
    edges: &[(0.48, 0.55, -0.16), (0.97, 0.83, 0.12), (2.3, 2.7, 0.1)],
    level: [6.6, 2.0, -2.2, -5.9, -8.8, -11.0, -12.7, -14.1, -15.1],
};

/// Two twelve-inch speakers in a big open box, with power to spare.
/// dB: 60 Hz -4, 120 +1.5, 450 -5.5, 1 k 0, 2.8 k +5.5, 4.2 k +5.5, 6 k -2, 8 k -9, 10 k -17.
const CLEAN: Voicing = Voicing {
    front: &[Eq::Bell(480.0, 0.6, -3.0), Eq::HighShelf(3_000.0, 1.0)],
    boost: None,
    gain: [-4.0, 19.0],
    lean: 0.14,
    drift: 0.15,
    coupling_hz: 45.0,
    power: [-9.0, 5.0],
    sag: 0.16,
    bounce: 0.16,
    cone: 0.3,
    speaker: &[
        Eq::LowCut(72.0, 0.85),
        Eq::Bell(118.0, 1.3, 2.0),
        Eq::Bell(450.0, 0.8, -3.0),
        Eq::Bell(930.0, 3.0, -1.5),
        Eq::Bell(1_320.0, 5.0, 1.4),
        Eq::Bell(2_050.0, 5.0, -1.5),
        Eq::Bell(2_800.0, 1.1, 3.0),
        Eq::Bell(4_250.0, 3.0, 2.0),
        Eq::Bell(5_300.0, 5.0, -2.0),
        Eq::HighCut(5_300.0, 0.85),
        Eq::HighCut(7_000.0, 0.7),
    ],
    edges: &[(0.55, 0.66, -0.13), (1.12, 0.94, 0.1), (3.1, 2.6, 0.08)],
    level: [15.5, 11.0, 6.5, 2.1, -2.2, -6.1, -9.5, -12.3, -14.3],
};

/// Two bright twelve-inch speakers in an open box, power valves that never rest. They run hot, so a
/// loud chord is squeezed and springs back at once: the jangle.
/// dB: 60 Hz -10, 110 +1.5, 400 -3, 1 k 0, 2.5 k +7, 3.5 k +5.5, 4.6 k +8, 7 k -2.5, 10 k -17.
const CHIME: Voicing = Voicing {
    front: &[Eq::LowCut(70.0, 0.7), Eq::HighShelf(1_900.0, 4.0)],
    boost: Some(Boost {
        gain: [0.0, 14.0],
        lean: 0.22,
        keeps: (70.0, 9_500.0),
        tight: 0.0,
    }),
    gain: [-3.0, 22.0],
    lean: 0.28,
    drift: 0.4,
    coupling_hz: 60.0,
    power: [-4.0, 10.0],
    sag: 0.45,
    bounce: 0.09,
    cone: 0.3,
    speaker: &[
        Eq::LowCut(68.0, 0.9),
        Eq::LowShelf(170.0, 3.0),
        Eq::Bell(108.0, 1.3, 2.0),
        Eq::Bell(420.0, 0.8, -3.0),
        Eq::Bell(800.0, 4.0, 1.2),
        Eq::Bell(1_250.0, 4.0, -1.2),
        Eq::Bell(2_450.0, 1.3, 4.0),
        Eq::Bell(3_350.0, 5.0, -2.0),
        Eq::Bell(4_600.0, 2.5, 4.0),
        Eq::HighCut(5_600.0, 0.95),
        Eq::HighCut(7_400.0, 0.75),
    ],
    edges: &[(0.52, 0.61, -0.14), (1.06, 0.9, 0.11), (2.7, 3.0, 0.08)],
    level: [10.4, 4.1, -1.8, -6.8, -10.6, -13.0, -14.4, -15.1, -15.5],
};

/// Four twelve-inch speakers in a big closed box, a loud head that likes its mids. Every stage gives
/// in a little, which is what lets a note sing.
/// dB: 60 Hz -15, 110 +0.5, 300 -2.5, 700 +0.5, 1 k 0, 2.5 k +4, 3 k +4.5, 4 k -1, 6 k -12, 8 k -26.
const STACK: Voicing = Voicing {
    front: &[
        Eq::LowCut(70.0, 0.7),
        Eq::Bell(720.0, 0.6, 3.5),
        Eq::HighShelf(2_400.0, 3.0),
    ],
    boost: Some(Boost {
        gain: [0.0, 24.0],
        lean: 0.25,
        keeps: (120.0, 6_500.0),
        tight: 0.0,
    }),
    gain: [-1.0, 23.0],
    lean: 0.2,
    drift: 0.35,
    coupling_hz: 90.0,
    power: [-3.0, 9.0],
    sag: 0.3,
    bounce: 0.2,
    cone: 0.45,
    speaker: &[
        Eq::LowCut(68.0, 1.0),
        Eq::LowShelf(200.0, 6.0),
        Eq::Bell(115.0, 1.4, 3.5),
        Eq::Bell(380.0, 1.0, -2.0),
        Eq::Bell(620.0, 2.0, 1.0),
        Eq::Bell(1_350.0, 4.0, -1.5),
        Eq::Bell(2_150.0, 2.5, 2.5),
        Eq::Bell(2_950.0, 2.0, 4.5),
        Eq::Bell(3_700.0, 5.0, -2.0),
        Eq::HighCut(4_300.0, 1.0),
        Eq::HighCut(5_600.0, 0.8),
        Eq::Bell(7_500.0, 2.5, -5.0),
    ],
    edges: &[(0.66, 0.74, -0.15), (1.31, 1.17, 0.11), (3.2, 2.8, 0.09)],
    level: [9.6, 2.6, -3.6, -8.3, -11.4, -13.1, -14.0, -14.3, -14.5],
};

/// The same size of box with stiffer speakers and a supply that does not budge. Lows are cut before
/// the gain and given back after it, so they stay tight; the scoop also comes after.
/// dB: 60 Hz -12, 110 +4.5, 200 +1.5, 450 -5.5, 1 k 0, 1.6 k +2.5, 2.5 k +5, 4 k +5, 6 k -9, 8 k -24.
const MODERN: Voicing = Voicing {
    front: &[
        Eq::LowCut(110.0, 0.75),
        Eq::Bell(900.0, 0.6, 4.0),
        Eq::HighShelf(2_800.0, 2.0),
    ],
    boost: Some(Boost {
        gain: [0.0, 32.0],
        lean: 0.18,
        keeps: (190.0, 5_500.0),
        tight: 1.0,
    }),
    gain: [-3.0, 25.0],
    lean: 0.12,
    drift: 0.12,
    coupling_hz: 70.0,
    power: [-6.0, 5.0],
    sag: 0.08,
    bounce: 0.06,
    cone: 0.25,
    speaker: &[
        Eq::LowCut(55.0, 1.1),
        Eq::LowShelf(230.0, 10.0),
        Eq::Bell(92.0, 1.1, 7.0),
        Eq::Bell(480.0, 0.7, -7.0),
        Eq::Bell(760.0, 4.0, 1.0),
        Eq::Bell(1_750.0, 3.0, 1.5),
        Eq::Bell(2_700.0, 1.6, 4.5),
        Eq::Bell(3_300.0, 5.0, -1.5),
        Eq::Bell(4_000.0, 2.5, 4.0),
        Eq::HighCut(4_700.0, 1.0),
        Eq::HighCut(5_700.0, 0.85),
        Eq::Bell(7_600.0, 2.5, -5.0),
    ],
    edges: &[(0.61, 0.7, -0.11), (1.24, 1.1, 0.08), (3.0, 3.4, 0.06)],
    level: [19.8, 11.3, 3.4, -3.0, -7.3, -9.7, -10.9, -11.6, -11.9],
};

/// Four ten-inch speakers in a closed box.
/// dB: 40 Hz -1, 85 +3, 420 -4, 1.4 k +1, 1.7 k +2, 2.7 k +1, 4.2 k -6, 6 k -16, 8 k -28.
const BASS: Voicing = Voicing {
    front: &[Eq::LowShelf(90.0, 1.5), Eq::Bell(520.0, 0.8, -1.5)],
    boost: None,
    gain: [-3.0, 24.0],
    lean: 0.2,
    drift: 0.25,
    coupling_hz: 28.0,
    power: [-6.0, 7.0],
    sag: 0.25,
    bounce: 0.16,
    cone: 0.75,
    speaker: &[
        Eq::LowCut(40.0, 0.9),
        Eq::Bell(86.0, 1.0, 2.6),
        Eq::Bell(480.0, 0.8, -3.6),
        Eq::Bell(850.0, 4.0, 1.4),
        Eq::Bell(1_400.0, 1.6, 2.8),
        Eq::Bell(2_050.0, 4.5, -2.2),
        Eq::Bell(2_700.0, 4.0, 2.0),
        Eq::HighCut(3_400.0, 0.9),
        Eq::HighCut(4_300.0, 0.7),
    ],
    edges: &[(0.71, 0.71, -0.12), (1.64, 1.64, 0.08)],
    level: [9.4, 4.6, 0.0, -4.3, -8.1, -11.0, -13.1, -14.5, -15.4],
};

/// A two-inch paper cone in a plastic box.
/// dB: 120 Hz -31, 200 -12, 620 +7, 950 0, 1.7 k +12, 2.2 k +7, 2.8 k +9, 4.2 k -1, 6 k -11, 8 k -24.
const RADIO: Voicing = Voicing {
    front: &[Eq::LowCut(240.0, 0.7)],
    boost: None,
    gain: [2.0, 25.0],
    lean: 0.12,
    drift: 0.3,
    coupling_hz: 160.0,
    power: [0.0, 9.0],
    sag: 0.35,
    bounce: 0.16,
    cone: 0.2,
    speaker: &[
        Eq::LowCut(330.0, 1.1),
        Eq::Bell(620.0, 3.0, 5.0),
        Eq::Bell(950.0, 3.0, -4.5),
        Eq::Bell(1_700.0, 2.5, 6.0),
        Eq::Bell(2_300.0, 5.0, -4.0),
        Eq::Bell(2_900.0, 5.0, 4.0),
        Eq::HighCut(3_600.0, 1.0),
        Eq::HighCut(4_300.0, 0.8),
    ],
    edges: &[(0.21, 0.21, -0.3), (0.43, 0.43, 0.2)],
    level: [1.1, -2.6, -6.1, -9.2, -11.8, -13.8, -15.3, -16.5, -17.3],
};

fn voicing(kind: AmpKind) -> Option<&'static Voicing> {
    match kind {
        AmpKind::Suitcase => Some(&SUITCASE),
        AmpKind::Tweed => Some(&TWEED),
        AmpKind::Clean => Some(&CLEAN),
        AmpKind::Chime => Some(&CHIME),
        AmpKind::Stack => Some(&STACK),
        AmpKind::Modern => Some(&MODERN),
        AmpKind::Bass => Some(&BASS),
        AmpKind::Radio => Some(&RADIO),
        AmpKind::None | AmpKind::Tape => None,
    }
}

const MAX_EDGES: usize = 3;

/// The curves of the three valves at rest.
fn hits(v: &Voicing) -> [Edge; 3] {
    let boost = v.boost.as_ref().map_or(0.0, |b| b.lean);
    [boost, v.lean, 0.0].map(Edge::at)
}

pub struct Amp {
    v: &'static Voicing,
    push: Smooth,
    front: Curve,
    speaker: Curve,
    now: Setting,
    /// In use without a boost and with one.
    twice: Twice,
    quad: Quad,
    edges_hit: [Edge; 3],
    gate: Gate,
    sides: [Side; 2],
    /// Loudness the valves see, as a supply shared by both sides would.
    load: f32,
    lean_env: f32,
    low_env: f32,
    load_up: Eases,
    load_down: Eases,
    lean_ease: Eases,
    low_up: Eases,
    low_down: Eases,
    /// Headroom of the power valves and gain against it, after the last frame.
    room: f32,
    press: f32,
    coupling: f32,
    soften: Option<f32>,
    keeps: (f32, f32),
    cone_coef: f32,
    dc_coef: f32,
    /// Delay in frames per side, and level.
    edges: [([f32; 2], f32); MAX_EDGES],
    edge_coef: f32,
}

/// What follows from the Drive macro.
#[derive(Clone, Copy, Default)]
struct Setting {
    boost: f32,
    tight: f32,
    gain: f32,
    power: f32,
    makeup: f32,
}

struct Side {
    thin: OnePole,
    round: OnePole,
    coupling: OnePole,
    soften: OnePole,
    cone: OnePole,
    dc: OnePole,
    edge: OnePole,
    memory: Line,
}

impl Side {
    fn new(longest: usize) -> Self {
        Self {
            thin: OnePole::default(),
            round: OnePole::default(),
            coupling: OnePole::default(),
            soften: OnePole::default(),
            cone: OnePole::default(),
            dc: OnePole::default(),
            edge: OnePole::default(),
            memory: Line::new(longest),
        }
    }

    fn clear(&mut self) {
        self.thin = OnePole::default();
        self.round = OnePole::default();
        self.coupling = OnePole::default();
        self.soften = OnePole::default();
        self.cone = OnePole::default();
        self.dc = OnePole::default();
        self.edge = OnePole::default();
        self.memory.clear();
    }
}

impl Amp {
    /// `None` for kinds that are no amplifier.
    pub fn new(sample_rate: f32, kind: AmpKind, push: f32) -> Option<Self> {
        let v = voicing(kind)?;
        let per_ms = sample_rate / 1000.0;
        let mut edges = [([1.0; 2], 0.0); MAX_EDGES];
        for (to, (l, r, gain)) in edges.iter_mut().zip(v.edges) {
            *to = ([l * per_ms, r * per_ms], *gain);
        }
        let fast_rate = sample_rate * if v.boost.is_some() { 4.0 } else { 2.0 };
        let keeps = v.boost.as_ref().map_or((0.0, 1.0), |b| b.keeps);
        let mut amp = Self {
            v,
            push: Smooth::new(sample_rate, 0.03, push.clamp(0.0, 1.0)),
            front: Curve::new(sample_rate, v.front).levelled(),
            speaker: Curve::new(sample_rate, v.speaker).levelled(),
            now: Setting::default(),
            twice: Twice::default(),
            quad: Quad::default(),
            edges_hit: hits(v),
            gate: Gate::new(sample_rate),
            sides: [(); 2].map(|_| Side::new((4.0 * per_ms) as usize + 4)),
            load: 0.0,
            lean_env: 0.0,
            low_env: 0.0,
            load_up: eases(sample_rate, 0.018),
            load_down: eases(sample_rate, v.bounce),
            lean_ease: eases(sample_rate, 0.03),
            low_up: eases(sample_rate, 0.012),
            low_down: eases(sample_rate, 0.14),
            room: 1.0,
            press: 0.0,
            coupling: OnePole::coef(fast_rate, v.coupling_hz),
            soften: v.boost.as_ref().map(|_| OnePole::coef(fast_rate, ROUND_HZ)),
            keeps: (
                OnePole::coef(fast_rate, keeps.0),
                OnePole::coef(fast_rate, keeps.1),
            ),
            cone_coef: OnePole::coef(sample_rate, 190.0),
            dc_coef: OnePole::coef(sample_rate, 12.0),
            edges,
            edge_coef: OnePole::coef(sample_rate, 2_400.0),
        };
        amp.set_up();
        amp.press = amp.now.power;
        Some(amp)
    }

    /// 0 is as clean as this amplifier gets, 1 is flat out.
    pub fn set(&mut self, push: f32) {
        self.push.set(push.clamp(0.0, 1.0));
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.push.snap();
        self.set_up();
        self.press = self.now.power;
    }

    /// Forget past sound.
    pub fn clear(&mut self) {
        self.front.clear();
        self.speaker.clear();
        self.twice = Twice::default();
        self.quad = Quad::default();
        self.edges_hit = hits(self.v);
        self.gate.clear();
        self.sides.iter_mut().for_each(Side::clear);
        (self.load, self.lean_env, self.low_env) = (0.0, 0.0, 0.0);
    }

    fn set_up(&mut self) {
        let p = self.push.now();
        let between = |[a, b]: [f32; 2]| gain_of(a + (b - a) * p);
        let boost = self.v.boost.as_ref();
        self.now = Setting {
            boost: boost.map_or(1.0, |b| between(b.gain)),
            tight: boost.map_or(0.0, |b| b.tight * p),
            gain: between(self.v.gain),
            power: between(self.v.power),
            makeup: gain_of(between_steps(&self.v.level, p)),
        };
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.front.process(l, r);
        for (l, r) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
            if !self.push.settled() {
                l.iter().for_each(|_| _ = self.push.tick());
            }
            let before = self.now;
            self.set_up();
            self.valves(&before, l, r);
            self.cone(&before, l, r);
        }
        self.twice.rest();
        self.quad.rest();
        self.speaker.process(l, r);
        self.edges(l, r);
    }

    /// All valve stages, for a handful of frames. Everything slow glides from where the last handful
    /// left it.
    #[inline]
    fn valves(&mut self, before: &Setting, l: &mut [f32], r: &mut [f32]) {
        let (v, n) = (self.v, l.len());
        let peak = loudest(l).max(loudest(r));
        let grid = soft(soft(peak * self.now.boost) * self.now.gain);
        let lean_before = v.lean + v.drift * self.lean_env;
        self.lean_env = flush(self.lean_env + (grid - self.lean_env) * self.lean_ease[n]);
        let lean = Glide::new(lean_before, v.lean + v.drift * self.lean_env, n);
        let gain = Glide::new(before.gain, self.now.gain, n);

        // A supply under load leaves less headroom and a little less gain.
        let droop = v.sag * self.load;
        let room = Glide::new(self.room, 1.0 - droop, n);
        self.room = 1.0 - droop;
        let push = self.now.power * (1.0 - 0.4 * droop) / (1.0 - droop);
        let push = Glide::new(std::mem::replace(&mut self.press, push), push, n);

        let stages = Stages {
            gain,
            lean,
            push,
            room,
            coupling: self.coupling,
            soften: self.soften,
        };
        let sides = &mut self.sides;
        let mut load = 0.0;
        if let Some(b) = &v.boost {
            let (boost, keeps) = (Glide::new(before.boost, self.now.boost, n), self.keeps);
            let [first, second, third] = &mut self.edges_hit;
            self.quad.bend(l, r, |eight| {
                let rest = firm(b.lean);
                for (i, x) in eight.iter_mut().enumerate() {
                    let boost = boost.at(i);
                    x.iter_mut().for_each(|x| *x = *x * boost + b.lean);
                    first.bend(x);
                    x.iter_mut().for_each(|x| *x -= rest);
                }
                for x in eight.iter_mut() {
                    for [a, b] in x.as_chunks_mut::<2>().0 {
                        for (side, x) in sides.iter_mut().zip([a, b]) {
                            let thin = side.thin.high(*x, keeps.0);
                            *x = side.round.low(thin, keeps.1);
                        }
                    }
                }
                load = stages.play(eight, sides, firm, |x| second.bend(x), |x| third.bend(x));
            });
        } else {
            let bend = |x: &mut [f32; 4]| x.iter_mut().for_each(|x| *x = soft(*x));
            self.twice.bend(l, r, |four| {
                load = stages.play(four, sides, soft, bend, bend);
            });
        }
        // Behind the last valve: ahead of it, the gain that is left would undo what the gate does.
        let gate = match v.boost {
            Some(_) => self.gate.next(peak, self.now.tight, n),
            None => Glide::new(1.0, 1.0, n),
        };
        for (side, x) in self.sides.iter_mut().zip([l, r]) {
            for (i, x) in x.iter_mut().enumerate() {
                *x = side.dc.high(*x, self.dc_coef) * gate.at(i);
            }
        }
        let ease = if load > self.load {
            self.load_up[n]
        } else {
            self.load_down[n]
        };
        self.load = flush(self.load + (load - self.load) * ease);
    }

    /// The cone stiffens towards the end of its travel, which only the lows ever reach.
    #[inline]
    fn cone(&mut self, before: &Setting, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let mut low = [[0.0; PART]; 2];
        for ((side, low), x) in self.sides.iter_mut().zip(&mut low).zip([&*l, &*r]) {
            for (low, x) in low.iter_mut().zip(x) {
                *low = side.cone.low(*x, self.cone_coef);
            }
        }
        let travel = loudest(&low[0]).max(loudest(&low[1]));
        let ease = if travel > self.low_env {
            self.low_up[n]
        } else {
            self.low_down[n]
        };
        let held = |env: f32| 1.0 - 1.0 / (1.0 + self.v.cone * env);
        let held_before = held(self.low_env);
        self.low_env = flush(self.low_env + (travel - self.low_env) * ease);
        let held = Glide::new(held_before, held(self.low_env), n);
        let makeup = Glide::new(before.makeup, self.now.makeup, n);
        for (low, x) in low.iter().zip([l, r]) {
            for (i, (x, low)) in x.iter_mut().zip(low).enumerate() {
                *x = (*x - low * held.at(i)) * makeup.at(i);
            }
        }
    }

    /// Edges and floor send the sound back once more, a little later and with less treble.
    fn edges(&mut self, l: &mut [f32], r: &mut [f32]) {
        let edges = &self.edges[..self.v.edges.len()];
        for (c, (side, x)) in self.sides.iter_mut().zip([l, r]).enumerate() {
            for x in x {
                side.memory.push(*x);
                let edge: f32 = edges
                    .iter()
                    .map(|(delay, gain)| side.memory.tap(delay[c] as usize) * gain)
                    .sum();
                *x += side.edge.low(edge, self.edge_coef);
            }
        }
    }
}

/// First valve, coupling and power valves for a handful of frames, at two or four times the sample
/// rate.
struct Stages {
    gain: Glide,
    lean: Glide,
    push: Glide,
    room: Glide,
    coupling: f32,
    soften: Option<f32>,
}

impl Stages {
    /// `frames` hold left and right in turn, `N / 2` moments per frame. `curve` is how a valve bends,
    /// and `first` and `power` do it for many samples at once. Returns the loudest sample.
    #[inline]
    fn play<const N: usize>(
        &self,
        frames: &mut [[f32; N]],
        sides: &mut [Side; 2],
        curve: impl Fn(f32) -> f32,
        mut first: impl FnMut(&mut [f32; N]),
        mut power: impl FnMut(&mut [f32; N]),
    ) -> f32 {
        for (i, x) in frames.iter_mut().enumerate() {
            let (gain, lean) = (self.gain.at(i), self.lean.at(i));
            // The first valve bends one half of the wave earlier than the other.
            let rest = curve(lean);
            x.iter_mut().for_each(|x| *x = *x * gain + lean);
            first(x);
            x.iter_mut().for_each(|x| *x -= rest);
        }
        for x in frames.iter_mut() {
            for [a, b] in x.as_chunks_mut::<2>().0 {
                *a = sides[0].coupling.high(*a, self.coupling);
                *b = sides[1].coupling.high(*b, self.coupling);
            }
            if let Some(coef) = self.soften {
                for [a, b] in x.as_chunks_mut::<2>().0 {
                    *a = sides[0].soften.low(*a, coef);
                    *b = sides[1].soften.low(*b, coef);
                }
            }
        }
        let mut load = 0.0f32;
        for (i, x) in frames.iter_mut().enumerate() {
            let (push, room) = (self.push.at(i), self.room.at(i));
            // The power valves work in pairs, one for each half, so they bend both alike.
            x.iter_mut().for_each(|x| *x *= push);
            power(x);
            x.iter_mut().for_each(|x| *x *= room);
            load = x.iter().fold(load, |m, x| m.max(x.abs()));
        }
        load
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::level;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;
    const ALL: [AmpKind; 8] = [
        AmpKind::Suitcase,
        AmpKind::Tweed,
        AmpKind::Clean,
        AmpKind::Chime,
        AmpKind::Stack,
        AmpKind::Modern,
        AmpKind::Bass,
        AmpKind::Radio,
    ];

    fn sine(hz: f32, level: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                level * (i as f64 * hz as f64 / SR as f64 * std::f64::consts::TAU).sin() as f32
            })
            .collect()
    }

    fn play(kind: AmpKind, push: f32, x: &[f32]) -> Vec<f32> {
        let mut amp = Amp::new(SR, kind, push).unwrap();
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for (l, r) in l.chunks_mut(100).zip(r.chunks_mut(100)) {
            amp.process(l, r);
        }
        l
    }

    /// Response at low level in dB against 1 kHz.
    fn curve(kind: AmpKind, hz: f32) -> f32 {
        let level = |hz: f32| {
            let y = play(kind, 0.0, &sine(hz, 0.004, 24_000));
            lab::db(lab::rms(&y[12_000..]))
        };
        level(hz) - level(1_000.0)
    }

    #[test]
    fn cabinets_follow_their_curves() {
        for (kind, points) in [
            (
                AmpKind::Suitcase,
                [
                    (100.0, 3.0),
                    (420.0, -3.0),
                    (2_200.0, 4.0),
                    (8_000.0, -15.0),
                ],
            ),
            (
                AmpKind::Tweed,
                [(60.0, -6.5), (112.0, 0.5), (2_800.0, 4.0), (8_000.0, -22.0)],
            ),
            (
                AmpKind::Clean,
                [
                    (120.0, 2.0),
                    (450.0, -5.0),
                    (2_800.0, 5.0),
                    (10_000.0, -17.0),
                ],
            ),
            (
                AmpKind::Bass,
                [(85.0, 3.0), (420.0, -4.0), (1_700.0, 2.0), (6_000.0, -16.0)],
            ),
            (
                AmpKind::Radio,
                [
                    (120.0, -31.0),
                    (620.0, 7.0),
                    (1_700.0, 12.0),
                    (8_000.0, -24.0),
                ],
            ),
        ] {
            for (hz, wanted) in points {
                let got = curve(kind, hz);
                assert!(
                    (got - wanted).abs() < 1.5,
                    "{kind:?} at {hz} Hz: {got:.1} dB, meant {wanted}"
                );
            }
        }
    }

    /// How much louder it makes the instrument it is for: the loud ones guitars, the others a chord.
    fn louder(kind: AmpKind, push: f32) -> f32 {
        let mut amp = Amp::new(SR, kind, push).unwrap();
        let mut process = |l: &mut [f32], r: &mut [f32]| amp.process(l, r);
        match kind {
            AmpKind::Chime | AmpKind::Stack | AmpKind::Modern => level::played(process) - LOUD,
            AmpKind::Bass => level::steady(55.0, &mut process),
            _ => level::steady(110.0, &mut process),
        }
    }
    /// What the other amplifiers do to the guitar of these tests, so that all of them match.
    const LOUD: f32 = 2.0;

    #[test]
    fn rows_of_levels_are_up_to_date() {
        let mut old = Vec::new();
        for kind in ALL {
            let now = &voicing(kind).unwrap().level;
            let needed: [f32; STEPS] =
                std::array::from_fn(|i| now[i] - louder(kind, i as f32 / (STEPS - 1) as f32));
            if now.iter().zip(&needed).any(|(a, b)| (a - b).abs() > 0.3) {
                old.push(format!("{kind:?}: {needed:.1?}"));
            }
        }
        assert!(old.is_empty(), "new rows for:\n{}", old.join("\n"));
    }

    #[test]
    fn the_loud_ones_stay_clean_and_closed_when_driven_hard() {
        for kind in [AmpKind::Chime, AmpKind::Stack, AmpKind::Modern] {
            let mut amp = Amp::new(SR, kind, 1.0).unwrap();
            let stray = level::stray(0.12, |l, r| amp.process(l, r));
            assert!(stray < -60.0, "{kind:?}: {stray:.0} dB of foreign notes");
            let hiss: Vec<f32> = level::noise(48_000).iter().map(|x| x * 3e-5).collect();
            let y = play(kind, 1.0, &hiss);
            assert!(lab::db(lab::rms(&y[24_000..])) < -80.0, "{kind:?}");
        }
    }

    #[test]
    fn drive_adds_colour_and_keeps_the_loudness() {
        for kind in ALL {
            // This tone sits on the radio's strongest resonance, where chords hardly go, so there it
            // is loud when clean and squashed when driven.
            let (hz, slack) = match kind {
                AmpKind::Radio => (680.0, 7.0),
                _ => (220.0, 4.0),
            };
            let x = sine(hz, 0.2, 48_000);
            let colour = |push: f32| {
                let y = play(kind, push, &x);
                let y = &y[12_000..12_000 + 32_768];
                let power = |k: u32| 10f32.powf(lab::level_at(y, SR, hz * k as f32) / 10.0);
                // Without the octave, which an amplifier gives even when it is hardly pushed.
                let more = (3..9).map(power).sum::<f32>() / power(1);
                (10.0 * more.log10(), lab::db(lab::rms(y)))
            };
            let [clean, some, full] = [0.0, 0.5, 1.0].map(colour);
            assert!(clean.0 < -30.0, "{kind:?} clean: {:.0} dB", clean.0);
            assert!(
                some.0 > clean.0 + 4.0 && full.0 > some.0 + 3.0,
                "{kind:?}: {:.0} {:.0} {:.0} dB",
                clean.0,
                some.0,
                full.0
            );
            assert!(
                (some.1 - clean.1).abs() < slack - 1.0 && (full.1 - clean.1).abs() < slack,
                "{kind:?}: {:.1} {:.1} {:.1} dB",
                clean.1,
                some.1,
                full.1
            );
        }
    }

    #[test]
    fn damped_notes_stop_dead_on_the_modern_one_and_ringing_ones_sing() {
        // A note that falls by so many dB per second, against its first 50 ms.
        let after = |fall: f32, secs: f32| {
            let x: Vec<f32> = sine(82.4, 0.3, 96_000)
                .iter()
                .enumerate()
                .map(|(i, x)| x * gain_of(-fall * i as f32 / SR))
                .collect();
            let y = play(AmpKind::Modern, 0.9, &x);
            let at = (secs * SR) as usize;
            lab::db(lab::rms(&y[at..at + 2_400]) / lab::rms(&y[..2_400]))
        };
        assert!(after(12.0, 1.8) > -6.0, "sings: {:.1} dB", after(12.0, 1.8));
        // So much gain would bring them all up to the same level, were it not for the gate.
        assert!(after(150.0, 0.16) < -18.0, "{:.1} dB", after(150.0, 0.16));
    }

    #[test]
    fn a_loud_chord_blooms() {
        // The supply gives way in the first moment and the level comes back as the note fades.
        let mut amp = Amp::new(SR, AmpKind::Tweed, 0.6).unwrap();
        let mut l = sine(196.0, 0.5, 24_000);
        let mut r = l.clone();
        amp.process(&mut l, &mut r);
        let level = |ms: usize| lab::db(lab::rms(&l[ms * 48..(ms + 10) * 48]));
        assert!(level(4) > level(120) + 0.8, "{} {}", level(4), level(120));
    }

    #[test]
    fn harmonics_do_not_fold_back() {
        let y = play(AmpKind::Tweed, 0.7, &sine(5_000.0, 0.2, 48_000));
        let y = &y[12_000..12_000 + 32_768];
        let base = lab::level_at(y, SR, 5_000.0);
        for hz in [2_000.0, 3_000.0, 7_000.0, 8_000.0] {
            let stray = lab::level_at(y, SR, hz) - base;
            assert!(stray < -48.0, "{hz} Hz at {stray:.0} dB");
        }
    }

    #[test]
    fn turning_the_knob_is_smooth_and_silence_stays_silent() {
        for kind in ALL {
            let mut amp = Amp::new(SR, kind, 0.0).unwrap();
            let mut out = vec![];
            for block in 0..300 {
                let at = |i: usize| ((block * 64 + i) as f32 * 0.03).sin() * 0.2;
                let mut l: Vec<f32> = (0..64).map(at).collect();
                let mut r = l.clone();
                if block % 40 == 20 {
                    amp.set(((block / 40) % 2) as f32);
                }
                amp.process(&mut l, &mut r);
                out.extend(l);
            }
            // No more top than the settings themselves have.
            let tone = sine(229.2, 0.2, 19_200);
            let most = [0.0, 0.5, 1.0].map(|push| level::fizz(&play(kind, push, &tone)));
            let most = most.into_iter().fold(-90.0, f32::max);
            let turning = level::fizz(&out);
            assert!(
                lab::finite(&out) && turning < most + 1.5,
                "{kind:?}: {turning:.0} against {most:.0} dB"
            );
            amp.clear();
            let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
            amp.process(&mut l, &mut r);
            assert_eq!(lab::peak(&l), 0.0);
        }
    }
}
