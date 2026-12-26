//! Loudspeaker cabinet and microphone simulation after the amplifier head.
//!
//! ```text
//! head -> speaker impedance load -> cone excursion -> speaker EQ
//!      -> cabinet edge reflections -> microphone EQ + arrivals + width -> calibrated trim
//! ```
//!
//! `CabKind::Matched` resolves once off-thread via [`super::amp::matched_cab`]. `CabKind::Direct`
//! returns `None` from [`Cab::new`] with zero allocations, zero phase shift, and the microphone
//! retained on the patch without audible effect.

use super::amp::{head_impedance, head_index, matched_cab, Impedance};
use super::cab_levels;
use super::eq::{Curve, Eq};
use super::parts::{
    between_steps, eases, flush, gain_of, loudest, sane, smoothstep, soft, valid_rate, Eases,
    Glide, Line, OnePole, Svf, PART,
};
use super::smooth::Smooth;
use super::swap::Part;
use crate::MAX_BLOCK;
use rh_model::{AmpKind, CabKind, MicKind};

/// Maximum discrete early reflection taps for either cabinet edges or a microphone.
const MAX_TAPS: usize = 3;
/// Edge reflection low-pass cutoff in hertz.
const EDGE_LP_HZ: f32 = 2_400.0;
/// Cone low-frequency excursion sensing corner in hertz.
const CONE_HZ: f32 = 190.0;
/// 25 microsecond phase offset on the ribbon branch of `Blend57121`.
const BLEND_OFFSET_SECS: f32 = 0.000_025;
/// Flat zero dB trim row for untrimmed calibration runs.
#[cfg(test)]
const ZERO_ROW: [f32; cab_levels::KNOTS] = [0.0; cab_levels::KNOTS];

/// All 14 physical cabinets in canonical table order (excluding `Matched` and `Direct`).
#[cfg(test)]
pub(crate) const PHYSICAL_CABS: [CabKind; cab_levels::PHYSICAL_CABS] = [
    CabKind::Combo1x8,
    CabKind::Combo1x12Tweed,
    CabKind::Combo1x12American,
    CabKind::Combo2x12Open,
    CabKind::Combo2x12Alnico,
    CabKind::Cab2x12Closed,
    CabKind::Cab4x12Green,
    CabKind::Cab4x12Vintage,
    CabKind::Cab4x12Scooped,
    CabKind::Cab1x15Warm,
    CabKind::Cab4x10Bass,
    CabKind::Cab8x10Fridge,
    CabKind::Suitcase4x12,
    CabKind::PocketRadio,
];

/// All 6 microphones in canonical table order.
#[cfg(test)]
pub(crate) const ALL_MICS: [MicKind; cab_levels::MICS] = [
    MicKind::Dynamic57,
    MicKind::DynamicOffAxis,
    MicKind::Ribbon121,
    MicKind::Condenser87,
    MicKind::Blend57121,
    MicKind::RoomMic,
];

/// Resolve `CabKind::Matched` using the head's matched cabinet; leave explicit selections as-is.
pub fn resolve_cab(head: AmpKind, selected: CabKind) -> CabKind {
    match selected {
        CabKind::Matched => matched_cab(head),
        other => other,
    }
}

/// Exhaustive table index (`0..14`) for a resolved physical cabinet (`None` for Matched/Direct).
const fn physical_cab_index(cab: CabKind) -> Option<usize> {
    match cab {
        CabKind::Matched | CabKind::Direct => None,
        CabKind::Combo1x8 => Some(0),
        CabKind::Combo1x12Tweed => Some(1),
        CabKind::Combo1x12American => Some(2),
        CabKind::Combo2x12Open => Some(3),
        CabKind::Combo2x12Alnico => Some(4),
        CabKind::Cab2x12Closed => Some(5),
        CabKind::Cab4x12Green => Some(6),
        CabKind::Cab4x12Vintage => Some(7),
        CabKind::Cab4x12Scooped => Some(8),
        CabKind::Cab1x15Warm => Some(9),
        CabKind::Cab4x10Bass => Some(10),
        CabKind::Cab8x10Fridge => Some(11),
        CabKind::Suitcase4x12 => Some(12),
        CabKind::PocketRadio => Some(13),
    }
}

/// Exhaustive table index (`0..6`) for a microphone selection.
const fn mic_index(mic: MicKind) -> usize {
    match mic {
        MicKind::Dynamic57 => 0,
        MicKind::DynamicOffAxis => 1,
        MicKind::Ribbon121 => 2,
        MicKind::Condenser87 => 3,
        MicKind::Blend57121 => 4,
        MicKind::RoomMic => 5,
    }
}

/// Physical cabinet voicing and reflection specification.
struct CabSpec {
    /// Fundamental cabinet/cone resonance frequency in hertz.
    res_hz: f32,
    /// Cone low-frequency excursion stiffening factor.
    cone: f32,
    /// Speaker frequency-response moves before any reference inversion.
    speaker: &'static [Eq],
    /// Signed linear early reflections `(left_ms, right_ms, gain)`.
    edges: &'static [(f32, f32, f32)],
    /// Reference head for the eight inherited recorded speaker curves (uses integer `Line::tap`).
    legacy_ref: Option<AmpKind>,
}

/// Close reference microphone EQ (all sections invertible by negating dB).
const DYNAMIC_57_EQ: &[Eq] = &[
    Eq::LowShelf(165.0, 1.2),
    Eq::Bell(470.0, 1.1, -1.1),
    Eq::Bell(3_850.0, 1.15, 2.6),
    Eq::HighShelf(8_200.0, -1.5),
];

/// Inverse of `DYNAMIC_57_EQ`, appended once to the eight inherited recorded speaker curves.
const INV_DYNAMIC_57_EQ: &[Eq] = &[
    Eq::LowShelf(165.0, -1.2),
    Eq::Bell(470.0, 1.1, 1.1),
    Eq::Bell(3_850.0, 1.15, -2.6),
    Eq::HighShelf(8_200.0, 1.5),
];

const COMBO_1X8: CabSpec = CabSpec {
    res_hz: 138.0,
    cone: 0.58,
    speaker: &[
        Eq::LowCut(96.0, 1.04),
        Eq::Bell(138.0, 1.25, 4.3),
        Eq::Bell(365.0, 0.84, -2.1),
        Eq::Bell(760.0, 1.45, 2.6),
        Eq::Bell(1_190.0, 3.2, -1.8),
        Eq::Bell(2_020.0, 1.45, 3.5),
        Eq::Bell(3_180.0, 2.2, 3.1),
        Eq::Bell(4_120.0, 4.8, -3.2),
        Eq::HighCut(4_380.0, 0.90),
        Eq::HighCut(5_680.0, 0.72),
    ],
    edges: &[
        (0.33, 0.39, -0.18),
        (0.74, 0.67, 0.115),
        (1.95, 2.18, 0.085),
    ],
    legacy_ref: None,
};

const COMBO_1X12_TWEED: CabSpec = CabSpec {
    res_hz: 112.0,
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
    legacy_ref: Some(AmpKind::Tweed),
};

