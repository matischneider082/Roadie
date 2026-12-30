use super::*;
use rh_model::*;

fn grooves() -> Vec<GrooveInfo> {
    vec![GrooveInfo {
        id: "slow-soul".into(),
        name: "Slow Soul".into(),
        blurb: "Deep pocket".into(),
        tempo: 72.0,
    }]
}

/// The smallest arguments that a tool accepts.
fn example(name: &str) -> Value {
    let sound = reply::write_sound(&rh_dsp::factory_patches()[0]);
    match name {
        "set_sound" => json!({"sound": sound}),
        "import_sound_profile" => {
            json!({"profile": serde_json::to_value(&rh_dsp::factory_patches()[0]).unwrap()})
        }
        "match_tone" => json!({"query": "warm blues"}),
        "show_gear_card" => json!({"kind": "amp"}),
        "choose_sound" | "delete_sound" => json!({"id": "velvet-room"}),
        "change_sound" => json!({"change": {"macros": {"tone": 5}}}),
        "set_macro" => json!({"macro": "tone", "value": 30}),
        "rename_sound" => json!({"id": "x", "name": "Low Tide"}),
        "set_tempo" => json!({"bpm": 90}),
        "add_drummer" => json!({"groove": "slow-soul"}),
        "tidy_timing" => json!({"grid": "eighth"}),
        "change_notes" => json!({"notes": [{"id": 5, "delete": true}]}),
        "write_part" => {
            json!({"name": "Lazy Keys", "notes": [{"bar": 1, "beat": 1, "note": "C4"}]})
        }
        "change_track" => json!({"mute": true}),
        _ => json!({}),
    }
}

#[test]
fn every_published_tool_can_be_called() {
    let list = tools(&grooves());
    assert_eq!(list.len(), 27);
    for t in &list {
        parse(t.name, &example(t.name)).unwrap_or_else(|e| panic!("{}: {e}", t.name));
        assert!(t.name.chars().all(|c| c.is_ascii_lowercase() || c == '_') && t.name.len() <= 64);
        assert!(
            (20..4096).contains(&t.description.len()),
            "{}: {}",
            t.name,
            t.description.len()
        );
        assert!(!t.description.contains("  "), "{}", t.description);
        // The root must be a plain object, and what is required must exist.
        assert_eq!(t.input_schema["type"], "object");
        for name in t.input_schema["required"].as_array().unwrap() {
            assert!(
                t.input_schema["properties"]
                    .get(name.as_str().unwrap())
                    .is_some(),
                "{}",
                t.name
            );
        }
        let error = parse(t.name, &json!({"wrong": 1})).unwrap_err();
        assert!(
            error.contains("wrong") || error.contains("needs"),
            "{}: {error}",
            t.name
        );
    }
    let shown = serde_json::to_value(&list[0]).unwrap();
    let mut keys: Vec<&str> = shown
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "_meta",
            "annotations",
            "description",
            "inputSchema",
            "name",
            "title"
        ]
    );
    assert_eq!(shown["_meta"]["ui"]["resourceUri"], "ui://roadie/rig-card");
    assert_eq!(shown["annotations"]["readOnlyHint"], true);
    let size = serde_json::to_string(&list).unwrap().len() / 4;
    println!("about {size} tokens for all tools");
    assert!(size < 12_000);
}

#[test]
fn hints_are_honest() {
    for t in tools(&grooves()) {
        assert_eq!(
            t.annotations.destructive_hint,
            t.name == "delete_sound",
            "{}",
            t.name
        );
        let reads = matches!(
            t.name,
            "get_studio"
                | "list_sounds"
                | "list_instruments"
                | "search_gear"
                | "get_sound_profile"
                | "match_tone"
                | "show_gear_card"
                | "listen_to_sound"
                | "read_notes"
        );
        assert_eq!(t.annotations.read_only_hint, reads, "{}", t.name);
        assert!(!t.annotations.open_world_hint);
    }
    let list = tools(&grooves());
    let drummer = list.iter().find(|t| t.name == "add_drummer").unwrap();
    assert!(drummer.description.contains("slow-soul: Deep pocket"));
    assert_eq!(
        drummer.input_schema["properties"]["groove"]["enum"],
        json!(["slow-soul"])
    );
}

