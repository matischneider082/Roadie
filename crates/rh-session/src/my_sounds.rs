//! "My sounds": what the player kept on this device, beside the factory sounds.
//!
//! They live in the view and in the settings, not in the song, so they are not part of undo. A
//! track holds a copy of its sound: deleting or replacing one here never changes a song.
//!
//! An own sound's id is `my-`, its first name, and six digits made from its contents, for example
//! `my-dusty-tape-3f9a1c`. The digits keep sounds of the same name apart, also those that arrive
//! inside songs from another computer. The browser app gives one that was changed in two tabs an id of
//! `my-` and a random part. Any id is fine that begins with `my-`.

use crate::{
    files, repair,
    sanitize::{sanitize, slug},
    sounds, Session,
};
use rh_dsp::factory_patches;
use rh_model::*;
use serde_json::{json, Value};
use std::collections::HashSet;

pub const MAX_SOUNDS: usize = 500;
/// More than this in one file is not a collection somebody made for others.
const MAX_AT_ONCE: usize = 100;
const OWN: &str = "my-";
/// Of the name, in an id.
const MAX_STEM: usize = 40;

fn is_own(id: &str) -> bool {
    id.len() > OWN.len() && id.starts_with(OWN)
}

/// Ids and names that a new sound may not have.
#[derive(Default)]
struct Taken {
    ids: HashSet<String>,
    /// In lower case.
    names: HashSet<String>,
}

impl Taken {
    /// Everything factory sounds and `mine` use.
    fn by<'a>(mine: impl IntoIterator<Item = &'a Patch>) -> Self {
        let mut taken = Self::default();
        let all = factory_patches().iter().chain(mine);
        all.for_each(|sound| taken.add(sound));
        taken
    }

    fn add(&mut self, sound: &Patch) {
        self.ids.insert(sound.id.clone());
        self.names.insert(sound.name.to_lowercase());
    }

    fn free_name(&self, name: &str) -> String {
        repair::free_name(name, |n| self.names.contains(&n.to_lowercase()))
    }

    /// The sound's own id if it is free, else a new one.
    fn free_id(&self, sound: &Patch) -> String {
        if is_own(&sound.id) && !self.ids.contains(&sound.id) {
            return sound.id.clone();
        }
        let mut stem = slug(&sound.name);
        stem.truncate(MAX_STEM);
        let stem = match stem.trim_end_matches('-') {
            "" => "sound",
            stem => stem,
        };
        let text = serde_json::to_string(sound).unwrap_or_default();
        let digits = text.bytes().fold(0x811C_9DC5u32, |h, b| {
            (h ^ b as u32).wrapping_mul(0x0100_0193)
        });
        (0..)
            .map(|n| format!("{OWN}{stem}-{:06x}", digits.wrapping_add(n) & 0xFF_FFFF))
            .find(|id| !self.ids.contains(id))
            .unwrap_or_default()
    }
}

/// Own sounds as saved with the settings, and those only a newer version can read.
pub fn restore(saved: &[Value]) -> (Vec<Patch>, Vec<Value>) {
    let mut mine: Vec<Patch> = vec![];
    let mut unreadable = vec![];
    // A factory sound that got the name of an own one in an update does not rename it.
    let mut taken = Taken::default();
    for value in saved {
        match read_sound(value) {
            Some(mut sound) if mine.len() < MAX_SOUNDS => {
                sound.id = taken.free_id(&sound);
                sound.name = taken.free_name(&sound.name);
                taken.add(&sound);
                mine.push(sound);
            }
            Some(_) => {}
            None if value.is_object() && unreadable.len() < MAX_SOUNDS => {
                unreadable.push(value.clone());
            }
            None => {}
        }
    }
    (mine, unreadable)
}

/// A sound from JSON. Whatever is missing, apart from its layers, gets its usual value.
fn read_sound(value: &Value) -> Option<Patch> {
    let mut whole = json!({
        "id": "", "name": "", "category": "keys", "blurb": "", "motion": "none",
        "macros": NEUTRAL_MACROS, "play": {}, "gainDb": 0.0,
    });
    fill_in(&mut whole, value)?;
    let layers = whole.get_mut("layers")?.as_array_mut()?;
    for layer in layers.iter_mut() {
        let mut full = json!({ "level": 1.0, "transpose": 0, "pan": 0.0 });
        fill_in(&mut full, layer)?;
        *layer = full;
    }
    if layers.is_empty() {
        return None;
    }
    serde_json::from_value(whole).ok().map(sanitize)
}

