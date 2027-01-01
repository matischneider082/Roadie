//! The first unit of the pedalboard: what makes the sound, and what else could.

use rh_model::*;

/// Instruments that a player would look for in the same place, in the order of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    Pianos,
    Keys,
    Guitars,
    Basses,
    Strings,
    Winds,
    Voices,
    Percussion,
    Synths,
    Others,
    /// Never beside the others, so they need no heading.
    Drums,
}

impl Family {
    pub fn heading(self) -> &'static str {
        match self {
            Self::Pianos => "Pianos",
            Self::Keys => "Organs and keys",
            Self::Guitars => "Guitars",
            Self::Basses => "Basses",
            Self::Strings => "Strings",
            Self::Winds => "Winds and brass",
            Self::Voices => "Voices",
            Self::Percussion => "Percussion",
            Self::Synths => "Synths",
            Self::Others => "Others",
            Self::Drums => "",
        }
    }

    /// The catalogue says how a recording is played: a vibraphone counts as keys there, a violin as a lead and a harp as
    /// a guitar. Its name tells more.
    fn of(category: Category, name: &str) -> Self {
        if category == Category::Drums {
            return Self::Drums;
        }
        let name = name.to_lowercase();
        let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
        let name = format!(" {} ", words.join(" "));
        let named = |names: &[&str]| names.iter().any(|it| name.contains(&format!(" {it} ")));
        let known = BY_NAME.iter().find(|(_, names)| named(names));
        known.map_or(
            match category {
                Category::Keys | Category::Organ => Self::Keys,
                Category::Guitar => Self::Guitars,
                Category::Bass => Self::Basses,
                _ => Self::Others,
            },
            |(family, _)| *family,
        )
    }
}

const BY_NAME: [(Family, &[&str]); 5] = [
    (Family::Pianos, &["piano", "grand"]),
    (
        Family::Strings,
        &["violin", "viola", "cello", "harp", "string section"],
    ),
    (
        Family::Winds,
        &[
            "sax", "clarinet", "oboe", "bassoon", "flute", "trumpet", "trombone", "horn", "tuba",
            "brass",
        ],
    ),
    (Family::Voices, &["choir", "voice", "voices"]),
    (
        Family::Percussion,
        &["vibraphone", "marimba", "xylophone", "timpani", "bells"],
    ),
];

/// What everybody knows stands before what is special.
const FIRST: [&str; 3] = [
    "sampled grand-piano",
    "sampled stage-piano",
    "sampled upright-piano",
];

/// An instrument that can take the place of another one, with the whole pedalboard left as it is.
pub struct Voice {
    /// Two choices are the same instrument when this is the same.
    id: String,
    pub name: String,
    pub about: String,
    pub family: Family,
    voice: VoiceParams,
    transpose: i8,
}

/// Which instrument a voice is, whatever its settings: an id, a name and what there is to say about it.
fn identify(voice: &VoiceParams, catalog: &Catalog) -> (String, String, String) {
    let known = |id: &str, name: &str, about: &str| (id.into(), name.into(), about.into());
    match voice {
        VoiceParams::Sampled(p) => {
            let info = catalog.instruments.iter().find(|i| i.id == p.instrument);
            let name = info.map_or("Recorded instrument", |i| i.name.as_str());
            let about = info.map_or("", |i| i.blurb.as_str());
            known(&format!("sampled {}", p.instrument), name, about)
        }
        VoiceParams::Electric(p) if p.reed >= 0.5 => {
            known("reed", "Reed piano", "Woody and biting.")
        }
        VoiceParams::Electric(_) => {
            known("electric", "Electric piano", "Bells on top, warm below.")
        }
        VoiceParams::Grand(p) if p.felt >= 0.6 => known("felt", "Felt piano", "Close and hushed."),
        VoiceParams::Grand(_) => known("grand", "Piano", "Open and clear."),
        VoiceParams::Organ(_) => known("organ", "Organ", "Holds for as long as you do."),
        VoiceParams::Plucked(p) => match p.material {
            StringMaterial::Nylon => known("nylon", "Nylon strings", "A soft classical guitar."),
            StringMaterial::Steel => known("steel", "Steel strings", "A bright guitar."),
            StringMaterial::BassFlat => {
                known("bassFlat", "Round bass", "Flat strings, deep and mellow.")
            }
            StringMaterial::BassRound => {
                known("bassRound", "Bright bass", "Wound strings with some growl.")
            }
        },
        VoiceParams::Synth(_) => known("synth", "Synth", ""),
        VoiceParams::Drums(p) => match p.kit {
            Kit::Brushes => known("brushes", "Brushes", "Soft, for ballads and jazz."),
            Kit::Studio => known("studio", "Clean kit", "A clean kit in a good room."),
            Kit::Vinyl => known(
                "vinyl",
                "Old record kit",
                "Dusty, as if from an old record.",
            ),
            Kit::Machine => known("machine", "Drum machine", "Dry and electronic."),
        },
        VoiceParams::Live(_) => known("live", "Your guitar", ITS_OWN_SOUND),
    }
}

