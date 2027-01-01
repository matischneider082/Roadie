//! Play as somebody meets it: how much of it is in sight, what is told and when, and the way to every sound.

use super::{songs, Shelf};
use crate::{
    theme::{self, size},
    ui::{frame::by_eye, tests::Stage},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Event, Key, Modifiers, Pos2, Rect, Vec2};
use rh_model::{
    Action, Category, Metronome, Mix, Patch, SongTone, Station, StationRole, StationSound,
    TransportState,
};

const SMALLEST: Vec2 = vec2(1140.0, 660.0);
const SIZES: [Vec2; 5] = [
    SMALLEST,
    vec2(1180.0, 720.0),
    vec2(1366.0, 768.0),
    vec2(1536.0, 864.0),
    vec2(1920.0, 1200.0),
];
const LONG_TITLE: &str = "A Very Long Name for a Song (But Not the Longest One)";
const HINT: &str = "Octaves on the low strings, short and dry";

fn stage(name: &str, screen: Vec2) -> Stage {
    let mut s = Stage::new(name);
    s.screen = screen;
    s.rest(4);
    s
}

/// What is whole between the words of the shelves, or the line under them, and the line above the neck.
fn in_sight(s: &Stage, role: Role) -> Vec<(String, Rect)> {
    let line = |c: &&(Role, String, Rect)| {
        c.0 == Role::Button && ["Which song?", "All stations"].contains(&c.1.as_str())
    };
    let words = s.find(Role::RadioButton, "My sounds");
    let line = s.controls.iter().find(line).map_or(words, |c| c.2);
    let top = line.bottom() - 1.0;
    let bottom = s.find(Role::RadioButton, "Neck").top() + 1.0;
    let right = s.find(Role::Slider, "Tone").left();
    let seen = |at: &Rect| at.top() >= top && at.bottom() <= bottom && at.right() <= right;
    let mut all = of_role(s, role);
    all.retain(|(_, at)| seen(at));
    all
}

/// From the top to the bottom, and from left to right in a row.
fn of_role(s: &Stage, role: Role) -> Vec<(String, Rect)> {
    let all = s.controls.iter().filter(|c| c.0 == role);
    let mut all: Vec<_> = all.map(|c| (c.1.clone(), c.2)).collect();
    let place = |at: &Rect| (at.top() as i32, at.left() as i32);
    all.sort_by_key(|(_, at)| place(at));
    all
}

fn names(seen: &[(String, Rect)]) -> Vec<&str> {
    seen.iter().map(|(name, _)| name.as_str()).collect()
}

fn keep(s: &mut Stage, name: &str) {
    let mut patch = s.studio().catalog().patches[3].clone();
    (patch.id, patch.name) = (String::new(), name.into());
    s.studio().dispatch(Action::SaveSound { patch });
}

fn current(s: &mut Stage) -> Patch {
    s.studio().view().project.tracks[0].patch.clone()
}

fn choose(s: &mut Stage, preset: &str) {
    let track = s.studio().view().armed.unwrap();
    let preset = preset.into();
    s.studio().dispatch(Action::SetPreset { track, preset });
    s.rest(3);
}

fn write(s: &mut Stage, words: &str) {
    for letter in words.chars() {
        s.frame(vec![Event::Text(letter.into())]);
    }
    s.rest(3);
}

/// Everything that can be read at this moment.
fn written(s: &mut Stage) -> String {
    by_eye::inside(&s.read(), Rect::EVERYTHING)
}

/// The name of the sound, which leads to all the others.
fn display(s: &Stage) -> String {
    let mut all = s.controls.iter().filter(|c| c.0 == Role::Button);
    let found = all.find(|c| c.1.ends_with("Find a sound or a song"));
    found
        .unwrap_or_else(|| panic!("no way to a search: {:?}", s.controls))
        .1
        .clone()
}

fn on_the_neck(s: &Stage, fret: u8, string: u8) -> Pos2 {
    let content = theme::measures_at(s.screen.x).content;
    let area = Rect::from_min_max(pos2(0.0, content), s.screen.to_pos2());
    super::neck_spot(area, false, fret, string)
}

