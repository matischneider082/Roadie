//! Reading what was saved: songs, and the settings that belong to the device.

use crate::repair;
use rh_model::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const UNREADABLE: &str =
    "This file could not be read as a Roadie song. Your current song is unchanged.";
const TOO_NEW: &str = "This song was saved by a newer version of Roadie. Update the app to \
                       open it. Your current song is unchanged.";

/// Songs and sounds larger than this are not even looked at. Hours of playing take a tenth of it.
/// Apps do well to ask for a file's size before they read it.
pub const MAX_FILE_BYTES: usize = 50 << 20;

/// Regions on one track: two for every bar there is.
const MAX_REGIONS: usize = 4000;

/// How large a song is, as far as opening it again is concerned.
#[derive(Clone, Copy)]
pub struct Size {
    /// On the track that has most of them.
    regions: usize,
    /// Its file is no longer than this.
    bytes: usize,
}

impl Size {
    /// Counts instead of writing the file, which would take a moment with every edit.
    pub fn of(p: &Project) -> Self {
        /// Everything written out with the largest numbers there are, and the sounds of all tracks.
        const NOTE: usize = 100;
        const POINT: usize = 40;
        const REGION: usize = 200;
        const REST: usize = 1 << 20;
        let regions = || p.tracks.iter().flat_map(|t| &t.regions);
        // Quotation marks take two bytes.
        let named = |r: &Region| REGION + 2 * r.name.len();
        let points = |n: &Note| n.bends.len() + n.expr.len();
        let notes = regions().flat_map(|r| &r.notes);
        Self {
            regions: p.tracks.iter().map(|t| t.regions.len()).max().unwrap_or(0),
            bytes: REST
                + regions().map(named).sum::<usize>()
                + notes.map(|n| NOTE + POINT * points(n)).sum::<usize>(),
        }
    }

    /// Could a song that has grown from `before` to this be opened again, with a little room for whatever comes
    /// next? One that was too large already may stay as it is.
    pub fn is_fine_after(self, before: Self) -> bool {
        const MOST: usize = MAX_FILE_BYTES / 10 * 9;
        (self.regions <= MAX_REGIONS || self.regions <= before.regions)
            && (self.bytes <= MOST || self.bytes <= before.bytes)
    }
}

/// Refuses text that is too long to be a song or a sound; `consequence` says what that means.
pub fn check_size(text: &str, consequence: &str) -> Result<(), String> {
    if text.len() <= MAX_FILE_BYTES {
        return Ok(());
    }
    let most = MAX_FILE_BYTES >> 20;
    Err(format!(
        "This file is larger than {most} MB, which is too much to open. {consequence}"
    ))
}

/// A `Value` takes up to seventy times the memory of its text. No song a person made comes near this.
const WORTH_A_SECOND_LOOK: usize = 4 << 20;

/// Read a file that may be damaged. A number too large for its place is an error at first sight; by way of a
/// `Value` it becomes infinity, which `repair` and `sanitize` then put right.
pub fn forgiving<T: serde::de::DeserializeOwned>(json: &str) -> Option<T> {
    let first = serde_json::from_str(json);
    if first.is_err() && json.len() <= WORTH_A_SECOND_LOOK {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        return serde_json::from_value(value).ok();
    }
    first.ok()
}

/// Names of sections are not worth losing the music for.
fn without_sections(json: &str) -> Option<Project> {
    if json.len() > WORTH_A_SECOND_LOOK {
        return None;
    }
    let mut song: Value = serde_json::from_str(json).ok()?;
    song.as_object_mut()?.remove("sections")?;
    serde_json::from_value(song).ok()
}

/// A song and, if something had to be left out, a word about it.
pub fn read_project(json: &str) -> Result<(Project, Option<String>), String> {
    /// Read on its own first: a song from a newer version may look different otherwise.
    #[derive(Deserialize)]
    struct Age {
        version: u64,
    }
    check_size(json, "Your current song is unchanged.")?;
    let json = json.trim_start_matches('\u{feff}');
    let age: Age = serde_json::from_str(json).map_err(|_| UNREADABLE.to_owned())?;
    if age.version > PROJECT_VERSION as u64 {
        return Err(TOO_NEW.into());
    }
    let mut left_out = vec![];
    let mut project: Project = match forgiving(json) {
        Some(project) => project,
        None => {
            left_out.push("The sections of this song could not be read and were left out.".into());
            without_sections(json).ok_or_else(|| UNREADABLE.to_owned())?
        }
    };
    let extra = project.tracks.len().saturating_sub(MAX_TRACKS);
    if extra > 0 {
        left_out.push(format!(
            "This song has more than {MAX_TRACKS} tracks. The last {extra} were left out."
        ));
    }
    project.tracks.truncate(MAX_TRACKS);
    let crowded = |t: &&mut Track| t.regions.len() > MAX_REGIONS;
    let mut any = false;
    for track in project.tracks.iter_mut().filter(crowded) {
        track.regions.truncate(MAX_REGIONS);
        any = true;
    }
    if any {
        left_out.push(format!(
            "A track can hold {MAX_REGIONS} blocks. The others were left out."
        ));
    }
    repair::sections(&mut project.sections);
    if project.sections.len() > MAX_SECTIONS {
        left_out.push(format!(
            "A song can hold {MAX_SECTIONS} sections. The others were left out."
        ));
    }
    repair::project(&mut project);
    let notice = (!left_out.is_empty()).then(|| left_out.join(" "));
    Ok((project, notice))
}

