//! What people read about the packs: the app's list of instruments, the credits, and the words inside a
//! pack itself.
//!
//! All of it starts in the recipes. A pack carries its name, description and credit with it, and the list
//! and the credits are written from what is really in the packs, so that nothing is promised that is not
//! there and nobody is forgotten.

use crate::{recipe::Recipe, Result};
use rh_dsp::samples::{header_range, Pack};
use rh_model::InstrumentInfo;
use std::{fs, path::Path};

/// An open pack, read from a file.
pub type OpenPack = Pack<Vec<u8>>;

/// All packs of a folder, in the order people see: by kind, then by name.
pub fn packs(folder: &Path) -> Result<Vec<OpenPack>> {
    let entries = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut packs = vec![];
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|e| e != "rhpack") {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let pack = Pack::open(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let id = pack.info().id.as_str();
        if path.file_stem().is_some_and(|stem| stem != id) {
            return Err(format!("{} holds {id}; rename it", path.display()));
        }
        packs.push(pack);
    }
    packs.sort_by_key(|p| (p.info().category as u8, p.info().name.clone()));
    Ok(packs)
}

/// The list of instruments the apps are built with.
pub fn catalogue(packs: &[&InstrumentInfo]) -> Result<String> {
    let json = serde_json::to_string_pretty(packs).map_err(|e| e.to_string())?;
    Ok(json + "\n")
}

/// The credits that have to go wherever the packs go.
pub fn credits(packs: &[&InstrumentInfo]) -> String {
    let mut text = String::from("# Recorded instruments\n\n");
    text += "Made with `rh-pack` from recordings whose authors allow it. Thank you.\n\n";
    for info in packs {
        text += &format!("- **{}** (`{}`): {}\n", info.name, info.id, info.credit);
    }
    text
}

/// What would keep recordings with this licence and credit from being passed on inside an app and as
/// files of their own. Empty when nothing does.
pub fn doubts(licence: &str, credit: &str) -> Vec<String> {
    let mut doubts = vec![];
    let words: Vec<&str> = licence
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .collect();
    let has = |word: &str| words.iter().any(|w| w.eq_ignore_ascii_case(word));
    for (word, why) in [
        ("NC", "forbids selling"),
        ("ND", "forbids changes"),
        (
            "SA",
            "asks for the same licence for whatever is made from it",
        ),
    ] {
        if has(word) {
            doubts.push(format!("{licence} {why}"));
        }
    }
    let versions: Vec<&str> = words
        .windows(3)
        .filter(|w| w[0] == "CC" && w[1] == "BY")
        .map(|w| w[2])
        .collect();
    let public = has("CC0") || licence.to_lowercase().contains("public domain");
    if versions.is_empty() && !public {
        doubts.push(format!(
            "{licence} does not say that anybody may pass it on"
        ));
    }
    for version in &versions {
        // This licence wants to be linked to, not only named, and changes have to be mentioned.
        let link = format!("https://creativecommons.org/licenses/by/{version}/");
        if !credit.contains(&link) {
            doubts.push(format!("the credit has no link to {link}"));
        }
    }
    let said = ["edited", "trimmed", "changed"];
    if !versions.is_empty() && !said.iter().any(|word| credit.to_lowercase().contains(word)) {
        doubts.push("the credit does not say that the recordings were edited".into());
    }
    doubts
}

/// Give a pack the words of its recipe, without building it again. The recordings stay as they are, to
/// the byte, so this needs none of the originals.
pub fn relabel(pack: &[u8], recipe: &Recipe) -> Result<Vec<u8>> {
    let info = Pack::open(pack)?.info().clone();
    if info.id != recipe.id || info.category != recipe.category {
        return Err(format!(
            "this is the pack of {}, not {}",
            info.id, recipe.id
        ));
    }
    let said = [&info.name, &info.blurb, &info.credit];
    if said == [&recipe.name, &recipe.blurb, &recipe.credit()] {
        return Ok(pack.into());
    }
    let header = header_range(pack).ok_or("this is not an instrument pack")?;
    let fixed = 12;
    let text = &pack[fixed..header.end];
    let mut json: serde_json::Value = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    let said = json
        .get_mut("info")
        .and_then(|info| info.as_object_mut())
        .ok_or("the pack does not say what it is")?;
    for (field, words) in [
        ("name", recipe.name.clone()),
        ("blurb", recipe.blurb.clone()),
        ("credit", recipe.credit()),
    ] {
        said.insert(field.into(), words.into());
    }
    let text = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
    let length = u32::try_from(text.len()).map_err(|e| e.to_string())?;
    let mut new = pack[..fixed - 4].to_vec();
    new.extend(length.to_le_bytes());
    new.extend(text);
    new.extend(&pack[header.end..]);
    Pack::open(new.as_slice())?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_dsp::samples::read_pack;

    const TINY: &[u8] = include_bytes!("../../rh-dsp/tests/data/tiny.rhpack");

    fn recipe(id: &str) -> Recipe {
        let json = r#"{ "id": "ID", "name": "New name", "category": "keys", "blurb": "New words.",
            "author": "Somebody", "licence": "CC0 1.0", "home": "https://example.org/a much longer address",
            "sources": [], "maps": [] }"#;
        serde_json::from_str(&json.replace("ID", id)).unwrap()
    }

    #[test]
    fn new_words_leave_the_recordings_alone() {
        let new = relabel(TINY, &recipe("tiny")).unwrap();
        let (before, after) = (read_pack(TINY).unwrap(), read_pack(&new).unwrap());
        assert_eq!(after.zones, before.zones);
        assert_eq!(after.habits, before.habits);
        assert_eq!(after.info.name, "New name");
        assert_eq!(after.info.blurb, "New words.");
        assert!(after.info.credit.contains("Somebody") && after.info.credit.contains("CC0 1.0"));
        assert_eq!(after.info.low_key, before.info.low_key);
        // Once more changes nothing.
        assert_eq!(relabel(&new, &recipe("tiny")).unwrap(), new);
        let other = relabel(TINY, &recipe("other"));
        assert!(other.unwrap_err().contains("tiny"));
    }

    #[test]
    fn only_licences_that_allow_passing_on_are_fine() {
        let by = "Bells by Ana, CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/), edited.";
        assert_eq!(doubts("CC BY 4.0", by), [""; 0]);
        assert_eq!(doubts("CC0 1.0", "Bells by Ana"), [""; 0]);
        assert_eq!(doubts("Public domain", "Bells by Ana"), [""; 0]);
        for bad in [
            "CC BY-NC 4.0",
            "CC BY-ND 4.0",
            "CC BY-SA 3.0",
            "Royalty-free",
            "",
        ] {
            assert!(!doubts(bad, by).is_empty(), "{bad}");
        }
        assert!(doubts("CC BY 3.0", by)[0].contains("by/3.0/"));
        assert!(doubts("CC BY 4.0, conversion CC BY 3.0", by)[0].contains("by/3.0/"));
        let silent = by.replace(", edited", "");
        assert!(doubts("CC BY 4.0", &silent)[0].contains("edited"));
    }
}
