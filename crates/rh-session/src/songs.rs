//! Songs and the sounds that suit them: `data/songs.json`. See `docs/develop/songs-stations-and-drummers.md`.

use rh_model::SongTone;
use std::sync::OnceLock;

pub fn all() -> &'static [SongTone] {
    static ALL: OnceLock<Vec<SongTone>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../data/songs.json")).expect("song JSON is valid")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{grooves, stations};
    use rh_dsp::find_patch;
    use rh_model::Category;
    use std::collections::HashSet;

    #[test]
    fn songs_name_sounds_that_exist() {
        let mut missing = vec![];
        for (song, part) in all()
            .iter()
            .flat_map(|s| s.parts.iter().map(move |p| (s, p)))
        {
            match find_patch(&part.preset) {
                Some(patch) => assert!(
                    patch.category != Category::Drums,
                    "{}: {} is a kit",
                    song.title,
                    patch.id
                ),
                None => missing.push(format!("{}: {}", song.title, part.preset)),
            }
        }
        assert!(missing.is_empty(), "no such sounds: {missing:#?}");
    }

    #[test]
    fn every_song_has_a_station_or_a_drummer_of_its_own() {
        let stations: HashSet<_> = stations::all().iter().map(|s| &s.id).collect();
        for song in all() {
            match (&song.station, &song.groove) {
                (Some(id), None) => assert!(stations.contains(id), "{}: no {id}", song.title),
                (None, Some(id)) => {
                    assert!(grooves::find(id).is_some(), "{}: no {id}", song.title);
                }
                _ => panic!("{} needs a station or a groove, not both", song.title),
            }
        }
        for station in stations {
            assert!(
                all().iter().any(|s| s.station.as_ref() == Some(station)),
                "{station} is empty"
            );
        }
    }

    #[test]
    fn every_song_is_there_once_with_something_to_play() {
        let mut seen = HashSet::new();
        for song in all() {
            let name = format!("{} by {}", song.title, song.artist);
            assert!(!song.title.trim().is_empty() && !song.artist.trim().is_empty());
            assert!(seen.insert(name.to_lowercase()), "{name} is there twice");
            assert!(!song.parts.is_empty(), "{name} has no parts");
            for part in &song.parts {
                let long = part.hint.chars().count();
                assert!((8..=60).contains(&long), "{name}: {:?}", part.hint);
            }
        }
        assert!(all().len() > 200);
    }

    #[test]
    fn no_field_is_misspelled() {
        let source: serde_json::Value =
            serde_json::from_str(include_str!("../data/songs.json")).unwrap();
        assert_eq!(source, serde_json::to_value(all()).unwrap());
    }
}