const COMBO_1X12_AMERICAN: CabSpec = CabSpec {
    res_hz: 104.0,
    cone: 0.34,
    speaker: &[
        Eq::LowCut(65.0, 0.88),
        Eq::Bell(104.0, 1.18, 3.1),
        Eq::Bell(390.0, 0.90, -3.2),
        Eq::Bell(720.0, 3.0, 1.0),
        Eq::Bell(1_180.0, 2.5, -1.4),
        Eq::Bell(2_150.0, 1.8, 2.9),
        Eq::Bell(3_030.0, 2.7, 3.4),
        Eq::Bell(3_750.0, 4.2, -2.0),
        Eq::Bell(4_650.0, 3.7, 1.7),
        Eq::HighCut(5_250.0, 0.84),
        Eq::HighCut(6_750.0, 0.72),
    ],
    edges: &[
        (0.46, 0.53, -0.12),
        (1.08, 0.92, 0.095),
        (2.75, 2.39, 0.072),
    ],
    legacy_ref: None,
};

const COMBO_2X12_OPEN: CabSpec = CabSpec {
    res_hz: 118.0,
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
    legacy_ref: Some(AmpKind::Clean),
};

const COMBO_2X12_ALNICO: CabSpec = CabSpec {
    res_hz: 108.0,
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
    legacy_ref: Some(AmpKind::Chime),
};

const CAB_2X12_CLOSED: CabSpec = CabSpec {
    res_hz: 97.0,
    cone: 0.42,
    speaker: &[
        Eq::LowCut(59.0, 0.95),
        Eq::LowShelf(180.0, 3.0),
        Eq::Bell(97.0, 1.3, 3.3),
        Eq::Bell(310.0, 0.86, -1.9),
        Eq::Bell(690.0, 1.4, 1.6),
        Eq::Bell(1_240.0, 3.2, -1.5),
        Eq::Bell(2_070.0, 1.75, 3.1),
        Eq::Bell(2_940.0, 2.7, 2.8),
        Eq::Bell(3_650.0, 4.0, -2.1),
        Eq::HighCut(4_700.0, 0.93),
        Eq::HighCut(5_950.0, 0.75),
    ],
    edges: &[
        (0.59, 0.64, -0.135),
        (1.23, 1.09, 0.095),
        (2.83, 3.15, 0.08),
    ],
    legacy_ref: None,
};

const CAB_4X12_GREEN: CabSpec = CabSpec {
    res_hz: 115.0,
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
    legacy_ref: Some(AmpKind::Stack),
};

const CAB_4X12_VINTAGE: CabSpec = CabSpec {
    res_hz: 101.0,
    cone: 0.32,
    speaker: &[
        Eq::LowCut(61.0, 1.04),
        Eq::LowShelf(198.0, 5.0),
        Eq::Bell(101.0, 1.35, 4.0),
        Eq::Bell(355.0, 1.05, -2.6),
        Eq::Bell(645.0, 1.7, 0.9),
        Eq::Bell(1_180.0, 3.0, -1.4),
        Eq::Bell(1_880.0, 1.9, 2.3),
        Eq::Bell(2_870.0, 1.6, 4.8),
        Eq::Bell(3_580.0, 3.4, -2.0),
        Eq::Bell(4_150.0, 2.9, 2.6),
        Eq::HighCut(4_920.0, 0.94),
        Eq::HighCut(6_200.0, 0.76),
        Eq::Bell(7_400.0, 2.2, -4.9),
    ],
    edges: &[(0.64, 0.72, -0.13), (1.28, 1.15, 0.095), (3.18, 2.92, 0.07)],
    legacy_ref: None,
};

const CAB_4X12_SCOOPED: CabSpec = CabSpec {
    res_hz: 92.0,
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
    legacy_ref: Some(AmpKind::Modern),
};

const CAB_1X15_WARM: CabSpec = CabSpec {
    res_hz: 72.0,
    cone: 0.69,
    speaker: &[
        Eq::LowCut(36.0, 0.84),
        Eq::LowShelf(125.0, 2.1),
        Eq::Bell(72.0, 1.1, 3.6),
        Eq::Bell(305.0, 0.84, -2.3),
        Eq::Bell(640.0, 1.9, 1.8),
        Eq::Bell(1_070.0, 3.5, -1.7),
        Eq::Bell(1_690.0, 1.6, 2.1),
        Eq::Bell(2_590.0, 3.0, -2.2),
        Eq::HighCut(3_150.0, 0.86),
        Eq::HighCut(4_220.0, 0.70),
    ],
    edges: &[
        (0.82, 0.84, -0.135),
        (1.71, 1.68, 0.09),
        (3.55, 3.64, 0.055),
    ],
    legacy_ref: None,
};

const CAB_4X10_BASS: CabSpec = CabSpec {
    res_hz: 86.0,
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
    legacy_ref: Some(AmpKind::Bass),
};

const CAB_8X10_FRIDGE: CabSpec = CabSpec {
    res_hz: 80.0,
    cone: 0.59,
    speaker: &[
        Eq::LowCut(43.0, 1.05),
        Eq::LowShelf(118.0, 1.6),
        Eq::Bell(80.0, 1.28, 3.8),
        Eq::Bell(260.0, 0.83, -2.6),
        Eq::Bell(490.0, 1.8, 1.4),
        Eq::Bell(870.0, 3.2, -1.2),
        Eq::Bell(1_530.0, 1.35, 3.1),
        Eq::Bell(2_450.0, 3.0, 1.4),
        Eq::Bell(3_420.0, 4.0, -2.1),
        Eq::HighCut(3_960.0, 0.9),
        Eq::HighCut(5_050.0, 0.73),
    ],
    edges: &[
        (0.76, 0.8, -0.105),
        (1.64, 1.52, 0.083),
        (3.74, 3.43, 0.054),
    ],
    legacy_ref: None,
};

const SUITCASE_4X12: CabSpec = CabSpec {
    res_hz: 98.0,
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
    legacy_ref: Some(AmpKind::Suitcase),
};

const POCKET_RADIO: CabSpec = CabSpec {
    res_hz: 620.0,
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
    legacy_ref: Some(AmpKind::Radio),
};

/// Look up the static cabinet specification by resolved physical cabinet.
fn cab_spec(cab: CabKind) -> Option<&'static CabSpec> {
    match cab {
        CabKind::Matched | CabKind::Direct => None,
        CabKind::Combo1x8 => Some(&COMBO_1X8),
        CabKind::Combo1x12Tweed => Some(&COMBO_1X12_TWEED),
        CabKind::Combo1x12American => Some(&COMBO_1X12_AMERICAN),
        CabKind::Combo2x12Open => Some(&COMBO_2X12_OPEN),
        CabKind::Combo2x12Alnico => Some(&COMBO_2X12_ALNICO),
        CabKind::Cab2x12Closed => Some(&CAB_2X12_CLOSED),
        CabKind::Cab4x12Green => Some(&CAB_4X12_GREEN),
        CabKind::Cab4x12Vintage => Some(&CAB_4X12_VINTAGE),
        CabKind::Cab4x12Scooped => Some(&CAB_4X12_SCOOPED),
        CabKind::Cab1x15Warm => Some(&CAB_1X15_WARM),
        CabKind::Cab4x10Bass => Some(&CAB_4X10_BASS),
        CabKind::Cab8x10Fridge => Some(&CAB_8X10_FRIDGE),
        CabKind::Suitcase4x12 => Some(&SUITCASE_4X12),
        CabKind::PocketRadio => Some(&POCKET_RADIO),
    }
}

