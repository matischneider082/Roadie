//! Stateless audio and project worker for services/tones. No access to server credentials or storage.
//! Run `roadie-tones audit` offline to check all sounds and add `--level` to suggest gain trims after editing.
use rh_ai::{listen, reply};
use rh_dsp::{find_patch, samples};
use rh_model::{Action, Patch};
use rh_session::{songs, Session};
use serde_json::json;
use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
    path::PathBuf,
    thread,
};

#[path = "roadie-tones/studio.rs"]
mod studio;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("studio") => studio::run()?,
        Some("presets") => {
            let presets: Vec<_> = rh_dsp::factory_patches()
                .iter()
                .map(|p| json!({"id":p.id,"name":p.name,"category":p.category,"blurb":p.blurb}))
                .collect();
            println!("{}", json!(presets));
        }
        Some("catalog") => println!("{}", serde_json::to_string(&songs::catalog())?),
        Some("audit") => audit(args.get(1).is_some_and(|a| a == "--level"))?,
        Some("get" | "preview") => {
            let id = args.get(1).ok_or("missing tone id")?;
            let patch = songs::tone(id).ok_or("unknown song tone")?;
            if args[0] == "get" {
                let mut session = Session::new();
                session.dispatch(Action::ImportSounds {
                    json: serde_json::to_string(patch)?,
                });
                if session.view().my_sounds.len() != 1 {
                    return Err("sound did not survive import".into());
                }
                let missing: Vec<_> = samples::needed_by(patch)
                    .filter(|id| !pack_path(id).is_file())
                    .collect();
                let file: serde_json::Value = serde_json::from_str(&session.sounds_json(&[]))?;
                println!(
                    "{}",
                    json!({"settings": reply::write_sound(patch), "file": file, "modelledSubstitutes": missing})
                );
            } else {
                let base = songs::catalog()
                    .iter()
                    .flat_map(|s| &s.parts)
                    .find(|p| p.tone.as_ref() == Some(id))
                    .and_then(|p| find_patch(&p.preset))
                    .ok_or("missing base")?;
                load_packs(patch)?;
                let wav = preview(base, patch, args.get(2).is_some_and(|a| a == "base"))?;
                io::stdout().lock().write_all(&wav)?;
            }
        }
        _ => {
            return Err(
                "expected catalog, presets, studio, audit, get ID or preview ID [base]".into(),
            )
        }
    }
    Ok(())
}

// Instrument ids come only from the compiled catalogue. No client paths, uploads, or URLs.
fn pack_path(id: &str) -> PathBuf {
    env::var_os("ROADIE_INSTRUMENTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("assets/instruments"))
        .join(format!("{id}.rhpack"))
}

fn load_packs(patch: &Patch) -> Result<()> {
    for id in samples::needed_by(patch) {
        if samples::installed(id).is_some() {
            continue;
        }
        let path = pack_path(id);
        if !path.try_exists()? {
            // Same fallback as the apps when an instrument has no published pack.
            continue;
        }
        let pack = samples::read_pack(&fs::read(path)?)?;
        if pack.info.id != id || !pack.playable() {
            return Err(format!("invalid instrument: {id}").into());
        }
        samples::install(pack);
    }
    Ok(())
}

fn preview(base: &Patch, tuned: &Patch, original: bool) -> Result<Vec<u8>> {
    let mut a = listen::phrase(base);
    let mut b = listen::phrase(tuned);
    let left = listen::measure(&a);
    let right = listen::measure(&b);
    if left.silent() || right.silent() {
        return Err("silent audition".into());
    }
    let safe = |h: listen::Heard| h.loudness - (h.peak_db + 1.).max(0.);
    let common = safe(left).min(safe(right));
    let (phrase, level) = if original {
        (&mut a, left)
    } else {
        (&mut b, right)
    };
    let gain = 10_f32.powf((common - level.loudness) / 20.);
    for value in phrase.left.iter_mut().chain(&mut phrase.right) {
        *value *= gain;
        if !value.is_finite() || value.abs() > 1. {
            return Err("invalid preview sample".into());
        }
    }
    Ok(rh_lab::wav(
        &phrase.left,
        &phrase.right,
        phrase.sample_rate as u32,
    ))
}

fn audit(level: bool) -> Result<()> {
    let catalog = songs::catalog();
    let mut pairs = vec![];
    for part in catalog.iter().flat_map(|s| &s.parts) {
        let patch =
            songs::tone(part.tone.as_deref().ok_or("untuned part")?).ok_or("missing tone")?;
        load_packs(patch)?;
        pairs.push((find_patch(&part.preset).ok_or("missing base")?, patch));
    }
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    thread::scope(|scope| {
        for group in pairs.chunks(pairs.len().div_ceil(workers)) {
            scope.spawn(move || {
                for (base, tuned) in group {
                    let mut p = (*tuned).clone();
                    if level {
                        listen::level(&mut p).expect("audible tone");
                    }
                    let a = listen::hear(base);
                    let b = listen::hear(&p);
                    assert!(
                        !a.silent() && !b.silent() && b.peak_db.is_finite(),
                        "{}",
                        p.id
                    );
                    println!(
                        "{}",
                        json!({"id": p.id, "gainDb": p.gain_db, "before": a, "after": b,
                        "comparison": listen::compare(&a, &b)})
                    );
                }
            });
        }
    });
    Ok(())
}