/// A song with a bass, a lead and a drummer of its own.
fn pin(s: &mut Stage) {
    let part = |preset: &str, role, hint: &str| StationSound {
        tone: None,
        preset: preset.into(),
        role,
        hint: hint.into(),
    };
    let groove = s.studio().catalog().grooves[1].id.clone();
    s.ui.play.pretend.songs = vec![SongTone {
        title: LONG_TITLE.into(),
        artist: "Somebody".into(),
        station: None,
        groove: Some(groove),
        parts: vec![
            part("flatwound", StationRole::Bass, HINT),
            part("mellow-lead", StationRole::Lead, "Airy single notes"),
        ],
    }];
    let studio = s.studio.as_mut().unwrap();
    s.ui.play.pin(studio, LONG_TITLE);
    s.rest(4);
}

// ------------------------------------------------------------ how much of it is in sight

#[test]
fn four_rows_of_sounds_are_in_sight_in_every_window() {
    for screen in SIZES {
        let mut s = stage("rows of sounds", screen);
        let keys = |p: &&Patch| p.category == Category::Keys;
        let all: Vec<String> = s
            .studio()
            .catalog()
            .patches
            .iter()
            .filter(keys)
            .map(|p| p.name.clone())
            .collect();
        let seen = in_sight(&s, Role::RadioButton);
        let mut rows: Vec<i32> = seen
            .iter()
            .filter(|(name, _)| all.contains(name))
            .map(|(_, at)| at.top() as i32)
            .collect();
        rows.sort_unstable();
        rows.dedup();
        assert!(rows.len() >= 4, "{screen:?}: {:?}", names(&seen));
        let neck = on_the_neck(&s, 1, 6).y - on_the_neck(&s, 1, 1).y;
        assert!(
            neck >= 124.0,
            "{screen:?}: the strings of a neck of 150 px, not {neck}"
        );
    }
}

#[test]
fn ones_own_sounds_are_in_sight_with_what_can_be_done() {
    let mine = [
        "Bridge of the slow song",
        "Bridge of the other slow song",
        "Porch",
        "Attic",
        "Cellar",
    ];
    for screen in SIZES {
        let mut s = stage("own sounds in sight", screen);
        mine.iter().for_each(|name| keep(&mut s, name));
        s.tap(Role::RadioButton, "My sounds");
        s.rest(12);
        let seen = in_sight(&s, Role::RadioButton);
        for name in mine {
            assert!(
                names(&seen).contains(&name),
                "{screen:?}, {name}: {:?}",
                names(&seen)
            );
        }
        let deeds = in_sight(&s, Role::Button);
        assert!(
            names(&deeds).contains(&"Keep this sound"),
            "{screen:?}: {:?}",
            names(&deeds)
        );
        let texts = s.read();
        let whole = |name: &str| texts.iter().any(|t| t.words == name && !t.cut);
        for name in &mine[..2] {
            assert!(whole(name), "{screen:?}: {name} is cut: {texts:?}");
        }
    }
}

#[test]
fn without_sounds_of_ones_own_all_there_is_to_do_is_in_sight() {
    for screen in SIZES {
        let mut s = stage("no sounds of one's own", screen);
        s.tap(Role::RadioButton, "My sounds");
        s.rest(12);
        let (deeds, sounds) = (in_sight(&s, Role::Button), in_sight(&s, Role::RadioButton));
        let (deeds, sounds) = (names(&deeds), names(&sounds));
        for deed in ["Keep this sound", "Import sounds"] {
            assert!(deeds.contains(&deed), "{screen:?}, {deed}: {deeds:?}");
        }
        let now = current(&mut s).name;
        assert!(sounds.contains(&now.as_str()), "{screen:?}: {sounds:?}");
    }
}

#[test]
fn the_stations_are_seen_at_once_and_it_is_said_what_they_are() {
    for screen in SIZES {
        let mut s = stage("stations in sight", screen);
        s.tap(Role::RadioButton, "Roadie Radio");
        s.rest(20);
        let sound = s.preset();
        let all = s.studio().catalog().stations.clone();
        let seen = in_sight(&s, Role::RadioButton);
        let seen: Vec<&Station> = all
            .iter()
            .filter(|s| names(&seen).contains(&s.name.as_str()))
            .collect();
        assert!(seen.len() >= 6, "{screen:?}: {}", seen.len());
        let has_it = |s: &&Station| s.sounds.iter().any(|s| s.preset == sound);
        if let Some(first) = all.iter().find(has_it) {
            assert!(
                seen.contains(&first),
                "{screen:?}: the one with the sound that is on"
            );
        }
        let words = written(&mut s);
        assert!(words.contains("plays no radio"), "{screen:?}: {words}");
    }
}

