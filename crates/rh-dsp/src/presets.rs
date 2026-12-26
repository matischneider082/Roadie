//! Factory sounds, embedded from `presets/*.json` (each file is an array of `Patch`).
//!
//! To add a sound, add an entry to one of the files. The tests below catch typos, silent sounds
//! and sounds much louder or softer than the rest.

use rh_model::Patch;
use std::sync::OnceLock;

/// In catalog order.
const FILES: [(&str, &str); 9] = [
    ("recorded", include_str!("../presets/recorded.json")),
    ("keys", include_str!("../presets/keys.json")),
    ("guitar", include_str!("../presets/guitar.json")),
    ("amps", include_str!("../presets/amps.json")),
    ("bass", include_str!("../presets/bass.json")),
    ("synth", include_str!("../presets/synth.json")),
    ("drums", include_str!("../presets/drums.json")),
    ("bands", include_str!("../presets/bands.json")),
    ("clubs", include_str!("../presets/clubs.json")),
];
/// The sound a new project opens with.
const DEFAULT: &str = "velvet-room";

/// Every factory sound in catalog order. The first one is the default.
pub fn factory_patches() -> &'static [Patch] {
    static ALL: OnceLock<Vec<Patch>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<Patch> = FILES
            .iter()
            .flat_map(|(name, text)| {
                serde_json::from_str::<Vec<Patch>>(text)
                    .unwrap_or_else(|e| panic!("presets/{name}.json: {e}"))
            })
            .collect();
        // Stable, so everything after the default keeps the order of the files.
        all.sort_by_key(|p| p.id != DEFAULT);
        all
    })
}

pub fn find_patch(id: &str) -> Option<&'static Patch> {
    factory_patches().iter().find(|p| p.id == id)
}

/// Embedded gear encyclopedia JSON (`presets/encyclopedia.json`).
pub fn encyclopedia_json() -> &'static str {
    include_str!("../presets/encyclopedia.json")
}