/// Static specification of a single-microphone branch (EQ, stereo width, and discrete arrivals).
struct MicSpec {
    eq: &'static [Eq],
    width: f32,
    taps: &'static [(f32, f32, f32)],
    lp_hz: f32,
}

const MIC_DYNAMIC_57: MicSpec = MicSpec {
    eq: DYNAMIC_57_EQ,
    width: 1.0,
    taps: &[],
    lp_hz: 0.0,
};

const MIC_DYNAMIC_OFF_AXIS: MicSpec = MicSpec {
    eq: &[
        Eq::LowShelf(165.0, 0.65),
        Eq::Bell(550.0, 1.0, -0.65),
        Eq::Bell(2_700.0, 1.25, 1.15),
        Eq::HighShelf(4_100.0, -3.6),
        Eq::HighCut(11_600.0, 0.72),
    ],
    width: 0.96,
    taps: &[(0.31, 0.37, 0.025)],
    lp_hz: 3_300.0,
};

const MIC_RIBBON_121: MicSpec = MicSpec {
    eq: &[
        Eq::LowShelf(185.0, 2.5),
        Eq::Bell(350.0, 1.0, 0.75),
        Eq::Bell(2_400.0, 1.1, -1.3),
        Eq::HighShelf(4_800.0, -3.0),
        Eq::HighCut(13_200.0, 0.72),
    ],
    width: 0.98,
    taps: &[(0.49, 0.54, 0.024)],
    lp_hz: 2_600.0,
};

const MIC_CONDENSER_87: MicSpec = MicSpec {
    eq: &[
        Eq::LowShelf(150.0, 0.45),
        Eq::LowCut(44.0, 0.72),
        Eq::Bell(2_200.0, 1.35, 0.85),
        Eq::HighShelf(6_900.0, 2.6),
    ],
    width: 1.04,
    taps: &[(0.72, 0.83, 0.035), (1.64, 1.5, -0.018)],
    lp_hz: 6_200.0,
};

const MIC_ROOM: MicSpec = MicSpec {
    eq: &[
        Eq::LowShelf(180.0, -1.25),
        Eq::LowCut(63.0, 0.75),
        Eq::Bell(510.0, 1.1, -0.8),
        Eq::HighShelf(4_700.0, -2.2),
        Eq::HighCut(11_500.0, 0.72),
    ],
    width: 1.12,
    taps: &[
        (3.75, 4.61, 0.118),
        (7.8, 6.64, -0.078),
        (12.6, 15.2, 0.067),
    ],
    lp_hz: 3_700.0,
};

/// Build the two speaker-impedance EQ moves for `(imp, res_hz)` (or inverse when `sign == -1.0`).
fn load_moves(imp: Impedance, res_hz: f32, sign: f32) -> [Eq; 2] {
    let center = 0.35 * imp.hz + 0.65 * res_hz;
    [
        Eq::Bell(center, imp.q, sign * imp.db),
        Eq::HighShelf(3_200.0, sign * imp.rise_db),
    ]
}

/// Clamp a control float to `0..=1`, mapping NaN/Inf to 0.
#[inline]
fn unit(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// One single-microphone branch with levelled curve, optional discrete arrivals, and stereo width.
struct MicBranch {
    curve: Curve,
    taps: [([f32; 2], f32); MAX_TAPS],
    tap_count: usize,
    lp_coef: f32,
    width: f32,
    lines: Option<[Line; 2]>,
    lp: [OnePole; 2],
}

impl MicBranch {
    /// Allocate mic EQ and (only when taps exist) its 16 ms arrival lines off-thread.
    fn new(sr: f32, spec: &MicSpec) -> Self {
        let per_ms = sr / 1_000.0;
        let mut taps = [([1.0; 2], 0.0); MAX_TAPS];
        for (slot, (l, r, gain)) in taps.iter_mut().zip(spec.taps) {
            *slot = ([(l * per_ms).max(1.0), (r * per_ms).max(1.0)], *gain);
        }
        let tap_count = spec.taps.len().min(MAX_TAPS);
        let lines = if tap_count > 0 {
            let max_delay = (0.016 * sr).ceil() as usize + 4;
            Some([Line::new(max_delay), Line::new(max_delay)])
        } else {
            None
        };
        Self {
            curve: Curve::new(sr, spec.eq).levelled(),
            taps,
            tap_count,
            lp_coef: if tap_count > 0 {
                OnePole::coef(sr, spec.lp_hz)
            } else {
                0.0
            },
            width: spec.width,
            lines,
            lp: [OnePole::default(); 2],
        }
    }

    /// Clear filter and arrival line histories.
    fn clear(&mut self) {
        self.curve.clear();
        if let Some(lines) = &mut self.lines {
            lines.iter_mut().for_each(Line::clear);
        }
        self.lp = [OnePole::default(); 2];
    }

    /// Process equal-length stereo buffers through mic EQ, arrivals, and width.
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.curve.is_flat() {
            self.curve.process(l, r);
        }
        if let Some(lines) = &mut self.lines {
            let taps = &self.taps[..self.tap_count];
            for (c, ((line, lp), side)) in lines
                .iter_mut()
                .zip(&mut self.lp)
                .zip([&mut *l, &mut *r])
                .enumerate()
            {
                for x in side.iter_mut() {
                    line.push(*x);
                    let sum: f32 = taps.iter().map(|(d, g)| line.read(d[c]) * g).sum();
                    *x += lp.low(sum, self.lp_coef);
                }
            }
        }
        if self.width != 1.0 {
            let w = self.width;
            for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                let mid = 0.5 * (*a + *b);
                let side = 0.5 * (*a - *b) * w;
                *a = mid + side;
                *b = mid - side;
            }
        }
    }
}

/// Active microphone stage: either a single branch or parallel Dynamic57 + Ribbon121 blend.
enum MicStage {
    Single(MicBranch),
    Blend {
        dynamic: MicBranch,
        ribbon: MicBranch,
        delay: f32,
        lines: [Line; 2],
    },
}