const ITS_OWN_SOUND: &str =
    "The real strings instead of an instrument, through an audio input of this computer.";

/// "Electric piano". For the strings themselves, "Your guitar".
pub fn name_of(voice: &VoiceParams, catalog: &Catalog) -> String {
    identify(voice, catalog).1
}

/// What there is to say about it. Of a synth, nothing.
pub fn about_of(voice: &VoiceParams, catalog: &Catalog) -> String {
    identify(voice, catalog).2
}

/// Synths differ in what they are for, so there is one of each.
fn synth(category: Category) -> Option<(&'static str, &'static str)> {
    Some(match category {
        Category::Keys => ("Synth keys", "Short and bright."),
        Category::Pads => ("Synth pad", "Swells in and stays."),
        Category::Leads => ("Synth lead", "Sings above the rest."),
        Category::Bass => ("Synth bass", "Deep and firm."),
        _ => return None,
    })
}

/// Everything that could take the place of the instrument, one family after the other: first its recordings, then
/// what a model plays.
pub fn choices(catalog: &Catalog, drums: bool) -> Vec<Voice> {
    let fits = |category: Category| (category == Category::Drums) == drums;
    let recorded = catalog.instruments.iter().filter(|i| fits(i.category));
    let mut all: Vec<Voice> = recorded
        .map(|info| Voice {
            id: format!("sampled {}", info.id),
            name: info.name.clone(),
            about: info.blurb.clone(),
            family: Family::of(info.category, &info.name),
            voice: VoiceParams::Sampled(SampledParams {
                instrument: info.id.clone(),
                ..SampledParams::default()
            }),
            // A guitar's low E is an octave above that of a bass.
            transpose: if info.category == Category::Bass {
                -12
            } else {
                0
            },
        })
        .collect();
    for patch in catalog.patches.iter().filter(|p| fits(p.category)) {
        let Some(layer) = patch.layers.first() else {
            continue;
        };
        let known = match &layer.voice {
            VoiceParams::Sampled(_) | VoiceParams::Live(_) => None,
            VoiceParams::Synth(_) => synth(patch.category)
                .map(|(name, about)| (format!("synth {name}"), name.into(), about.into())),
            voice => Some(identify(voice, catalog)),
        };
        let Some((id, name, about)) = known else {
            continue;
        };
        if all.iter().all(|v| v.id != id) {
            all.push(Voice {
                id,
                family: family(&layer.voice, patch.category, &name),
                name,
                about,
                voice: layer.voice.clone(),
                transpose: layer.transpose,
            });
        }
    }
    if !drums {
        let voice = VoiceParams::Live(LiveParams::default());
        let (id, name, about) = identify(&voice, catalog);
        all.push(Voice {
            id,
            name,
            about,
            family: Family::Guitars,
            voice,
            transpose: 0,
        });
    }
    let rank = |v: &Voice| FIRST.iter().position(|id| *id == v.id);
    all.sort_by_key(|v| (v.family, rank(v).unwrap_or(FIRST.len())));
    all
}

/// Of an instrument that a model plays. The sound it was found in may be on any shelf.
fn family(voice: &VoiceParams, category: Category, name: &str) -> Family {
    match voice {
        VoiceParams::Electric(_) | VoiceParams::Grand(_) => Family::Pianos,
        VoiceParams::Organ(_) => Family::Keys,
        VoiceParams::Synth(_) if category == Category::Bass => Family::Basses,
        VoiceParams::Synth(_) => Family::Synths,
        VoiceParams::Plucked(p) => match p.material {
            StringMaterial::Nylon | StringMaterial::Steel => Family::Guitars,
            StringMaterial::BassFlat | StringMaterial::BassRound => Family::Basses,
        },
        _ => Family::of(category, name),
    }
}

impl Voice {
    /// Whether this is what makes the sound now. Synths are told apart by their settings.
    pub fn plays(&self, sound: &Patch, catalog: &Catalog) -> bool {
        let Some(layer) = sound.layers.first() else {
            return false;
        };
        match &layer.voice {
            voice @ VoiceParams::Synth(_) => *voice == self.voice,
            voice => identify(voice, catalog).0 == self.id,
        }
    }

