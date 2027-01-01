//! Any sound on a track, and the player's own sounds.

mod common;

use common::*;
use rh_model::*;
use rh_session::{catalog, sanitize, Session};
use serde_json::{json, Value};

const KEYS: &str = "velvet-room";

fn factory(id: &str) -> Patch {
    let patches = catalog().patches;
    patches.into_iter().find(|p| p.id == id).expect("a sound")
}

/// A sound no factory has.
fn made_up(name: &str) -> Patch {
    let electric = ElectricParams {
        bell: 0.9,
        ..ElectricParams::default()
    };
    Patch {
        id: String::new(),
        name: name.into(),
        category: Category::Keys,
        blurb: "Made for this song".into(),
        layers: vec![Layer {
            voice: VoiceParams::Electric(electric),
            level: 0.8,
            transpose: 0,
            pan: 0.0,
        }],
        dirt: Default::default(),
        bypass: Default::default(),
        shape: Shape {
            amp: AmpKind::Tape,
            room: 0.3,
            ..Shape::default()
        },
        motion: MotionKind::Chorus,
        macros: [0.4, 0.1, 0.2, 0.3, 0.0, 0.6],
        play: PlayStyle::default(),
        gain_db: -2.0,
    }
}

fn track(p: &Player) -> &Track {
    let armed = p.armed();
    let mut tracks = p.project().tracks.iter();
    tracks.find(|t| t.id == armed).expect("the armed track")
}

fn set(p: &mut Player, patch: Patch) -> Vec<EngineCmd> {
    let track = p.armed();
    p.act(Action::SetSound { track, patch })
}

fn save(p: &mut Player, patch: Patch) -> Patch {
    p.act(Action::SaveSound { patch });
    p.s.view().my_sounds.last().expect("a saved sound").clone()
}

fn import(p: &mut Player, json: &Value) -> String {
    p.act(Action::ImportSounds {
        json: json.to_string(),
    });
    p.notice().to_owned()
}

fn names(p: &Player) -> Vec<&str> {
    let mine = p.s.view().my_sounds.iter();
    mine.map(|s| s.name.as_str()).collect()
}

// ---------------------------------------------------------------- any sound on a track

#[test]
fn a_track_takes_any_sound_and_keeps_its_mix() {
    let mut p = Player::new(Template::JustPlay);
    let id = p.armed();
    let mix = Mix {
        volume: 0.4,
        pan: -0.5,
        ..Mix::default()
    };
    p.act(Action::SetMix { track: id, mix });
    let before = p.project().clone();
    let patch = made_up("Dusty tape");
    assert_eq!(
        set(&mut p, patch.clone()),
        [EngineCmd::SetPatch {
            id,
            patch: patch.clone()
        }]
    );
    assert_eq!(track(&p).patch, patch);
    assert_eq!(track(&p).mix, mix);
    assert_eq!(track(&p).name, "Dusty tape", "it was named after its sound");
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);

    p.act(Action::RenameTrack {
        track: id,
        name: "Verse keys".into(),
    });
    set(&mut p, patch);
    assert_eq!(track(&p).name, "Verse keys", "the player's name stays");
}

#[test]
fn out_of_range_values_never_reach_the_engine() {
    let mut p = Player::new(Template::JustPlay);
    let mut patch = made_up("Wild");
    patch.gain_db = f32::INFINITY;
    patch.macros[1] = 40.0;
    patch.layers[0].level = f32::NAN;
    set(&mut p, patch.clone());
    assert_eq!(track(&p).patch, sanitize(patch));
    assert_eq!(track(&p).patch.macros[1], 1.0);
}

#[test]
fn shaping_a_sound_is_one_undo_step_until_the_gesture_ends() {
    let mut p = Player::new(Template::JustPlay);
    let id = p.armed();
    let start = p.project().clone();
    p.act(Action::StepPreset {
        track: id,
        offset: 1,
    });
    let stepped = p.project().clone();
    // A slider, or a model trying things, adjusts it many times.
    let mut patch = made_up("Dusty tape");
    for i in 0..30 {
        patch.shape.room = i as f32 / 40.0;
        let cmds = set(&mut p, patch.clone());
        assert!(matches!(cmds[..], [EngineCmd::SetPatch { .. }]), "{cmds:?}");
    }
    p.act(Action::EndGesture);
    let first = p.project().clone();
    patch.macros[0] = 1.0;
    let turned = EngineCmd::SetMacro {
        id,
        index: 0,
        value: 1.0,
    };
    assert_eq!(set(&mut p, patch), [turned], "only a knob has moved");
    p.act(Action::Undo);
    assert_eq!(p.project(), &first);
    p.act(Action::Undo);
    assert_eq!(p.project(), &stepped, "choosing a preset was another step");
    p.act(Action::Undo);
    assert_eq!(p.project(), &start);
}

