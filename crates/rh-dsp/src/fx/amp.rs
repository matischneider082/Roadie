//! Amplifier heads, between the dirt pedal and the loudspeaker cabinet.
//!
//! ```text
//! front EQ -> (boost + keeps) -> main valve -> coupling -> (round)
//!          -> power stage <- sagging supply -> (transformer) -> DC cut -> (gate)
//!          -> post EQ -> head make-up
//! ```
//!
//! Direct callers of [`Amp`] receive **head-only** output (no speaker load, cone, cabinet curve,
//! edge reflections, or microphone). Pair it with [`super::cab::Cab`] (or use [`crate::TrackSound`])
//! for a complete rig. Every modelled head runs its nonlinear stages inside 2x or 4x oversampling
//! with anti-aliased clipping ([`Edge`]), dynamic bias drift, a shared sagging supply, and optional
//! low-frequency output-transformer saturation.

use super::drive::Drive;
use super::eq::{Curve, Eq};
use super::parts::{
    between_steps, eases, firm, flush, gain_of, loudest, sane, soft, valid_rate, Eases, Edge, Gate,
    Glide, OnePole, Quad, Twice, PART,
};
use super::smooth::Smooth;
use super::swap::Part;
use super::tape::Tape;
use crate::MAX_BLOCK;
use rh_model::{AmpKind, AmpMod, CabKind};

/// Number of evenly spaced Drive calibration knots (`p = i / (STEPS - 1)`).
pub(crate) const STEPS: usize = 9;
// Per-head makeup for the two modified circuits at the same Drive knots as Stock.
#[rustfmt::skip]
const MOD_LEVELS: [[[f32; STEPS]; 2]; 19] = [
    // None
    [[0.0; STEPS]; 2],
    // Suitcase
    [[2.1, -1.6, -5.2, -8.5, -11.5, -14.1, -16.2, -17.8, -18.9], [-0.6, -4.0, -7.2, -10.1, -12.6, -14.6, -16.2, -17.4, -18.4]],
    // Tweed
    [[-1.4, -5.6, -9.3, -12.3, -14.6, -16.1, -17.2, -17.8, -18.1], [-3.7, -7.4, -10.6, -12.9, -14.6, -15.9, -16.7, -17.2, -17.5]],
    // Clean
    [[8.9, 4.4, -0.0, -4.2, -8.1, -11.6, -14.5, -16.7, -18.1], [5.9, 1.5, -2.6, -6.4, -9.8, -12.7, -15.0, -16.7, -17.8]],
    // Chime
    [[3.5, -2.5, -7.7, -11.9, -14.6, -16.3, -17.1, -17.5, -17.7], [0.4, -5.0, -9.5, -12.8, -14.8, -16.1, -16.8, -17.1, -17.2]],
    // Stack
    [[0.2, -6.3, -11.6, -15.2, -17.3, -18.4, -19.0, -19.2, -19.4], [-2.7, -8.3, -12.5, -15.2, -16.7, -17.7, -18.2, -18.4, -18.5]],
    // Modern
    [[4.7, -3.3, -10.2, -14.9, -17.6, -19.1, -19.9, -20.3, -20.5], [1.5, -5.7, -11.1, -14.4, -16.3, -17.6, -18.4, -19.0, -19.3]],
    // Bass
    [[5.0, 0.3, -4.2, -8.4, -11.9, -14.8, -16.7, -17.9, -18.7], [2.1, -2.3, -6.5, -10.1, -13.0, -15.1, -16.6, -17.6, -18.2]],
    // Tape
    [[0.0; STEPS]; 2],
    // Radio
    [[-6.0, -9.0, -11.6, -13.7, -15.2, -16.3, -17.0, -17.5, -17.9], [-8.0, -10.6, -12.7, -14.2, -15.3, -16.1, -16.6, -17.0, -17.3]],
    // SmallStudio
    [[0.9, -3.8, -8.1, -11.6, -14.2, -15.8, -16.7, -17.2, -17.6], [-1.7, -6.1, -10.0, -12.8, -14.6, -15.5, -16.1, -16.5, -16.7]],
    // Plexi
    [[1.2, -4.0, -8.6, -12.5, -15.2, -17.0, -18.1, -18.7, -19.1], [-1.6, -6.5, -10.7, -13.8, -15.8, -17.0, -17.7, -18.1, -18.4]],
    // Boutique
    [[6.6, -0.2, -6.4, -11.6, -15.3, -17.5, -18.7, -19.2, -19.4], [3.2, -3.1, -8.5, -12.7, -15.4, -17.0, -17.9, -18.4, -18.6]],
    // JazzSolid
    [[8.4, 5.2, 1.9, -1.3, -4.5, -7.7, -10.9, -14.1, -17.1], [4.4, 1.1, -2.1, -5.2, -8.4, -11.4, -14.4, -17.4, -20.1]],
    // California
    [[6.4, -1.5, -8.4, -13.4, -16.5, -18.2, -19.0, -19.4, -19.4], [3.3, -3.9, -9.6, -13.4, -15.7, -17.2, -18.0, -18.4, -18.5]],
    // BritishHigh
    [[4.1, -3.2, -9.5, -14.5, -17.8, -19.3, -19.9, -20.1, -20.2], [1.3, -5.2, -10.7, -14.9, -17.5, -18.7, -19.1, -19.3, -19.3]],
    // Rectifier
    [[4.9, -3.2, -9.8, -14.2, -16.5, -17.7, -18.2, -18.4, -18.4], [1.8, -5.3, -10.6, -13.8, -15.7, -16.8, -17.3, -17.5, -17.6]],
    // Stoner
    [[5.3, -2.5, -9.1, -13.7, -16.3, -17.5, -17.9, -18.0, -18.1], [2.0, -5.1, -10.6, -14.0, -16.0, -16.9, -17.2, -17.3, -17.3]],
    // Acoustic
    [[9.2, 6.9, 4.5, 2.1, -0.3, -2.6, -5.0, -7.4, -9.7], [6.0, 3.6, 1.3, -1.1, -3.4, -5.7, -8.1, -10.4, -12.7]],
];
/// Transformer core flux low-pass corner at fast rate, in hertz.
const XFMR_HZ: f32 = 118.0;

/// All 19 amplifier heads in canonical Section 1 / table order (independent of discriminants).
#[cfg(test)]
pub(crate) const ALL_HEADS: [AmpKind; 19] = [
    AmpKind::None,
    AmpKind::Suitcase,
    AmpKind::Tweed,
    AmpKind::Clean,
    AmpKind::Chime,
    AmpKind::Stack,
    AmpKind::Modern,
    AmpKind::Bass,
    AmpKind::Tape,
    AmpKind::Radio,
    AmpKind::SmallStudio,
    AmpKind::Plexi,
    AmpKind::Boutique,
    AmpKind::JazzSolid,
    AmpKind::California,
    AmpKind::BritishHigh,
    AmpKind::Rectifier,
    AmpKind::Stoner,
    AmpKind::Acoustic,
];

/// Map an `AmpKind` to its exhaustive table index (`0..19`).
pub(crate) const fn head_index(kind: AmpKind) -> usize {
    match kind {
        AmpKind::None => 0,
        AmpKind::Suitcase => 1,
        AmpKind::Tweed => 2,
        AmpKind::Clean => 3,
        AmpKind::Chime => 4,
        AmpKind::Stack => 5,
        AmpKind::Modern => 6,
        AmpKind::Bass => 7,
        AmpKind::Tape => 8,
        AmpKind::Radio => 9,
        AmpKind::SmallStudio => 10,
        AmpKind::Plexi => 11,
        AmpKind::Boutique => 12,
        AmpKind::JazzSolid => 13,
        AmpKind::California => 14,
        AmpKind::BritishHigh => 15,
        AmpKind::Rectifier => 16,
        AmpKind::Stoner => 17,
        AmpKind::Acoustic => 18,
    }
}

/// Speaker-impedance interaction parameters of an amplifier head, used by [`super::cab::Cab`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Impedance {
    /// Nominal cabinet resonance frequency in hertz (0 disables load shaping).
    pub hz: f32,
    /// Resonance peak Q.
    pub q: f32,
    /// Resonance peak height in dB.
    pub db: f32,
    /// Inductive voice-coil high-shelf lift at 3.2 kHz, in dB.
    pub rise_db: f32,
}

impl Impedance {
    /// Zero load interaction (desk, tape, acoustic).
    const NONE: Self = Self {
        hz: 0.0,
        q: 1.0,
        db: 0.0,
        rise_db: 0.0,
    };

    /// True when this head applies no speaker-impedance curve.
    pub(crate) const fn is_flat(self) -> bool {
        self.db == 0.0 && self.rise_db == 0.0
    }
}

/// Extra drive-dependent head makeup over `Drive`'s internal curve (`A[None, 0]` pinned to 0).
const NONE_LEVEL: [f32; STEPS] = [0.0, 0.1, 0.1, 0.0, -0.2, -0.5, -1.1, -1.8, -2.5];
/// Extra drive-dependent head makeup over `Tape`'s internal curve so it matches 0 dB on guitar takes.
const TAPE_LEVEL: [f32; STEPS] = [0.0, 0.0, 0.0, 0.2, 0.2, 0.4, 0.6, 0.8, 0.8];

/// Oversampling factor shared across all nonlinear stages of a head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Os {
    X2,
    X4,
}

