//! What can stand in each place of the pedalboard, in plain words. The web app uses the same ones.

use rh_model::{
    AmpKind, AmpMod, CabKind, CompKind, DirtKind, EchoKind, MicKind, MotionKind, PickupKind,
    SpaceKind,
};

pub struct Kind<T: 'static> {
    pub value: T,
    pub name: &'static str,
    /// What it does to the sound, in one line.
    pub about: &'static str,
}

const fn kind<T>(value: T, name: &'static str, about: &'static str) -> Kind<T> {
    Kind { value, name, about }
}

/// The first of each list is the empty place.
pub const DIRTS: [Kind<DirtKind>; 8] = [
    kind(
        DirtKind::None,
        "No dirt",
        "The sound goes into the amp as it is.",
    ),
    kind(
        DirtKind::Overdrive,
        "Overdrive",
        "Warm. Cleans up when you pick softly.",
    ),
    kind(
        DirtKind::Distortion,
        "Distortion",
        "Tight and even, for riffs and long lead notes.",
    ),
    kind(DirtKind::Fuzz, "Fuzz", "Thick, woolly and wild."),
    kind(
        DirtKind::Boost,
        "Boost",
        "Nudge the front of the amp with a bright, clean lift.",
    ),
    kind(
        DirtKind::Transparent,
        "Clear drive",
        "Blend clean strings with a focused midrange push.",
    ),
    kind(
        DirtKind::Rodent,
        "Ratchet",
        "Hard clipping with a reverse tone control. Turn up to darken.",
    ),
    kind(
        DirtKind::OctaveFuzz,
        "Octave fuzz",
        "Fuzz with an octave above each note.",
    ),
];

/// Choose how the head is driven without changing its cabinet.
pub const AMP_MODS: [Kind<AmpMod>; 3] = [
    kind(AmpMod::Stock, "Stock", "Use the original head circuit."),
    kind(
        AmpMod::PreampBoost,
        "Boost",
        "Push the input for extra bite.",
    ),
    kind(
        AmpMod::HotRod,
        "Hot rod",
        "Cascade the gain stages for a thicker sustain.",
    ),
];

/// Choose the response of the leveler to each attack.
pub const COMPS: [Kind<CompKind>; 3] = [
    kind(
        CompKind::Optical,
        "Optical",
        "Let the attack through and ride the tail slowly.",
    ),
    kind(
        CompKind::Fet,
        "FET",
        "Catch sharp peaks and add a trace of grit.",
    ),
    kind(
        CompKind::Stomp,
        "Stomp",
        "Even the pick attack and draw out the sustain.",
    ),
];

/// Choose the colour and direction of the repeats.
pub const ECHOES: [Kind<EchoKind>; 4] = [
    kind(
        EchoKind::Tape,
        "Tape",
        "Warm repeats bounce across the stereo field.",
    ),
    kind(
        EchoKind::Analog,
        "Analog",
        "Dark repeats with a drifting clock.",
    ),
    kind(
        EchoKind::Digital,
        "Digital",
        "Clear repeats locked to the beat.",
    ),
    kind(
        EchoKind::Reverse,
        "Reverse",
        "Overlapping backwards swells.",
    ),
];

/// Choose the tank behind the room reflections.
pub const SPACES: [Kind<SpaceKind>; 5] = [
    kind(
        SpaceKind::Studio,
        "Studio",
        "Wooden reflections with a chamber behind them.",
    ),
    kind(
        SpaceKind::Spring,
        "Spring",
        "Metallic ripples on the attack.",
    ),
    kind(SpaceKind::Plate, "Plate", "A bright, dense studio tail."),
    kind(
        SpaceKind::Hall,
        "Hall",
        "A long, slowly moving concert space.",
    ),
    kind(
        SpaceKind::Shimmer,
        "Shimmer",
        "An octave rises through the reverb.",
    ),
];