// ---------------------------------------------------------------- saving

#[test]
fn a_saved_sound_is_the_one_on_the_track() {
    let mut p = Player::new(Template::JustPlay);
    let id = p.armed();
    set(&mut p, made_up("Dusty tape"));
    p.act(Action::SetMacro {
        track: id,
        index: 1,
        value: 0.7,
    });
    let label = p.s.view().undo_label.clone();
    let revision = p.s.view().revision;
    // The caller still has the sound as it was before the knob was turned.
    let cmds = p.act(Action::SaveSound {
        patch: made_up("Dusty tape"),
    });
    assert_eq!(cmds, [], "saving is silent");
    let saved = p.s.view().my_sounds[0].clone();
    assert!(saved.id.starts_with("my-dusty-tape-"), "{}", saved.id);
    assert_eq!(saved.macros[1], 0.7, "the knobs are saved as they stand");
    assert_eq!(p.notice(), "Dusty tape is now in My sounds.");
    assert_eq!(
        track(&p).patch,
        saved,
        "the track now plays the saved sound"
    );
    assert!(p.s.view().revision > revision);
    assert_eq!(p.s.view().undo_label, label, "saving is not an edit");

    // Shaping it further and saving again updates it.
    let mut patch = track(&p).patch.clone();
    patch.shape.low = 0.5;
    set(&mut p, patch.clone());
    p.act(Action::SaveSound { patch });
    assert_eq!(p.s.view().my_sounds, [track(&p).patch.clone()]);
    assert_eq!(p.s.view().my_sounds[0].id, saved.id);
    assert_eq!(p.notice(), "Dusty tape is saved.");
}

#[test]
fn saving_under_a_new_name_keeps_the_old_sound_too() {
    let mut p = Player::new(Template::JustPlay);
    set(&mut p, made_up("Dusty tape"));
    let old = save(&mut p, made_up("Dusty tape"));
    let new = Patch {
        id: String::new(),
        name: "Attic".into(),
        ..track(&p).patch.clone()
    };
    let new = save(&mut p, new);
    assert_eq!(names(&p), ["Dusty tape", "Attic"]);
    assert_ne!(new.id, old.id);
    assert_eq!(track(&p).patch, new, "the player goes on with the new one");
    assert_eq!(track(&p).name, "Attic");
}

#[test]
fn saving_leaves_other_tracks_alone() {
    let mut p = Player::new(Template::JustPlay);
    let first = p.armed();
    p.act(Action::DuplicateTrack { track: first });
    assert_ne!(p.armed(), first);
    let patch = track(&p).patch.clone();
    let saved = save(&mut p, patch);
    assert_eq!(track(&p).patch.id, saved.id);
    assert_eq!(p.project().tracks[0].patch.id, KEYS);
    // A sound that is on no track, such as an idea that was not tried, can be kept too.
    let before = p.project().clone();
    assert_eq!(save(&mut p, made_up("Not tried")).macros[1], 0.1);
    assert_eq!(p.project(), &before);
}

#[test]
fn names_and_ids_stay_unique() {
    let mut p = Player::new(Template::Empty);
    let copy = save(&mut p, factory(KEYS));
    assert_ne!(copy.id, KEYS);
    assert_eq!(copy.name, format!("{} 2", factory(KEYS).name));
    for _ in 0..3 {
        save(&mut p, made_up("Dusty tape"));
    }
    save(&mut p, made_up("DUSTY TAPE"));
    save(&mut p, made_up("\u{96E8}"));
    save(&mut p, made_up(" \n "));
    assert_eq!(
        names(&p)[1..],
        [
            "Dusty tape",
            "Dusty tape 2",
            "Dusty tape 3",
            "DUSTY TAPE 4",
            "\u{96E8}",
            "New sound"
        ]
    );
    let mut ids: Vec<_> = p.s.view().my_sounds.iter().map(|s| &s.id).collect();
    assert!(ids.iter().all(|id| id.starts_with("my-")));
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 7);
}