#[test]
fn schemas_stay_simple() {
    fn walk(v: &Value) {
        match v {
            Value::Object(o) => {
                for key in [
                    "oneOf", "allOf", "$ref", "$defs", "const", "pattern", "nullable",
                ] {
                    assert!(!o.contains_key(key), "{key}");
                }
                o.values().for_each(walk);
            }
            Value::Array(a) => a.iter().for_each(walk),
            _ => {}
        }
    }
    let list = tools(&grooves());
    list.iter().for_each(|t| walk(&t.input_schema));
    let change = &list
        .iter()
        .find(|t| t.name == "change_sound")
        .unwrap()
        .input_schema["properties"]["change"];
    assert!(
        change.get("required").is_none() && change["properties"]["shape"].get("required").is_none()
    );
    assert_eq!(
        change["properties"]["macros"]["properties"]["tone"]["type"],
        "integer"
    );
}

#[test]
fn calls_are_checked() {
    assert_eq!(
        parse("get_studio", &Value::Null).unwrap(),
        ToolCall::GetStudio
    );
    assert_eq!(
        parse(
            "set_macro",
            &json!({"macro": "Space", "value": "40", "track": 3})
        )
        .unwrap(),
        ToolCall::SetMacro {
            track: Some(3),
            index: 3,
            value: 0.4
        }
    );
    assert_eq!(
        parse("list_sounds", &json!({"category": "Bass", "search": null})).unwrap(),
        ToolCall::ListSounds {
            category: Some(Category::Bass),
            search: String::new()
        }
    );
    assert_eq!(
        parse("add_drummer", &json!({"groove": "x"})).unwrap(),
        ToolCall::AddDrummer {
            groove: "x".into(),
            bars: 8
        }
    );
    // Wrapped, not wrapped, or as text.
    let sound = example("set_sound")["sound"].clone();
    let ToolCall::SetSound { patch, track: None } = parse("set_sound", &sound).unwrap() else {
        panic!()
    };
    for args in [json!({"sound": sound}), json!({"sound": sound.to_string()})] {
        assert_eq!(
            parse("set_sound", &args).unwrap(),
            ToolCall::SetSound {
                track: None,
                patch: patch.clone()
            }
        );
    }
    assert_eq!(
        parse("change_sound", &json!({"macros": {"tone": 5}, "track": 2})).unwrap(),
        ToolCall::ChangeSound {
            track: Some(2),
            change: json!({"macros": {"tone": 5}})
        }
    );
    for (name, args, words) in [
        ("fly", json!({}), ["no tool called fly", "get_studio"]),
        ("set_tempo", json!({"bpm": 900}), ["bpm", "40 to 240"]),
        (
            "set_macro",
            json!({"macro": "wobble", "value": 1}),
            ["wobble", "sustain"],
        ),
        ("set_macro", json!({"macro": "tone"}), ["needs", "value"]),
        (
            "list_sounds",
            json!({"category": "brass"}),
            ["brass", "organ"],
        ),
        (
            "get_studio",
            json!({"track": 1}),
            ["takes no arguments", "track"],
        ),
        (
            "set_sound",
            json!({"name": "x"}),
            ["needs a sound", "layers"],
        ),
        (
            "set_sound",
            json!({"sound": {"layers": [{"voice": {"type": "kazoo"}}]}}),
            ["voice.type", "electric"],
        ),
        (
            "change_sound",
            json!({"change": {"tone": 5}}),
            ["\"tone\"", "macros"],
        ),
        ("change_sound", json!({}), ["fields to change", "tone"]),
        ("save_sound", json!({"name": {}}), ["name", "text"]),
        ("undo", json!([1]), ["arguments", "object"]),
    ] {
        let error = parse(name, &args).unwrap_err();
        assert!(words.iter().all(|w| error.contains(w)), "{name}: {error}");
    }
}

