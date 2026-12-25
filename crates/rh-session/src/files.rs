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

/// Read a file that may be damaged. A number too large for its place is an error at first sight; by way of a
/// `Value` it becomes infinity, which `repair` and `sanitize` then put right.
pub fn forgiving<T: serde::de::DeserializeOwned>(json: &str) -> Option<T> {
    /// A `Value` takes up to seventy times the memory of its text. No song a person made comes near this.
    const WORTH_A_SECOND_LOOK: usize = 4 << 20;
    let first = serde_json::from_str(json);
    if first.is_err() && json.len() <= WORTH_A_SECOND_LOOK {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        return serde_json::from_value(value).ok();
    }
    first.ok()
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
    let mut project: Project = forgiving(json).ok_or_else(|| UNREADABLE.to_owned())?;
    let mut left_out = vec![];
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
            "A track can hold {MAX_REGIONS} regions. The others were left out."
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