#[test]
fn a_foreign_id_is_not_taken_over() {
    let mut p = Player::new(Template::Empty);
    let mut patch = made_up("Dusty tape");
    patch.id = "warm-pad-of-a-model".into();
    assert!(save(&mut p, patch.clone()).id.starts_with("my-dusty-tape-"));
    // One that was deleted a moment ago comes back as itself.
    let mine = p.s.view().my_sounds[0].clone();
    p.act(Action::DeleteSound {
        id: mine.id.clone(),
    });
    assert!(p.s.view().my_sounds.is_empty());
    assert_eq!(save(&mut p, mine.clone()), mine);
}

// ---------------------------------------------------------------- choosing

#[test]
fn from_a_sound_that_was_never_kept_it_goes_on_with_others_of_its_kind() {
    let mut p = Player::new(Template::JustPlay);
    let id = p.armed();
    let mut idea = made_up("Low idea");
    idea.category = Category::Bass;
    let sounds = rh_session::catalog().patches;
    let mut low = sounds.iter().filter(|s| s.category == Category::Bass);
    let (first, last) = (low.next().unwrap(), low.next_back().unwrap());
    for (offset, next) in [(1, first), (-1, last)] {
        set(&mut p, idea.clone());
        p.act(Action::StepPreset { track: id, offset });
        assert_eq!(track(&p).patch.id, next.id);
    }
}

#[test]
fn own_sounds_follow_the_factory_ones() {
    let mut p = Player::new(Template::JustPlay);
    let id = p.armed();
    let mine = save(&mut p, made_up("Dusty tape"));
    let kit = save(&mut p, factory("vinyl-kit"));
    let step = |p: &mut Player, offset| {
        p.act(Action::StepPreset { track: id, offset });
        track(p).patch.id.clone()
    };
    assert_eq!(step(&mut p, -1), mine.id, "round the end, and no drums");
    assert_eq!(step(&mut p, 1), KEYS);
    let set_preset = |p: &mut Player, preset: &str| {
        let preset = preset.to_owned();
        p.act(Action::SetPreset { track: id, preset });
    };
    let sounds = rh_session::catalog().patches;
    let first_kit = sounds.iter().find(|s| s.category == Category::Drums);
    set_preset(&mut p, &first_kit.unwrap().id);
    assert_eq!(step(&mut p, -1), kit.id, "drums stay drums");
    set_preset(&mut p, &mine.id);
    assert_eq!(track(&p).patch, mine);
    assert_eq!(track(&p).name, "Dusty tape");
    p.act(Action::AddTrack {
        preset: mine.id.clone(),
    });
    assert_eq!(track(&p).name, "Dusty tape 2");

    p.act(Action::DeleteSound { id: mine.id });
    assert_eq!(
        p.notice(),
        "Dusty tape is no longer in My sounds. Tracks that use it keep it."
    );
    assert_eq!(track(&p).patch.name, "Dusty tape");
    set_preset(&mut p, "my-dusty-tape");
    assert!(p.notice().contains("not here any more"));
}

#[test]
fn a_new_name_reaches_the_tracks() {
    let mut p = Player::new(Template::JustPlay);
    set(&mut p, made_up("Dusty tape"));
    let mine = save(&mut p, made_up("Dusty tape"));
    let other = Patch {
        gain_db: 1.0,
        ..made_up("Other")
    };
    save(&mut p, other);
    let rename = |p: &mut Player, name: &str| {
        let (id, name) = (mine.id.clone(), name.to_owned());
        assert_eq!(p.act(Action::RenameSound { id, name }), [], "it is silent");
    };
    rename(&mut p, "  Attic  ");
    assert_eq!(names(&p), ["Attic", "Other"]);
    assert_eq!((track(&p).name.as_str(), p.notice()), ("Attic", ""));
    assert_eq!(track(&p).patch.name, "Attic");
    rename(&mut p, "other");
    assert_eq!(names(&p)[0], "other 2");
    assert!(p.notice().contains("already a sound called other"));
    rename(&mut p, "");
    assert_eq!(names(&p)[0], "other 2");
    rename(&mut p, "OTHER 2");
    assert_eq!((names(&p)[0], p.notice()), ("OTHER 2", ""));

    let id = KEYS.to_owned();
    p.act(Action::RenameSound {
        id,
        name: "Mine".into(),
    });
    assert!(p.notice().contains("comes with the app"));
}