#[test]
fn auditions_are_short_and_quiet() {
    let ToolCall::PlayPhrase { notes, .. } = parse("play_phrase", &json!({})).unwrap() else {
        panic!()
    };
    assert!(!notes.is_empty() && notes.iter().all(|n| n.vel <= 80));
    let args =
        json!({"notes": [{"at": 14, "secs": 99, "key": 60, "vel": 127}, {"at": 0, "key": 45}]});
    let error = parse("play_phrase", &args).unwrap_err();
    assert!(
        error.contains("notes[0]") && error.contains("secs"),
        "{error}"
    );
    let args =
        json!({"notes": [{"at": 14, "secs": 9, "key": 60, "vel": 127}, {"at": 0, "key": 45}]});
    let ToolCall::PlayPhrase { notes, .. } = parse("play_phrase", &args).unwrap() else {
        panic!()
    };
    assert_eq!(
        notes[0],
        PhraseNote {
            at: 14.0,
            secs: 1.0,
            key: 60,
            vel: 80
        }
    );
    assert_eq!(
        notes[1],
        PhraseNote {
            at: 0.0,
            secs: 0.5,
            key: 45,
            vel: 60
        }
    );
    let many = json!({"notes": vec![json!({"at": 0, "key": 60}); 65]});
    assert!(parse("play_phrase", &many).is_err());
}

fn view() -> SessionView {
    let track = |id: u32, preset: &str| Track {
        id,
        name: format!("Track {id}"),
        patch: rh_dsp::find_patch(preset).unwrap().clone(),
        mix: Mix::default(),
        regions: Vec::new(),
    };
    SessionView {
        project: Project {
            version: 1,
            name: "Night".into(),
            tempo: 72.04,
            time_sig: serde_json::from_value(json!({"num": 4, "den": 4})).unwrap(),
            cycle: Cycle::default(),
            metronome: Metronome::default(),
            master_volume: 0.8,
            tracks: vec![track(1, "velvet-room"), track(2, "flatwound")],
            sections: Vec::new(),
            next_id: 3,
        },
        revision: 1,
        armed: Some(2),
        can_undo: false,
        can_redo: false,
        undo_label: String::new(),
        recording: None,
        can_capture: false,
        input: InputConfig::default(),
        mappings: Vec::new(),
        learning: None,
        tuner: false,
        my_sounds: Vec::new(),
        sections: Vec::new(),
        clip: None,
        made: None,
        notice: None,
    }
}

#[test]
fn the_studio_is_described_in_full_but_briefly() {
    let studio = describe_studio(&view(), Some(&EngineStatus::default()), Some("Jamstik"));
    assert_eq!(
        (&studio["tempo"], &studio["guitar"], &studio["transport"]),
        (&json!(72.0), &json!("Jamstik"), &json!("stopped"))
    );
    assert_eq!(studio["tracks"][1]["playedByGuitar"], true);
    assert_eq!(studio["tracks"][1]["notes"], 0);
    assert_eq!(studio["tracks"][1]["volume"], 80.0);
    assert_eq!(studio["sound"]["name"], "Flatwound");
    // What it shows can be sent back.
    let sound = studio["sound"].clone();
    assert!(parse("set_sound", &json!({"sound": sound})).is_ok());
    assert!(studio.to_string().len() < 3000);
    let mut empty = view();
    empty.project.tracks.clear();
    let studio = describe_studio(&empty, None, None);
    assert_eq!(
        (&studio["sound"], &studio["guitar"]),
        (&Value::Null, &json!("none connected"))
    );
}