impl MicStage {
    /// Allocate only the branches needed by `mic`.
    fn new(sr: f32, mic: MicKind) -> Self {
        match mic {
            MicKind::Dynamic57 => Self::Single(MicBranch::new(sr, &MIC_DYNAMIC_57)),
            MicKind::DynamicOffAxis => Self::Single(MicBranch::new(sr, &MIC_DYNAMIC_OFF_AXIS)),
            MicKind::Ribbon121 => Self::Single(MicBranch::new(sr, &MIC_RIBBON_121)),
            MicKind::Condenser87 => Self::Single(MicBranch::new(sr, &MIC_CONDENSER_87)),
            MicKind::RoomMic => Self::Single(MicBranch::new(sr, &MIC_ROOM)),
            MicKind::Blend57121 => {
                let delay = (BLEND_OFFSET_SECS * sr).max(1.0);
                let len = (BLEND_OFFSET_SECS * sr).ceil() as usize + 4;
                Self::Blend {
                    dynamic: MicBranch::new(sr, &MIC_DYNAMIC_57),
                    ribbon: MicBranch::new(sr, &MIC_RIBBON_121),
                    delay,
                    lines: [Line::new(len), Line::new(len)],
                }
            }
        }
    }

    /// Clear all microphone histories.
    fn clear(&mut self) {
        match self {
            Self::Single(b) => b.clear(),
            Self::Blend {
                dynamic,
                ribbon,
                lines,
                ..
            } => {
                dynamic.clear();
                ribbon.clear();
                lines.iter_mut().for_each(Line::clear);
            }
        }
    }

    /// Process one `<= MAX_BLOCK` stereo chunk through the microphone stage.
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        match self {
            Self::Single(b) => b.process(l, r),
            Self::Blend {
                dynamic,
                ribbon,
                delay,
                lines,
            } => {
                let n = l.len();
                let (mut rl, mut rr) = ([0.0f32; MAX_BLOCK], [0.0f32; MAX_BLOCK]);
                rl[..n].copy_from_slice(l);
                rr[..n].copy_from_slice(r);
                dynamic.process(l, r);
                ribbon.process(&mut rl[..n], &mut rr[..n]);
                let d = *delay;
                for i in 0..n {
                    lines[0].push(rl[i]);
                    lines[1].push(rr[i]);
                    l[i] = 0.58 * l[i] + 0.42 * lines[0].read(d);
                    r[i] = 0.58 * r[i] + 0.42 * lines[1].read(d);
                }
            }
        }
    }
}

/// Per-channel cone and cabinet-edge state inside [`Cab`].
struct CabSide {
    cone: OnePole,
    // A lightly damped cone mode rings only when the pick excites it.
    cry: Svf,
    edge_lp: OnePole,
    edge_line: Line,
}

impl CabSide {
    /// Allocate the 4 ms cabinet-edge reflection delay line off-thread.
    fn new(sr: f32, cry_hz: f32) -> Self {
        // Leave room for interpolation on the latest edge reflection.
        let len = (0.004 * sr).ceil() as usize + 4;
        Self {
            cone: OnePole::default(),
            cry: Svf::new(sr, cry_hz, 4.2),
            edge_lp: OnePole::default(),
            edge_line: Line::new(len),
        }
    }

    /// Reset filter states and clear the reflection line.
    fn clear(&mut self) {
        self.cone = OnePole::default();
        self.cry.reset();
        self.edge_lp = OnePole::default();
        self.edge_line.clear();
    }
}

/// Complete cabinet + microphone acoustic path after the amplifier head.
pub struct Cab {
    head: AmpKind,
    resolved: CabKind,
    mic_kind: MicKind,
    load: Curve,
    cone: f32,
    cone_coef: f32,
    low_env: f32,
    // Separate fast excursion from sustained pressure to catch attacks without a static presence boost.
    excursion: OnePole,
    pressure: OnePole,
    attack: Eases,
    low_up: Eases,
    low_down: Eases,
    speaker: Curve,
    sides: [CabSide; 2],
    edges: [([f32; 2], f32); MAX_TAPS],
    edge_count: usize,
    edge_coef: f32,
    legacy_taps: bool,
    mic: MicStage,
    drive: Smooth,
    trim_row: &'static [f32; cab_levels::KNOTS],
    trim: f32,
}

impl Cab {
    /// Construct a cabinet + microphone path. Returns `None` when resolved to `CabKind::Direct`.
    pub fn new(
        sample_rate: f32,
        head: AmpKind,
        selected: CabKind,
        mic: MicKind,
        drive: f32,
    ) -> Option<Self> {
        let sr = valid_rate(sample_rate);
        let resolved = resolve_cab(head, selected);
        let cab_idx = physical_cab_index(resolved)?;
        let spec = cab_spec(resolved)?;
        let trim_row = &cab_levels::LEVELS[head_index(head)][cab_idx][mic_index(mic)];
        Some(Self::build(sr, head, resolved, mic, spec, drive, trim_row))
    }

    #[cfg(test)]
    /// Construct a cabinet with final calibration trim disabled (`0 dB`), for offline calibration.
    pub(crate) fn new_untrimmed(
        sample_rate: f32,
        head: AmpKind,
        selected: CabKind,
        mic: MicKind,
        drive: f32,
    ) -> Option<Self> {
        let sr = valid_rate(sample_rate);
        let resolved = resolve_cab(head, selected);
        let spec = cab_spec(resolved)?;
        Some(Self::build(sr, head, resolved, mic, spec, drive, &ZERO_ROW))
    }

    /// Build all cabinet filters, reflection lines, microphone stage, and drive-smoothed trim.
    fn build(
        sr: f32,
        head: AmpKind,
        resolved: CabKind,
        mic_kind: MicKind,
        spec: &'static CabSpec,
        drive: f32,
        trim_row: &'static [f32; cab_levels::KNOTS],
    ) -> Self {
        // Smaller drivers break up higher, following the cabinet resonance.
        let cry_hz = (spec.res_hz * 19.0).clamp(1400.0, 2600.0);
        let actual_imp = head_impedance(head);
        let load = if actual_imp.is_flat() {
            Curve::new(sr, &[])
        } else {
            Curve::new(sr, &load_moves(actual_imp, spec.res_hz, 1.0))
        };

        // Append inverse reference load and inverse Dynamic57 EQ once for the 8 inherited boxes.
        let speaker = if let Some(ref_head) = spec.legacy_ref {
            let ref_imp = head_impedance(ref_head);
            let mut moves = Vec::with_capacity(spec.speaker.len() + 2 + INV_DYNAMIC_57_EQ.len());
            moves.extend_from_slice(spec.speaker);
            if !ref_imp.is_flat() {
                moves.extend_from_slice(&load_moves(ref_imp, spec.res_hz, -1.0));
            }
            moves.extend_from_slice(INV_DYNAMIC_57_EQ);
            Curve::new(sr, &moves).levelled()
        } else {
            Curve::new(sr, spec.speaker).levelled()
        };

        let per_ms = sr / 1_000.0;
        let legacy_taps = spec.legacy_ref.is_some();
        let mut edges = [([1.0; 2], 0.0); MAX_TAPS];
        for (slot, (l, r, gain)) in edges.iter_mut().zip(spec.edges) {
            let (dl, dr) = if legacy_taps {
                ((l * per_ms).floor(), (r * per_ms).floor())
            } else {
                ((l * per_ms).max(1.0), (r * per_ms).max(1.0))
            };
            *slot = ([dl, dr], *gain);
        }

        let drive = Smooth::new(sr, 0.03, unit(drive));
        let trim = gain_of(between_steps(trim_row, drive.now()));

        Self {
            head,
            resolved,
            mic_kind,
            load,
            cone: spec.cone,
            cone_coef: OnePole::coef(sr, CONE_HZ),
            low_env: 0.0,
            excursion: OnePole::default(),
            pressure: OnePole::default(),
            attack: eases(sr, 0.0012),
            low_up: eases(sr, 0.012),
            low_down: eases(sr, 0.14),
            speaker,
            sides: [(); 2].map(|_| CabSide::new(sr, cry_hz)),
            edges,
            edge_count: spec.edges.len().min(MAX_TAPS),
            edge_coef: OnePole::coef(sr, EDGE_LP_HZ),
            legacy_taps,
            mic: MicStage::new(sr, mic_kind),
            drive,
            trim_row,
            trim,
        }
    }