fn fill_in(usual: &mut Value, given: &Value) -> Option<()> {
    let given = given.as_object()?.clone();
    usual.as_object_mut()?.extend(given);
    Some(())
}

/// The sounds in a file: one sound, a list, an exported file, or a device's settings.
fn sounds_in(json: &str) -> Result<Vec<Value>, String> {
    const NOTHING: &str = "There is no sound in this file that can be read. Nothing was added.";
    files::check_size(json, "Nothing was added.")?;
    let value = files::parse(json).ok_or(NOTHING)?;
    let list = match &value {
        Value::Array(items) => items.clone(),
        Value::Object(o) if o.contains_key("layers") => vec![value],
        Value::Object(o) if o.contains_key("tracks") => {
            return Err("This file is a song, not a sound. Open it as a song instead.".into())
        }
        Value::Object(o) => {
            let list = o.get("sounds").or_else(|| o.get("mySounds"));
            list.and_then(Value::as_array).cloned().unwrap_or_default()
        }
        _ => vec![],
    };
    match list.len() {
        0 => Err(NOTHING.into()),
        1..=MAX_AT_ONCE => Ok(list),
        many => Err(format!(
            "This file holds {many} sounds, and {MAX_AT_ONCE} can be added at once. Nothing was added."
        )),
    }
}

/// How an import went.
#[derive(Default)]
struct Tally {
    added: usize,
    last: String,
    already_there: usize,
    unreadable: usize,
    no_room: usize,
}

impl Tally {
    fn notice(&self) -> String {
        let were = |n: usize| if n == 1 { "was" } else { "were" };
        let mut text = match (self.added, self.already_there) {
            (0, 1) => "You already have this sound.".to_owned(),
            (0, n) if n > 1 => "You already have these sounds.".to_owned(),
            (0, _) if self.no_room > 0 => {
                format!("My sounds is full: it holds {MAX_SOUNDS}. Delete some to make room.")
            }
            (0, _) => {
                "There is no sound in this file that can be read. Nothing was added.".to_owned()
            }
            (1, _) => format!("{} is now in My sounds.", self.last),
            (n, _) => format!("{n} new sounds are now in My sounds."),
        };
        if self.added > 0 && self.already_there > 0 {
            let n = self.already_there;
            text += &format!(" {n} {} already there.", were(n));
        }
        if self.added > 0 && self.no_room > 0 {
            let n = self.no_room;
            text += &format!(" {n} did not fit: it holds {MAX_SOUNDS}.");
        }
        if self.added + self.already_there > 0 && self.unreadable > 0 {
            let n = self.unreadable;
            text += &format!(" {n} could not be read.");
        }
        text
    }
}

impl Session {
    /// Text of a `.rhsound.json` file with these own sounds, or with all of them if `ids` is
    /// empty. [`Action::ImportSounds`] reads it back.
    pub fn sounds_json(&self, ids: &[String]) -> String {
        let wanted = |s: &&Patch| ids.is_empty() || ids.contains(&s.id);
        let sounds: Vec<&Patch> = self.view.my_sounds.iter().filter(wanted).collect();
        json!({ "version": 1, "sounds": sounds }).to_string()
    }

    pub(crate) fn save_sound(&mut self, patch: Patch) -> Vec<EngineCmd> {
        let mut sound = sanitize(patch);
        let track = self.track_playing(&sound);
        if let Some(i) = track {
            // As it sounds now, wherever the caller got the sound from.
            sound.macros = self.view.project.tracks[i].patch.macros;
        }
        let mine = &mut self.view.my_sounds;
        let taken = Taken::by(mine.iter().filter(|m| m.id != sound.id));
        sound.name = taken.free_name(&sound.name);
        if let Some(old) = mine.iter_mut().find(|m| m.id == sound.id) {
            *old = sound.clone();
            self.view.notice = Some(format!("{} is saved.", sound.name));
        } else if mine.len() < MAX_SOUNDS {
            sound.id = taken.free_id(&sound);
            mine.push(sound.clone());
            self.view.notice = Some(format!("{} is now in My sounds.", sound.name));
        } else {
            self.view.notice = Some(format!(
                "My sounds is full: it holds {MAX_SOUNDS}. Delete some to make room."
            ));
            return vec![];
        }
        if let Some(i) = track {
            relabel(&mut self.view.project.tracks[i], &sound);
        }
        self.amend()
    }