#[test]
fn a_station_opens_with_its_sounds_and_leads_back_to_all_of_them() {
    let mut s = stage("station and back", SMALLEST);
    s.tap(Role::RadioButton, "Roadie Radio");
    s.rest(20);
    let seen = in_sight(&s, Role::RadioButton);
    let all = s.studio().catalog().stations.clone();
    let on = |s: &&Station| names(&seen).contains(&s.name.as_str());
    let station = all.iter().filter(on).nth(1).unwrap();
    s.tap(Role::RadioButton, &station.name);
    s.rest(4);
    let sounds: Vec<String> = {
        let patches = &s.studio().catalog().patches;
        let name = |id: &String| patches.iter().find(|p| p.id == *id).map(|p| p.name.clone());
        station
            .sounds
            .iter()
            .filter_map(|s| name(&s.preset))
            .collect()
    };
    let seen = in_sight(&s, Role::RadioButton);
    for sound in &sounds {
        assert!(
            names(&seen).contains(&sound.as_str()),
            "{sound}: {:?}",
            names(&seen)
        );
    }
    assert!(
        written(&mut s).contains(&station.name),
        "whose sounds these are"
    );
    s.tap(Role::Button, "All stations");
    s.rest(20);
    let seen = in_sight(&s, Role::RadioButton);
    assert!(
        names(&seen).contains(&station.name.as_str()),
        "{:?}",
        names(&seen)
    );
}

// ------------------------------------------------------------ the way to every sound

#[test]
fn the_name_of_the_sound_leads_to_a_search_among_all_sounds() {
    let mut s = Stage::new("search sounds");
    let way = display(&s);
    s.tap(Role::Button, &way);
    assert!(s.ui.play.shown().search);
    write(&mut s, "nylon ev");
    s.find(Role::Status, "1 sound");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.preset(), "nylon-evening");
    // It stays open, so that two can be compared.
    assert!(s.ui.play.shown().search);
    s.tap(Role::Button, "Done");
    assert!(!s.ui.play.shown().search);
    assert_eq!(s.preset(), "nylon-evening");
}

#[test]
fn a_sound_is_found_by_what_it_is_good_for() {
    let mut s = Stage::new("search by words");
    // A word from a description that is in no name.
    let patches = s.studio().catalog().patches.clone();
    let named = |word: &str| patches.iter().any(|p| p.name.to_lowercase().contains(word));
    let words = patches
        .iter()
        .flat_map(|p| p.blurb.split(' ').map(move |w| (p, w.to_lowercase())));
    let fits = |w: &str| w.len() > 6 && w.chars().all(char::is_alphabetic) && !named(w);
    let (patch, word) = words.into_iter().find(|(_, w)| fits(w)).unwrap();
    let way = display(&s);
    s.tap(Role::Button, &way);
    write(&mut s, &word);
    assert!(
        s.has(&patch.name),
        "{word} for {}: {:?}",
        patch.name,
        s.controls
    );
    assert_eq!(s.described(&patch.name), patch.blurb);
}

#[test]
fn ones_own_sounds_and_songs_are_found_in_the_same_place() {
    let mut s = Stage::new("search everything");
    keep(&mut s, "Bridge of the slow song");
    let way = display(&s);
    s.tap(Role::Button, &way);
    write(&mut s, "bridge");
    s.find(Role::RadioButton, "Bridge of the slow song");
    // The same words among the songs, and how many there are.
    let songs = s
        .controls
        .iter()
        .find(|c| c.0 == Role::RadioButton && (c.1.ends_with(" songs") || c.1 == "1 song"));
    let songs = songs.expect("the other half of the search").1.clone();
    s.tap(Role::RadioButton, &songs);
    assert!(!s.has("Bridge of the slow song"), "{:?}", s.controls);
    s.find(Role::TextInput, "Title or artist of a song");
}

#[test]
fn every_sound_is_within_reach_beside_a_panel() {
    for screen in [SMALLEST, vec2(1180.0, 720.0), vec2(1536.0, 864.0)] {
        let mut s = stage("sounds beside a panel", screen);
        s.ui.state.session = true;
        s.rest(6);
        assert!(!s.has("Organ"), "no room for the shelves");
        let way = display(&s);
        s.tap(Role::Button, &way);
        let organ = |p: &&Patch| p.category == Category::Organ;
        let organ = s
            .studio()
            .catalog()
            .patches
            .iter()
            .find(organ)
            .cloned()
            .unwrap();
        write(&mut s, &organ.name);
        s.tap(Role::RadioButton, &organ.name);
        assert_eq!(s.preset(), organ.id, "{screen:?}");
    }
}