impl Os {
    /// Multiplier for the fast internal rate.
    const fn factor(self) -> f32 {
        match self {
            Self::X2 => 2.0,
            Self::X4 => 4.0,
        }
    }
}

/// Circuit family of the optional extra input/boost stage ahead of the main valve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoostKind {
    /// Cascaded valve triode stage (rail 1.0, active gate).
    Valve,
    /// Cold-biased 39 kOhm cathode surrogate (rail 0.78, early one-sided cutoff, active gate).
    Cold,
    /// High-headroom solid-state/JFET input stage (rail 3.8, no gate).
    Jfet,
}

impl BoostKind {
    /// Clipping rail for `F(boostGain * x, boost.lean, rail)`.
    const fn rail(self) -> f32 {
        match self {
            Self::Valve => 1.0,
            Self::Cold => 0.78,
            Self::Jfet => 3.8,
        }
    }

    /// Whether this boost topology engages the post-power noise gate.
    const fn uses_gate(self) -> bool {
        matches!(self, Self::Valve | Self::Cold)
    }
}

/// Output stage topology controlling symmetry, headroom rail, and idle bias.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PowerClass {
    /// Single-ended Class A stage (`F(z, 0.46, 1.02)`): strong even harmonics, quick bloom.
    SingleEndedA,
    /// Symmetric Class A push-pull pair (`F(z, 0.0, 0.91)`): early knee and rapid supply motion.
    PushPullA,
    /// Symmetric Class AB push-pull pair (`F(z, 0.0, 1.0)`): stronger odd partials at high power.
    PushPullAB,
    /// Symmetric solid-state output stage (`F(z, 0.0, rail)`).
    SolidState(f32),
}

impl PowerClass {
    /// Idle bias and clipping rail `(bias, rail)` for `F(z, bias, rail)`.
    const fn transfer(self) -> (f32, f32) {
        match self {
            Self::SingleEndedA => (0.46, 1.02),
            Self::PushPullA => (0.0, 0.91),
            Self::PushPullAB => (0.0, 1.0),
            Self::SolidState(rail) => (0.0, rail),
        }
    }
}

/// Optional extra stage ahead of the main clipping stage.
#[derive(Clone, Copy)]
struct Boost {
    kind: BoostKind,
    /// Gain at Drive 0 and 1, in decibels.
    gain: [f32; 2],
    /// Fixed idle bias of the boost stage.
    lean: f32,
    /// Interstage high-pass and low-pass cutoffs in hertz.
    keeps: (f32, f32),
}

/// Everything that defines one modelled amplifier head.
#[derive(Clone, Copy)]
struct Voicing {
    /// Fixed tone shaping ahead of any clipping.
    front: &'static [Eq],
    /// Fixed tone stack after decimation and before the cabinet.
    post: &'static [Eq],
    /// Optional boost stage ahead of the main valve.
    boost: Option<Boost>,
    /// Gain into the main stage at Drive 0 and 1, in decibels.
    gain: [f32; 2],
    /// Idle bias and dynamic bias drift of the main stage.
    lean: f32,
    drift: f32,
    /// Clipping rail of the main stage (3.6 JazzSolid, 4.5 Acoustic, 1.0 otherwise).
    main_rail: f32,
    /// Coupling high-pass cutoff between main and power stages, in hertz.
    coupling_hz: f32,
    /// Gain into the power stage at Drive 0 and 1, in decibels.
    power: [f32; 2],
    power_class: PowerClass,
    /// Supply droop share under full power load.
    sag: f32,
    /// Supply attack time constant in seconds.
    load_attack: f32,
    /// Supply recovery time constant in seconds.
    bounce: f32,
    /// Low-frequency output-transformer saturation depth (0 disables it).
    xfmr: f32,
    /// Speaker-impedance interaction for the cabinet stage.
    imp: Impedance,
    /// Noise-gate tightness at Drive 1 (only active for V/C boosts).
    tight: f32,
    /// Oversampling factor for all nonlinear stages of this head.
    os: Os,
    /// Cabinet used when `Shape::cab == CabKind::Matched`.
    matched_cab: CabKind,
    /// Measured head-only makeup in dB at evenly spaced Drive knots.
    level: [f32; STEPS],
}

impl Voicing {
    /// Interstage rounding low-pass cutoff before the power stage, in hertz, if enabled.
    const fn round_hz(&self) -> Option<f32> {
        match (&self.boost, self.os) {
            (
                Some(Boost {
                    kind: BoostKind::Valve | BoostKind::Cold,
                    ..
                }),
                _,
            ) => Some(8_500.0),
            (
                Some(Boost {
                    kind: BoostKind::Jfet,
                    ..
                }),
                _,
            ) => Some(16_000.0),
            (None, Os::X4) => Some(10_500.0),
            (None, Os::X2) => None,
        }
    }
}

/// Stage electric-piano transistor amplifier head.
const SUITCASE: Voicing = Voicing {
    front: &[Eq::LowShelf(140.0, 1.5), Eq::HighShelf(2_600.0, 1.5)],
    post: &[],
    boost: None,
    gain: [0.0, 21.0],
    lean: 0.20,
    drift: 0.22,
    main_rail: 1.0,
    coupling_hz: 32.0,
    power: [-6.0, 5.0],
    power_class: PowerClass::SolidState(1.15),
    sag: 0.22,
    load_attack: 0.018,
    bounce: 0.16,
    xfmr: 0.0,
    imp: Impedance {
        hz: 98.0,
        q: 1.2,
        db: 0.45,
        rise_db: 0.22,
    },
    tight: 0.0,
    os: Os::X2,
    matched_cab: CabKind::Suitcase4x12,
    level: [6.5, 2.7, -1.1, -4.8, -8.2, -11.3, -14.0, -16.2, -17.7],
};