/// All nineteen amplifier heads in canonical contract order with trademark-safe player labels.
pub const AMPS: [Kind<AmpKind>; 19] = [
    kind(AmpKind::None, "No amp", "Straight into the desk."),
    kind(
        AmpKind::Suitcase,
        "Suitcase",
        "Round and warm, made for electric pianos.",
    ),
    kind(AmpKind::Tweed, "Tweed", "Small and warm. Breaks up early."),
    kind(
        AmpKind::Clean,
        "Clean",
        "Big and glassy. Stays clean for long.",
    ),
    kind(AmpKind::Chime, "Chime", "Bright, and jangles when pushed."),
    kind(
        AmpKind::Stack,
        "Stack",
        "Loud with thick mids, for classic rock.",
    ),
    kind(
        AmpKind::Modern,
        "Modern",
        "Lots of gain and tight lows, for heavy riffs.",
    ),
    kind(AmpKind::Bass, "Bass", "Deep, with no top."),
    kind(
        AmpKind::Tape,
        "Tape",
        "A worn tape machine. Soft, with a gentle wobble.",
    ),
    kind(AmpKind::Radio, "Radio", "A pocket radio. Thin and boxy."),
    kind(
        AmpKind::SmallStudio,
        "Five watt room",
        "Small single-ended combo that blooms early.",
    ),
    kind(
        AmpKind::Plexi,
        "Amber hall",
        "Clean preamp, breaking up wide in the power stage.",
    ),
    kind(
        AmpKind::Boutique,
        "Silk current",
        "Smooth overdrive with a vocal mid lift.",
    ),
    kind(
        AmpKind::JazzSolid,
        "Glass avenue",
        "High-headroom transistor combo, clean and bright.",
    ),
    kind(
        AmpKind::California,
        "Coastline lead",
        "Tight lows and singing, compressed lead mids.",
    ),
    kind(
        AmpKind::BritishHigh,
        "Night wire",
        "Hot, biting high gain with a cold extra stage.",
    ),
    kind(
        AmpKind::Rectifier,
        "Fault line",
        "Heavy low end, scooped mids and a slow sag.",
    ),
    kind(
        AmpKind::Stoner,
        "Low sun",
        "Thick, dark wall of lows for slow riffs.",
    ),
    kind(
        AmpKind::Acoustic,
        "Cedar air",
        "Wide, clean acoustic amp that keeps the wood.",
    ),
];

/// All sixteen cabinet selections in canonical contract order with trademark-safe labels.
pub const CABS: [Kind<CabKind>; 16] = [
    kind(
        CabKind::Matched,
        "Matched cab",
        "Uses the cabinet that belongs to this amp.",
    ),
    kind(
        CabKind::Direct,
        "Direct",
        "No cabinet and no mic, straight to the desk.",
    ),
    kind(
        CabKind::Combo1x8,
        "1x8 small combo",
        "Tiny open box with barky upper mids.",
    ),
    kind(
        CabKind::Combo1x12Tweed,
        "1x12 open tweed",
        "Warm open combo with a loose, woody low end.",
    ),
    kind(
        CabKind::Combo1x12American,
        "1x12 tight combo",
        "Focused open combo with clear upper mids.",
    ),
    kind(
        CabKind::Combo2x12Open,
        "2x12 open combo",
        "Wide, airy open combo with scooped mids.",
    ),
    kind(
        CabKind::Combo2x12Alnico,
        "2x12 chime combo",
        "Bright open pair with sweet, ringing highs.",
    ),
    kind(
        CabKind::Cab2x12Closed,
        "2x12 closed",
        "Punchy closed pair with firm, even lows.",
    ),
    kind(
        CabKind::Cab4x12Green,
        "4x12 warm stack",
        "Four warm speakers with woody classic-rock mids.",
    ),
    kind(
        CabKind::Cab4x12Vintage,
        "4x12 bright stack",
        "Four tight speakers with cutting upper mids.",
    ),
    kind(
        CabKind::Cab4x12Scooped,
        "4x12 heavy stack",
        "Huge low end and deep scoop for heavy riffs.",
    ),
    kind(
        CabKind::Cab1x15Warm,
        "1x15 warm",
        "One big, round speaker with soft highs.",
    ),
    kind(
        CabKind::Cab4x10Bass,
        "4x10 bass",
        "Punchy four-speaker bass box with no fizz.",
    ),
    kind(
        CabKind::Cab8x10Fridge,
        "8x10 tall bass",
        "Tall closed bass wall, tight and authoritative.",
    ),
    kind(
        CabKind::Suitcase4x12,
        "Stage piano cab",
        "Four warm speakers built for electric piano.",
    ),
    kind(
        CabKind::PocketRadio,
        "Pocket speaker",
        "Tiny plastic speaker, thin and boxy.",
    ),
];

