//! Songs and the sounds that suit them: `data/songs.json`. See `docs/develop/songs-stations-and-drummers.md`.

use rh_model::{MotionKind, Patch, SongTone, StationRole};
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

fn all() -> &'static [SongTone] {
    static ALL: OnceLock<Vec<SongTone>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../data/songs.json")).expect("song JSON is valid")
    })
}

/// Only the controls which change. Keep the complete factory instrument, including its layers,
/// cabinet and playing response. Values here use the pedalboard scale, in percent.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Setting {
    id: String,
    base: String,
    role: StationRole,
    macros: [u8; 6],
    eq: [i8; 3],
    squash: u8,
    room: u8,
    width: u8,
    motion: Option<MotionKind>,
    expression: Option<u8>,
    gain_db: f32,
}

impl Setting {
    fn patch(&self) -> Patch {
        let mut p = rh_dsp::find_patch(&self.base)
            .expect("missing song instrument")
            .clone();
        p.id.clone_from(&self.id);
        p.macros = self.macros.map(percent);
        [p.shape.low, p.shape.mid, p.shape.high] = self.eq.map(|v| f32::from(v) / 100.);
        p.shape.squash = percent(self.squash);
        p.shape.room = percent(self.room);
        p.shape.width = percent(self.width);
        if let Some(motion) = self.motion {
            p.motion = motion;
        }
        if let Some(expression) = self.expression {
            p.play.expression = percent(expression);
        }
        p.gain_db = self.gain_db;
        p
    }
}

fn percent(value: u8) -> f32 {
    f32::from(value) / 100.
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    artist: String,
    title: String,
    parts: Vec<Setting>,
}

struct Library {
    songs: Vec<SongTone>,
    tones: HashMap<String, Patch>,
}

fn library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let profiles: Vec<Profile> = serde_json::from_str(include_str!("../data/song-tones.json"))
            .expect("invalid song tone settings");
        let mut songs = all().to_vec();
        let mut index: HashMap<_, _> = songs
            .iter_mut()
            .map(|s| ((s.artist.clone(), s.title.clone()), &mut s.parts))
            .collect();
        let mut tones = HashMap::new();
        for profile in profiles {
            let parts = index
                .remove(&(profile.artist, profile.title.clone()))
                .expect("unknown or repeated song profile");
            assert_eq!(parts.len(), profile.parts.len(), "{}", profile.title);
            for (part, setting) in parts.iter_mut().zip(profile.parts) {
                assert_eq!(part.preset, setting.base, "{}", profile.title);
                assert_eq!(part.role, setting.role, "{}", profile.title);
                let patch = setting.patch();
                part.tone = Some(setting.id.clone());
                assert!(
                    tones.insert(setting.id, patch).is_none(),
                    "duplicate song tone id"
                );
            }
        }
        Library { songs, tones }
    })
}

/// Descriptions and stable ids only. The browser never needs a second copy of every instrument.
pub fn catalog() -> Vec<SongTone> {
    library().songs.clone()
}

/// Song variations stay out of the factory shelves and ordinary Next Sound rotation.
pub fn tone(id: &str) -> Option<&'static Patch> {
    if !id.starts_with("song-") {
        return None;
    }
    library().tones.get(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{grooves, stations};
    use rh_dsp::find_patch;
    use rh_model::Category;
    use std::collections::HashSet;

    #[test]
    fn every_part_has_a_distinct_playable_variation() {
        let mut ids = HashSet::new();
        for song in catalog() {
            for part in song.parts {
                let id = part.tone.as_deref().expect("missing song variation");
                assert!(ids.insert(id.to_owned()) && find_patch(id).is_none());
                let patch = tone(id).expect("unresolvable variation");
                let base = find_patch(&part.preset).unwrap();
                assert_eq!(patch.category, base.category);
                assert_eq!(crate::sanitize(patch.clone()), *patch, "{id}");
                assert_ne!(
                    (base.macros, base.shape),
                    (patch.macros, patch.shape),
                    "{id}"
                );
                assert_eq!(crate::sounds::find(&[], id), Some(patch));
            }
        }
        assert_eq!(ids.len(), library().tones.len());
    }

    #[test]
    fn stepping_a_song_uses_the_tuned_patches() {
        use rh_model::{Action, RemoteCommand};
        let song = catalog().into_iter().find(|s| s.parts.len() > 1).unwrap();
        let presets: Vec<_> = song
            .parts
            .into_iter()
            .map(|part| part.tone.unwrap())
            .collect();
        let mut session = crate::Session::new();
        let track = session.view().armed.unwrap();
        session.dispatch(Action::SetSoundRow {
            presets: presets.clone(),
        });
        session.dispatch(Action::SetPreset {
            track,
            preset: presets[0].clone(),
        });
        session.run_remote(RemoteCommand::NextSound);
        let playing = session
            .view()
            .project
            .tracks
            .iter()
            .find(|t| t.id == track)
            .unwrap();
        assert_eq!(&playing.patch, tone(&presets[1]).unwrap());
    }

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
