//! What can stand in each place of the pedalboard, in plain words. The web app uses the same ones.

use rh_model::{AmpKind, DirtKind, MotionKind};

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
pub const DIRTS: [Kind<DirtKind>; 4] = [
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
];

pub const AMPS: [Kind<AmpKind>; 10] = [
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
];

pub const MOTIONS: [Kind<MotionKind>; 8] = [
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
        let all = [DIRTS.len(), AMPS.len(), MOTIONS.len()];
        assert_eq!(all, [4, 10, 8]);
        match DirtKind::None {
            DirtKind::None | DirtKind::Overdrive | DirtKind::Distortion | DirtKind::Fuzz => {}
        }
        match AmpKind::None {
            AmpKind::None | AmpKind::Suitcase | AmpKind::Tweed | AmpKind::Clean => {}
            AmpKind::Chime | AmpKind::Stack | AmpKind::Modern => {}
            AmpKind::Bass | AmpKind::Tape | AmpKind::Radio => {}
        }
        match MotionKind::None {
            MotionKind::None | MotionKind::Tremolo | MotionKind::AutoPan => {}
            MotionKind::Chorus | MotionKind::Rotary | MotionKind::Phaser => {}
            MotionKind::Flanger | MotionKind::Wah => {}
        }
        assert_eq!(name_of(&AMPS, &AmpKind::Tweed), "Tweed");
        assert_eq!(name_of(&MOTIONS, &MotionKind::AutoPan), "Auto-pan");
    }
}