/// JSON from a file, which some programs begin with a byte order mark.
pub fn parse(json: &str) -> Option<Value> {
    serde_json::from_str(json.trim_start_matches('\u{feff}').trim()).ok()
}

/// What belongs to the device rather than to a song.
#[derive(Default)]
pub struct Settings {
    pub input: InputConfig,
    pub mappings: Vec<Mapping>,
    /// `None` when the text says nothing about them.
    pub my_sounds: Option<Vec<Value>>,
}

/// `unreadable` are own sounds from a newer version, handed on as they came.
pub fn write_settings(view: &SessionView, unreadable: &[Value]) -> String {
    #[derive(Serialize)]
    #[serde(untagged)]
    enum Sound<'a> {
        Mine(&'a Patch),
        Unreadable(&'a Value),
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Written<'a> {
        version: u32,
        input: InputConfig,
        mappings: &'a [Mapping],
        my_sounds: Vec<Sound<'a>>,
    }
    let mine = view.my_sounds.iter().map(Sound::Mine);
    serde_json::to_string(&Written {
        version: 1,
        input: view.input,
        mappings: &view.mappings,
        my_sounds: mine
            .chain(unreadable.iter().map(Sound::Unreadable))
            .collect(),
    })
    .unwrap_or_default()
}

/// `None` if the text is damaged. Whatever is missing or unknown falls back to its default, so
/// that settings survive moving between versions.
pub fn read_settings(json: &str) -> Option<Settings> {
    if json.trim_start_matches('\u{feff}').trim().is_empty() {
        return Some(Settings::default());
    }
    let value = parse(json)?;
    let fields = value.as_object()?;
    let input = fields
        .get("input")
        .cloned()
        .map(read_input)
        .unwrap_or_default();
    let mut mappings: Vec<Mapping> = vec![];
    let saved = fields.get("mappings").and_then(Value::as_array);
    for mapping in saved.into_iter().flatten() {
        if let Ok(mapping) = serde_json::from_value::<Mapping>(mapping.clone()) {
            mappings.retain(|m| m.trigger != mapping.trigger);
            mappings.push(mapping);
        }
    }
    let my_sounds = fields.get("mySounds").and_then(Value::as_array).cloned();
    Some(Settings {
        input,
        mappings,
        my_sounds,
    })
}

/// Field by field, so that one unknown value does not reset the others.
fn read_input(value: Value) -> InputConfig {
    let mut good = serde_json::to_value(InputConfig::default()).unwrap_or_default();
    for (key, field) in value.as_object().into_iter().flatten() {
        let mut candidate = good.clone();
        candidate[key.as_str()] = field.clone();
        if serde_json::from_value::<InputConfig>(candidate.clone()).is_ok() {
            good = candidate;
        }
    }
    repair::input(serde_json::from_value(good).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{regions::blank, regions::MAX_TICK, templates};

    /// The longest numbers and names there can be, so that no song is longer than it was taken to be.
    #[test]
    fn no_song_is_larger_than_expected() {
        let point = |i: Tick| Point {
            at: MAX_TICK - 1000 + i,
            value: -1.175_494_4e-38 * (1.0 + i as f32 / 7.0),
        };
        let note = Note {
            id: u32::MAX,
            start: MAX_TICK - 1,
            len: MAX_TICK,
            key: 127,
            vel: 127,
            string: 6,
            bends: vec![],
            expr: vec![],
        };
        let bent = Note {
            bends: (0..1000).map(point).collect(),
            expr: (0..1000).map(point).collect(),
            ..note.clone()
        };
        let region = Region {
            content_len: MAX_TICK,
            transpose: -48,
            quantize: Quantize {
                grid: PPQ * 4,
                strength: 0.123_456_78,
                swing: 0.123_456_78,
            },
            ..blank(
                u32::MAX,
                &"\"".repeat(repair::MAX_NAME),
                MAX_TICK - 1,
                MAX_TICK,
            )
        };
        let song = |region: Region, count: usize| {
            let mut song = templates::build(Template::JustPlay);
            song.tracks[0].regions = vec![region; count];
            song
        };
        let length = |p: &Project| serde_json::to_string(p).unwrap().len();
        let empty = song(region.clone(), 0);
        for (name, notes, count) in [
            ("blocks", vec![], 3000),
            ("notes", vec![note; 20_000], 1),
            ("bends", vec![bent; 20], 1),
        ] {
            let full = song(
                Region {
                    notes,
                    ..region.clone()
                },
                count,
            );
            let grown = length(&full) - length(&empty);
            let expected = Size::of(&full).bytes - Size::of(&empty).bytes;
            assert!(grown <= expected, "{name}: {grown} and not {expected}");
            assert!(expected < 2 * grown, "{name}: only {grown} of {expected}");
        }
    }
}