/// Small American tweed tube combo head.
const TWEED: Voicing = Voicing {
    front: &[Eq::Bell(750.0, 0.6, 2.0)],
    post: &[],
    boost: None,
    gain: [1.0, 29.0],
    lean: 0.30,
    drift: 0.60,
    main_rail: 1.0,
    coupling_hz: 58.0,
    power: [-3.0, 9.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.42,
    load_attack: 0.018,
    bounce: 0.16,
    xfmr: 0.35,
    imp: Impedance {
        hz: 112.0,
        q: 1.12,
        db: 1.65,
        rise_db: 0.80,
    },
    tight: 0.0,
    os: Os::X4,
    matched_cab: CabKind::Combo1x12Tweed,
    level: [2.8, -1.8, -6.0, -9.7, -12.7, -14.8, -16.3, -17.2, -17.8],
};

/// High-headroom clean American tube combo head.
const CLEAN: Voicing = Voicing {
    front: &[Eq::Bell(480.0, 0.6, -3.0), Eq::HighShelf(3_000.0, 1.0)],
    post: &[],
    boost: None,
    gain: [-4.0, 19.0],
    lean: 0.14,
    drift: 0.15,
    main_rail: 1.0,
    coupling_hz: 45.0,
    power: [-9.0, 5.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.16,
    load_attack: 0.018,
    bounce: 0.16,
    xfmr: 0.13,
    imp: Impedance {
        hz: 118.0,
        q: 1.25,
        db: 0.90,
        rise_db: 0.48,
    },
    tight: 0.0,
    os: Os::X2,
    matched_cab: CabKind::Combo2x12Open,
    level: [13.5, 8.9, 4.4, -0.1, -4.3, -8.3, -11.9, -14.7, -16.8],
};

/// Hot Class A British chime combo head with rapid supply motion.
const CHIME: Voicing = Voicing {
    front: &[Eq::LowCut(70.0, 0.7), Eq::HighShelf(1_900.0, 4.0)],
    post: &[],
    boost: Some(Boost {
        kind: BoostKind::Valve,
        gain: [0.0, 14.0],
        lean: 0.22,
        keeps: (70.0, 9_500.0),
    }),
    gain: [-3.0, 22.0],
    lean: 0.28,
    drift: 0.40,
    main_rail: 1.0,
    coupling_hz: 60.0,
    power: [-4.0, 10.0],
    power_class: PowerClass::PushPullA,
    sag: 0.45,
    load_attack: 0.010,
    bounce: 0.09,
    xfmr: 0.21,
    imp: Impedance {
        hz: 108.0,
        q: 1.30,
        db: 1.85,
        rise_db: 1.15,
    },
    tight: 0.0,
    os: Os::X4,
    matched_cab: CabKind::Combo2x12Alnico,
    level: [8.1, 1.7, -4.1, -9.1, -12.9, -15.3, -16.6, -17.2, -17.6],
};

/// Classic British rock stack head.
const STACK: Voicing = Voicing {
    front: &[
        Eq::LowCut(70.0, 0.7),
        Eq::Bell(720.0, 0.6, 3.5),
        Eq::HighShelf(2_400.0, 3.0),
    ],
    post: &[],
    boost: Some(Boost {
        kind: BoostKind::Valve,
        gain: [0.0, 24.0],
        lean: 0.25,
        keeps: (120.0, 6_500.0),
    }),
    gain: [-1.0, 23.0],
    lean: 0.20,
    drift: 0.35,
    main_rail: 1.0,
    coupling_hz: 90.0,
    power: [-3.0, 9.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.30,
    load_attack: 0.018,
    bounce: 0.20,
    xfmr: 0.32,
    imp: Impedance {
        hz: 115.0,
        q: 1.40,
        db: 1.65,
        rise_db: 0.95,
    },
    tight: 0.0,
    os: Os::X4,
    matched_cab: CabKind::Cab4x12Green,
    level: [4.8, -2.2, -8.4, -13.2, -16.2, -17.9, -18.7, -19.1, -19.3],
};

/// Tight, stiff high-gain metal head.
const MODERN: Voicing = Voicing {
    front: &[
        Eq::LowCut(110.0, 0.75),
        Eq::Bell(900.0, 0.6, 4.0),
        Eq::HighShelf(2_800.0, 2.0),
    ],
    post: &[],
    boost: Some(Boost {
        kind: BoostKind::Valve,
        gain: [0.0, 32.0],
        lean: 0.18,
        keeps: (190.0, 5_500.0),
    }),
    gain: [-3.0, 25.0],
    lean: 0.12,
    drift: 0.12,
    main_rail: 1.0,
    coupling_hz: 70.0,
    power: [-6.0, 5.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.08,
    load_attack: 0.018,
    bounce: 0.06,
    xfmr: 0.14,
    imp: Impedance {
        hz: 92.0,
        q: 1.10,
        db: 1.15,
        rise_db: 0.70,
    },
    tight: 1.0,
    os: Os::X4,
    matched_cab: CabKind::Cab4x12Scooped,
    level: [9.5, 0.9, -6.8, -12.9, -16.7, -18.7, -19.7, -20.2, -20.5],
};

/// Deep tube bass amplifier head.
const BASS: Voicing = Voicing {
    front: &[Eq::LowShelf(90.0, 1.5), Eq::Bell(520.0, 0.8, -1.5)],
    post: &[],
    boost: None,
    gain: [-3.0, 24.0],
    lean: 0.20,
    drift: 0.25,
    main_rail: 1.0,
    coupling_hz: 28.0,
    power: [-6.0, 7.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.25,
    load_attack: 0.018,
    bounce: 0.16,
    xfmr: 0.31,
    imp: Impedance {
        hz: 86.0,
        q: 1.0,
        db: 1.45,
        rise_db: 0.45,
    },
    tight: 0.0,
    os: Os::X4,
    matched_cab: CabKind::Cab4x10Bass,
    level: [9.6, 4.7, 0.0, -4.6, -8.8, -12.3, -15.1, -16.9, -18.0],
};

/// Transistor pocket-radio amplifier head.
const RADIO: Voicing = Voicing {
    front: &[Eq::LowCut(240.0, 0.7)],
    post: &[],
    boost: None,
    gain: [2.0, 25.0],
    lean: 0.12,
    drift: 0.30,
    main_rail: 1.0,
    coupling_hz: 160.0,
    power: [0.0, 9.0],
    power_class: PowerClass::SolidState(0.9),
    sag: 0.35,
    load_attack: 0.018,
    bounce: 0.16,
    xfmr: 0.0,
    imp: Impedance {
        hz: 620.0,
        q: 1.7,
        db: 0.35,
        rise_db: 0.12,
    },
    tight: 0.0,
    os: Os::X4,
    matched_cab: CabKind::PocketRadio,
    level: [-1.9, -5.4, -8.5, -11.2, -13.4, -15.0, -16.1, -16.9, -17.5],
};

/// Five watt room: single-ended Class A studio combo head with early bloom and core saturation.
const SMALL_STUDIO: Voicing = Voicing {
    front: &[
        Eq::LowCut(52.0, 0.72),
        Eq::Bell(780.0, 0.78, 2.2),
        Eq::HighShelf(3_000.0, -1.2),
    ],
    post: &[Eq::Bell(1_550.0, 1.1, 1.0)],
    boost: None,
    gain: [-2.0, 22.0],
    lean: 0.36,
    drift: 0.29,
    main_rail: 1.0,
    coupling_hz: 64.0,
    power: [-2.0, 15.0],
    power_class: PowerClass::SingleEndedA,
    sag: 0.37,
    load_attack: 0.006,
    bounce: 0.115,
    xfmr: 0.63,
    imp: Impedance {
        hz: 138.0,
        q: 1.35,
        db: 2.25,
        rise_db: 1.25,
    },
    tight: 0.0,
    os: Os::X4,
    matched_cab: CabKind::Combo1x8,
    level: [5.4, 0.5, -4.2, -8.4, -11.9, -14.4, -15.9, -16.7, -17.3],
};

/// Amber hall: early non-master British head where breakup lives in the output stage.
const PLEXI: Voicing = Voicing {
    front: &[
        Eq::LowCut(58.0, 0.72),
        Eq::LowShelf(180.0, -2.0),
        Eq::Bell(760.0, 0.68, 2.2),
        Eq::HighShelf(2_200.0, 2.8),
    ],
    post: &[Eq::Bell(1_700.0, 0.95, 1.4), Eq::HighShelf(4_400.0, 0.8)],
    boost: None,
    gain: [-3.0, 13.0],
    lean: 0.13,
    drift: 0.16,
    main_rail: 1.0,
    coupling_hz: 78.0,
    power: [-3.0, 25.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.31,
    load_attack: 0.018,
    bounce: 0.19,
    xfmr: 0.78,
    imp: Impedance {
        hz: 112.0,
        q: 1.40,
        db: 2.15,
        rise_db: 1.30,
    },
    tight: 0.0,
    os: Os::X4,
    matched_cab: CabKind::Cab4x12Green,
    level: [5.7, 0.4, -4.7, -9.3, -12.9, -15.5, -17.2, -18.2, -18.8],
};

/// Silk current: hand-wired boutique overdrive head with vocal midrange focus.
const BOUTIQUE: Voicing = Voicing {
    front: &[
        Eq::LowCut(62.0, 0.72),
        Eq::Bell(580.0, 0.68, 1.8),
        Eq::HighShelf(2_750.0, 1.2),
    ],
    post: &[Eq::Bell(920.0, 0.85, 2.5), Eq::Bell(3_400.0, 1.4, -1.6)],
    boost: Some(Boost {
        kind: BoostKind::Valve,
        gain: [-3.0, 17.0],
        lean: 0.19,
        keeps: (88.0, 7_400.0),
    }),
    gain: [-3.0, 21.0],
    lean: 0.26,
    drift: 0.34,
    main_rail: 1.0,
    coupling_hz: 58.0,
    power: [-5.0, 8.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.26,
    load_attack: 0.018,
    bounce: 0.145,
    xfmr: 0.24,
    imp: Impedance {
        hz: 97.0,
        q: 1.2,
        db: 1.30,
        rise_db: 0.55,
    },
    tight: 0.12,
    os: Os::X4,
    matched_cab: CabKind::Cab2x12Closed,
    level: [11.3, 4.4, -2.3, -8.3, -13.1, -16.3, -18.1, -18.9, -19.3],
};

/// Glass avenue: ultra-clean high-headroom stereo transistor jazz combo head.
const JAZZ_SOLID: Voicing = Voicing {
    front: &[
        Eq::LowCut(32.0, 0.72),
        Eq::Bell(470.0, 0.82, -1.6),
        Eq::HighShelf(3_600.0, 1.7),
    ],
    post: &[Eq::Bell(2_400.0, 1.1, 1.1), Eq::HighCut(14_500.0, 0.72)],
    boost: Some(Boost {
        kind: BoostKind::Jfet,
        gain: [-2.0, 3.0],
        lean: 0.045,
        keeps: (32.0, 16_000.0),
    }),
    gain: [-5.0, 8.0],
    lean: 0.025,
    drift: 0.025,
    main_rail: 3.6,
    coupling_hz: 31.0,
    power: [-6.0, 2.0],
    power_class: PowerClass::SolidState(4.2),
    sag: 0.015,
    load_attack: 0.018,
    bounce: 0.045,
    xfmr: 0.0,
    imp: Impedance {
        hz: 121.0,
        q: 1.1,
        db: 0.18,
        rise_db: 0.12,
    },
    tight: 0.0,
    os: Os::X2,
    matched_cab: CabKind::Combo2x12Open,
    level: [13.2, 10.0, 6.7, 3.5, 0.3, -3.0, -6.2, -9.4, -12.6],
};

/// Coastline lead: cascaded Californian lead head with pre-gain bass cut and post-clip V-shape.
const CALIFORNIA: Voicing = Voicing {
    front: &[
        Eq::LowCut(105.0, 0.76),
        Eq::LowShelf(230.0, -3.7),
        Eq::Bell(820.0, 0.64, 3.6),
        Eq::HighShelf(2_500.0, 2.5),
    ],
    post: &[
        Eq::LowShelf(130.0, 3.2),
        Eq::Bell(720.0, 1.15, -3.4),
        Eq::Bell(2_150.0, 1.25, 2.8),
        Eq::HighShelf(5_100.0, -1.6),
    ],
    boost: Some(Boost {
        kind: BoostKind::Valve,
        gain: [0.0, 27.0],
        lean: 0.20,
        keeps: (138.0, 6_700.0),
    }),
    gain: [-4.0, 25.0],
    lean: 0.23,
    drift: 0.23,
    main_rail: 1.0,
    coupling_hz: 72.0,
    power: [-6.0, 7.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.18,
    load_attack: 0.018,
    bounce: 0.13,
    xfmr: 0.22,
    imp: Impedance {
        hz: 104.0,
        q: 1.2,
        db: 1.20,
        rise_db: 0.90,
    },
    tight: 0.46,
    os: Os::X4,
    matched_cab: CabKind::Combo1x12American,
    level: [11.2, 2.9, -4.8, -11.1, -15.3, -17.6, -18.8, -19.3, -19.4],
};

/// Night wire: hot British high-gain head with a cold-biased extra cathode stage.
const BRITISH_HIGH: Voicing = Voicing {
    front: &[
        Eq::LowCut(99.0, 0.74),
        Eq::LowShelf(250.0, -2.8),
        Eq::Bell(1_100.0, 0.7, 3.2),
        Eq::HighShelf(3_000.0, 2.0),
    ],
    post: &[
        Eq::Bell(330.0, 1.2, -2.0),
        Eq::Bell(1_950.0, 0.94, 2.4),
        Eq::HighShelf(5_100.0, -0.9),
    ],
    boost: Some(Boost {
        kind: BoostKind::Cold,
        gain: [0.0, 26.0],
        lean: -0.78,
        keeps: (162.0, 6_100.0),
    }),
    gain: [-2.0, 24.0],
    lean: 0.15,
    drift: 0.21,
    main_rail: 1.0,
    coupling_hz: 89.0,
    power: [-4.0, 10.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.19,
    load_attack: 0.018,
    bounce: 0.105,
    xfmr: 0.30,
    imp: Impedance {
        hz: 106.0,
        q: 1.35,
        db: 1.60,
        rise_db: 1.15,
    },
    tight: 0.78,
    os: Os::X4,
    matched_cab: CabKind::Cab4x12Vintage,
    level: [8.7, 0.9, -6.3, -12.2, -16.4, -18.7, -19.6, -20.0, -20.1],
};

/// Fault line: heavy scooped high-gain head with pronounced rectifier sag and slow bounce.
const RECTIFIER: Voicing = Voicing {
    front: &[
        Eq::LowCut(82.0, 0.74),
        Eq::LowShelf(190.0, -2.1),
        Eq::Bell(1_050.0, 0.72, 3.4),
        Eq::HighShelf(2_600.0, 1.8),
    ],
    post: &[
        Eq::LowShelf(145.0, 4.4),
        Eq::Bell(450.0, 0.88, -3.8),
        Eq::Bell(2_550.0, 1.0, 2.7),
        Eq::HighShelf(5_300.0, -1.4),
    ],
    boost: Some(Boost {
        kind: BoostKind::Valve,
        gain: [1.0, 31.0],
        lean: 0.27,
        keeps: (142.0, 5_750.0),
    }),
    gain: [-3.0, 26.0],
    lean: 0.17,
    drift: 0.16,
    main_rail: 1.0,
    coupling_hz: 61.0,
    power: [-6.0, 8.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.32,
    load_attack: 0.018,
    bounce: 0.175,
    xfmr: 0.39,
    imp: Impedance {
        hz: 88.0,
        q: 1.18,
        db: 2.50,
        rise_db: 0.85,
    },
    tight: 0.88,
    os: Os::X4,
    matched_cab: CabKind::Cab4x12Vintage,
    level: [9.5, 0.9, -6.7, -12.4, -15.7, -17.4, -18.1, -18.3, -18.4],
};

/// Low sun: thick, dark doom head with fixed Baxandall-like shelving and heavy core compression.
const STONER: Voicing = Voicing {
    front: &[
        Eq::LowCut(38.0, 0.70),
        Eq::LowShelf(175.0, 4.2),
        Eq::HighShelf(1_850.0, -2.7),
        Eq::Bell(370.0, 0.76, 2.4),
    ],
    post: &[Eq::LowShelf(130.0, 1.8), Eq::HighShelf(2_800.0, -1.8)],
    boost: Some(Boost {
        kind: BoostKind::Valve,
        gain: [-2.0, 22.0],
        lean: 0.42,
        keeps: (48.0, 4_400.0),
    }),
    gain: [-1.0, 26.0],
    lean: 0.37,
    drift: 0.44,
    main_rail: 1.0,
    coupling_hz: 41.0,
    power: [-4.0, 13.0],
    power_class: PowerClass::PushPullAB,
    sag: 0.38,
    load_attack: 0.018,
    bounce: 0.23,
    xfmr: 0.68,
    imp: Impedance {
        hz: 103.0,
        q: 1.05,
        db: 2.10,
        rise_db: 0.52,
    },
    tight: 0.06,
    os: Os::X4,
    matched_cab: CabKind::Cab4x12Green,
    level: [9.8, 1.6, -5.8, -11.6, -15.2, -17.0, -17.7, -17.9, -18.0],
};

/// Cedar air: wide, near-linear acoustic amplifier with gentle top air and subtle warmth.
const ACOUSTIC: Voicing = Voicing {
    front: &[
        Eq::LowCut(44.0, 0.7),
        Eq::Bell(230.0, 1.1, -1.7),
        Eq::Bell(2_600.0, 1.2, -1.9),
    ],
    post: &[Eq::HighShelf(7_500.0, 2.5), Eq::HighCut(17_800.0, 0.7)],
    boost: None,
    gain: [-9.0, 3.0],
    lean: 0.012,
    drift: 0.018,
    main_rail: 4.5,
    coupling_hz: 27.0,
    power: [-5.0, 2.0],
    power_class: PowerClass::SolidState(5.0),
    sag: 0.008,
    load_attack: 0.018,
    bounce: 0.05,
    xfmr: 0.085,
    imp: Impedance::NONE,
    tight: 0.0,
    os: Os::X2,
    matched_cab: CabKind::Direct,
    level: [13.9, 11.6, 9.2, 6.8, 4.4, 2.1, -0.3, -2.7, -5.0],
};

/// Look up the circuit voicing for a modelled head (`None` for the `Drive` and `Tape` adapters).
fn voicing(kind: AmpKind) -> Option<&'static Voicing> {
    match kind {
        AmpKind::None | AmpKind::Tape => None,
        AmpKind::Suitcase => Some(&SUITCASE),
        AmpKind::Tweed => Some(&TWEED),
        AmpKind::Clean => Some(&CLEAN),
        AmpKind::Chime => Some(&CHIME),
        AmpKind::Stack => Some(&STACK),
        AmpKind::Modern => Some(&MODERN),
        AmpKind::Bass => Some(&BASS),
        AmpKind::Radio => Some(&RADIO),
        AmpKind::SmallStudio => Some(&SMALL_STUDIO),
        AmpKind::Plexi => Some(&PLEXI),
        AmpKind::Boutique => Some(&BOUTIQUE),
        AmpKind::JazzSolid => Some(&JAZZ_SOLID),
        AmpKind::California => Some(&CALIFORNIA),
        AmpKind::BritishHigh => Some(&BRITISH_HIGH),
        AmpKind::Rectifier => Some(&RECTIFIER),
        AmpKind::Stoner => Some(&STONER),
        AmpKind::Acoustic => Some(&ACOUSTIC),
    }
}

/// Resolve the default matched cabinet for an amplifier head (never returns `CabKind::Matched`).
pub fn matched_cab(kind: AmpKind) -> CabKind {
    match voicing(kind) {
        Some(v) => v.matched_cab,
        None => CabKind::Direct,
    }
}

/// Speaker-impedance interaction parameters for any head (`Impedance::NONE` for desk/tape/acoustic).
pub(crate) fn head_impedance(kind: AmpKind) -> Impedance {
    voicing(kind).map_or(Impedance::NONE, |v| v.imp)
}

/// Idle input bias of the boost, main, and power clipping stages.
fn hits(v: &Voicing) -> [Edge; 3] {
    let boost = v.boost.as_ref().map_or(0.0, |b| b.lean);
    let (power_bias, _) = v.power_class.transfer();
    [boost, v.lean, power_bias].map(Edge::at)
}

/// Clamp a control value to `0..=1`, resetting NaN/Inf to 0.
#[inline]
fn unit(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Head-only modelled amplifier stage (no speaker load, cone, cabinet curve, or mic).
pub struct Amp {
    v: Voicing,
    push: Smooth,
    front: Curve,
    post: Curve,
    now: Setting,
    twice: Twice,
    quad: Quad,
    edges_hit: [Edge; 3],
    gate: Gate,
    has_gate: bool,
    sides: [Side; 2],
    /// Loudness the power valves see, as a supply shared by both sides would.
    load: f32,
    lean_env: f32,
    load_up: Eases,
    load_down: Eases,
    lean_ease: Eases,
    /// Headroom of the power valves and drive gain against it, after the last chunk.
    room: f32,
    press: f32,
    coupling: f32,
    soften: Option<f32>,
    keeps: (f32, f32),
    flux_coef: f32,
    dc_coef: f32,
}

/// Derived linear stage gains for the current smoothed Drive value.
#[derive(Clone, Copy, Default)]
struct Setting {
    boost: f32,
    tight: f32,
    gain: f32,
    power: f32,
    makeup: f32,
}

/// Per-channel one-pole filter histories inside the amplifier head.
#[derive(Clone, Copy, Default)]
struct Side {
    thin: OnePole,
    round: OnePole,
    coupling: OnePole,
    soften: OnePole,
    flux: OnePole,
    dc: OnePole,
}

impl Side {
    /// Reset every channel filter state to zero.
    fn clear(&mut self) {
        *self = Self::default();
    }
}

impl Amp {
    /// Construct a head-only amplifier. Returns `None` for `AmpKind::None` and `AmpKind::Tape`.
    pub fn new(sample_rate: f32, kind: AmpKind, push: f32) -> Option<Self> {
        Self::with_mod(sample_rate, kind, push, AmpMod::Stock)
    }

    /// Modify a private copy of the circuit before computing filters and drive curves off-thread.
    pub fn with_mod(sample_rate: f32, kind: AmpKind, push: f32, circuit: AmpMod) -> Option<Self> {
        // Preserve every stock coefficient and use 4x oversampling for additional gain stages.
        let mut v = *voicing(kind)?;
        if circuit != AmpMod::Stock {
            // Push the existing input stage or fit a bright preamp ahead of a single-stage head.
            let hot = circuit == AmpMod::HotRod;
            v.os = Os::X4;
            let stage = v.boost.get_or_insert(Boost {
                kind: if hot {
                    BoostKind::Valve
                } else {
                    BoostKind::Jfet
                },
                gain: [0.0; 2],
                lean: if hot { 0.18 } else { 0.07 },
                keeps: if hot {
                    (60.0, 7200.0)
                } else {
                    (105.0, 12500.0)
                },
            });
            stage.gain = stage.gain.map(|db| db + if hot { 9.0 } else { 5.0 });
            if hot {
                // Lower supply headroom and shift grid bias for an asymmetric, sagging cascade.
                v.main_rail *= 0.79;
                v.lean += 0.11;
                v.sag = (v.sag + 0.13).min(0.55);
            } else {
                stage.keeps.0 = stage.keeps.0.max(105.0);
            }
            v.level = MOD_LEVELS[head_index(kind)][hot as usize];
        }
        // Derive the detector and interstage filters from the modified circuit.
        let sr = valid_rate(sample_rate);
        let fast_rate = sr * v.os.factor();
        let keeps = v.boost.as_ref().map_or((0.0, 1.0), |b| b.keeps);
        let has_gate = v.boost.as_ref().is_some_and(|b| b.kind.uses_gate());
        let mut amp = Self {
            v,
            push: Smooth::new(sr, 0.03, unit(push)),
            front: Curve::new(sr, v.front).levelled(),
            post: Curve::new(sr, v.post).levelled(),
            now: Setting::default(),
            twice: Twice::default(),
            quad: Quad::default(),
            edges_hit: hits(&v),
            gate: Gate::new(sr),
            has_gate,
            sides: [Side::default(); 2],
            load: 0.0,
            lean_env: 0.0,
            load_up: eases(sr, v.load_attack),
            load_down: eases(sr, v.bounce),
            lean_ease: eases(sr, 0.03),
            room: 1.0,
            press: 0.0,
            coupling: OnePole::coef(fast_rate, v.coupling_hz),
            soften: v.round_hz().map(|hz| OnePole::coef(fast_rate, hz)),
            keeps: (
                OnePole::coef(fast_rate, keeps.0),
                OnePole::coef(fast_rate, keeps.1),
            ),
            flux_coef: OnePole::coef(fast_rate, XFMR_HZ),
            dc_coef: OnePole::coef(sr, 12.0),
        };
        amp.set_up();
        amp.press = amp.now.power;
        Some(amp)
    }

    /// 0 is as clean as this amplifier gets, 1 is flat out.
    pub fn set(&mut self, push: f32) {
        self.push.set(unit(push));
    }

    /// Current smoothed Drive value in `0..=1`, used to align a newly swapped cabinet follower.
    pub(crate) fn current_drive(&self) -> f32 {
        self.push.now()
    }

    /// Snap Drive and recompute dependent supply settings against the current load.
    pub fn settle(&mut self) {
        self.push.snap();
        self.set_up();
        let droop = self.v.sag * self.load.clamp(0.0, 1.0);
        self.room = (1.0 - droop).max(0.45);
        self.press = self.now.power * (1.0 - 0.4 * droop) / self.room;
    }

    /// Forget all past audio and reset nonlinear/supply histories to idle.
    pub fn clear(&mut self) {
        self.front.clear();
        self.post.clear();
        self.twice = Twice::default();
        self.quad = Quad::default();
        self.edges_hit = hits(&self.v);
        self.gate.clear();
        self.sides.iter_mut().for_each(Side::clear);
        (self.load, self.lean_env) = (0.0, 0.0);
        self.room = 1.0;
        self.press = self.now.power;
    }

    /// Recompute stage gains in dB before converting to linear factors.
    fn set_up(&mut self) {
        let p = self.push.now();
        let between = |[a, b]: [f32; 2]| gain_of(a + (b - a) * p);
        let boost = self.v.boost.as_ref();
        self.now = Setting {
            boost: boost.map_or(1.0, |b| between(b.gain)),
            tight: if self.has_gate { self.v.tight * p } else { 0.0 },
            gain: between(self.v.gain),
            power: between(self.v.power),
            makeup: gain_of(between_steps(&self.v.level, p)),
        };
    }

    /// Process stereo audio in-place through the head-only circuit chain.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let total = l.len().min(r.len());
        if total == 0 {
            return;
        }
        // Chunk by MAX_BLOCK so fixed scratch fits any caller buffer size without allocation.
        for (bl, br) in l[..total]
            .chunks_mut(MAX_BLOCK)
            .zip(r[..total].chunks_mut(MAX_BLOCK))
        {
            bl.iter_mut()
                .chain(br.iter_mut())
                .for_each(|x| *x = sane(*x));
            if !self.front.is_flat() {
                self.front.process(bl, br);
            }
            let mut makeup = [1.0f32; MAX_BLOCK];
            let mut offset = 0;
            for (cl, cr) in bl.chunks_mut(PART).zip(br.chunks_mut(PART)) {
                let n = cl.len();
                if !self.push.settled() {
                    cl.iter().for_each(|_| _ = self.push.tick());
                }
                let before = self.now;
                self.set_up();
                self.valves(&before, cl, cr);
                let glide = Glide::new(before.makeup, self.now.makeup, n);
                for (i, slot) in makeup[offset..offset + n].iter_mut().enumerate() {
                    *slot = glide.at(i);
                }
                offset += n;
            }
            match self.v.os {
                Os::X2 => self.twice.rest(),
                Os::X4 => self.quad.rest(),
            }
            if !self.post.is_flat() {
                self.post.process(bl, br);
            }
            for ((a, b), g) in bl.iter_mut().zip(br.iter_mut()).zip(&makeup[..offset]) {
                *a *= *g;
                *b *= *g;
            }
        }
    }

    /// Run boost, main gain, coupling, power stage, transformer, DC cut, and gate for one PART chunk.
    #[inline]
    fn valves(&mut self, before: &Setting, l: &mut [f32], r: &mut [f32]) {
        let (v, n) = (&self.v, l.len());
        let peak = loudest(l).max(loudest(r));
        let grid = if v.boost.is_some() {
            soft(soft(peak * self.now.boost) * self.now.gain)
        } else {
            soft(peak * self.now.gain)
        };
        let lean_before = v.lean + v.drift * self.lean_env;
        self.lean_env = flush(self.lean_env + (grid - self.lean_env) * self.lean_ease[n]);
        let lean = Glide::new(lean_before, v.lean + v.drift * self.lean_env, n);
        let gain = Glide::new(before.gain, self.now.gain, n);

        // Shared power supply droop clamps headroom to >= 0.45 and drives the output stage harder.
        let droop = v.sag * self.load.clamp(0.0, 1.0);
        let target_room = (1.0 - droop).max(0.45);
        let room = Glide::new(
            std::mem::replace(&mut self.room, target_room),
            target_room,
            n,
        );
        let target_press = self.now.power * (1.0 - 0.4 * droop) / target_room;
        let press = Glide::new(
            std::mem::replace(&mut self.press, target_press),
            target_press,
            n,
        );

        let boost = v.boost.as_ref().map(|b| BoostRun {
            gain: Glide::new(before.boost, self.now.boost, n),
            bias: b.lean,
            rail: b.kind.rail(),
            keeps: self.keeps,
        });
        let stages = Stages {
            boost,
            gain,
            lean,
            main_rail: v.main_rail,
            press,
            room,
            power_class: v.power_class,
            coupling: self.coupling,
            soften: self.soften,
            xfmr: v.xfmr,
            flux_coef: self.flux_coef,
        };
        let sides = &mut self.sides;
        let edges = &mut self.edges_hit;
        let mut peak_power = 0.0f32;
        match v.os {
            Os::X2 => {
                self.twice.bend(l, r, |four| {
                    peak_power = stages.play(four, sides, edges, Edge::bend_four);
                });
            }
            Os::X4 => {
                self.quad.bend(l, r, |eight| {
                    peak_power = stages.play(eight, sides, edges, Edge::bend);
                });
            }
        }
        // Apply base-rate 12 Hz DC cut and optional noise gate after decimation.
        let gate = if self.has_gate {
            self.gate.next(peak, self.now.tight, n)
        } else {
            Glide::new(1.0, 1.0, n)
        };
        for (side, x) in self.sides.iter_mut().zip([l, r]) {
            for (i, x) in x.iter_mut().enumerate() {
                *x = side.dc.high(*x, self.dc_coef) * gate.at(i);
            }
        }
        let ease = if peak_power > self.load {
            self.load_up[n]
        } else {
            self.load_down[n]
        };
        self.load = flush(self.load + (peak_power - self.load) * ease);
    }
}

/// Active boost parameters for a single PART chunk.
struct BoostRun {
    gain: Glide,
    bias: f32,
    rail: f32,
    keeps: (f32, f32),
}

/// Oversampled nonlinear stages of a head for one PART chunk.
struct Stages {
    boost: Option<BoostRun>,
    gain: Glide,
    lean: Glide,
    main_rail: f32,
    press: Glide,
    room: Glide,
    power_class: PowerClass,
    coupling: f32,
    soften: Option<f32>,
    xfmr: f32,
    flux_coef: f32,
}

impl Stages {
    /// Process `frames` (interleaved stereo subframes at 2x or 4x) and return clamped power peak.
    #[inline]
    fn play<const N: usize>(
        &self,
        frames: &mut [[f32; N]],
        sides: &mut [Side; 2],
        edges: &mut [Edge; 3],
        mut bend: impl FnMut(&mut Edge, &mut [f32; N]),
    ) -> f32 {
        if let Some(boost) = &self.boost {
            let inv_rail = 1.0 / boost.rail;
            let rest = firm(boost.bias);
            for (i, x) in frames.iter_mut().enumerate() {
                let scale = boost.gain.at(i) * inv_rail;
                x.iter_mut().for_each(|v| *v = *v * scale + boost.bias);
                bend(&mut edges[0], x);
                x.iter_mut().for_each(|v| *v = (*v - rest) * boost.rail);
            }
            for x in frames.iter_mut() {
                for [a, b] in x.as_chunks_mut::<2>().0 {
                    for (side, v) in sides.iter_mut().zip([a, b]) {
                        let thin = side.thin.high(*v, boost.keeps.0);
                        *v = side.round.low(thin, boost.keeps.1);
                    }
                }
            }
        }

        let inv_main = 1.0 / self.main_rail;
        for (i, x) in frames.iter_mut().enumerate() {
            let (gain, lean) = (self.gain.at(i), self.lean.at(i));
            let scale = gain * inv_main;
            let rest = firm(lean);
            x.iter_mut().for_each(|v| *v = *v * scale + lean);
            bend(&mut edges[1], x);
            x.iter_mut().for_each(|v| *v = (*v - rest) * self.main_rail);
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

        let (power_bias, power_rail) = self.power_class.transfer();
        let inv_power = 1.0 / power_rail;
        let power_rest = firm(power_bias);
        let mut peak_power = 0.0f32;
        for (i, x) in frames.iter_mut().enumerate() {
            let (push, room) = (self.press.at(i), self.room.at(i));
            let in_scale = push * inv_power;
            let out_scale = power_rail * room;
            x.iter_mut().for_each(|v| *v = *v * in_scale + power_bias);
            bend(&mut edges[2], x);
            x.iter_mut()
                .for_each(|v| *v = (*v - power_rest) * out_scale);
            peak_power = x.iter().fold(peak_power, |m, v| m.max(v.abs()));
        }

        // Bounded low-frequency transformer saturation; skipped identically when xfmr == 0.
        if self.xfmr > 0.0 {
            let k = 1.0 + 3.5 * self.xfmr;
            let inv_k = 1.0 / k;
            for x in frames.iter_mut() {
                for [a, b] in x.as_chunks_mut::<2>().0 {
                    for (side, v) in sides.iter_mut().zip([a, b]) {
                        let lo = side.flux.low(*v, self.flux_coef);
                        *v += self.xfmr * (soft(k * lo) * inv_k - lo);
                    }
                }
            }
        }

        peak_power.clamp(0.0, 1.0)
    }
}

/// Extra drive-smoothed scalar makeup for the `None` (`Drive`) and `Tape` adapters.
struct AdapterTrim {
    row: &'static [f32; STEPS],
    push: Smooth,
    gain: f32,
}

impl AdapterTrim {
    /// Build a 30 ms follower initialized to the prepared Drive value.
    fn new(sample_rate: f32, row: &'static [f32; STEPS], push: f32) -> Self {
        let push = Smooth::new(sample_rate, 0.03, unit(push));
        let gain = gain_of(between_steps(row, push.now()));
        Self { row, push, gain }
    }

    /// Update target Drive value.
    fn set(&mut self, push: f32) {
        self.push.set(unit(push));
    }

    /// Snap follower and recompute makeup gain.
    fn settle(&mut self) {
        self.push.snap();
        self.gain = gain_of(between_steps(self.row, self.push.now()));
    }

    /// Re-sync cached gain on clear without altering the Drive target.
    fn clear(&mut self) {
        self.gain = gain_of(between_steps(self.row, self.push.now()));
    }

    /// Apply smoothed makeup, skipping scalar multiplication when settled at unity.
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.push.settled() && self.gain == 1.0 {
            return;
        }
        for (cl, cr) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
            let n = cl.len();
            let before = self.gain;
            if !self.push.settled() {
                cl.iter().for_each(|_| _ = self.push.tick());
                self.gain = gain_of(between_steps(self.row, self.push.now()));
            }
            if before == self.gain {
                if self.gain != 1.0 {
                    let g = self.gain;
                    cl.iter_mut().chain(cr.iter_mut()).for_each(|x| *x *= g);
                }
            } else {
                let glide = Glide::new(before, self.gain, n);
                for (i, (a, b)) in cl.iter_mut().zip(cr.iter_mut()).enumerate() {
                    let g = glide.at(i);
                    *a *= g;
                    *b *= g;
                }
            }
        }
    }
}

/// Complete front-end head: plain `Drive`, `Tape`, or any of the 17 modelled `Amp` heads.
pub(crate) struct Front {
    kind: AmpKind,
    circuit: AmpMod,
    body: Body,
}

enum Body {
    Desk(Box<Drive>, AdapterTrim),
    Amp(Box<Amp>),
    Tape(Box<Tape>, AdapterTrim),
}

impl Front {
    /// Construct the front-end head off the audio thread.
    #[cfg(test)]
    pub(crate) fn new(sample_rate: f32, kind: AmpKind, push: f32) -> Self {
        Self::with_mod(sample_rate, kind, push, AmpMod::Stock)
    }

    /// Leave adapters untouched so choosing a circuit cannot reset a running tape or desk.
    pub(crate) fn with_mod(sample_rate: f32, kind: AmpKind, push: f32, circuit: AmpMod) -> Self {
        // Normalize the adapter selection before comparing live heads.
        let circuit = if matches!(kind, AmpKind::None | AmpKind::Tape) {
            AmpMod::Stock
        } else {
            circuit
        };
        let sr = valid_rate(sample_rate);
        let push = unit(push);
        let body = match Amp::with_mod(sr, kind, push, circuit) {
            Some(amp) => Body::Amp(Box::new(amp)),
            None if kind == AmpKind::Tape => Body::Tape(
                Box::new(Tape::new(sr, push)),
                AdapterTrim::new(sr, &TAPE_LEVEL, push),
            ),
            None => Body::Desk(
                Box::new(Drive::new(sr, push)),
                AdapterTrim::new(sr, &NONE_LEVEL, push),
            ),
        };
        Self {
            kind,
            circuit,
            body,
        }
    }

    /// Update Drive target for both head and any adapter extra trim.
    pub(crate) fn set(&mut self, push: f32) {
        let push = unit(push);
        match &mut self.body {
            Body::Desk(x, trim) => {
                x.set(push);
                trim.set(push);
            }
            Body::Amp(x) => x.set(push),
            Body::Tape(x, trim) => {
                x.set(push);
                trim.set(push);
            }
        }
    }

    /// Return the current smoothed Drive value (`0..=1`).
    pub(crate) fn current_drive(&self) -> f32 {
        match &self.body {
            Body::Desk(_, trim) | Body::Tape(_, trim) => trim.push.now(),
            Body::Amp(x) => x.current_drive(),
        }
    }

    /// Process stereo buffers in-place through the head.
    pub(crate) fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if n == 0 {
            return;
        }
        let (l, r) = (&mut l[..n], &mut r[..n]);
        match &mut self.body {
            Body::Desk(x, trim) => {
                x.process(l, r);
                trim.process(l, r);
            }
            Body::Amp(x) => x.process(l, r),
            Body::Tape(x, trim) => {
                x.process(l, r);
                trim.process(l, r);
            }
        }
    }

    #[cfg(test)]
    /// Freeze wobble delay when measuring Tape aliasing.
    pub(crate) fn freeze_tape_wobble(&mut self) {
        if let Body::Tape(x, _) = &mut self.body {
            x.freeze_wobble();
        }
    }
}

impl Part for Front {
    fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
        self.process(l, r);
    }

    /// Keep the state of the same head and circuit so ordinary Drive edits never reset it.
    fn follow(&mut self, other: &Self) -> bool {
        self.kind == other.kind && self.circuit == other.circuit
    }

    fn settle(&mut self) {
        match &mut self.body {
            Body::Desk(x, trim) => {
                x.settle();
                trim.settle();
            }
            Body::Amp(x) => x.settle(),
            Body::Tape(x, trim) => {
                x.settle();
                trim.settle();
            }
        }
    }

    fn clear(&mut self) {
        match &mut self.body {
            Body::Desk(x, trim) => {
                x.clear();
                trim.clear();
            }
            Body::Amp(x) => x.clear(),
            Body::Tape(x, trim) => {
                x.clear();
                trim.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::cab::Cab;
    use crate::fx::level;
    use rh_lab as lab;
    use rh_model::MicKind;

    const SR: f32 = 48_000.0;

    /// All 17 modelled heads (excluding the None and Tape adapters).
    const MODELLED: [AmpKind; 17] = [
        AmpKind::Suitcase,
        AmpKind::Tweed,
        AmpKind::Clean,
        AmpKind::Chime,
        AmpKind::Stack,
        AmpKind::Modern,
        AmpKind::Bass,
        AmpKind::Radio,
        AmpKind::SmallStudio,
        AmpKind::Plexi,
        AmpKind::Boutique,
        AmpKind::JazzSolid,
        AmpKind::California,
        AmpKind::BritishHigh,
        AmpKind::Rectifier,
        AmpKind::Stoner,
        AmpKind::Acoustic,
    ];

    fn sine(hz: f32, level: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                level * (i as f64 * hz as f64 / SR as f64 * std::f64::consts::TAU).sin() as f32
            })
            .collect()
    }

    /// Play a dual-mono signal through the head alone.
    fn play_head(kind: AmpKind, push: f32, x: &[f32]) -> Vec<f32> {
        let mut amp = Amp::new(SR, kind, push).unwrap();
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for (l, r) in l.chunks_mut(100).zip(r.chunks_mut(100)) {
            amp.process(l, r);
        }
        l
    }

    /// Play a dual-mono signal through a matched head + cabinet + Dynamic57 rig.
    fn play_matched(kind: AmpKind, push: f32, x: &[f32]) -> Vec<f32> {
        let mut front = Front::new(SR, kind, push);
        let mut cab = Cab::new(SR, kind, CabKind::Matched, MicKind::Dynamic57, push);
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for (l, r) in l.chunks_mut(100).zip(r.chunks_mut(100)) {
            front.process(l, r);
            if let Some(cab) = &mut cab {
                cab.process(l, r);
            }
        }
        l
    }

    /// Small-signal response of a matched cabinet + front tone stack in dB against 1 kHz.
    /// Measure small-signal legacy cabinet curve (front + coupling + cab) relative to 1 kHz,
    /// and verify the full modelled head+cab matches it plus the analytical interstage rounding LP.
    fn matched_curve(kind: AmpKind, hz: f32) -> (f32, f32) {
        let v = voicing(kind).unwrap();
        let linear_level = |f: f32| {
            let mut front = Curve::new(SR, v.front).levelled();
            let mut hp = OnePole::default();
            let hp_coef = OnePole::coef(SR, v.coupling_hz);
            let mut cab = Cab::new(SR, kind, CabKind::Matched, MicKind::Dynamic57, 0.0).unwrap();
            let x = sine(f, 0.004, 24_000);
            let (mut l, mut r) = (x.clone(), x);
            for (l, r) in l.chunks_mut(100).zip(r.chunks_mut(100)) {
                front.process(l, r);
                for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                    let y = hp.high(*a, hp_coef);
                    *a = y;
                    *b = y;
                }
                cab.process(l, r);
            }
            lab::db(lab::rms(&l[12_000..]))
        };
        let full_level = |f: f32| {
            let y = play_matched(kind, 0.0, &sine(f, 0.004, 24_000));
            lab::db(lab::rms(&y[12_000..]))
        };
        let head_hf_db = |f: f32| -> f32 {
            let fast = SR * v.os.factor();
            // First-order ADAA averages adjacent fast-rate samples (cos(pi*f/fast) per stage).
            let stages = if v.boost.is_some() { 3 } else { 2 };
            let adaa = |freq: f32| {
                (std::f32::consts::PI * freq / fast)
                    .cos()
                    .abs()
                    .powi(stages)
            };
            let mut db = 20.0 * (adaa(f) / adaa(1_000.0)).log10();
            if let Some(cut) = v.round_hz() {
                let a = OnePole::coef(fast, cut);
                let mag2 = |freq: f32| {
                    let w = std::f32::consts::TAU * freq / fast;
                    let b = 1.0 - a;
                    (a * a) / (1.0 + b * b - 2.0 * b * w.cos())
                };
                db += 10.0 * (mag2(f) / mag2(1_000.0)).log10();
            }
            db
        };
        let linear = linear_level(hz) - linear_level(1_000.0);
        let full_minus_hf = (full_level(hz) - full_level(1_000.0)) - head_hf_db(hz);
        (linear, full_minus_hf)
    }

    // Verify the legacy matched rigs recover their original small-signal cabinet curves up to a scalar.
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
                let (linear, full) = matched_curve(kind, hz);
                assert!(
                    (linear - wanted).abs() < 1.5,
                    "{kind:?} linear at {hz} Hz: {linear:.1} dB, meant {wanted}"
                );
                assert!(
                    (full - wanted).abs() < 1.5,
                    "{kind:?} full at {hz} Hz: {full:.1} dB, meant {wanted}"
                );
            }
        }
    }

    /// Measure average loudness change of a Front head across the four dry guitar takes at Drive `push`.
    fn head_delta(kind: AmpKind, push: f32) -> f32 {
        let mut front = Front::new(SR, kind, push);
        level::played(|l, r| front.process(l, r))
    }

    /// Current committed level row for any head (Voicing.level or adapter extra row).
    fn current_row(kind: AmpKind) -> &'static [f32; STEPS] {
        match kind {
            AmpKind::None => &NONE_LEVEL,
            AmpKind::Tape => &TAPE_LEVEL,
            _ => &voicing(kind).unwrap().level,
        }
    }

    // Measure the modified heads against the same four dry guitar parts as Stock.
    #[test]
    fn modified_heads_match_dry_guitar() {
        for kind in MODELLED {
            for mode in [AmpMod::PreampBoost, AmpMod::HotRod] {
                // Include a corrected row in failures so circuit changes can be recalibrated.
                let mut row = MOD_LEVELS[head_index(kind)][(mode == AmpMod::HotRod) as usize];
                let mut worst = 0.0_f32;
                for (i, db) in row.iter_mut().enumerate() {
                    // Sweep the full drive taper including clean and fully saturated settings.
                    let mut amp = Amp::with_mod(SR, kind, i as f32 / 8.0, mode).unwrap();
                    let delta = level::played(|l, r| amp.process(l, r));
                    worst = worst.max(delta.abs());
                    *db -= delta;
                }
                assert!(worst < 0.30, "{kind:?} {mode:?} {row:.1?} {worst:.2}");
            }
        }
    }

    // Verify all 19 head level rows keep Front-only loudness within 0.30 dB of dry at every knot.
    #[test]
    fn rows_of_levels_are_up_to_date() {
        let mut old = Vec::new();
        for kind in ALL_HEADS {
            let now = current_row(kind);
            let mut needed = [0.0f32; STEPS];
            let mut worst = 0.0f32;
            for i in 0..STEPS {
                let p = i as f32 / (STEPS - 1) as f32;
                let delta = head_delta(kind, p);
                worst = worst.max(delta.abs());
                let raw = if kind == AmpKind::None && i == 0 {
                    0.0
                } else {
                    ((now[i] - delta) * 10.0).round() / 10.0
                };
                needed[i] = if raw == 0.0 { 0.0 } else { raw };
            }
            if worst > 0.30 {
                old.push(format!("{kind:?} (worst {worst:.2} dB): {needed:.1?}"));
            }
        }
        assert!(
            old.is_empty(),
            "new head level rows for:\n{}",
            old.join("\n")
        );
    }

    // Verify legacy strict <-60 dB aliasing on Chime/Stack/Modern matched routes plus gate closure.
    #[test]
    fn the_loud_ones_stay_clean_and_closed_when_driven_hard() {
        for kind in [AmpKind::Chime, AmpKind::Stack, AmpKind::Modern] {
            let mut front = Front::new(SR, kind, 1.0);
            let mut cab = Cab::new(SR, kind, CabKind::Matched, MicKind::Dynamic57, 1.0).unwrap();
            let (stray_l, stray_r) = level::stray_stereo(0.12, |l, r| {
                front.process(l, r);
                cab.process(l, r);
            });
            assert!(
                stray_l < -60.0 && stray_r < -60.0,
                "{kind:?}: ({stray_l:.1}, {stray_r:.1}) dB of foreign notes"
            );
            let hiss: Vec<f32> = level::noise(48_000).iter().map(|x| x * 3e-5).collect();
            let y = play_head(kind, 1.0, &hiss);
            assert!(lab::db(lab::rms(&y[24_000..])) < -80.0, "{kind:?}");
        }
    }

    // Verify Drive adds harmonics while keeping loudness steady across all modelled heads.
    #[test]
    fn drive_adds_colour_and_keeps_the_loudness() {
        let legacy = [
            AmpKind::Suitcase,
            AmpKind::Tweed,
            AmpKind::Clean,
            AmpKind::Chime,
            AmpKind::Stack,
            AmpKind::Modern,
            AmpKind::Bass,
            AmpKind::Radio,
        ];
        for kind in MODELLED {
            // Radio's 680 Hz peak and Stoner's heavy low-mid Baxandall boost sit right on the test
            // sine, so those two are loud when clean and compress harder under saturation.
            let (hz, slack) = match kind {
                AmpKind::Radio => (680.0, 7.0),
                AmpKind::Stoner => (220.0, 7.0),
                _ => (220.0, 4.0),
            };
            let x = sine(hz, 0.2, 48_000);
            let colour = |push: f32| {
                let y = play_matched(kind, push, &x);
                let y = &y[12_000..12_000 + 32_768];
                let power = |k: u32| 10f32.powf(lab::level_at(y, SR, hz * k as f32) / 10.0);
                let more = (3..9).map(power).sum::<f32>() / power(1);
                (10.0 * more.log10(), lab::db(lab::rms(y)))
            };
            let [clean, some, full] = [0.0, 0.5, 1.0].map(colour);
            assert!(clean.0 < -28.0, "{kind:?} clean: {:.0} dB", clean.0);
            if legacy.contains(&kind) {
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
            } else if !matches!(kind, AmpKind::JazzSolid | AmpKind::Acoustic) {
                // High-gain/doom heads saturate heavily by Drive 0.5 and thicken further to 1.0.
                assert!(
                    some.0 > clean.0 + 3.0 && full.0 > some.0 + 1.0,
                    "{kind:?}: {:.0} {:.0} {:.0} dB",
                    clean.0,
                    some.0,
                    full.0
                );
                assert!(
                    (some.1 - clean.1).abs() < slack + 1.0
                        && (full.1 - clean.1).abs() < slack + 1.5,
                    "{kind:?}: {:.1} {:.1} {:.1} dB",
                    clean.1,
                    some.1,
                    full.1
                );
            } else {
                assert!(
                    (some.1 - clean.1).abs() < slack && (full.1 - clean.1).abs() < slack,
                    "{kind:?}: {:.1} {:.1} {:.1} dB",
                    clean.1,
                    some.1,
                    full.1
                );
            }
        }
    }

    #[test]
    fn damped_notes_stop_dead_on_the_modern_one_and_ringing_ones_sing() {
        let after = |fall: f32, secs: f32| {
            let x: Vec<f32> = sine(82.4, 0.3, 96_000)
                .iter()
                .enumerate()
                .map(|(i, x)| x * gain_of(-fall * i as f32 / SR))
                .collect();
            let y = play_matched(AmpKind::Modern, 0.9, &x);
            let at = (secs * SR) as usize;
            lab::db(lab::rms(&y[at..at + 2_400]) / lab::rms(&y[..2_400]))
        };
        assert!(after(12.0, 1.8) > -6.0, "sings: {:.1} dB", after(12.0, 1.8));
        assert!(after(150.0, 0.16) < -18.0, "{:.1} dB", after(150.0, 0.16));
    }

    #[test]
    fn a_loud_chord_blooms() {
        let mut amp = Amp::new(SR, AmpKind::Tweed, 0.6).unwrap();
        let mut l = sine(196.0, 0.5, 24_000);
        let mut r = l.clone();
        amp.process(&mut l, &mut r);
        let level = |ms: usize| lab::db(lab::rms(&l[ms * 48..(ms + 10) * 48]));
        assert!(level(4) > level(120) + 0.8, "{} {}", level(4), level(120));
    }

    #[test]
    fn harmonics_do_not_fold_back() {
        let y = play_head(AmpKind::Tweed, 0.7, &sine(5_000.0, 0.2, 48_000));
        let y = &y[12_000..12_000 + 32_768];
        let base = lab::level_at(y, SR, 5_000.0);
        for hz in [2_000.0, 3_000.0, 7_000.0, 8_000.0] {
            let stray = lab::level_at(y, SR, hz) - base;
            assert!(stray < -48.0, "{hz} Hz at {stray:.0} dB");
        }
    }

    #[test]
    fn turning_the_knob_is_smooth_and_silence_stays_silent() {
        for kind in MODELLED {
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
            let tone = sine(229.2, 0.2, 19_200);
            let most = [0.0, 0.5, 1.0].map(|push| level::fizz(&play_head(kind, push, &tone)));
            let most = most.into_iter().fold(-90.0, f32::max);
            let turning = level::fizz(&out);
            assert!(
                lab::finite(&out) && turning < most + 2.0,
                "{kind:?}: {turning:.0} against {most:.0} dB"
            );
            amp.clear();
            let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
            amp.process(&mut l, &mut r);
            assert_eq!(lab::peak(&l), 0.0);
        }
    }

    // Verify matched_cab never returns Matched and maps adapters/Acoustic to Direct.
    #[test]
    fn matched_cab_resolves_all_nineteen_heads_without_recursion() {
        for kind in ALL_HEADS {
            let cab = matched_cab(kind);
            assert_ne!(cab, CabKind::Matched, "{kind:?}");
        }
        assert_eq!(matched_cab(AmpKind::None), CabKind::Direct);
        assert_eq!(matched_cab(AmpKind::Tape), CabKind::Direct);
        assert_eq!(matched_cab(AmpKind::Acoustic), CabKind::Direct);
        assert_eq!(matched_cab(AmpKind::SmallStudio), CabKind::Combo1x8);
        assert_eq!(matched_cab(AmpKind::Plexi), CabKind::Cab4x12Green);
        assert_eq!(matched_cab(AmpKind::Boutique), CabKind::Cab2x12Closed);
        assert_eq!(matched_cab(AmpKind::JazzSolid), CabKind::Combo2x12Open);
        assert_eq!(matched_cab(AmpKind::California), CabKind::Combo1x12American);
        assert_eq!(matched_cab(AmpKind::BritishHigh), CabKind::Cab4x12Vintage);
        assert_eq!(matched_cab(AmpKind::Rectifier), CabKind::Cab4x12Vintage);
        assert_eq!(matched_cab(AmpKind::Stoner), CabKind::Cab4x12Green);
    }

    // Verify all 19 heads (Direct + matched cab) and Dirt->head combos meet Section 8.2 aliasing limits.
    #[test]
    fn all_heads_and_dirt_into_heads_stay_below_aliasing_limit() {
        use crate::fx::dirt::Dirt;
        use rh_model::DirtKind;

        let mut worst_direct = (-200.0f32, String::new());
        for kind in ALL_HEADS {
            for push in [0.0, 0.5, 1.0] {
                let mut front = Front::new(SR, kind, push);
                front.freeze_tape_wobble();
                let (sl, sr) = level::stray_stereo(0.12, |l, r| front.process(l, r));
                let peak = sl.max(sr);
                if peak > worst_direct.0 {
                    worst_direct = (peak, format!("{kind:?}/Direct@{push}"));
                }
                assert!(
                    sl < -52.0 && sr < -52.0,
                    "{kind:?}/Direct@{push}: ({sl:.1}, {sr:.1}) dB"
                );

                // Also check matched rig with default mic.
                let mut front = Front::new(SR, kind, push);
                front.freeze_tape_wobble();
                let mut cab = Cab::new(SR, kind, CabKind::Matched, MicKind::Dynamic57, push);
                let (sl, sr) = level::stray_stereo(0.12, |l, r| {
                    front.process(l, r);
                    if let Some(c) = &mut cab {
                        c.process(l, r);
                    }
                });
                assert!(
                    sl < -52.0 && sr < -52.0,
                    "{kind:?}/Matched@{push}: ({sl:.1}, {sr:.1}) dB"
                );
            }

            // Dirt {Overdrive, Distortion, Fuzz} at (0.65, 0.55) into every head at Drive 0.75.
            for dirt_kind in [DirtKind::Overdrive, DirtKind::Distortion, DirtKind::Fuzz] {
                for cab_sel in [CabKind::Direct, CabKind::Matched] {
                    let mut dirt = Dirt::new(SR, dirt_kind, 0.65, 0.55).unwrap();
                    let mut front = Front::new(SR, kind, 0.75);
                    front.freeze_tape_wobble();
                    let mut cab = Cab::new(SR, kind, cab_sel, MicKind::Dynamic57, 0.75);
                    let (sl, sr) = level::stray_stereo(0.12, |l, r| {
                        dirt.process(l, r);
                        front.process(l, r);
                        if let Some(c) = &mut cab {
                            c.process(l, r);
                        }
                    });
                    assert!(
                        sl < -52.0 && sr < -52.0,
                        "{dirt_kind:?}->{kind:?}/{cab_sel:?}: ({sl:.1}, {sr:.1}) dB"
                    );
                }
            }
        }
        // Multi-rate aliasing stress check at 44.1, 96, and 192 kHz on high-gain & 2x heads.
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            for kind in [
                AmpKind::Suitcase,
                AmpKind::Clean,
                AmpKind::SmallStudio,
                AmpKind::Plexi,
                AmpKind::BritishHigh,
                AmpKind::Rectifier,
                AmpKind::Modern,
                AmpKind::Tape,
            ] {
                let mut front = Front::new(rate, kind, 1.0);
                front.freeze_tape_wobble();
                let (sl, sr) = level::stray_stereo_at(rate, 0.12, |l, r| front.process(l, r));
                assert!(
                    sl < -52.0 && sr < -52.0,
                    "sr={rate} {kind:?}/Direct@1.0: ({sl:.1}, {sr:.1}) dB"
                );
            }
        }
        println!(
            "worst Direct aliasing: {:.1} dB ({})",
            worst_direct.0, worst_direct.1
        );
    }
}
