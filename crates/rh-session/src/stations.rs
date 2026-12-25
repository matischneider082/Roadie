//! Sounds and a drummer for every radio station somebody may want to play along with:
//! `data/stations.json`. The names of the stations only say which sounds go with which.
//!
//! `docs/develop/songs-stations-and-drummers.md` says what the sounds are meant to be.

use rh_model::Station;
use std::sync::OnceLock;

pub fn all() -> &'static [Station] {
    static ALL: OnceLock<Vec<Station>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../data/stations.json")).expect("station JSON is valid")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grooves;
    use rh_dsp::find_patch;
    use rh_model::{Category, StationRole};
    use std::collections::HashSet;

    /// Sounds that were made for playing along.
    const MADE_FOR_THIS: &[&str] = &[
        "neon-lift",
        "rubber-pulse",
        "glass-causeway",
        "sunset-brass",
        "night-drive-bass",
        "chorus-coast",
        "arena-crunch",
        "highway-organ",
        "iron-hall",
        "grinder-bass",
        "porch-light",
        "juke-upright",
        "reed-harp",
        "dust-road-twang",
        "lonely-steel",
        "slow-jam-bells",
        "silk-lead",
        "bedroom-sub",
        "lighter-glow",
        "wide-curtain",
        "trunk-rattler",
        "haunted-hallway",
        "sunday-menace",
        "cathedral-fuzz",
        "chrome-choir",
        "speedboat-lead",
        "warehouse-stab",
        "hollow-organ-bass",
        "piano-at-six",
        "balcony-pluck",
        "bachata-silk",
        "dembow-low",
        "montuno-grand",
        "baby-upright",
        "log-drum",
        "highlife-sparkle",
        "lagos-combo",
        "bubble-organ",
        "echo-yard",
        "dread-weight",
        "paper-reed",
        "phased-suitcase",
        "fretless-moon",
        "fusion-whistle",
        "after-hours-vibes",
        "kompa-shimmer",
        "concert-strings",
    ];

    fn slug(name: &str) -> String {
        let words = name.split(|c: char| !c.is_ascii_alphanumeric());
        let words: Vec<_> = words.filter(|w| !w.is_empty()).collect();
        words.join("-").to_lowercase()
    }

    #[test]
    fn every_station_offers_every_part() {
        // 22 stations, and what is played between them.
        assert_eq!(all().len(), 23);
        assert_eq!(all().last().map(|s| s.id.as_str()), Some("score"));
        let mut ids = HashSet::new();
        for s in all() {
            assert!(s.id == slug(&s.name) || s.name == "The score", "{}", s.id);
            assert!(ids.insert(&s.id), "{} is there twice", s.id);
            assert!(!s.music.is_empty());
            for role in [StationRole::Chords, StationRole::Lead, StationRole::Bass] {
                assert!(
                    s.sounds.iter().any(|x| x.role == role),
                    "{}: {role:?}",
                    s.id
                );
            }
            let presets: HashSet<_> = s.sounds.iter().map(|x| &x.preset).collect();
            assert_eq!(presets.len(), s.sounds.len(), "{} repeats a sound", s.id);
        }
    }

    #[test]
    fn hints_fit_on_a_card() {
        for (s, sound) in all()
            .iter()
            .flat_map(|s| s.sounds.iter().map(move |x| (s, x)))
        {
            let hint = &sound.hint;
            let long = hint.chars().count();
            assert!(
                (10..=45).contains(&long),
                "{}: {hint} is {long} letters",
                s.id
            );
            let first = hint.chars().next().unwrap();
            assert!(first.is_ascii_uppercase() && !hint.ends_with('.'), "{hint}");
        }
    }

    #[test]
    fn stations_name_sounds_and_drummers_that_exist() {
        let mut missing: Vec<&str> = vec![];
        for s in all() {
            if let Some(groove) = &s.groove {
                assert!(
                    grooves::find(groove).is_some(),
                    "{}: no drummer {groove}",
                    s.id
                );
            }
            for sound in &s.sounds {
                let Some(patch) = find_patch(&sound.preset) else {
                    missing.push(&sound.preset);
                    continue;
                };
                assert!(patch.category != Category::Drums, "{} is a kit", patch.id);
            }
        }
        missing.sort_unstable();
        missing.dedup();
        assert!(missing.is_empty(), "no such sounds: {missing:?}");
    }

    #[test]
    fn every_sound_made_for_playing_along_is_offered() {
        let offered = |id: &str| all().iter().flat_map(|s| &s.sounds).any(|x| x.preset == id);
        let forgotten: Vec<_> = MADE_FOR_THIS.iter().filter(|id| !offered(id)).collect();
        assert!(forgotten.is_empty(), "{forgotten:?}");
    }

    #[test]
    fn no_field_is_misspelled() {
        let source: serde_json::Value =
            serde_json::from_str(include_str!("../data/stations.json")).unwrap();
        assert_eq!(source, serde_json::to_value(all()).unwrap());
    }
}