#[test]
fn the_arrows_reach_every_result() {
    let mut s = Stage::new("search columns");
    s.ui.play.search.open();
    s.rest(4);
    write(&mut s, "love");
    let mut found = of_role(&s, Role::Button);
    found.retain(|(name, _)| name.contains(" by "));
    assert!(found.len() > 2, "{found:?}");
    assert_eq!(found[0].1.top(), found[1].1.top(), "two beside each other");
    s.key(Modifiers::NONE, Key::ArrowRight);
    s.key(Modifiers::NONE, Key::Enter);
    let pinned = s.ui.play.pinned.as_ref().unwrap().song.clone();
    assert!(
        found[1].0.starts_with(&pinned.title),
        "{} and not {}",
        found[1].0,
        pinned.title
    );
    // And back again.
    s.ui.play.search.open();
    s.rest(4);
    s.key(Modifiers::NONE, Key::End);
    s.key(Modifiers::NONE, Key::ArrowRight);
    s.key(Modifiers::NONE, Key::ArrowLeft);
    s.key(Modifiers::NONE, Key::Enter);
    let pinned = s.ui.play.pinned.as_ref().unwrap().song.clone();
    assert!(
        found[0].0.starts_with(&pinned.title),
        "{} and not {}",
        found[0].0,
        pinned.title
    );
}

#[test]
fn a_search_that_shows_only_the_first_says_how_many_there_are() {
    for screen in SIZES {
        let mut s = stage("many songs", screen);
        s.ui.play.search.open();
        s.rest(4);
        write(&mut s, "lo");
        let number =
            |c: &&(Role, String, Rect)| c.0 == Role::RadioButton && c.1.ends_with(" songs");
        let songs = s.controls.iter().find(number).expect("how many").1.clone();
        let mut shown = of_role(&s, Role::Button);
        shown.retain(|(name, _)| name.contains(" by "));
        assert_eq!(shown.len(), 40, "{screen:?}");
        let words = format!("40 of {songs}. Type more to narrow it down.");
        s.find(Role::Status, &words);
        let read = written(&mut s);
        assert!(read.contains(&words), "{screen:?}: {read}");
        // With fewer there is nothing to add to the number.
        write(&mut s, "ve me do");
        let read = written(&mut s);
        assert!(!read.contains("Type more"), "{screen:?}: {read}");
    }
}

#[test]
fn learn_ends_the_search_and_neck_and_keys_stay_below_it() {
    for (way, keys, learning) in [
        ("Neck", false, false),
        ("Keys", true, false),
        ("Learn", false, true),
    ] {
        let mut s = Stage::new("search and learn");
        s.ui.play.search.open();
        s.rest(4);
        s.tap(Role::RadioButton, way);
        assert_eq!(s.ui.play.shown().search, !learning, "{way}");
        assert_eq!(
            (s.ui.play.show_keys, s.ui.play.learning),
            (keys, learning),
            "{way}"
        );
        assert_eq!(
            s.has("Chords") && s.has("Scales"),
            learning,
            "{way}: {:?}",
            s.controls
        );
    }
}

#[test]
fn a_search_keeps_what_was_looked_for_apart() {
    let mut s = Stage::new("search halves");
    s.ui.play.search.open();
    s.rest(4);
    write(&mut s, "love");
    s.key(Modifiers::NONE, Key::Escape);
    let way = display(&s);
    s.tap(Role::Button, &way);
    assert_eq!(s.ui.play.search.typed, "", "that was a song");
    // Enter takes what is marked, and before a letter or an arrow nothing is.
    let before = s.preset();
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.preset(), before);
    assert!(s.ui.play.shown().search);
    s.key(Modifiers::NONE, Key::ArrowDown);
    s.key(Modifiers::NONE, Key::ArrowDown);
    s.key(Modifiers::NONE, Key::Enter);
    assert_ne!(s.preset(), before, "the one below the current sound");
    assert!(s.ui.play.shown().search, "for the next one");
    let chosen = s.preset();
    s.key(Modifiers::NONE, Key::Enter);
    assert!(!s.ui.play.shown().search, "the same again is an answer");
    assert_eq!(s.preset(), chosen);
}