    /// Update the Drive macro target so the calibration trim tracks head Drive smoothly.
    pub fn set(&mut self, drive: f32) {
        self.drive.set(unit(drive));
    }

    /// Initialize the drive follower's starting position to match an active head during a cab swap.
    pub(crate) fn start_drive_at(&mut self, drive: f32) {
        self.drive.start_at(unit(drive));
        self.trim = gain_of(between_steps(self.trim_row, self.drive.now()));
    }

    /// Snap the drive follower and trim immediately (for use in silence).
    pub fn settle(&mut self) {
        self.drive.snap();
        self.trim = gain_of(between_steps(self.trim_row, self.drive.now()));
    }

    /// Clear every filter, delay line, cone envelope, and microphone history.
    pub fn clear(&mut self) {
        self.load.clear();
        self.speaker.clear();
        self.sides.iter_mut().for_each(CabSide::clear);
        self.low_env = 0.0;
        self.excursion = OnePole::default();
        self.pressure = OnePole::default();
        self.mic.clear();
    }

    /// Process stereo audio in-place through load, cone, speaker, edges, mic, and trim.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let total = l.len().min(r.len());
        if total == 0 {
            return;
        }
        for (bl, br) in l[..total]
            .chunks_mut(MAX_BLOCK)
            .zip(r[..total].chunks_mut(MAX_BLOCK))
        {
            bl.iter_mut()
                .chain(br.iter_mut())
                .for_each(|x| *x = sane(*x));
            if !self.load.is_flat() {
                self.load.process(bl, br);
            }
            self.process_cone(bl, br);
            if !self.speaker.is_flat() {
                self.speaker.process(bl, br);
            }
            self.process_edges(bl, br);
            self.mic.process(bl, br);
            self.apply_trim(bl, br);
        }
    }

    /// Linked stereo cone stiffening on low-frequency excursion.
    #[inline]
    fn process_cone(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (cl, cr) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
            let n = cl.len();
            let mut low = [[0.0f32; PART]; 2];
            for ((side, low), x) in self.sides.iter_mut().zip(&mut low).zip([&*cl, &*cr]) {
                for (low, x) in low[..n].iter_mut().zip(x) {
                    *low = side.cone.low(*x, self.cone_coef);
                }
            }
            let travel = loudest(&low[0][..n]).max(loudest(&low[1][..n]));
            let ease = if travel > self.low_env {
                self.low_up[n]
            } else {
                self.low_down[n]
            };
            let held = |env: f32| 1.0 - 1.0 / (1.0 + self.cone * env);
            let held_before = held(self.low_env);
            self.low_env = flush(self.low_env + (travel - self.low_env) * ease);
            let held = Glide::new(held_before, held(self.low_env), n);
            // Blend compression above strong playing and excite the resonance only on rising peaks.
            let peak = loudest(cl).max(loudest(cr));
            let speed = if peak > self.excursion.z {
                self.attack[n]
            } else {
                self.low_up[n]
            };
            let fast = self.excursion.low(peak, speed);
            let slow = self.pressure.low(fast, self.low_down[n]);
            let stress = smoothstep((fast - 0.25) * 2.5);
            let attack = smoothstep((fast - slow - 0.12) * 3.0);
            for ((side, low), x) in self.sides.iter_mut().zip(&low).zip([cl, cr]) {
                for (i, (x, low)) in x.iter_mut().zip(&low[..n]).enumerate() {
                    *x -= low * held.at(i);
                    if stress > 0.0 {
                        // The residual of the crossover is the normalized resonant band.
                        let (bass, treble) = side.cry.split(*x);
                        let cry = *x - bass - treble;
                        *x += stress * (0.11 * (soft(2.0 * *x) * 0.5 - *x) + 0.09 * attack * cry);
                    } else {
                        side.cry.reset();
                    }
                }
            }
        }
    }

    /// Add low-passed cabinet edge and floor reflections using integer or cubic taps.
    #[inline]
    fn process_edges(&mut self, l: &mut [f32], r: &mut [f32]) {
        let edges = &self.edges[..self.edge_count];
        for (c, (side, x)) in self.sides.iter_mut().zip([l, r]).enumerate() {
            if self.legacy_taps {
                for x in x.iter_mut() {
                    side.edge_line.push(*x);
                    let sum: f32 = edges
                        .iter()
                        .map(|(d, g)| side.edge_line.tap(d[c] as usize) * g)
                        .sum();
                    *x += side.edge_lp.low(sum, self.edge_coef);
                }
            } else {
                for x in x.iter_mut() {
                    side.edge_line.push(*x);
                    let sum: f32 = edges
                        .iter()
                        .map(|(d, g)| side.edge_line.read(d[c]) * g)
                        .sum();
                    *x += side.edge_lp.low(sum, self.edge_coef);
                }
            }
        }
    }

    /// Apply the drive-smoothed calibrated post-mic output trim.
    #[inline]
    fn apply_trim(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (cl, cr) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
            let n = cl.len();
            let before = self.trim;
            if !self.drive.settled() {
                cl.iter().for_each(|_| _ = self.drive.tick());
                self.trim = gain_of(between_steps(self.trim_row, self.drive.now()));
            }
            if before == self.trim {
                if self.trim != 1.0 {
                    let g = self.trim;
                    cl.iter_mut().chain(cr.iter_mut()).for_each(|x| *x *= g);
                }
            } else {
                let glide = Glide::new(before, self.trim, n);
                for (i, (a, b)) in cl.iter_mut().zip(cr.iter_mut()).enumerate() {
                    let g = glide.at(i);
                    *a *= g;
                    *b *= g;
                }
            }
        }
    }
}