/// Embedded content-addressed factory preset lockfile (`presets/lock.json`).
pub fn lock_json() -> &'static str {
    include_str!("../presets/lock.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TrackSound, MAX_BLOCK};
    use rh_lab as lab;
    use rh_model::Category;
    use serde_json::Value;
    use std::collections::HashSet;

    #[test]
    fn velvet_room_comes_first_then_file_order() {
        let ids: Vec<&str> = factory_patches().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids[0], DEFAULT);
        let mut from_files = Vec::new();
        for (_, text) in FILES {
            let patches: Vec<Patch> = serde_json::from_str(text).unwrap();
            from_files.extend(patches.into_iter().map(|p| p.id).filter(|id| id != DEFAULT));
        }
        assert_eq!(ids[1..], from_files);
        assert_eq!(find_patch(DEFAULT).unwrap().id, DEFAULT);
        assert!(find_patch("no-such-sound").is_none());
    }

    #[test]
    fn entries_are_well_formed() {
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for p in factory_patches() {
            let id = p.id.as_str();
            let slug = id.split('-').all(|w| {
                !w.is_empty()
                    && w.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            });
            assert!(slug, "{id} is not a slug");
            assert!(ids.insert(id), "{id} is used twice");
            assert!(names.insert(&p.name), "the name {} is used twice", p.name);
            assert!(
                !p.name.trim().is_empty() && !p.blurb.trim().is_empty(),
                "{id} needs a name and a blurb"
            );
            assert!(
                (1..=2).contains(&p.layers.len()),
                "{id} has {} layers",
                p.layers.len()
            );
            assert!(
                p.macros.iter().all(|m| (0.0..=1.0).contains(m)),
                "{id}: macros {:?}",
                p.macros
            );
            for l in &p.layers {
                assert!(
                    (0.0..=1.0).contains(&l.level) && (-1.0..=1.0).contains(&l.pan),
                    "{id}: {l:?}"
                );
            }
            assert!(
                p.gain_db.abs() <= 18.0,
                "{id}: {} dB of trim hides a problem",
                p.gain_db
            );
        }
    }

    /// Path of the first field in `source` that did not survive a trip through the real types.
    fn lost_field(source: &Value, parsed: &Value, path: &str) -> Option<String> {
        match (source, parsed) {
            (Value::Object(s), Value::Object(p)) => s.iter().find_map(|(key, v)| {
                let path = format!("{path}.{key}");
                p.get(key)
                    .map_or(Some(path.clone()), |q| lost_field(v, q, &path))
            }),
            (Value::Array(s), Value::Array(p)) => s
                .iter()
                .zip(p)
                .enumerate()
                .find_map(|(i, (a, b))| lost_field(a, b, &format!("{path}[{i}]"))),
            _ => None,
        }
    }

    #[test]
    fn no_field_is_misspelled() {
        // Missing fields silently get defaults, so a typo would otherwise go unnoticed.
        let check = |text: &str| {
            let source: Value = serde_json::from_str(text).unwrap();
            let patches: Vec<Patch> = serde_json::from_value(source.clone()).unwrap();
            lost_field(&source, &serde_json::to_value(patches).unwrap(), "")
        };
        for (name, text) in FILES {
            assert_eq!(check(text), None, "unknown field in {name}.json");
        }
        let (_, guitars) = FILES.iter().find(|(name, _)| *name == "guitar").unwrap();
        let typo = guitars.replacen("\"decaySecs\"", "\"decaySeconds\"", 1);
        assert!(
            check(&typo).unwrap().ends_with(".decaySeconds"),
            "the check itself works"
        );
    }

    /// The first two seconds of a typical phrase: a chord, a single bass or lead note, or a beat.
    fn play(p: &Patch) -> (Vec<f32>, Vec<f32>) {
        let keys: &[u8] = match p.category {
            Category::Bass => &[43],
            Category::Leads => &[69],
            Category::Drums => &[36, 42, 38, 42],
            _ => &[45, 52, 60, 64, 67],
        };
        let spacing = if p.category == Category::Drums { 94 } else { 0 };
        let mut sound = TrackSound::new(48_000.0, p);
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for block in 0..750 {
            for (i, key) in keys
                .iter()
                .enumerate()
                .filter(|(i, _)| i * spacing == block)
            {
                sound.note_on(i as u32 + 1, *key, 72);
            }
            let [mut a, mut b, mut c, mut d] = [[0.0; MAX_BLOCK]; 4];
            sound.render(&mut a, &mut b, &mut c, &mut d);
            assert!(
                lab::finite(&a) && lab::finite(&b) && lab::finite(&c) && lab::finite(&d),
                "{}",
                p.id
            );
            l.extend(a);
            r.extend(b);
        }
        (l, r)
    }

    #[test]
    fn sounds_are_audible_and_match_in_level() {
        let heard: Vec<(&Patch, f32, f32)> = factory_patches()
            .iter()
            .map(|p| {
                let (l, r) = play(p);
                (
                    p,
                    lab::loudness(&l, &r, 48_000.0),
                    lab::db(lab::peak(&l).max(lab::peak(&r))),
                )
            })
            .collect();
        let mut problems = Vec::new();
        for drums in [false, true] {
            let group: Vec<_> = heard
                .iter()
                .filter(|h| (h.0.category == Category::Drums) == drums)
                .collect();
            let mut levels: Vec<f32> = group.iter().map(|h| h.1).collect();
            levels.sort_by(f32::total_cmp);
            let typical = levels[levels.len() / 2];
            for (p, level, peak) in group {
                println!(
                    "{:<22} {level:>6.1} LUFS ({:+.1}), peak {peak:>5.1} dB",
                    p.id,
                    level - typical
                );
                if (level - typical).abs() > 3.0 || !(-24.0..=0.0).contains(peak) {
                    problems.push(format!(
                        "{}: {level:.1} dB against {typical:.1}, peak {peak:.1} dB",
                        p.id
                    ));
                }
            }
        }
        assert!(
            problems.is_empty(),
            "adjust gainDb of:\n{}",
            problems.join("\n")
        );
    }

    // Verify embedded encyclopedia and preset lockfile parse as expected JSON documents.
    #[test]
    fn encyclopedia_and_lock_json_parse_cleanly() {
        let encyclopedia: Value =
            serde_json::from_str(encyclopedia_json()).expect("encyclopedia.json parses");
        assert_eq!(encyclopedia["version"], 1);
        for key in ["instruments", "amps", "cabs", "mics", "fx"] {
            assert!(
                encyclopedia[key]
                    .as_array()
                    .is_some_and(|items| !items.is_empty()),
                "encyclopedia.{key} should be a non-empty array"
            );
        }

        let lock: Value = serde_json::from_str(lock_json()).expect("lock.json parses");
        assert_eq!(lock["version"], 1);
        assert_eq!(lock["stimulus"], "roadie-ref-v1");
        assert_eq!(lock["sampleRate"], 32_000);
        assert_eq!(
            lock["derivations"].as_array().map(Vec::len),
            Some(factory_patches().len()),
            "lock.json must cover 100% of factory_patches()"
        );
    }
}
