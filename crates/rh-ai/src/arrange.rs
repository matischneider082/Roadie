//! Validate MCP operations against the current song, in the native worker or in a browser.
//! Only return document edits. The host measures changed sounds off the UI thread before commit.
use crate::{
    reply,
    tools::{self, notes, ToolCall},
};
use rh_dsp::find_patch;
use rh_model::{Action, Mix, NewNote, Patch, Track};
use rh_session::{songs, Session};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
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

fn sound(id: &str) -> Result<Patch, String> {
    Ok(find_patch(id)
        .or_else(|| songs::tone(id))
        .ok_or("Unknown sound. Use search_presets for factory ids or search_songs for a tone id.")?
        .clone())
}

pub fn find(session: &Session, id: u32) -> Result<&Track, String> {
    Ok(session
        .view()
        .project
        .tracks
        .iter()
        .find(|t| t.id == id)
        .ok_or("Unknown track. Read get_project for its current track ids.")?)
}

fn part(
    session: &Session,
    values: Vec<Value>,
    strings: Option<Vec<u8>>,
) -> Result<Vec<NewNote>, String> {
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

#[derive(Serialize)]
#[serde(untagged)]
pub enum Plan {
    Read { data: Value },
    Edit { actions: Vec<Action>, level: bool },
}

pub fn plan(s: &Session, operation: Operation) -> Result<Plan, String> {
    let clock = notes::Clock::of(&s.view().project);
    let mut actions = Vec::new();
    let mut level = false;
    match operation {
        Operation::Tempo { bpm } => actions.push(Action::SetTempo { bpm }),
        Operation::Add {
            name,
            sound: id,
            notes,
            strings,
        } => {
            let patch = sound(&id)?;
            if let Some(values) = notes {
                let sig = s.view().project.time_sig;
                if strings.is_some() && (sig.num != 4 || sig.den != 4) {
                    return Err("ASCII tab requires a song in 4/4.".into());
                }
                let notes = part(s, values, strings)?;
                actions.push(Action::AddPart {
                    name,
                    patch: Box::new(patch),
                    notes,
                    mute: None,
                });
            } else {
                actions.push(Action::AddTrack { preset: id });
                actions.push(Action::RenameTrack {
                    track: s.view().project.next_id,
                    name,
                });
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
            let old = find(s, track)?;
            let Mix {
                volume: old_volume,
                pan: balance,
                mute: silent,
                solo: alone,
            } = old.mix;
            let mix = Mix {
                volume: volume.map_or(old_volume, |v| v / 100.),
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
                    level = true;
                }
                actions.push(Action::SetSound { track, patch });
            }
            actions.push(Action::SetTrack { track, name, mix });
        }
        Operation::Notes { track, changes } => {
            let args = json!({"track":track,"notes":changes});
            let ToolCall::ChangeNotes { changes, .. } = tools::parse("change_notes", &args)? else {
                unreachable!()
            };
            let edits = notes::edits(&changes, find(s, track)?, clock)?;
            actions.push(Action::EditNotes { track, edits });
        }
        Operation::Read { track, start, bars } => {
            if !(1..=16000).contains(&start) || !(1..=32).contains(&bars) {
                return Err("Choose a starting bar and 1 to 32 bars.".into());
            }
            let t = find(s, track)?;
            let range = notes::Bars {
                from: Some(start),
                to: Some(start + bars - 1),
            };
            let mut data = notes::describe_notes(t, clock, range, None);
            data["settings"] = reply::write_sound(&t.patch);
            return Ok(Plan::Read { data });
        }
        _ => return Err("This operation requires a saved server project.".into()),
    }
    Ok(Plan::Edit { actions, level })
}