#[test]
fn the_sounds_that_were_played_last_are_at_hand() {
    let mut s = Stage::new("played lately");
    for preset in ["nylon-evening", "flatwound", "mellow-lead"] {
        choose(&mut s, preset);
        // What is on for a moment only was passed on the way.
        s.wait(3.0);
    }
    choose(&mut s, "open-grand");
    choose(&mut s, "mellow-lead");
    s.tap(Role::RadioButton, "My sounds");
    s.rest(8);
    assert!(written(&mut s).contains("Played lately"));
    let name = |s: &mut Stage, id: &str| {
        let patches = &s.studio().catalog().patches;
        patches.iter().find(|p| p.id == id).unwrap().name.clone()
    };
    let wanted = ["mellow-lead", "flatwound", "nylon-evening"].map(|id| name(&mut s, id));
    let seen = in_sight(&s, Role::RadioButton);
    let at = wanted
        .clone()
        .map(|name| names(&seen).iter().position(|n| *n == name.as_str()));
    assert!(
        at.iter().all(Option::is_some) && at.is_sorted(),
        "{:?}",
        names(&seen)
    );
    s.tap(Role::RadioButton, &wanted[1]);
    assert_eq!(s.preset(), "flatwound");
    // And first of all in the search, before anything is typed.
    let way = display(&s);
    s.tap(Role::Button, &way);
    let sounds = of_role(&s, Role::RadioButton);
    let at = |name: &String| names(&sounds).iter().position(|n| *n == name.as_str());
    let other = name(&mut s, "open-grand");
    for name in &wanted {
        assert!(at(name).unwrap() < at(&other).unwrap(), "{name}");
    }
}

#[test]
fn what_a_sound_is_good_for_is_told_before_it_is_chosen() {
    let mut s = Stage::new("told before");
    let before = s.preset();
    let seen = in_sight(&s, Role::RadioButton);
    let patches = s.studio().catalog().patches.clone();
    let other = |p: &&Patch| p.id != before && names(&seen).contains(&p.name.as_str());
    let other = patches.iter().find(other).unwrap();
    assert_eq!(s.described(&other.name), other.blurb);
    assert!(!written(&mut s).contains(&other.blurb));
    let at = s.find(Role::RadioButton, &other.name).center();
    s.frame(vec![Event::PointerMoved(at)]);
    s.rest(3);
    assert!(
        written(&mut s).contains(&other.blurb),
        "{}",
        written(&mut s)
    );
    assert_eq!(s.preset(), before);
}

// ------------------------------------------------------------ one's own sounds

#[test]
fn a_deleted_sound_can_be_put_back_after_a_look_at_other_shelves() {
    let mut s = Stage::new("put back");
    keep(&mut s, "Porch");
    keep(&mut s, "Attic");
    s.tap(Role::RadioButton, "My sounds");
    for name in ["Porch", "Attic"] {
        s.tap(Role::Button, &format!("More for {name}"));
        s.tap(Role::MenuItem, "Delete");
    }
    s.tap(Role::RadioButton, "Organ");
    s.tap(Role::RadioButton, "My sounds");
    s.tap(Role::Button, "Put it back");
    s.tap(Role::Button, "Put it back");
    let mut mine: Vec<String> = s
        .studio()
        .view()
        .my_sounds
        .iter()
        .map(|p| p.name.clone())
        .collect();
    mine.sort();
    assert_eq!(mine, ["Attic", "Porch"]);
    assert!(!s.has("Put it back"));
}

#[test]
fn a_deleted_sound_waits_until_there_is_room_for_it() {
    let mut s = Stage::new("no room");
    keep(&mut s, "Porch");
    s.tap(Role::RadioButton, "My sounds");
    s.tap(Role::Button, "More for Porch");
    s.tap(Role::MenuItem, "Delete");
    loop {
        let before = s.studio().view().my_sounds.len();
        keep(&mut s, "Attic");
        if s.studio().view().my_sounds.len() == before {
            break;
        }
    }
    let first = s.studio().view().my_sounds[0].id.clone();
    s.rest(3);
    s.tap(Role::Button, "Put it back");
    let here = |s: &mut Stage| {
        s.studio()
            .view()
            .my_sounds
            .iter()
            .any(|p| p.name == "Porch")
    };
    assert!(!here(&mut s), "there are as many as there can be");
    s.studio().dispatch(Action::DeleteSound { id: first });
    s.rest(3);
    s.tap(Role::Button, "Put it back");
    assert!(here(&mut s));
}