impl Part for Cab {
    fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
        self.process(l, r);
    }

    /// Reuse existing state whenever `(head, resolved_cab, mic)` match; Drive is updated separately.
    fn follow(&mut self, other: &Self) -> bool {
        (self.head, self.resolved, self.mic_kind) == (other.head, other.resolved, other.mic_kind)
    }

    fn settle(&mut self) {
        self.settle();
    }

    fn clear(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::amp::{Front, ALL_HEADS};
    use crate::fx::level;
    use rh_lab as lab;

    const SR: f32 = 48_000.0;

    /// Render the four dry takes sequentially through a single head at `(sr, head, drive)`.
    fn render_head_takes(
        sr: f32,
        dry: &[Vec<f32>; 4],
        head: AmpKind,
        drive: f32,
    ) -> [(Vec<f32>, Vec<f32>); 4] {
        let mut front = Front::new(sr, head, drive);
        std::array::from_fn(|j| {
            let mut l = dry[j].clone();
            let mut r = dry[j].clone();
            for (cl, cr) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                front.process(cl, cr);
            }
            (l, r)
        })
    }

    /// Measure average loudness delta (dB) of four stereo takes relative to `dry_lufs`.
    fn mean_delta(takes: &[(Vec<f32>, Vec<f32>); 4], dry_lufs: &[f32; 4], sr: f32) -> f32 {
        let sum: f32 = takes
            .iter()
            .zip(dry_lufs)
            .map(|((l, r), dry)| lab::loudness(l, r, sr) - dry)
            .sum();
        sum / 4.0
    }

    /// Measure scaled untrimmed cabinet takes without re-running the cabinet DSP.
    fn scaled_delta(
        untrimmed: &[(Vec<f32>, Vec<f32>); 4],
        trim_db: f32,
        dry_lufs: &[f32; 4],
        sr: f32,
    ) -> f32 {
        let g = gain_of(trim_db);
        let sum: f32 = untrimmed
            .iter()
            .zip(dry_lufs)
            .map(|((l, r), dry)| {
                let sl: Vec<f32> = l.iter().map(|v| v * g).collect();
                let sr_buf: Vec<f32> = r.iter().map(|v| v * g).collect();
                lab::loudness(&sl, &sr_buf, sr) - dry
            })
            .sum();
        sum / 4.0
    }

    /// Measure calibrated rig loudness delta and per-take diagnostics for one `(head, cab, mic, drive)`.
    fn measure_rig(
        sr: f32,
        head_takes: &[(Vec<f32>, Vec<f32>); 4],
        dry_lufs: &[f32; 4],
        head: AmpKind,
        cab: CabKind,
        mic: MicKind,
        drive: f32,
    ) -> (f32, [f32; 4], bool, bool) {
        let mut cabinet = Cab::new(sr, head, cab, mic, drive);
        let mut per_take = [0.0f32; 4];
        let mut all_finite = true;
        let mut all_nonsilent = true;
        for j in 0..4 {
            let mut l = head_takes[j].0.clone();
            let mut r = head_takes[j].1.clone();
            if let Some(c) = &mut cabinet {
                for (cl, cr) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                    c.process(cl, cr);
                }
            }
            all_finite &= lab::finite(&l) && lab::finite(&r);
            all_nonsilent &= lab::rms(&l).max(lab::rms(&r)) > 1e-6;
            let lufs = lab::loudness(&l, &r, sr);
            all_finite &= lufs.is_finite();
            per_take[j] = lufs - dry_lufs[j];
        }
        let mean = per_take.iter().sum::<f32>() / 4.0;
        (mean, per_take, all_finite, all_nonsilent)
    }

    // Verify Direct returns None, Matched resolves cleanly, and follow reuses state for equivalent routes.
    #[test]
    fn direct_and_matched_resolution_and_follow() {
        assert!(Cab::new(SR, AmpKind::None, CabKind::Matched, MicKind::RoomMic, 0.5).is_none());
        assert!(Cab::new(
            SR,
            AmpKind::Acoustic,
            CabKind::Matched,
            MicKind::Ribbon121,
            0.2
        )
        .is_none());
        assert!(Cab::new(SR, AmpKind::Stack, CabKind::Direct, MicKind::Dynamic57, 0.5).is_none());
        // Explicit physical cabinet still runs behind None, Tape, and Acoustic.
        assert!(Cab::new(
            SR,
            AmpKind::None,
            CabKind::Combo1x8,
            MicKind::Dynamic57,
            0.0
        )
        .is_some());
        assert!(Cab::new(
            SR,
            AmpKind::Acoustic,
            CabKind::Combo2x12Open,
            MicKind::Condenser87,
            0.0
        )
        .is_some());

        let mut matched = Cab::new(
            SR,
            AmpKind::Stack,
            CabKind::Matched,
            MicKind::Dynamic57,
            0.4,
        )
        .unwrap();
        let explicit = Cab::new(
            SR,
            AmpKind::Stack,
            CabKind::Cab4x12Green,
            MicKind::Dynamic57,
            0.9,
        )
        .unwrap();
        let other_mic = Cab::new(
            SR,
            AmpKind::Stack,
            CabKind::Cab4x12Green,
            MicKind::Ribbon121,
            0.4,
        )
        .unwrap();
        let other_head = Cab::new(
            SR,
            AmpKind::Plexi,
            CabKind::Cab4x12Green,
            MicKind::Dynamic57,
            0.4,
        )
        .unwrap();
        assert!(matched.follow(&explicit));
        assert!(!matched.follow(&other_mic));
        assert!(!matched.follow(&other_head));
    }

    // Verify Blend57121 sums in like polarity with positive correlation against both component mics.
    #[test]
    fn blend_mic_sums_in_like_polarity_and_stays_balanced() {
        let dry = &level::guitar()[0];
        let run = |mic: MicKind| {
            let mut cab = Cab::new(SR, AmpKind::Plexi, CabKind::Cab4x12Green, mic, 0.5).unwrap();
            let (mut l, mut r) = (dry.clone(), dry.clone());
            for (cl, cr) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                cab.process(cl, cr);
            }
            (l, r)
        };
        let (dl, _) = run(MicKind::Dynamic57);
        let (rl, _) = run(MicKind::Ribbon121);
        let (bl, br) = run(MicKind::Blend57121);
        let corr = |a: &[f32], b: &[f32]| -> f64 {
            let num: f64 = a.iter().zip(b).map(|(x, y)| *x as f64 * *y as f64).sum();
            let da: f64 = a.iter().map(|x| (*x as f64).powi(2)).sum::<f64>().sqrt();
            let db: f64 = b.iter().map(|x| (*x as f64).powi(2)).sum::<f64>().sqrt();
            num / (da * db).max(1e-12)
        };
        assert!(corr(&bl, &dl) > 0.7, "blend vs 57: {}", corr(&bl, &dl));
        assert!(corr(&bl, &rl) > 0.7, "blend vs 121: {}", corr(&bl, &rl));
        let balance = lab::db(lab::rms(&bl) / lab::rms(&br));
        assert!(balance.abs() < 0.5, "stereo balance {balance:.2} dB");
    }

    // Quick CI check of representative rigs, aliases, and stereo channel balance at 48 kHz.
    #[test]
    fn representative_rigs_stay_level_and_balanced() {
        let dry = level::guitar();
        let dry_lufs = level::dry_loudness(SR);
        let sample_cases = [
            (AmpKind::None, CabKind::Direct, MicKind::Dynamic57, 0.0),
            (AmpKind::None, CabKind::Combo1x8, MicKind::RoomMic, 0.5),
            (
                AmpKind::SmallStudio,
                CabKind::Matched,
                MicKind::Dynamic57,
                0.5,
            ),
            (AmpKind::Plexi, CabKind::Matched, MicKind::Blend57121, 0.75),
            (
                AmpKind::California,
                CabKind::Matched,
                MicKind::Condenser87,
                0.625,
            ),
            (
                AmpKind::BritishHigh,
                CabKind::Cab4x12Vintage,
                MicKind::DynamicOffAxis,
                1.0,
            ),
            (
                AmpKind::Rectifier,
                CabKind::Matched,
                MicKind::Ribbon121,
                0.875,
            ),
            (AmpKind::Stoner, CabKind::Cab1x15Warm, MicKind::RoomMic, 0.5),
            (
                AmpKind::Bass,
                CabKind::Cab8x10Fridge,
                MicKind::Dynamic57,
                0.5,
            ),
            (
                AmpKind::JazzSolid,
                CabKind::Matched,
                MicKind::Condenser87,
                0.25,
            ),
            (AmpKind::Acoustic, CabKind::Matched, MicKind::RoomMic, 0.5),
            (AmpKind::Tape, CabKind::PocketRadio, MicKind::Dynamic57, 0.5),
        ];
        for (head, cab, mic, drive) in sample_cases {
            let head_takes = render_head_takes(SR, dry, head, drive);
            let (delta, per_take, finite, nonsilent) =
                measure_rig(SR, &head_takes, &dry_lufs, head, cab, mic, drive);
            assert!(finite && nonsilent, "{head:?}/{cab:?}/{mic:?}@{drive}");
            assert!(
                delta.abs() <= 1.5,
                "{head:?}/{cab:?}/{mic:?}@{drive}: {delta:+.2} dB (takes {per_take:+.2?})"
            );
        }
    }

    // Offline generator for `crates/rh-dsp/src/fx/cab_levels.rs` (run explicitly in `--release`).
    #[test]
    #[ignore]
    fn generate_rig_levels() {
        let dry = level::guitar();
        let dry_lufs = level::dry_loudness(SR);
        let mut table = [[[[0.0f32; cab_levels::KNOTS]; cab_levels::MICS];
            cab_levels::PHYSICAL_CABS]; cab_levels::HEADS];
        let mut failures: Vec<String> = Vec::new();

        for (h_idx, &head) in ALL_HEADS.iter().enumerate() {
            // Render the head once per drive knot and reuse across all 14 * 6 = 84 cab/mic routes.
            let head_by_knot: Vec<[(Vec<f32>, Vec<f32>); 4]> = (0..cab_levels::KNOTS)
                .map(|i| {
                    let p = i as f32 / (cab_levels::KNOTS - 1) as f32;
                    render_head_takes(SR, dry, head, p)
                })
                .collect();

            let mut head_rows =
                [[[0.0f32; cab_levels::KNOTS]; cab_levels::MICS]; cab_levels::PHYSICAL_CABS];
            let mut head_fails: Vec<String> = Vec::new();

            std::thread::scope(|scope| {
                let mut handles = Vec::new();
                for (c_idx, &cab) in PHYSICAL_CABS.iter().enumerate() {
                    let head_ref = &head_by_knot;
                    let dry_ref = &dry_lufs;
                    handles.push(scope.spawn(move || {
                        let mut cab_rows = [[0.0f32; cab_levels::KNOTS]; cab_levels::MICS];
                        let mut local_fails = Vec::new();
                        for (m_idx, &mic) in ALL_MICS.iter().enumerate() {
                            for (k_idx, head_takes) in head_ref.iter().enumerate() {
                                let p = k_idx as f32 / (cab_levels::KNOTS - 1) as f32;
                                let mut cabinet =
                                    Cab::new_untrimmed(SR, head, cab, mic, p).unwrap();
                                let untrimmed: [(Vec<f32>, Vec<f32>); 4] =
                                    std::array::from_fn(|j| {
                                        let mut l = head_takes[j].0.clone();
                                        let mut r = head_takes[j].1.clone();
                                        for (cl, cr) in
                                            l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK))
                                        {
                                            cabinet.process(cl, cr);
                                        }
                                        (l, r)
                                    });
                                let d0 = mean_delta(&untrimmed, dry_ref, SR);
                                let mut trim = ((-d0) * 100.0).round() / 100.0;
                                let mut err = scaled_delta(&untrimmed, trim, dry_ref, SR);
                                let mut pass = 1usize;
                                while err.abs() > 0.30 && pass < 4 {
                                    trim = ((trim - err) * 100.0).round() / 100.0;
                                    err = scaled_delta(&untrimmed, trim, dry_ref, SR);
                                    pass += 1;
                                }
                                if err.abs() > 0.30 {
                                    local_fails.push(format!(
                                        "{head:?}/{cab:?}/{mic:?}@k{k_idx}: trim={trim:.2} err={err:+.2} dB"
                                    ));
                                }
                                cab_rows[m_idx][k_idx] = if trim == 0.0 { 0.0 } else { trim };
                            }
                        }
                        (c_idx, cab_rows, local_fails)
                    }));
                }
                for handle in handles {
                    let (c_idx, cab_rows, local_fails) = handle.join().unwrap();
                    head_rows[c_idx] = cab_rows;
                    head_fails.extend(local_fails);
                }
            });

            table[h_idx] = head_rows;
            failures.extend(head_fails);
            println!(
                "calibrated head {}/{}: {head:?}",
                h_idx + 1,
                ALL_HEADS.len()
            );
        }

        assert!(
            failures.is_empty(),
            "calibration failed after 4 passes:\n{}",
            failures.join("\n")
        );

        let mut out = String::with_capacity(140_000);
        out.push_str("//! Measured cabinet + microphone loudness corrections, in dB, indexed as `[head][cab][mic][drive]`.\n");
        out.push_str("//!\n");
        out.push_str("//! Generated deterministically by `fx::cab::tests::generate_rig_levels` in `--release` mode.\n\n");
        out.push_str("/// Number of amp heads in `AmpKind` table order.\n");
        out.push_str("pub(crate) const HEADS: usize = 19;\n");
        out.push_str("/// Number of physical cabinets (excluding `Matched` and `Direct`).\n");
        out.push_str("pub(crate) const PHYSICAL_CABS: usize = 14;\n");
        out.push_str("/// Number of microphones in `MicKind` table order.\n");
        out.push_str("pub(crate) const MICS: usize = 6;\n");
        out.push_str("/// Number of evenly spaced Drive knots (`p = i / (KNOTS - 1)`).\n");
        out.push_str("pub(crate) const KNOTS: usize = 9;\n\n");
        out.push_str("/// Per-(head, physical cab, mic, drive knot) output trim in dB.\n");
        out.push_str("#[allow(clippy::approx_constant)]\n");
        out.push_str("#[rustfmt::skip]\n");
        out.push_str(
            "pub(crate) static LEVELS: [[[[f32; KNOTS]; MICS]; PHYSICAL_CABS]; HEADS] = [\n",
        );
        for (h_idx, head) in ALL_HEADS.iter().enumerate() {
            out.push_str(&format!("    // {head:?}\n    [\n"));
            for (c_idx, cab) in PHYSICAL_CABS.iter().enumerate() {
                out.push_str(&format!("        // {cab:?}\n        [\n"));
                for (m_idx, _) in ALL_MICS.iter().enumerate() {
                    let row = table[h_idx][c_idx][m_idx];
                    let nums: Vec<String> = row.iter().map(|v| format!("{v:.2}")).collect();
                    out.push_str(&format!("            [{}],\n", nums.join(", ")));
                }
                out.push_str("        ],\n");
            }
            out.push_str("    ],\n");
        }
        out.push_str("];\n");

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/fx/cab_levels.rs");
        std::fs::write(&path, out).expect("write cab_levels.rs");
        println!("wrote calibrated table to {}", path.display());
    }

    // Read-only release verifier across all 1,615 unique acoustic routes x 17 drive points and 4 sample rates.
    #[test]
    #[ignore]
    fn verify_rig_matrix() {
        let drive_points: [f32; 17] = std::array::from_fn(|i| i as f32 / 16.0);
        for sr in [48_000.0, 44_100.0, 96_000.0, 192_000.0] {
            let dry = if sr == 48_000.0 {
                level::guitar().clone()
            } else {
                level::guitar_at(sr)
            };
            let dry_lufs = level::dry_loudness(sr);
            let mut worst_abs = 0.0f32;
            let mut min_delta = f32::INFINITY;
            let mut max_delta = f32::NEG_INFINITY;
            let mut worst_desc = String::new();
            let mut worst_takes = [0.0f32; 4];
            let mut failures = Vec::new();

            for &head in &ALL_HEADS {
                let head_by_p: Vec<[(Vec<f32>, Vec<f32>); 4]> = drive_points
                    .iter()
                    .map(|&p| render_head_takes(sr, &dry, head, p))
                    .collect();

                // Verify Direct across all 6 mics (every mic must produce the identical Direct result).
                for (p_idx, &p) in drive_points.iter().enumerate() {
                    let (delta, per_take, finite, nonsilent) = measure_rig(
                        sr,
                        &head_by_p[p_idx],
                        &dry_lufs,
                        head,
                        CabKind::Direct,
                        MicKind::Dynamic57,
                        p,
                    );
                    assert!(finite && nonsilent, "sr={sr} {head:?}/Direct@{p}");
                    min_delta = min_delta.min(delta);
                    max_delta = max_delta.max(delta);
                    if delta.abs() > worst_abs {
                        worst_abs = delta.abs();
                        worst_desc = format!("{head:?}/Direct@{p:.4}");
                        worst_takes = per_take;
                    }
                    if delta.abs() > 1.5 {
                        failures.push(format!(
                            "sr={sr} {head:?}/Direct@{p:.4}: {delta:+.2} dB takes={per_take:+.2?}"
                        ));
                    }
                    // Spot-check Direct alias invariants at endpoints and midpoint.
                    if p_idx % 8 == 0 {
                        for &mic in &ALL_MICS {
                            assert!(Cab::new(sr, head, CabKind::Direct, mic, p).is_none());
                        }
                    }
                }

                // Verify all 14 physical cabs x 6 mics x 17 drive points in parallel.
                std::thread::scope(|scope| {
                    let mut handles = Vec::new();
                    for &cab in &PHYSICAL_CABS {
                        let head_ref = &head_by_p;
                        let dry_ref = &dry_lufs;
                        handles.push(scope.spawn(move || {
                            let mut local_worst = (0.0f32, String::new(), [0.0f32; 4]);
                            let mut local_min = f32::INFINITY;
                            let mut local_max = f32::NEG_INFINITY;
                            let mut local_fails = Vec::new();
                            for &mic in &ALL_MICS {
                                for (p_idx, &p) in drive_points.iter().enumerate() {
                                    let (delta, per_take, finite, nonsilent) = measure_rig(
                                        sr,
                                        &head_ref[p_idx],
                                        dry_ref,
                                        head,
                                        cab,
                                        mic,
                                        p,
                                    );
                                    if !finite || !nonsilent {
                                        local_fails.push(format!(
                                            "sr={sr} {head:?}/{cab:?}/{mic:?}@{p:.4}: finite={finite} nonsilent={nonsilent}"
                                        ));
                                    }
                                    local_min = local_min.min(delta);
                                    local_max = local_max.max(delta);
                                    if delta.abs() > local_worst.0 {
                                        local_worst = (
                                            delta.abs(),
                                            format!("{head:?}/{cab:?}/{mic:?}@{p:.4} ({delta:+.2} dB)"),
                                            per_take,
                                        );
                                    }
                                    if delta.abs() > 1.5 {
                                        local_fails.push(format!(
                                            "sr={sr} {head:?}/{cab:?}/{mic:?}@{p:.4}: {delta:+.2} dB takes={per_take:+.2?}"
                                        ));
                                    }
                                }
                            }
                            (local_worst, local_min, local_max, local_fails)
                        }));
                    }
                    for handle in handles {
                        let (local_worst, local_min, local_max, local_fails) =
                            handle.join().unwrap();
                        min_delta = min_delta.min(local_min);
                        max_delta = max_delta.max(local_max);
                        if local_worst.0 > worst_abs {
                            worst_abs = local_worst.0;
                            worst_desc = local_worst.1;
                            worst_takes = local_worst.2;
                        }
                        failures.extend(local_fails);
                    }
                });

                // Check Matched alias equals its resolved cabinet bit-for-bit on the first take.
                let resolved = matched_cab(head);
                let mut m_cab = Cab::new(sr, head, CabKind::Matched, MicKind::Dynamic57, 0.5);
                let mut r_cab = Cab::new(sr, head, resolved, MicKind::Dynamic57, 0.5);
                assert_eq!(m_cab.is_some(), r_cab.is_some());
                if let (Some(a), Some(b)) = (&mut m_cab, &mut r_cab) {
                    let (mut la, mut ra) = (head_by_p[8][0].0.clone(), head_by_p[8][0].1.clone());
                    let (mut lb, mut rb) = (la.clone(), ra.clone());
                    a.process(&mut la, &mut ra);
                    b.process(&mut lb, &mut rb);
                    assert_eq!(la, lb, "Matched alias L mismatch for {head:?}");
                    assert_eq!(ra, rb, "Matched alias R mismatch for {head:?}");
                }
            }

            println!(
                "sr={sr:.0} Hz: range [{min_delta:+.2}, {max_delta:+.2}] dB, worst {worst_desc} takes={worst_takes:+.2?}"
            );
            assert!(
                failures.is_empty(),
                "sr={sr} failures ({}):\n{}",
                failures.len(),
                failures
                    .iter()
                    .take(20)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
    }
}