// ---------------------------------------------------------------- files

#[test]
fn exported_sounds_can_be_imported_elsewhere() {
    let mut p = Player::new(Template::Empty);
    for name in ["One", "Two", "Three"] {
        save(&mut p, made_up(name));
    }
    let mine = p.s.view().my_sounds.clone();
    let mut other = Player::new(Template::Empty);
    let some = p.s.sounds_json(&[mine[1].id.clone(), "nonsense".into()]);
    other.act(Action::ImportSounds { json: some });
    assert_eq!(other.s.view().my_sounds, mine[1..2]);
    assert_eq!(other.notice(), "Two is now in My sounds.");
    let all = p.s.sounds_json(&[]);
    other.act(Action::ImportSounds { json: all.clone() });
    assert_eq!(
        other.notice(),
        "2 new sounds are now in My sounds. 1 was already there."
    );
    assert_eq!(names(&other), ["Two", "One", "Three"]);
    other.act(Action::ImportSounds { json: all });
    assert_eq!(other.notice(), "You already have these sounds.");
    assert_eq!(other.s.view().my_sounds.len(), 3);
    assert!(!other.s.view().can_undo, "none of this is part of the song");
}

#[test]
fn an_import_never_replaces_a_sound() {
    let mut p = Player::new(Template::Empty);
    let mine = save(&mut p, made_up("Dusty tape"));
    let changed = Patch {
        gain_db: 3.0,
        ..mine.clone()
    };
    import(&mut p, &json!(changed));
    let all = &p.s.view().my_sounds;
    assert_eq!(all[0], mine);
    assert_ne!(all[1].id, mine.id);
    assert_eq!(
        (all[1].name.as_str(), all[1].gain_db),
        ("Dusty tape 2", 3.0)
    );
}

#[test]
fn hand_written_sounds_may_leave_things_out() {
    let mut p = Player::new(Template::Empty);
    let short = json!([
        { "name": "Short", "layers": [{ "voice": { "type": "grand", "felt": 9 } }] },
        { "name": "No layers", "layers": [] },
        { "name": "Theremin", "layers": [{ "voice": { "type": "theremin" } }] },
        7,
    ]);
    assert_eq!(
        import(&mut p, &short),
        "Short is now in My sounds. 3 could not be read."
    );
    let sound = &p.s.view().my_sounds[0];
    assert_eq!(sound.layers[0].level, 1.0);
    assert!(matches!(&sound.layers[0].voice, VoiceParams::Grand(g) if g.felt == 1.0));
}

#[test]
fn files_that_are_not_sounds_are_explained() {
    let mut p = Player::new(Template::SlowSoul);
    let before = p.s.view().clone();
    let deep = "[".repeat(100_000);
    for text in [
        "",
        "null",
        "[]",
        "{}",
        "hello",
        "{\"layers\":3}",
        "[[]]",
        &deep,
    ] {
        assert_eq!(p.act(Action::ImportSounds { json: text.into() }), []);
        assert!(p.notice().contains("no sound in this file"), "{text:.20}");
    }
    let json = p.s.to_json();
    p.act(Action::ImportSounds { json });
    assert!(p.notice().contains("is a song"), "{}", p.notice());
    assert_eq!(p.s.view().my_sounds, []);
    assert_eq!(p.s.view().revision, before.revision);
}

// ---------------------------------------------------------------- kept on the device

#[test]
fn own_sounds_are_kept_with_the_settings() {
    let mut p = Player::new(Template::JustPlay);
    save(&mut p, made_up("One"));
    save(&mut p, made_up("Two"));
    p.act(Action::NewProject {
        template: Template::Empty,
    });
    let mine = p.s.view().my_sounds.clone();
    assert_eq!(mine.len(), 2, "another song changes nothing");
    let mut other = Session::new();
    other.load_settings(&p.s.settings_json());
    assert_eq!(other.view().my_sounds, mine);
    // Settings from before there were own sounds say nothing about them.
    other.load_settings("{\"input\":{}}");
    assert_eq!(other.view().my_sounds, mine);
    assert!(
        !p.s.to_json().contains("mySounds"),
        "a song has only its own"
    );
}