    /// The track that plays this sound, knobs aside; the armed one if several do. Without an id it
    /// is to be saved as a new sound, whichever it was on the track.
    fn track_playing(&self, sound: &Patch) -> Option<usize> {
        let tracks = &self.view.project.tracks;
        let same_id = |t: &Track| sound.id.is_empty() || t.patch.id == sound.id;
        let plays = |t: &Track| same_id(t) && sounds::same_voice(&t.patch, sound);
        let armed = tracks.iter().position(|t| Some(t.id) == self.view.armed);
        armed
            .filter(|i| plays(&tracks[*i]))
            .or_else(|| tracks.iter().position(plays))
    }

    pub(crate) fn rename_sound(&mut self, id: &str, name: &str) -> Vec<EngineCmd> {
        let mine = &mut self.view.my_sounds;
        let Some(i) = mine.iter().position(|m| m.id == id) else {
            if factory_patches().iter().any(|p| p.id == id) {
                self.view.notice = Some(
                    "This sound comes with the app. Save a copy and name that as you like.".into(),
                );
            }
            return vec![];
        };
        let wanted = repair::name(name, &mine[i].name);
        let taken = Taken::by(mine.iter().filter(|m| m.id != id));
        mine[i].name = taken.free_name(&wanted);
        let sound = mine[i].clone();
        if sound.name != wanted {
            self.view.notice = Some(format!(
                "There is already a sound called {wanted}, so this one is {}.",
                sound.name
            ));
        }
        for track in &mut self.view.project.tracks {
            if track.patch.id == id {
                rename(track, &sound.name);
            }
        }
        self.amend()
    }

    pub(crate) fn delete_sound(&mut self, id: &str) {
        let mine = &mut self.view.my_sounds;
        if let Some(i) = mine.iter().position(|m| m.id == id) {
            let name = mine.remove(i).name;
            self.view.notice = Some(format!(
                "{name} is no longer in My sounds. Tracks that use it keep it."
            ));
        }
    }

    /// Only ever adds. A different sound with the id of one that is here gets a new id.
    pub(crate) fn import_sounds(&mut self, json: &str) {
        let list = match sounds_in(json) {
            Ok(list) => list,
            Err(notice) => {
                self.view.notice = Some(notice);
                return;
            }
        };
        let mine = &mut self.view.my_sounds;
        let mut taken = Taken::by(&*mine);
        let mut tally = Tally::default();
        for value in &list {
            let Some(mut sound) = read_sound(value) else {
                tally.unreadable += 1;
                continue;
            };
            let is_this = |m: &Patch| m.name == sound.name && sounds::same_sound(m, &sound);
            if mine.iter().any(is_this) {
                tally.already_there += 1;
            } else if mine.len() >= MAX_SOUNDS {
                tally.no_room += 1;
            } else {
                sound.name = taken.free_name(&sound.name);
                sound.id = taken.free_id(&sound);
                taken.add(&sound);
                tally.added += 1;
                tally.last.clone_from(&sound.name);
                mine.push(sound);
            }
        }
        self.view.notice = Some(tally.notice());
    }
}

/// The track's sound is now known as this one.
fn relabel(track: &mut Track, sound: &Patch) {
    rename(track, &sound.name);
    track.patch.id.clone_from(&sound.id);
    track.patch.blurb.clone_from(&sound.blurb);
    track.patch.category = sound.category;
}

/// Rename a track's sound, and the track with it unless the player has named that.
fn rename(track: &mut Track, name: &str) {
    if track.name == track.patch.name {
        track.name = name.to_owned();
    }
    track.patch.name = name.to_owned();
}
