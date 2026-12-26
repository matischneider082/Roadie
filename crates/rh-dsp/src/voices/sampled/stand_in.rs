//! What plays while an instrument's recordings are loading, or when they are missing: the modelled
//! voice that comes closest, set up from the instrument's kind and name.

use crate::samples::library;
use rh_model::*;

pub fn stand_in(wanted: &SampledParams) -> VoiceParams {
    match library().iter().find(|i| i.id == wanted.instrument) {
        Some(info) => stand_in_for(info, wanted),
        None => {
            let words = wanted.instrument.to_lowercase();
            choose(guess(&words), &words, wanted)
        }
    }
}

/// The same for an instrument whose description is at hand.
pub fn stand_in_for(info: &InstrumentInfo, wanted: &SampledParams) -> VoiceParams {
    let words = format!("{} {} {}", info.id, info.name, info.blurb).to_lowercase();
    choose(info.category, &words, wanted)
}

fn choose(category: Category, words: &str, wanted: &SampledParams) -> VoiceParams {
    let named = |any: &[&str]| any.iter().any(|w| words.contains(w));
    let soft = wanted.softness.clamp(0.0, 1.0);
    match category {
        Category::Keys => keys(&named, soft, wanted),
        Category::Organ => VoiceParams::Organ(OrganParams {
            attack_ms: 8.0 + 900.0 * wanted.swell,
            ..OrganParams::default()
        }),
        Category::Guitar => guitar(&named, soft),
        Category::Bass => VoiceParams::Plucked(PluckedParams {
            material: if named(&["upright", "double", "acoustic", "flat"]) {
                StringMaterial::BassFlat
            } else {
                StringMaterial::BassRound
            },
            attack: if named(&["pick"]) { 0.7 } else { 0.25 } * (1.0 - 0.6 * soft),
            decay_secs: if named(&["upright", "double"]) {
                3.0
            } else {
                7.0
            },
            ..PluckedParams::default()
        }),
        Category::Pads => VoiceParams::Synth(SynthParams {
            shape: if named(&["choir", "voice", "vocal"]) {
                0.4
            } else {
                0.62
            },
            spread: 0.55,
            sub: 0.1,
            cutoff: 0.5 - 0.12 * soft,
            resonance: 0.08,
            env_amount: 0.12,
            attack_ms: 90.0 + 900.0 * wanted.swell,
            decay_ms: 800.0,
            sustain: 0.85,
            release_ms: 600.0,
            ..SynthParams::default()
        }),
        Category::Leads => VoiceParams::Synth(SynthParams {
            shape: if named(&["flute", "ocarina", "recorder", "whistle"]) {
                0.15
            } else {
                0.5
            },
            spread: 0.05,
            sub: 0.0,
            noise: if named(&["flute", "breath"]) {
                0.08
            } else {
                0.03
            },
            cutoff: 0.55 - 0.12 * soft,
            resonance: 0.1,
            env_amount: 0.2,
            attack_ms: 45.0 + 700.0 * wanted.swell,
            decay_ms: 500.0,
            sustain: 0.85,
            release_ms: 160.0,
            vibrato: 0.25,
            ..SynthParams::default()
        }),
        Category::Drums => VoiceParams::Drums(DrumParams {
            kit: if named(&["brush", "jazz"]) {
                Kit::Brushes
            } else if named(&["vinyl", "dusty", "lofi", "lo-fi"]) {
                Kit::Vinyl
            } else {
                Kit::Studio
            },
            ..DrumParams::default()
        }),
    }
}

/// For a name nobody has heard of, as in a sound made for another version of the app.
fn guess(words: &str) -> Category {
    let named = |any: &[&str]| any.iter().any(|w| words.contains(w));
    if named(&["drum", "kit", "perc"]) {
        Category::Drums
    } else if named(&["bass"]) && !named(&["bassoon", "bass-clarinet"]) {
        Category::Bass
    } else if named(&["guitar", "ukulele", "harp", "banjo", "mandolin"]) {
        Category::Guitar
    } else if named(&["string", "choir", "pad", "ensemble", "voice", "brass"]) {
        Category::Pads
    } else if named(&["organ", "harmonium", "accordion"]) {
        Category::Organ
    } else if named(&[
        "flute",
        "sax",
        "clarinet",
        "trumpet",
        "horn",
        "oboe",
        "violin",
        "cello",
        "viola",
        "lead",
        "trombone",
        "bassoon",
        "harmonica",
    ]) {
        Category::Leads
    } else {
        Category::Keys
    }
}