    /// Take the first instrument's place in a sound. A second one stays.
    pub fn put_into(&self, sound: &mut Patch) {
        if let Some(layer) = sound.layers.first_mut() {
            layer.voice = self.voice.clone();
            layer.transpose = self.transpose;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the instruments that really come with the app.
    #[test]
    fn no_two_instruments_have_the_same_name() {
        let catalog = rh_session::catalog();
        assert!(catalog.instruments.len() > 10);
        for drums in [false, true] {
            let all = choices(&catalog, drums);
            for (i, voice) in all.iter().enumerate() {
                let same = |v: &Voice| v.name.to_lowercase() == voice.name.to_lowercase();
                assert!(!all[..i].iter().any(same), "{} is there twice", voice.name);
                assert!(!voice.about.is_empty(), "{}: nothing about it", voice.name);
            }
        }
    }

    #[test]
    fn families_stand_together() {
        let all = choices(&rh_session::catalog(), false);
        let families: Vec<Family> = all.iter().map(|v| v.family).collect();
        assert!(families.is_sorted() && !families.contains(&Family::Drums));
        let family = |name: &str| all.iter().find(|v| v.name == name).unwrap().family;
        assert_eq!(family("Grand piano"), Family::Pianos);
        assert_eq!(family("Felt piano"), Family::Pianos, "played by a model");
        assert_eq!(family("Vibraphone"), Family::Percussion, "not a piano");
        assert_eq!(family("Nylon strings"), Family::Guitars);
        assert_eq!(family("Your guitar"), Family::Guitars);
        assert_eq!(family("Synth bass"), Family::Basses);
        assert_eq!(family("Tenor sax"), Family::Winds);
    }

    #[test]
    fn an_instrument_stands_where_a_player_looks_for_it() {
        let all = choices(&rh_session::catalog(), false);
        let named = |family| {
            let all = all.iter().filter(move |v| v.family == family);
            all.map(|v| v.name.as_str()).collect::<Vec<_>>()
        };
        for (family, some) in [
            (
                Family::Strings,
                &["Solo violin", "String section", "Concert harp"][..],
            ),
            (Family::Winds, &["Flute", "French horn", "Brass section"]),
            (Family::Voices, &["Concert choir"]),
            (Family::Percussion, &["Concert marimba", "Timpani"]),
            (
                Family::Keys,
                &["Organ", "Cathedral pipe organ", "Concert harpsichord"],
            ),
            (Family::Guitars, &["Steel-string guitar", "Nylon strings"]),
            (Family::Synths, &["Synth keys", "Synth lead", "Synth pad"]),
        ] {
            let names = named(family);
            let there = some.iter().all(|name| names.contains(name));
            assert!(there, "{family:?}: {names:?}");
        }
        assert_eq!(named(Family::Others), Vec::<&str>::new());
        let pianos = named(Family::Pianos);
        let known = [
            "Grand piano",
            "Stage electric piano",
            "Studio upright piano",
        ];
        assert_eq!(pianos[..3], known, "before the special ones");
    }

    #[test]
    fn every_instrument_is_offered_once() {
        let mut catalog = rh_session::catalog();
        catalog.instruments = vec![InstrumentInfo {
            id: "old-bass".into(),
            name: "Old bass".into(),
            category: Category::Bass,
            blurb: "Woody.".into(),
            low_key: 28,
            high_key: 60,
            size_mb: 3.0,
            credit: String::new(),
        }];
        let all = choices(&catalog, false);
        let bass = all.iter().find(|v| v.family == Family::Basses).unwrap();
        assert_eq!(bass.name, "Old bass", "recordings first");
        assert_eq!(bass.transpose, -12);
        for (i, voice) in all.iter().enumerate() {
            assert!(
                all[..i].iter().all(|v| v.name != voice.name),
                "{}",
                voice.name
            );
        }
        let kits = choices(&catalog, true);
        assert!(kits.iter().any(|k| k.name == "Brushes"));
        assert!(all.iter().all(|v| v.name != "Brushes"));
    }

    #[test]
    fn another_instrument_leaves_the_rest_alone() {
        let catalog = rh_session::catalog();
        let mut patches = catalog.patches.iter();
        let before = patches.find(|p| p.layers.len() == 2).unwrap().clone();
        let all = choices(&catalog, false);
        let voice = all.iter().find(|v| v.name == "Nylon strings").unwrap();
        let mut after = before.clone();
        voice.put_into(&mut after);
        assert!(voice.plays(&after, &catalog) && !voice.plays(&before, &catalog));
        assert_eq!(after.layers[1], before.layers[1]);
        assert_eq!(after.layers[0].level, before.layers[0].level);
        after.layers = before.layers.clone();
        assert_eq!(after, before);
    }
}
