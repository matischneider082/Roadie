//! What goes out has to agree with itself: the recipes, the app's list of instruments, the credits, the
//! factory sounds and the packs. The packs are too large for the repository; without them the rest is
//! still compared.

use rh_dsp::samples::needed_by;
use rh_model::InstrumentInfo;
use rh_pack::{catalogue, recipe::Recipe};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn project(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn text(path: &str) -> String {
    let text = fs::read_to_string(project(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.replace("\r\n", "\n")
}

fn listed() -> Vec<InstrumentInfo> {
    serde_json::from_str(&text("crates/rh-dsp/presets/instruments.json")).unwrap()
}

fn recipes() -> BTreeMap<String, Recipe> {
    let files = fs::read_dir(project("crates/rh-pack/recipes")).unwrap();
    files
        .map(|file| Recipe::read(&file.unwrap().path()).unwrap())
        .map(|recipe| (recipe.id.clone(), recipe))
        .collect()
}

/// A line that is seen even when the test passes.
fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

const HINT: &str = "run `rh-pack label` if only words have changed, then `rh-pack list`";

#[test]
fn the_list_says_what_the_recipes_say() {
    let (listed, recipes) = (listed(), recipes());
    let ids: Vec<&str> = listed.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        listed.len(),
        recipes.len(),
        "catalogue and recipe counts differ"
    );
    for id in recipes.keys() {
        assert!(ids.contains(&id.as_str()), "{id} is not listed; {HINT}");
    }
    for info in &listed {
        let recipe = recipes
            .get(&info.id)
            .unwrap_or_else(|| panic!("nobody can tell where {} came from", info.id));
        assert_eq!(info.name, recipe.name, "{}; {HINT}", info.id);
        assert_eq!(info.blurb, recipe.blurb, "{}; {HINT}", info.id);
        assert_eq!(info.credit, recipe.credit(), "{}; {HINT}", info.id);
        assert_eq!(info.category, recipe.category, "{}", info.id);
        assert!(info.low_key < info.high_key && info.high_key < 128);
    }
}

#[test]
fn everybody_is_credited_and_allows_it() {
    let listed = listed();
    let infos: Vec<&InstrumentInfo> = listed.iter().collect();
    let credits = text("assets/instruments/CREDITS.md");
    assert_eq!(credits, catalogue::credits(&infos), "{HINT}");
    for recipe in recipes().values() {
        let doubts = catalogue::doubts(&recipe.licence, &recipe.credit());
        assert!(doubts.is_empty(), "{}: {}", recipe.id, doubts.join("; "));
        assert!(recipe.credit().contains("http"), "{}: no link", recipe.id);
    }
}

#[test]
fn factory_sounds_only_ask_for_what_there_is() {
    let listed = listed();
    for patch in rh_dsp::factory_patches() {
        for id in needed_by(patch) {
            let known = listed.iter().any(|i| i.id == id);
            assert!(known, "{} wants {id}, which is not listed", patch.id);
        }
    }
}

/// Songs using Wooden Room Kit must keep the same articulations when recordings change.
#[test]
fn live_kit_keeps_its_drum_keys_and_hi_hat_choke() {
    let recipes = recipes();
    let kit = &recipes["live-kit"];
    let keys: BTreeSet<_> = kit
        .maps
        .iter()
        .flat_map(|m| m.drums.values().copied())
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            36, 37, 38, 39, 40, 41, 42, 44, 45, 46, 47, 48, 49, 51, 52, 53, 54, 55, 56, 57, 59, 62,
            63, 64, 70,
        ])
    );
    assert_eq!(kit.chokes, [vec![42, 44, 46]]);
}

#[test]
fn the_packs_are_what_the_list_says() {
    let folder = project("assets/instruments");
    // Opening a pack checks its size and that every recording lies inside the file.
    let packs = catalogue::packs(&folder).unwrap();
    let listed = listed();
    let recipes = recipes();
    for pack in &packs {
        let info = pack.info();
        let entry = listed.iter().find(|i| i.id == info.id);
        assert_eq!(entry, Some(info), "{HINT}");
        let path = folder.join(format!("{}.rhpack", info.id));
        let bytes = fs::metadata(path).unwrap().len();
        let budget = (recipes[&info.id].size_mb * 1e6) as u64;
        assert!(
            bytes <= budget,
            "{}: {bytes} bytes exceeds {budget}",
            info.id
        );
        assert!(pack.zones() > 0 && pack.decoded_bytes() > 0, "{}", info.id);
    }
    let missing: Vec<&str> = listed
        .iter()
        .filter(|i| packs.iter().all(|p| p.info().id != i.id))
        .map(|i| i.id.as_str())
        .collect();
    if packs.is_empty() {
        say("SKIPPED: no instrument packs in assets/instruments, so they were not compared.");
    } else if !missing.is_empty() {
        let missing = missing.join(", ");
        panic!("missing from assets/instruments: {missing}");
    }
}