#[test]
fn sounds_can_be_searched() {
    let mut mine = rh_dsp::factory_patches()[0].clone();
    (mine.id, mine.name) = ("low-tide-1234".into(), "Low Tide".into());
    let count = |v: &Value| v["sounds"].as_array().unwrap().len();
    let all = describe_sounds(std::slice::from_ref(&mine), None, "");
    assert_eq!(
        all["sounds"][0],
        json!({"id": "low-tide-1234", "name": "Low Tide", "category": "keys", "blurb": mine.blurb, "own": true})
    );
    assert!(count(&all) > 10);
    let bass = describe_sounds(&[], Some(Category::Bass), "");
    assert!(
        count(&bass) > 0
            && bass["sounds"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["category"] == "bass")
    );
    assert_eq!(count(&describe_sounds(&[mine], None, "LOW tide")), 1);
    let none = describe_sounds(&[], None, "zither");
    assert!(count(&none) == 0 && none["note"].as_str().unwrap().contains("set_sound"));
}

#[test]
fn instructions_fit_everywhere() {
    let text = instructions();
    assert!(text.len() < 4096, "{}", text.len());
    // The first 512 characters stand on their own.
    let start = &text[..512];
    for word in ["get_studio", "change_sound", "set_sound"] {
        assert!(start.contains(word), "{word}");
    }
    assert!(!text.contains('!') && !text.contains("  "));
    for tool_name in [
        "search_gear",
        "get_sound_profile",
        "import_sound_profile",
        "match_tone",
    ] {
        assert!(
            text.contains(tool_name),
            "missing {tool_name} in instructions"
        );
    }
    assert!(
        text.contains("MIDI keyboard") && text.contains("MIDI guitar"),
        "instructions should cover both MIDI keyboards and MIDI guitars"
    );
    assert!(describe_instruments()["note"].as_str().unwrap().len() > 20);
}

// Verify parsing and friendly error handling for the four retrieval and derivation tools.
#[test]
fn retrieval_and_profile_tools_parse_and_validate() {
    let ToolCall::SearchGear(q) = parse(
        "search_gear",
        &json!({"kind": "amp", "tag": "blues", "minWarmth": 60, "limit": 5}),
    )
    .unwrap() else {
        panic!("expected SearchGear")
    };
    assert_eq!(
        (q.kind, q.min_warmth, q.limit),
        (Some(GearKind::Amp), Some(60.0), Some(5))
    );
    assert!(parse("search_gear", &json!({"kind": "kazoo"}))
        .unwrap_err()
        .contains("instrument"));

    let ToolCall::GetSoundProfile { track, sound_id } =
        parse("get_sound_profile", &json!({"soundId": "velvet-room"})).unwrap()
    else {
        panic!("expected GetSoundProfile")
    };
    assert_eq!((track, sound_id.as_deref()), (None, Some("velvet-room")));

    let ToolCall::MatchTone(m) = parse(
        "match_tone",
        &json!({"centroidHz": 900, "warmth": 75, "tags": ["blues", "warm"]}),
    )
    .unwrap() else {
        panic!("expected MatchTone")
    };
    assert_eq!(
        (m.brightness_hz, m.warmth, m.tags.len()),
        (Some(900.0), Some(75.0), 2)
    );
    assert!(parse("match_tone", &json!({}))
        .unwrap_err()
        .contains("at least one"));

    let locked = crate::encyclopedia::locked_derivation("velvet-room").unwrap();
    let ToolCall::ImportSoundProfile {
        profile,
        equip,
        track,
    } = parse(
        "import_sound_profile",
        &json!({"profile": locked, "equip": true, "track": 1}),
    )
    .unwrap()
    else {
        panic!("expected ImportSoundProfile")
    };
    assert!(profile.was_derivation && equip && track == Some(1));
    assert!(parse("import_sound_profile", &json!({}))
        .unwrap_err()
        .contains("needs profile"));
}