#[test]
fn the_shelf_speaks_of_the_sliders_that_are_in_sight() {
    let mut s = Stage::new("sliders");
    s.tap(Role::RadioButton, "My sounds");
    assert!(!written(&mut s).contains("knob"), "{}", written(&mut s));
    s.tap(Role::Button, "Keep this sound");
    s.key(Modifiers::NONE, Key::Escape);
    let words = written(&mut s);
    assert!(
        words.contains("slider") && !words.contains("knob"),
        "{words}"
    );
}

// ------------------------------------------------------------ what is told

#[test]
fn the_line_under_the_name_is_spoken_whatever_it_says() {
    let mut s = Stage::new("line aloud");
    let blurb = current(&mut s).blurb;
    s.find(Role::Status, &blurb);
    s.ui.play.pretend.loading = true;
    s.rest(2);
    let loading = |c: &(Role, String, Rect)| c.0 == Role::Status && c.1.starts_with("Loading");
    assert!(s.controls.iter().any(loading), "{:?}", s.controls);
    let track = s.studio().view().armed.unwrap();
    let mix = Mix {
        mute: true,
        ..Mix::default()
    };
    s.studio().dispatch(Action::SetMix { track, mix });
    s.rest(3);
    s.find(Role::Status, "This track is muted.");
}

/// Somebody turns a knob and lets go of it.
fn turn(s: &mut Stage, index: u8, value: f32) {
    let track = s.studio().view().armed.unwrap();
    let turned = Action::SetMacro {
        track,
        index,
        value,
    };
    s.studio().dispatch(turned);
    s.studio().dispatch(Action::EndGesture);
    s.rest(3);
}

#[test]
fn a_changed_sound_says_so_beside_its_name_and_can_be_put_back() {
    for screen in SIZES {
        for page in ["Sounds", "Pedalboard"] {
            let mut s = stage("changed sound", screen);
            s.tap(Role::RadioButton, page);
            let made = current(&mut s);
            assert!(!s.has("Changed"), "{screen:?} {page}");
            let sliders = |s: &Stage| of_role(s, Role::Slider);
            let before = sliders(&s);
            turn(&mut s, 0, 0.95);
            assert_eq!(sliders(&s), before, "nothing moves under the hand");
            let (changed, way) = (s.find(Role::Button, "Changed"), display(&s));
            assert!(changed.height() >= size::TOUCH, "{changed:?}");
            let search = s.find(Role::Button, &way);
            assert!(search.right() <= changed.left(), "{search:?} {changed:?}");
            let all = s.read();
            let name = all.iter().find(|t| t.words == made.name).unwrap();
            assert!(!name.cut && !name.covered, "{screen:?} {page}: {name:?}");
            s.tap(Role::Button, "Changed");
            s.tap(Role::MenuItem, "Put back");
            assert_eq!(current(&mut s), made);
            assert!(!s.has("Changed"), "{screen:?} {page}");
            s.studio().dispatch(Action::Undo);
            s.rest(3);
            assert_eq!(current(&mut s).macros[0], 0.95, "one step brings it back");
            s.find(Role::Button, "Changed");
        }
    }
}

#[test]
fn a_changed_sound_of_a_song_says_so_as_well() {
    let mut s = stage("changed tone of a song", SMALLEST);
    let songs = s.studio().catalog().songs.iter();
    let with_a_tone = |song: &&SongTone| song.parts.first().is_some_and(|p| p.tone.is_some());
    let title = songs.clone().find(with_a_tone).unwrap().title.clone();
    let studio = s.studio.as_mut().unwrap();
    s.ui.play.pin(studio, &title);
    s.rest(4);
    let made = current(&mut s);
    assert!(made.id.starts_with("song-"), "{}", made.id);
    assert!(!s.has("Changed"));
    let other = if made.macros[0] > 0.5 { 0.05 } else { 0.95 };
    turn(&mut s, 0, other);
    s.tap(Role::Button, "Changed");
    s.tap(Role::MenuItem, "Put back");
    assert_eq!(current(&mut s), made);
}

