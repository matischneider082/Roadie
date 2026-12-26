//! A request contains a saved server project plus one operation. Only successful edits
//! return a replacement document. Playback and export never touch a live session.
use super::{load_packs, Result};
use rh_ai::{
    arrange::{find, plan, Operation, Plan},
    listen,
};
use rh_model::{Action, Project, Template};
use rh_session::Session;
use serde::Deserialize;
use serde_json::json;
use std::io::{self, Read, Write};

#[derive(Deserialize)]
struct Request {
    project: Option<Project>,
    #[serde(flatten)]
    operation: Operation,
}

pub fn run() -> Result<()> {
    let request = serde_json::from_reader(io::stdin().lock().take(8 << 20))?;
    match execute(request) {
        Ok(bytes) => io::stdout().lock().write_all(&bytes)?,
        // Expected, user-correctable music errors travel separately from process failures.
        Err(error) => println!("{}", json!({"error":error.to_string()})),
    }
    Ok(())
}

fn apply(session: &mut Session, action: Action) -> Result<()> {
    session.dispatch(action);
    if let Some(msg) = &session.view().notice {
        return Err(msg.clone().into());
    }
    Ok(())
}

fn execute(request: Request) -> Result<Vec<u8>> {
    let mut s = Session::new();
    if let Some(doc) = request.project {
        apply(
            &mut s,
            Action::LoadProject {
                json: serde_json::to_string(&doc)?,
            },
        )?;
    } else if !matches!(request.operation, Operation::New { .. }) {
        return Err("Missing project.".into());
    }
    let before = s.view().revision;
    match request.operation {
        Operation::New { name, bpm } => {
            apply(
                &mut s,
                Action::NewProject {
                    template: Template::Empty,
                },
            )?;
            apply(&mut s, Action::RenameProject { name })?;
            apply(&mut s, Action::SetTempo { bpm })?;
        }
        Operation::Preview { track, start, bars } => return preview(&s, track, start, bars),
        Operation::Midi => return Ok(s.export_midi()),
        Operation::Sound { track } => {
            let patch = find(&s, track)?.patch.clone();
            s.dispatch(Action::SaveSound { patch });
            if s.view().my_sounds.len() != 1 {
                return Err("Could not export the track sound.".into());
            }
            return Ok(s.sounds_json(&[]).into_bytes());
        }
        op => match plan(&s, op)? {
            Plan::Read { data } => return Ok(serde_json::to_vec(&data)?),
            Plan::Edit { mut actions, level } => {
                if level {
                    for action in &mut actions {
                        if let Action::SetSound { patch, .. } = action {
                            load_packs(patch)?;
                            listen::level(patch)?;
                        }
                    }
                }
                s.apply_edits("MCP", actions);
                if let Some(msg) = &s.view().notice {
                    return Err(msg.clone().into());
                }
            }
        },
    }
    if before == s.view().revision {
        return Err("No project changes. Read the current settings before editing.".into());
    }
    Ok(s.to_json().into_bytes())
}

/// Only non-looped, straight regions made by AddPart occur in server projects.
/// Trim before rendering so a late bar never requires rendering the whole song.
fn preview(s: &Session, track: Option<u32>, start: u32, bars: u32) -> Result<Vec<u8>> {
    let mut p = s.view().project.clone();
    if let Some(id) = track {
        let mut t = find(s, id)?.clone();
        load_packs(&t.patch)?;
        if t.regions.is_empty() {
            return super::preview(&t.patch, &t.patch, false);
        }
        t.mix.mute = false;
        p.tracks = vec![t];
    }
    let bar = p.time_sig.bar_ticks();
    let first = i64::from(start - 1) * bar;
    let end = first + i64::from(bars) * bar;
    let solo = p.tracks.iter().any(|t| t.mix.solo);
    p.tracks
        .retain(|t| !t.mix.mute && (!solo || t.mix.solo) && t.mix.volume > 0.);
    for t in &mut p.tracks {
        t.regions.retain_mut(|r| {
            let offset = r.start;
            r.notes.retain_mut(|n| {
                let at = n.start + offset;
                let stop = (at + n.len).min(end);
                if stop <= first || at >= end {
                    return false;
                }
                n.start = at.max(first) - first;
                n.len = stop - first - n.start;
                true
            });
            r.start = 0;
            r.len = end - first;
            r.content_len = r.len;
            !r.notes.is_empty()
        });
    }
    p.tracks.retain(|t| !t.regions.is_empty());
    if p.tracks.is_empty() {
        return Err("No audible notes here. Check the bar range, mute, solo and volume.".into());
    }
    for t in &p.tracks {
        load_packs(&t.patch)?;
    }
    let mut excerpt = Session::new();
    apply(
        &mut excerpt,
        Action::LoadProject {
            json: serde_json::to_string(&p)?,
        },
    )?;
    Ok(excerpt.export_wav(32_000))
}
