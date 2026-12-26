//! A request contains a saved server project plus one operation. Only successful edits
//! return a replacement document. Playback and export never touch a live session.
use super::{load_packs, Result};
use rh_ai::{
    listen, reply,
    tools::{self, notes, ToolCall},
};
use rh_dsp::find_patch;
use rh_model::{Action, Mix, NewNote, Patch, Project, Template, Track};
use rh_session::{songs, Session};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Read, Write};

#[derive(Deserialize)]
struct Request {
    project: Option<Project>,
    #[serde(flatten)]
    operation: Operation,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    New {
        name: String,
        bpm: f32,
    },
    Tempo {
        bpm: f32,
    },
    Add {
        name: String,
        sound: String,
        notes: Option<Vec<Value>>,
        strings: Option<Vec<u8>>,
    },
    Edit {
        track: u32,
        sound: Option<String>,
        change: Option<Value>,
        name: Option<String>,
        volume: Option<f32>,
        pan: Option<f32>,
        mute: Option<bool>,
        solo: Option<bool>,
    },
    Notes {
        track: u32,
        changes: Vec<Value>,
    },
    Read {
        track: u32,
        start: u32,
        bars: u32,
    },
    Preview {
        track: Option<u32>,
        start: u32,
        bars: u32,
    },
    Midi,
    Sound {
        track: u32,
    },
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

fn sound(id: &str) -> Result<Patch> {
    Ok(find_patch(id)
        .or_else(|| songs::tone(id))
        .ok_or("Unknown sound. Use search_presets for factory ids or search_songs for a tone id.")?
        .clone())
}

fn find(session: &Session, id: u32) -> Result<&Track> {
    Ok(session
        .view()
        .project
        .tracks
        .iter()
        .find(|t| t.id == id)
        .ok_or("Unknown track. Read get_project for its current track ids.")?)
}

fn apply(session: &mut Session, action: Action) -> Result<()> {
    session.dispatch(action);
    if let Some(msg) = &session.view().notice {
        return Err(msg.clone().into());
    }
    Ok(())
}

fn part(session: &Session, values: Vec<Value>, strings: Option<Vec<u8>>) -> Result<Vec<NewNote>> {
    let args = json!({"name":"Part","notes":values});
    let ToolCall::WritePart { notes: part, .. } = tools::parse("write_part", &args)? else {
        unreachable!()
    };
    let mut notes = notes::part_notes(&part, 0., notes::Clock::of(&session.view().project))?;
    if let Some(strings) = strings {
        if strings.len() != notes.len() || strings.iter().any(|s| !(1..=6).contains(s)) {
            return Err("Each fret needs one string number, from 1 to 6.".into());
        }
        for (note, string) in notes.iter_mut().zip(strings) {
            note.string = string;
        }
    }
    Ok(notes)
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
    let clock = notes::Clock::of(&s.view().project);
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
        Operation::Tempo { bpm } => apply(&mut s, Action::SetTempo { bpm })?,
        Operation::Add {
            name,
            sound: id,
            notes,
            strings,
        } => {
            let patch = sound(&id)?;
            if let Some(values) = notes {
                let notes = part(&s, values, strings)?;
                apply(
                    &mut s,
                    Action::AddPart {
                        name,
                        patch: Box::new(patch),
                        notes,
                        mute: None,
                    },
                )?;
            } else {
                apply(&mut s, Action::AddTrack { preset: id })?;
                let track = s
                    .view()
                    .project
                    .tracks
                    .last()
                    .ok_or("Could not add track.")?
                    .id;
                apply(&mut s, Action::RenameTrack { track, name })?;
            }
        }
        Operation::Edit {
            track,
            sound: id,
            change,
            name,
            volume,
            pan,
            mute,
            solo,
        } => {
            let old = find(&s, track)?;
            let Mix {
                volume: level,
                pan: balance,
                mute: silent,
                solo: alone,
            } = old.mix;
            let mix = Mix {
                volume: volume.map_or(level, |v| v / 100.),
                pan: pan.map_or(balance, |v| v / 100.),
                mute: mute.unwrap_or(silent),
                solo: solo.unwrap_or(alone),
            };
            let name = name.unwrap_or_else(|| old.name.clone());
            if id.is_some() || change.is_some() {
                let mut patch = match id {
                    Some(id) => sound(&id)?,
                    None => old.patch.clone(),
                };
                if let Some(fields) = change {
                    patch = reply::change_sound(&patch, &fields)?;
                    load_packs(&patch)?;
                    listen::level(&mut patch)?;
                }
                apply(&mut s, Action::SetSound { track, patch })?;
            }
            apply(&mut s, Action::SetTrack { track, name, mix })?;
        }
        Operation::Notes { track, changes } => {
            let args = json!({"track":track,"notes":changes});
            let ToolCall::ChangeNotes { changes, .. } = tools::parse("change_notes", &args)? else {
                unreachable!()
            };
            let edits = notes::edits(&changes, find(&s, track)?, clock)?;
            apply(&mut s, Action::EditNotes { track, edits })?;
        }
        Operation::Read { track, start, bars } => {
            let t = find(&s, track)?;
            let range = notes::Bars {
                from: Some(start),
                to: Some(start + bars - 1),
            };
            let mut data = notes::describe_notes(t, clock, range, None);
            data["settings"] = reply::write_sound(&t.patch);
            return Ok(serde_json::to_vec(&data)?);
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