#[test]
fn undo_is_not_promised_while_it_belongs_to_a_recording() {
    let mut s = stage("changed while recording", SMALLEST);
    turn(&mut s, 0, 0.95);
    let promised = |s: &mut Stage| {
        s.tap(Role::Button, "Changed");
        s.rest(3);
        let all = s.read();
        assert!(all.iter().any(|t| t.words == "Put back"));
        let promised = all.iter().any(|t| t.words.contains("Undo brings"));
        s.key(Modifiers::NONE, Key::Escape);
        s.rest(3);
        promised
    };
    assert!(promised(&mut s));
    s.studio().dispatch(Action::SetMetronome {
        metronome: Metronome {
            count_in_bars: 0,
            ..Metronome::default()
        },
    });
    s.studio().dispatch(Action::ToggleRecord);
    s.rest(10);
    assert_eq!(s.state(), TransportState::Recording);
    assert!(!promised(&mut s));
}

#[test]
fn a_changed_sound_is_kept_and_named_where_it_was_changed() {
    for page in ["Sounds", "Pedalboard"] {
        let mut s = stage("kept sound", SMALLEST);
        s.tap(Role::RadioButton, page);
        turn(&mut s, 0, 0.95);
        s.tap(Role::Button, "Changed");
        s.tap(Role::MenuItem, "Keep this sound");
        // The old name is selected, so that the new one takes its place.
        write(&mut s, "Kitchen table");
        s.tap(Role::Button, "Done");
        let kept = s.studio().view().my_sounds.clone();
        assert_eq!(kept.len(), 1, "{page}");
        assert_eq!(kept[0].name, "Kitchen table", "{page}");
        assert_eq!(
            (current(&mut s), kept[0].macros[0]),
            (kept[0].clone(), 0.95)
        );
        assert!(!s.has("Changed"), "{page}");
        // What is changed about it now stays with it.
        turn(&mut s, 1, 0.05);
        s.tap(Role::Button, "Changed");
        s.tap(Role::MenuItem, "Save changes");
        let kept = s.studio().view().my_sounds.clone();
        assert_eq!((kept.len(), kept[0].macros[1]), (1, 0.05), "{page}");
        assert!(!s.has("Changed") && !s.has("Done"), "{page}");
    }
}

#[test]
fn nobody_is_told_to_tap_a_neck_that_is_not_there() {
    let mut s = Stage::new("no neck");
    let told = |s: &mut Stage| written(s).contains("tap the neck");
    assert!(told(&mut s));
    s.tap(Role::Button, "Collapse instrument");
    s.rest(4);
    assert!(!told(&mut s), "it is folded away");
    s.tap(Role::Button, "Show instrument");
    s.rest(4);
    assert!(told(&mut s));
    let track = s.studio().view().armed.unwrap();
    s.studio().dispatch(Action::DeleteTrack { track });
    s.rest(4);
    assert!(!told(&mut s), "nothing would sound");
}

#[test]
fn the_neck_tells_once_what_a_finger_can_do_on_it() {
    let mut s = Stage::new("gestures");
    let told = |s: &mut Stage| written(s).contains("Slide along a string");
    assert!(!told(&mut s));
    let at = on_the_neck(&s, 5, 3);
    s.tap_at(at);
    s.rest(20);
    assert!(told(&mut s), "{}", written(&mut s));
    s.wait(30.0);
    s.tap_at(at);
    s.rest(20);
    assert!(!told(&mut s), "once is enough");
}

#[test]
fn the_arrows_that_fold_stand_between_the_two_parts() {
    let mut s = Stage::new("folding");
    let line = s.find(Role::RadioButton, "Neck").center().y;
    let (up, down) = (
        s.find(Role::Button, "Collapse sounds"),
        s.find(Role::Button, "Collapse instrument"),
    );
    for arrow in [up, down] {
        assert!((arrow.center().y - line).abs() < 1.0, "{arrow:?}");
    }
    assert!(
        (0.0..24.0).contains(&(down.left() - up.right())),
        "{up:?} {down:?}"
    );
    for part in ["sounds", "instrument"] {
        s.tap(Role::Button, &format!("Collapse {part}"));
        let arrows = s
            .controls
            .iter()
            .filter(|c| c.1.starts_with("Collapse ") || c.1.starts_with("Show "));
        let arrows: Vec<&String> = arrows.map(|c| &c.1).collect();
        assert_eq!(
            arrows,
            [&format!("Show {part}")],
            "the way back and nothing else"
        );
        s.tap(Role::Button, &format!("Show {part}"));
    }
}