// Pick a modelled keyboard stand-in matching the recorded instrument's timbre before its pack loads.
fn keys(named: &dyn Fn(&[&str]) -> bool, soft: f32, wanted: &SampledParams) -> VoiceParams {
    // A padded mallet needs a low, short ring without the beats of detuned piano strings.
    if named(&["timpani", "kettle"]) {
        return VoiceParams::Grand(GrandParams {
            felt: 1.0,
            noise: 0.25,
            shimmer: 0.0,
            width: 0.2,
            decay_secs: 2.4,
        });
    }

    // Classify electric reed, tine, and struck-bar instruments to choose electric vs grand synthesis.
    let reed = named(&["reed"]);
    let tine = named(&["tine", "electric", "suitcase", "stage", "e-piano", "ep-"]);
    let bell = named(&[
        "celesta",
        "vibraphone",
        "marimba",
        "xylophone",
        "glocken",
        "music box",
        "bell",
        "kalimba",
    ]);
    if reed || tine || bell {
        VoiceParams::Electric(ElectricParams {
            bell: if bell { 0.8 } else { 0.4 } * (1.0 - 0.5 * soft),
            bark: if reed { 0.45 } else { 0.3 } * (1.0 - 0.7 * soft),
            felt: 0.45 + 0.4 * soft,
            reed: if reed { 0.9 } else { 0.0 },
            decay_secs: if bell { 6.0 } else { 11.0 },
            ..ElectricParams::default()
        })
    } else {
        // Harpsichord uses minimal hammer felt so the modelled stand-in stays crisp and bright.
        let felt: f32 = if named(&["harpsichord"]) {
            0.05
        } else if named(&["felt", "upright", "soft"]) {
            0.7
        } else {
            0.35
        };
        VoiceParams::Grand(GrandParams {
            felt: (felt + 0.4 * soft).min(1.0),
            noise: 0.5 * wanted.noise,
            ..GrandParams::default()
        })
    }
}

// Pick an acoustic nylon, acoustic steel, or electric guitar stand-in before the pack loads.
fn guitar(named: &dyn Fn(&[&str]) -> bool, soft: f32) -> VoiceParams {
    let nylon = named(&["nylon", "classical", "spanish", "ukulele", "harp"]);
    // Explicit acoustic/archtop labels prevent words like "jazz" in a blurb from picking an electric voice.
    let acoustic = named(&["acoustic", "archtop", "steel-string"]);
    let electric = !acoustic && named(&["electric", "clean", "jazz", "hollow", "solidbody"]);
    VoiceParams::Plucked(PluckedParams {
        material: if nylon {
            StringMaterial::Nylon
        } else {
            StringMaterial::Steel
        },
        pick_position: if electric { 0.55 } else { 0.4 },
        body: if electric { 0.15 } else { 0.6 },
        decay_secs: if nylon { 4.5 } else { 7.0 },
        attack: if nylon { 0.2 } else { 0.4 } * (1.0 - 0.7 * soft),
        ..PluckedParams::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Check both catalogued and unfamiliar names so the fallback still fits without a pack.
    #[test]
    fn unknown_names_still_find_a_fitting_voice() {
        // Use the normal lookup so the tests exercise classification alongside voicing.
        let voice = |id: &str| {
            stand_in(&SampledParams {
                instrument: id.into(),
                ..SampledParams::default()
            })
        };
        assert!(matches!(voice("concert-grand"), VoiceParams::Grand(_)));
        assert!(matches!(voice("electric-piano"), VoiceParams::Electric(_)));
        assert!(matches!(voice("reed-piano"), VoiceParams::Electric(p) if p.reed > 0.5));
        assert!(matches!(
            voice("nylon-guitar"),
            VoiceParams::Plucked(p) if p.material == StringMaterial::Nylon
        ));
        assert!(matches!(
            voice("finger-bass"),
            VoiceParams::Plucked(p) if p.material == StringMaterial::BassRound
        ));
        assert!(matches!(
            voice("upright-bass"),
            VoiceParams::Plucked(p) if p.material == StringMaterial::BassFlat
        ));
        assert!(matches!(voice("string-ensemble"), VoiceParams::Synth(p) if p.attack_ms > 50.0));
        assert!(matches!(voice("alto-flute"), VoiceParams::Synth(p) if p.shape < 0.3));
        assert!(matches!(voice("brush-kit"), VoiceParams::Drums(p) if p.kit == Kit::Brushes));
        assert!(matches!(voice("accordion"), VoiceParams::Organ(_)));
        assert!(matches!(voice("brass-section"), VoiceParams::Synth(p) if p.attack_ms > 50.0));
        assert!(matches!(voice("concert-choir"), VoiceParams::Synth(p) if p.shape < 0.5));
        assert!(matches!(voice("marimba"), VoiceParams::Electric(p) if p.bell > 0.6));
        // A kettle drum should have a muted strike and stop ringing well before a grand.
        for id in ["timpani", "kettle"] {
            assert!(matches!(
                voice(id),
                VoiceParams::Grand(p) if p.felt == 1.0 && p.shimmer == 0.0 && p.decay_secs < 3.0
            ));
        }
        assert!(matches!(voice("harpsichord"), VoiceParams::Grand(p) if p.felt < 0.2));
        // Acoustic archtop mentioning "jazz" in its blurb must still stand in with an acoustic body.
        assert!(matches!(
            voice("archtop-guitar"),
            VoiceParams::Plucked(p) if p.material == StringMaterial::Steel && p.body >= 0.5
        ));
        assert!(matches!(voice(""), VoiceParams::Grand(_)));
    }
}