/// All six microphone choices in canonical contract order.
pub const MICS: [Kind<MicKind>; 6] = [
    kind(
        MicKind::Dynamic57,
        "Close dynamic",
        "Right on the cone. Direct, clear and focused.",
    ),
    kind(
        MicKind::DynamicOffAxis,
        "Angled dynamic",
        "Turned aside to soften the top and widen slightly.",
    ),
    kind(
        MicKind::Ribbon121,
        "Soft ribbon",
        "Dark, thick and smooth with rich low mids.",
    ),
    kind(
        MicKind::Condenser87,
        "Studio condenser",
        "Open and airy, pulled back a step.",
    ),
    kind(
        MicKind::Blend57121,
        "Dynamic and ribbon",
        "Close punch mixed with soft ribbon weight.",
    ),
    kind(
        MicKind::RoomMic,
        "Across the room",
        "Distant and wide, picking up the room around it.",
    ),
];

/// All nine plucked-string pickup modes in canonical contract order.
#[allow(dead_code)]
pub const PICKUPS: [Kind<PickupKind>; 9] = [
    kind(
        PickupKind::Auto,
        "Auto",
        "Follows the string material as before.",
    ),
    kind(
        PickupKind::SingleCoilNeck,
        "Neck single",
        "Round and glassy near the neck.",
    ),
    kind(
        PickupKind::SingleCoilBridge,
        "Bridge single",
        "Crisp and biting near the bridge.",
    ),
    kind(
        PickupKind::SingleCoilQuack,
        "Two singles",
        "Hollow, bright notch between two coils.",
    ),
    kind(PickupKind::P90, "Fat single", "Growly, punchy midrange."),
    kind(
        PickupKind::HumbuckerNeck,
        "Neck double",
        "Warm, thick and smooth.",
    ),
    kind(
        PickupKind::HumbuckerBridge,
        "Bridge double",
        "Strong mids built to push an amp.",
    ),
    kind(
        PickupKind::Active,
        "Active",
        "Tight, even and loud for heavy playing.",
    ),
    kind(
        PickupKind::Piezo,
        "Piezo",
        "Bright under-saddle acoustic attack.",
    ),
];

pub const MOTIONS: [Kind<MotionKind>; 10] = [
    kind(MotionKind::None, "No motion", "The sound stands still."),
    kind(MotionKind::Tremolo, "Tremolo", "The volume pulses."),
    kind(MotionKind::AutoPan, "Auto-pan", "Swings from side to side."),
    kind(
        MotionKind::Chorus,
        "Chorus",
        "Wide and shimmering, like several at once.",
    ),
    kind(
        MotionKind::Rotary,
        "Rotary",
        "Speakers that turn: slow below half, fast above.",
    ),
    kind(MotionKind::Phaser, "Phaser", "A slow, watery swirl."),
    kind(
        MotionKind::Flanger,
        "Flanger",
        "Sweeps like a jet passing over.",
    ),
    kind(
        MotionKind::Wah,
        "Wah",
        "Opens like a vowel with every pluck. Funky.",
    ),
    kind(
        MotionKind::Vibrato,
        "Vibrato",
        "Bend the pitch gently without adding a dry copy.",
    ),
    kind(
        MotionKind::MicroPitch,
        "Detune",
        "Double the part with opposite fine pitch shifts.",
    ),
];

