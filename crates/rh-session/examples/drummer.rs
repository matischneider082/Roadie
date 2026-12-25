//! Render drummer patterns to look at and listen to:
//! `cargo run -p rh-session --example drummer -- dembow out_dir`, or `all` for every pattern.
//! Writes `<id>.wav` (eight bars at the pattern's own tempo) and `<id>.png` (spectrogram of the last
//! two bars and the landing), and prints how loud each drum is against the whole kit.

use rh_lab as lab;
use rh_model::*;
use rh_session::{catalog, Session};
use std::collections::BTreeMap;

const RATE: f32 = 48_000.0;

struct Heard {
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Heard {
    fn loudness(&self) -> f32 {
        lab::loudness(&self.l, &self.r, RATE)
    }
    fn peak(&self) -> f32 {
        lab::db(lab::peak(&self.l).max(lab::peak(&self.r)))
    }
}

/// The song, or only the notes on one key of it.
fn render(session: &Session, only: Option<u8>) -> Heard {
    let Some(EngineCmd::Load { mut project }) = session.full_sync().into_iter().next() else {
        return Heard {
            l: vec![],
            r: vec![],
        };
    };
    if let Some(wanted) = only {
        let mut kept = vec![];
        for track in &mut project.tracks {
            track.events.retain(|e| match e.ev {
                PerfEvent::On { note, key, .. } if key == wanted => {
                    kept.push(note);
                    true
                }
                PerfEvent::Off { note } => kept.contains(&note),
                _ => false,
            });
        }
    }
    let sound = rh_engine::render_project(&project, RATE);
    let side = |i: usize| sound.iter().skip(i).step_by(2).copied().collect();
    Heard {
        l: side(0),
        r: side(1),
    }
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [wanted, dir] = args.as_slice() else {
        catalog().grooves.iter().for_each(|g| println!("{}", g.id));
        return Ok(());
    };
    std::fs::create_dir_all(dir)?;
    for groove in catalog().grooves {
        if wanted != "all" && *wanted != groove.id {
            continue;
        }
        let mut s = Session::new();
        s.dispatch(Action::NewProject {
            template: Template::Empty,
        });
        s.dispatch(Action::SetTempo { bpm: groove.tempo });
        s.dispatch(Action::AddGroove {
            groove: groove.id.clone(),
            start: 0,
            bars: 9,
        });
        let track = &s.view().project.tracks[0];
        let mut hits: BTreeMap<u8, usize> = BTreeMap::new();
        for note in &track.regions[0].notes {
            *hits.entry(note.key).or_default() += 1;
        }
        let all = render(&s, None);
        println!(
            "{} on {} at {} bpm: {:.1} LUFS, peak {:.1} dB",
            groove.id,
            track.patch.id,
            groove.tempo,
            all.loudness(),
            all.peak()
        );
        for (key, count) in hits {
            let alone = render(&s, Some(key));
            println!(
                "  key {key:<3} {count:>4} hits {:>6.1} dB, peak {:>6.1} dB",
                alone.loudness() - all.loudness(),
                alone.peak()
            );
        }
        let bar = (4.0 * 60.0 / groove.tempo * RATE) as usize;
        let from = (6 * bar).min(all.l.len());
        let mid: Vec<f32> = all.l[from..]
            .iter()
            .zip(&all.r[from..])
            .map(|(a, b)| (a + b) / 2.0)
            .collect();
        let mid = &mid[..mid.len().min(3 * bar)];
        lab::write_wav(
            format!("{dir}/{}.wav", groove.id),
            &all.l,
            &all.r,
            RATE as u32,
        )?;
        lab::write_spectrogram(format!("{dir}/{}.png", groove.id), mid, RATE)?;
    }
    Ok(())
}
