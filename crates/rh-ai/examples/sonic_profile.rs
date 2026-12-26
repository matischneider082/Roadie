//! Inspect a factory sound, or try a change without touching the player's library.
//! cargo run -p rh-ai --example sonic_profile -- PRESET [CHANGE.json NEW_FOLDER]
//! CHANGE uses the named, 0–100 controls printed by the one-argument form.

use rh_ai::{listen, reply};
use rh_dsp::{find_patch, samples};
use rh_model::{Action, Patch};
use rh_session::Session;
use serde::Serialize;
use std::{collections::BTreeSet, env, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report<'a> {
    base: &'a str,
    settings: serde_json::Value,
    gain_db: f32,
    modelled_substitutes: Vec<String>,
    before: listen::Heard,
    after: listen::Heard,
    comparison: String,
    preview_lufs: f32,
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (id, render) = match args.as_slice() {
        [id] => (id, None),
        [id, changes, folder] => (id, Some((changes, Path::new(folder)))),
        _ => return Err("Usage: sonic_profile PRESET [CHANGE.json NEW_FOLDER]".into()),
    };
    let base = find_patch(id).ok_or_else(|| format!("Unknown factory sound {id:?}"))?;
    let Some((changes, folder)) = render else {
        println!(
            "{}",
            serde_json::to_string_pretty(&reply::write_sound(base))?
        );
        return Ok(());
    };
    let change = serde_json::from_slice(&fs::read(changes)?)?;
    let mut patch = reply::change_sound(base, &change)?;
    if patch.category != base.category {
        return Err(
            "Choose a base in the target category so both sounds play the same phrase.".into(),
        );
    }
    let missing = load_packs(base, &patch)?;
    listen::level(&mut patch)?;

    // Use the same import and export paths as My sounds, including its name and ID rules.
    let mut session = Session::new();
    session.dispatch(Action::ImportSounds {
        json: serde_json::to_string(&patch)?,
    });
    let [imported] = session.view().my_sounds.as_slice() else {
        return Err("Roadie could not import the sound.".into());
    };
    let mut before = listen::phrase(base);
    let mut after = listen::phrase(imported);
    let a = listen::measure(&before);
    let b = listen::measure(&after);
    if a.silent() || b.silent() {
        return Err("Silent audition. Check the layers and their levels.".into());
    }

    // Attenuate only the previews. Keep the house gain in the exported patch.
    let target = |h: &listen::Heard| h.loudness - (h.peak_db + 1.0).max(0.0);
    let common = target(&a).min(target(&b));
    fs::create_dir(folder)?;
    preview(&folder.join("base.wav"), &mut before, common - a.loudness)?;
    preview(&folder.join("preview.wav"), &mut after, common - b.loudness)?;
    fs::write(folder.join("tone.rhsound.json"), session.sounds_json(&[]))?;
    let report = Report {
        base: id,
        settings: reply::write_sound(imported),
        gain_db: imported.gain_db,
        modelled_substitutes: missing,
        before: a,
        after: b,
        comparison: listen::compare(&a, &b),
        preview_lufs: common,
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn load_packs(base: &Patch, patch: &Patch) -> Result<Vec<String>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/instruments");
    let mut missing = vec![];
    let ids: BTreeSet<_> = samples::needed_by(base)
        .chain(samples::needed_by(patch))
        .collect();
    for id in ids {
        let path = root.join(format!("{id}.rhpack"));
        if !path.try_exists()? {
            missing.push(id.to_owned());
            continue;
        }
        let set = samples::read_pack(&fs::read(&path)?)?;
        if set.info.id != id || !set.playable() {
            return Err(format!("Wrong or unplayable instrument in {}", path.display()).into());
        }
        samples::install(set);
    }
    Ok(missing)
}

fn preview(path: &Path, phrase: &mut listen::Phrase, db: f32) -> Result<()> {
    let gain = 10.0_f32.powf(db / 20.0);
    for sample in phrase.left.iter_mut().chain(&mut phrase.right) {
        *sample *= gain;
        if !sample.is_finite() || sample.abs() > 1.0 {
            return Err("Invalid or clipped preview.".into());
        }
    }
    rh_lab::write_wav(path, &phrase.left, &phrase.right, phrase.sample_rate as u32)?;
    Ok(())
}