#[test]
fn sounds_from_a_newer_version_are_not_lost() {
    let mut p = Player::new(Template::JustPlay);
    save(&mut p, made_up("One"));
    save(&mut p, made_up("Two"));
    let mut settings: Value = serde_json::from_str(&p.s.settings_json()).unwrap();
    let mine = &mut settings["mySounds"];
    // A new field is skipped; a new kind of voice cannot be played here at all.
    mine[0]["sparkle"] = json!(true);
    mine[0]["shape"]["glitter"] = json!(0.5);
    mine[1]["layers"][0]["voice"] = json!({ "type": "theremin", "wobble": 1 });
    let mut other = Session::new();
    other.load_settings(&settings.to_string());
    assert_eq!(other.view().my_sounds, p.s.view().my_sounds[..1]);
    let kept: Value = serde_json::from_str(&other.settings_json()).unwrap();
    assert_eq!(kept["mySounds"][1], settings["mySounds"][1]);
}

#[test]
fn damaged_settings_are_put_right() {
    let twin = json!({ "id": "my-a", "name": "A", "layers": [{ "voice": { "type": "organ" } }] });
    let mut foreign = twin.clone();
    foreign["id"] = json!(KEYS);
    let mut s = Session::new();
    s.load_settings(&json!({ "mySounds": [twin, twin, foreign, null] }).to_string());
    let mine = &s.view().my_sounds;
    let names: Vec<_> = mine.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["A", "A 2", "A 3"]);
    assert_eq!(mine[0].id, "my-a");
    assert!(mine[1..].iter().all(|m| m.id.starts_with("my-a-")));
    assert_ne!(mine[1].id, mine[2].id);
}

// ---------------------------------------------------------------- many of them

#[test]
fn a_file_with_too_many_sounds_is_refused_as_a_whole() {
    let mut p = Player::new(Template::JustPlay);
    let many = |n: usize| json!({ "version": 1, "sounds": vec![made_up("Flood"); n] });
    assert_eq!(
        import(&mut p, &many(101)),
        "This file holds 101 sounds, and 100 can be added at once. Nothing was added."
    );
    assert!(p.s.view().my_sounds.is_empty());
    assert!(import(&mut p, &many(100)).starts_with("Flood is now in My sounds."));
}

#[test]
fn five_hundred_sounds_are_no_burden() {
    let mut p = Player::new(Template::SlowSoul);
    let started = std::time::Instant::now();
    let many: Vec<Patch> = (0..520).map(|_| made_up("Dusty tape")).collect();
    let many: Vec<Patch> = many
        .into_iter()
        .enumerate()
        .map(|(i, sound)| Patch {
            gain_db: i as f32 / 100.0,
            ..sound
        })
        .collect();
    let told: Vec<_> = many
        .chunks(90)
        .map(|some| import(&mut p, &json!(some)))
        .collect();
    assert_eq!(told[0], "90 new sounds are now in My sounds.");
    assert_eq!(
        told[5],
        "50 new sounds are now in My sounds. 20 did not fit: it holds 500."
    );
    assert_eq!(names(&p)[499], "Dusty tape 500");
    p.act(Action::SaveSound {
        patch: made_up("One more"),
    });
    assert!(p.notice().contains("is full"));
    // Updating one still works.
    let mut last = p.s.view().my_sounds[499].clone();
    last.gain_db = -9.0;
    p.act(Action::SaveSound {
        patch: last.clone(),
    });
    assert_eq!(p.s.view().my_sounds[499], last);
    let settings = p.s.settings_json();
    let mut other = Session::new();
    other.load_settings(&settings);
    assert_eq!(other.view().my_sounds, p.s.view().my_sounds);
    println!("import and settings: {:?}", started.elapsed());

    let started = std::time::Instant::now();
    let track = p.armed();
    for i in 0..1000 {
        let value = i as f32 / 1000.0;
        p.s.dispatch(Action::SetMacro {
            track,
            index: 0,
            value,
        });
        p.s.dispatch(Action::EndGesture);
    }
    for _ in 0..299 {
        p.s.dispatch(Action::Undo);
    }
    let took = started.elapsed();
    println!("1000 edits and 299 undos: {took:?}");
    assert!(took.as_millis() < 1500, "{took:?}");
}