#[test]
fn whoever_folds_a_part_with_the_keys_is_still_at_the_arrow_that_brings_it_back() {
    let mut s = Stage::new("folding by keys");
    for part in ["sounds", "instrument"] {
        let (away, back) = (format!("Collapse {part}"), format!("Show {part}"));
        for _ in 0..140 {
            if s.focused() == away {
                break;
            }
            s.key(Modifiers::NONE, Key::Tab);
        }
        s.key(Modifiers::NONE, Key::Enter);
        s.rest(4);
        assert_eq!(s.focused(), back);
        s.key(Modifiers::NONE, Key::Enter);
        s.rest(4);
        assert_eq!(s.focused(), away);
    }
}

/// The frame shows messages above the neck where the second line is too short for them.
#[test]
fn nothing_that_can_be_tapped_lies_under_a_message_above_the_neck() {
    for screen in SIZES {
        let mut s = stage("under a message", screen);
        let text = "This song is almost more than the computer can play: if the sound breaks up, switch off some pedals.";
        s.studio().notify(text);
        s.rest(20);
        let place = s.find(Role::Status, text);
        let mut buttons = s.controls.iter().filter(|c| c.0 == Role::Button);
        let hit = buttons.find(|c| {
            let in_line = place.y_range().contains(c.2.center().y);
            in_line && c.2.intersects(place)
        });
        assert!(hit.is_none(), "{screen:?}: {place:?} on {hit:?}");
        s.tap_at(place.center());
        s.rest(20);
        s.find(Role::Button, "Collapse sounds");
        s.find(Role::Button, "Collapse instrument");
    }
}

// ------------------------------------------------------------ the pinned song

#[test]
fn a_pinned_song_says_its_name_and_what_to_play_in_every_window() {
    for screen in SIZES {
        let mut s = stage("song and hint", screen);
        pin(&mut s);
        let texts = s.read();
        let whole = |words: &str| {
            let it = |t: &&by_eye::Text| t.words.to_lowercase().contains(&words.to_lowercase());
            texts.iter().find(it).is_some_and(|t| !t.cut && !t.covered)
        };
        assert!(whole(LONG_TITLE), "{screen:?}: {texts:?}");
        assert!(whole(HINT), "{screen:?}: {texts:?}");
    }
}

#[test]
fn there_is_one_drummer_to_add_and_it_is_told_when_it_is_there() {
    let mut s = stage("one drummer", SMALLEST);
    pin(&mut s);
    s.tap(Role::RadioButton, "Roadie Radio");
    let drummers = |s: &Stage, role| {
        let adds = |c: &&(Role, String, Rect)| c.0 == role && c.1.contains("rummer");
        s.controls
            .iter()
            .filter(adds)
            .map(|c| c.1.clone())
            .collect::<Vec<_>>()
    };
    let all = s.studio().catalog().stations.clone();
    let seen = in_sight(&s, Role::RadioButton);
    let on = |s: &&Station| s.groove.is_some() && names(&seen).contains(&s.name.as_str());
    let station = all.iter().find(on).unwrap().name.clone();
    s.tap(Role::RadioButton, &station);
    s.rest(4);
    let add = drummers(&s, Role::Button);
    assert_eq!(add.len(), 1, "{add:?}");
    s.tap(Role::Button, &add[0]);
    s.rest(4);
    assert!(
        drummers(&s, Role::Button).is_empty(),
        "nothing more to do: {:?}",
        s.controls
    );
    assert!(s.controls.iter().any(|c| c.1.starts_with("Drummer added")));
}

#[test]
fn a_preview_that_cannot_be_heard_says_why() {
    let mut s = stage("no preview", SMALLEST);
    pin(&mut s);
    s.tap(Role::Button, "Play");
    assert_eq!(s.state(), TransportState::Playing);
    s.tap(Role::Button, "Preview tone and groove");
    assert!(!s.studio().demo_is_playing());
    let words = written(&mut s);
    assert!(words.contains("Stop the song"), "{words}");
}

/// The list of a song is made once, so the tests hand it over like this.
#[test]
fn a_song_of_these_tests_can_be_played() {
    let mut s = Stage::new("pretend song");
    pin(&mut s);
    let pinned: &songs::Pinned = s.ui.play.pinned.as_ref().unwrap();
    assert_eq!(pinned.song.title, LONG_TITLE);
    assert_eq!(s.preset(), "flatwound");
    assert_eq!(s.ui.play.shelf, Some(Shelf::Category(Category::Bass)));
}