/// The name of what stands there.
pub fn name_of<T: PartialEq>(kinds: &[Kind<T>], value: &T) -> &'static str {
    let found = kinds.iter().find(|k| k.value == *value);
    found.unwrap_or(&kinds[0]).name
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new kind in the contract has to be told about here as well.
    #[test]
    fn every_kind_has_words() {
        let all = [
            DIRTS.len(),
            AMPS.len(),
            CABS.len(),
            MICS.len(),
            PICKUPS.len(),
            MOTIONS.len(),
        ];
        assert_eq!(all, [8, 19, 16, 6, 9, 10]);
        match DirtKind::None {
            DirtKind::None | DirtKind::Overdrive | DirtKind::Distortion | DirtKind::Fuzz => {}
            DirtKind::Boost | DirtKind::Transparent | DirtKind::Rodent | DirtKind::OctaveFuzz => {}
        }
        match AmpKind::None {
            AmpKind::None | AmpKind::Suitcase | AmpKind::Tweed | AmpKind::Clean => {}
            AmpKind::Chime | AmpKind::Stack | AmpKind::Modern => {}
            AmpKind::Bass | AmpKind::Tape | AmpKind::Radio => {}
            AmpKind::SmallStudio | AmpKind::Plexi | AmpKind::Boutique => {}
            AmpKind::JazzSolid | AmpKind::California | AmpKind::BritishHigh => {}
            AmpKind::Rectifier | AmpKind::Stoner | AmpKind::Acoustic => {}
        }
        match CabKind::Matched {
            CabKind::Matched | CabKind::Direct | CabKind::Combo1x8 | CabKind::Combo1x12Tweed => {}
            CabKind::Combo1x12American | CabKind::Combo2x12Open | CabKind::Combo2x12Alnico => {}
            CabKind::Cab2x12Closed | CabKind::Cab4x12Green | CabKind::Cab4x12Vintage => {}
            CabKind::Cab4x12Scooped | CabKind::Cab1x15Warm | CabKind::Cab4x10Bass => {}
            CabKind::Cab8x10Fridge | CabKind::Suitcase4x12 | CabKind::PocketRadio => {}
        }
        match MicKind::Dynamic57 {
            MicKind::Dynamic57 | MicKind::DynamicOffAxis | MicKind::Ribbon121 => {}
            MicKind::Condenser87 | MicKind::Blend57121 | MicKind::RoomMic => {}
        }
        match PickupKind::Auto {
            PickupKind::Auto | PickupKind::SingleCoilNeck | PickupKind::SingleCoilBridge => {}
            PickupKind::SingleCoilQuack | PickupKind::P90 | PickupKind::HumbuckerNeck => {}
            PickupKind::HumbuckerBridge | PickupKind::Active | PickupKind::Piezo => {}
        }
        match MotionKind::None {
            MotionKind::None | MotionKind::Tremolo | MotionKind::AutoPan => {}
            MotionKind::Chorus | MotionKind::Rotary | MotionKind::Phaser => {}
            MotionKind::Flanger
            | MotionKind::Wah
            | MotionKind::Vibrato
            | MotionKind::MicroPitch => {}
        }
        assert_eq!(name_of(&AMPS, &AmpKind::Tweed), "Tweed");
        assert_eq!(name_of(&AMPS, &AmpKind::Plexi), "Amber hall");
        assert_eq!(name_of(&CABS, &CabKind::Matched), "Matched cab");
        assert_eq!(name_of(&MICS, &MicKind::Ribbon121), "Soft ribbon");
        assert_eq!(name_of(&MOTIONS, &MotionKind::AutoPan), "Auto-pan");
    }
}
