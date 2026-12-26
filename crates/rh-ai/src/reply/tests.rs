use super::*;
use rh_model::{
    AmpKind, CabKind, ElectricParams, MicKind, OrganParams, PickupKind, SampledParams, SynthParams,
};

/// A modelled electric piano with a second layer.
fn velvet() -> Patch {
    rh_dsp::find_patch("velvet-lounge").unwrap().clone()
}

fn upright() -> Value {
    json!({
        "name": "Sawdust Upright",
        "blurb": "Worn piano.",
        "category": "keys",
        "layers": [{"voice": {"type": "grand", "felt": 48, "noise": 55, "shimmer": 84, "width": 35, "decaySecs": 7},
            "level": 100, "transpose": 0, "pan": 0}],
        "shape": {"amp": "tape", "low": -15, "mid": 20, "midHz": 900, "high": -25, "squash": 25, "room": 50, "width": 40},
        "motion": "none",
        "macros": {"tone": 48, "drive": 14, "motion": 0, "space": 12, "echo": 0, "sustain": 50},
        "play": {"mono": false, "glideMs": 0, "velocityCurve": 0.75, "expression": 0},
    })
}

/// Everything the engine and the file format rely on.
fn assert_safe(p: &Patch) {
    assert!((1..=2).contains(&p.layers.len()), "{p:?}");
    assert!(p.macros.iter().all(|m| (0.0..=1.0).contains(m)), "{p:?}");
    assert!((-30.0..=18.0).contains(&p.gain_db), "{p:?}");
    assert!(
        !p.name.trim().is_empty() && p.name.chars().count() <= MAX_NAME + 4,
        "{p:?}"
    );
    assert!(p.blurb.chars().count() <= MAX_BLURB);
    for l in &p.layers {
        assert!(
            (0.0..=1.0).contains(&l.level)
                && (-1.0..=1.0).contains(&l.pan)
                && l.transpose.abs() <= 24,
            "{p:?}"
        );
        if let VoiceParams::Sampled(s) = &l.voice {
            assert!(
                format::instruments().iter().any(|i| i.id == s.instrument),
                "{p:?}"
            );
        }
    }
    let mut again = p.clone();
    sanitize(&mut again);
    assert_eq!(again, *p, "a safe sound stays as it is");
    // Written the way projects are saved, it reads back.
    let saved = serde_json::to_string(p).unwrap();
    assert_eq!(serde_json::from_str::<Patch>(&saved).unwrap(), *p);
}

/// A field added to `rh_model` has to be described in the table, or models could never set it.
#[test]
fn the_table_knows_every_field() {
    let names = |v: Value| -> Vec<String> {
        let mut names: Vec<String> = v
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| *k != "type")
            .cloned()
            .collect();
        names.sort();
        names
    };
    let table = |fields: &[format::Field]| {
        let mut names: Vec<String> = fields.iter().map(|f| f.name.to_string()).collect();
        names.sort();
        names
    };
    let tag = |v: &VoiceParams| match v {
        // A new voice stops this from compiling: describe it in `format.rs`.
        VoiceParams::Sampled(_) => "sampled",
        VoiceParams::Electric(_) => "electric",
        VoiceParams::Grand(_) => "grand",
        VoiceParams::Organ(_) => "organ",
        VoiceParams::Plucked(_) => "plucked",
        VoiceParams::Synth(_) => "synth",
        VoiceParams::Drums(_) => "drums",
        // Needs a real guitar at the audio input, so models are not told about it.
        VoiceParams::Live(_) => "live",
    };
    for voice in format::VOICES {
        let model: VoiceParams = serde_json::from_value(json!({"type": voice.tag})).unwrap();
        assert_eq!(tag(&model), voice.tag);
        assert_eq!(names(json!(model)), table(voice.fields), "{}", voice.tag);
    }
    assert_eq!(names(json!(Shape::default())), table(format::SHAPE));
    assert_eq!(names(json!(PlayStyle::default())), table(format::PLAY));
    let mut layer = names(json!(velvet().layers[0]));
    layer.retain(|n| n != "voice");
    assert_eq!(layer, table(format::LAYER));
    assert_eq!(
        names(json!(velvet())),
        [
            "blurb", "bypass", "category", "dirt", "gainDb", "id", "layers", "macros", "motion",
            "name", "play", "shape"
        ]
    );
    let macros = format::MACROS.map(|f| f.name.to_string());
    assert_eq!(macros, rh_model::MACRO_NAMES.map(str::to_lowercase));
    // Every choice exists.
    let read = |field: &str, options: &[&str]| {
        for option in options {
            let mut patch = json!(velvet());
            patch[field] = json!(option);
            assert!(
                serde_json::from_value::<Patch>(patch).is_ok(),
                "{field} {option}"
            );
        }
    };
    read("category", format::CATEGORIES);
    read("motion", format::MOTIONS);
    for field in format::VOICES
        .iter()
        .flat_map(|v| v.fields)
        .chain(format::SHAPE)
    {
        if let format::Kind::Choice(options) = field.kind {
            for option in options {
                // Decode each advertised pedal choice with the same model as the engine.
                let ok = match field.name {
                    "ampMod" => serde_json::from_value::<rh_model::AmpMod>(json!(option)).is_ok(),
                    "comp" => serde_json::from_value::<rh_model::CompKind>(json!(option)).is_ok(),
                    "echoKind" => {
                        serde_json::from_value::<rh_model::EchoKind>(json!(option)).is_ok()
                    }
                    "spaceKind" => {
                        serde_json::from_value::<rh_model::SpaceKind>(json!(option)).is_ok()
                    }
                    "amp" => serde_json::from_value::<AmpKind>(json!(option)).is_ok(),
                    "cab" => serde_json::from_value::<CabKind>(json!(option)).is_ok(),
                    "mic" => serde_json::from_value::<MicKind>(json!(option)).is_ok(),
                    "pickup" => serde_json::from_value::<PickupKind>(json!(option)).is_ok(),
                    "material" => serde_json::from_value::<StringMaterial>(json!(option)).is_ok(),
                    "kit" => serde_json::from_value::<rh_model::Kit>(json!(option)).is_ok(),
                    other => panic!("{other}"),
                };
                assert!(ok, "{} {option}", field.name);
            }
        }
    }
    assert_eq!(format::AMPS.len(), 19);
    assert_eq!(format::CABS.len(), 16);
    assert_eq!(format::MICS.len(), 6);
    assert_eq!(format::PICKUPS.len(), 9);
}

#[test]
fn factory_sounds_survive_the_round_trip() {
    let near = |a: f64, b: f64| (a - b).abs() <= 0.0051 * b.abs().max(1.0);
    fn compare(a: &Value, b: &Value, near: &dyn Fn(f64, f64) -> bool, path: &str) {
        match (a, b) {
            (Value::Object(a), Value::Object(b)) => b
                .iter()
                .for_each(|(k, v)| compare(&a[k], v, near, &format!("{path}.{k}"))),
            (Value::Array(a), Value::Array(b)) => {
                assert_eq!(a.len(), b.len(), "{path}");
                a.iter().zip(b).for_each(|(a, b)| compare(a, b, near, path));
            }
            (Value::Number(a), Value::Number(b)) => assert!(
                near(a.as_f64().unwrap(), b.as_f64().unwrap()),
                "{path}: {a} {b}"
            ),
            _ => assert_eq!(a, b, "{path}"),
        }
    }
    for p in rh_dsp::factory_patches() {
        let mut same = p.clone();
        sanitize(&mut same);
        assert_eq!(same, *p, "sanitising changes {}", p.id);
        // Without their recordings, sampled voices are replaced on the way in.
        if p.layers
            .iter()
            .any(|l| matches!(l.voice, VoiceParams::Sampled(_)))
            && format::instruments().is_empty()
        {
            continue;
        }
        let read = read_sound(&write_sound(p)).unwrap();
        assert_safe(&read);
        let strip = |p: &Patch| {
            let mut v = json!(p);
            v["id"] = json!("");
            v["gainDb"] = json!(0);
            v
        };
        compare(&strip(&read), &strip(p), &near, &p.id);
    }
}

#[test]
fn reads_answers_in_every_disguise() {
    let sound = upright();
    let plain = json!({"say": "Here.", "sounds": [sound]}).to_string();
    let answers = [
        plain.clone(),
        format!("```json\n{plain}\n```"),
        format!("<think>Maybe {{a harp}}? No.</think>\nHere you go:\n{plain}\nEnjoy [it]."),
        format!("Of course {{smiles}}. {plain}"),
        json!([sound]).to_string(),
        sound.to_string(),
        json!({"result": {"Sounds": {"a": 1}, "patch": sound}}).to_string(),
        plain.replace("\"sounds\"", "\"Presets\""),
        // Not JSON, but clear enough.
        plain.replace("}]", "},]").replace("\"say\"", "say"),
        plain.replace('"', "'"),
        plain[..plain.len() - 4].to_string(),
    ];
    for answer in answers {
        let found = find_answer(&answer).unwrap_or_else(|e| panic!("{e}\n{answer}"));
        let p = read_sound(&found.sounds[0]).unwrap();
        assert_eq!(
            (p.name.as_str(), p.shape.amp),
            ("Sawdust Upright", AmpKind::Tape),
            "{answer}"
        );
        assert!((p.macros[0] - 0.48).abs() < 1e-6);
        assert_safe(&p);
    }
    for nothing in [
        "",
        "I cannot do that.",
        "{}",
        "[]",
        "{\"say\": \"hi\"}",
        "[1, 2]",
        "{\"sounds\": []}",
    ] {
        assert!(find_answer(nothing).is_err(), "{nothing}");
    }
}

#[test]
fn spelling_and_types_are_forgiven() {
    let p = read_sound(&json!({
        "Name": "low tide",
        "category": "PADS",
        "layers": [{
            "voice": {"type": "Synth", "Attack_Ms": "300 ms", "cutoff": "45%", "sustain": 85.4, "noise": 900, "resonance": null, "wow": 3},
            "level": "80", "transpose": 1.6, "pan": -300,
        }],
        "motion": "Auto Pan",
        "macros": [10, 20, 30, 40, 50, 60],
        "play": {"mono": "yes", "glide_ms": 5000},
        "shape": {"amp": "marshmallow", "midHz": 3},
        "extra": true,
    }))
    .unwrap();
    assert_eq!(
        (p.name.as_str(), p.category, p.motion),
        ("Low tide", Category::Pads, MotionKind::AutoPan)
    );
    let VoiceParams::Synth(s) = p.layers[0].voice else {
        panic!("{p:?}")
    };
    assert_eq!(
        (s.attack_ms, s.cutoff, s.sustain, s.noise),
        (300.0, 0.45, 0.854, 1.0)
    );
    assert_eq!(s.resonance, SynthParams::default().resonance);
    assert_eq!(
        (p.layers[0].level, p.layers[0].transpose, p.layers[0].pan),
        (0.8, 2, -1.0)
    );
    assert_eq!(p.macros, [0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
    assert_eq!((p.play.mono, p.play.glide_ms), (true, 1000.0));
    assert_eq!((p.shape.amp, p.shape.mid_hz), (AmpKind::None, 200.0));
    assert_safe(&p);
}

#[test]
fn gaps_are_filled_with_sense() {
    // Only the essentials.
    let p = read_sound(&json!({"layers": [{"voice": {"type": "organ", "drawbars": 8080000}}]}))
        .unwrap();
    assert_eq!(
        (p.category, p.name.as_str()),
        (Category::Organ, "New Sound")
    );
    let VoiceParams::Organ(o) = p.layers[0].voice else {
        panic!()
    };
    assert_eq!(o.drawbars, [0, 0, 8, 0, 8, 0, 0, 0, 0]);
    // A lone voice, a voice by its nickname, a voice without a name, fields without a voice.
    for sound in [
        json!({"name": "A", "voice": {"type": "piano", "felt": 80}}),
        json!({"name": "A", "layers": {"voice": "grand"}}),
        json!({"name": "A", "layers": [{"voice": {"felt": 80, "shimmer": 20, "decaySecs": 9}}]}),
        json!({"name": "A", "layers": [{"type": "grand", "felt": 80, "level": 70}]}),
    ] {
        let p = read_sound(&sound).unwrap();
        assert!(
            matches!(p.layers[0].voice, VoiceParams::Grand(_)),
            "{sound}"
        );
        assert_eq!(p.category, Category::Keys);
        assert_safe(&p);
    }
    // A second layer that makes no sense does not cost the first.
    let p = read_sound(
        &json!({"layers": [{"voice": {"type": "grand"}}, {"voice": {"type": "theremin"}}]}),
    )
    .unwrap();
    assert_eq!(p.layers.len(), 1);
    // Silence is all the drawbars pushed in.
    let p = read_sound(&json!({"layers": [{"voice": {"type": "organ", "drawbars": "000000000"}}]}))
        .unwrap();
    assert_eq!(
        p.layers[0].voice,
        VoiceParams::Organ(OrganParams::default())
    );
    let e = read_sound(&json!({"layers": [{"voice": {"type": "theremin"}}]})).unwrap_err();
    assert!(
        e.contains("layers[0].voice.type") && e.contains("electric"),
        "{e}"
    );
    for nonsense in [
        json!(null),
        json!({"name": "A"}),
        json!({"layers": []}),
        json!({"layers": 3}),
        json!({"layers": [3]}),
    ] {
        assert!(read_sound(&nonsense).is_err(), "{nonsense}");
    }
}

#[test]
fn knobs_from_0_to_1_are_noticed() {
    let mut sound = upright();
    sound["layers"][0]["level"] = json!(1);
    sound["layers"][0]["voice"] =
        json!({"type": "electric", "bell": 0.4, "bark": 0.9, "felt": 1, "reed": 0});
    sound["macros"] =
        json!({"tone": 0.3, "drive": 0, "motion": 0, "space": 0.5, "echo": 0, "sustain": 1});
    sound["shape"] = json!({"high": -0.5});
    let p = read_sound(&sound).unwrap();
    let VoiceParams::Electric(e) = p.layers[0].voice else {
        panic!()
    };
    assert_eq!(
        (e.bell, e.felt, p.macros[5], p.shape.high, p.layers[0].level),
        (0.4, 1.0, 1.0, -0.5, 1.0)
    );
    // A sound that really has everything at 0 or 1 of 100 is taken at its word.
    let quiet =
        json!({"layers": [{"voice": {"type": "electric", "bell": 1, "bark": 0}, "level": 100}]});
    let VoiceParams::Electric(e) = read_sound(&quiet).unwrap().layers[0].voice else {
        panic!()
    };
    assert_eq!(e.bell, 0.01);
}

#[test]
fn changes_touch_nothing_else() {
    let before = velvet();
    let p = change_sound(&before, &json!({"macros": {"tone": 20}})).unwrap();
    let mut wanted = before.clone();
    wanted.macros[0] = 0.2;
    wanted.id = p.id.clone();
    assert_eq!(p, wanted);
    assert_ne!(p.id, before.id);

    let p = change_sound(
        &before,
        &json!({"layers": [{}, {"level": 10}], "shape": {"amp": "tape"}, "why": "warmer"}),
    )
    .unwrap();
    assert_eq!((&p.layers[0], p.layers[1].level), (&before.layers[0], 0.1));
    assert_eq!(p.layers[1].voice, before.layers[1].voice);
    assert_eq!(p.shape.amp, AmpKind::Tape);

    let p = change_sound(&before, &json!({"layers": [{"voice": {"bell": 5}}]})).unwrap();
    let (VoiceParams::Electric(new), VoiceParams::Electric(old)) =
        (p.layers[0].voice.clone(), before.layers[0].voice.clone())
    else {
        panic!()
    };
    assert_eq!(new, ElectricParams { bell: 0.05, ..old });

    // Another kind of voice starts afresh but keeps its place in the mix.
    let p = change_sound(
        &before,
        &json!({"layers": [{}, {"voice": {"type": "synth", "cutoff": 30}}]}),
    )
    .unwrap();
    assert_eq!(
        p.layers[1].voice,
        VoiceParams::Synth(SynthParams {
            cutoff: 0.3,
            ..Default::default()
        })
    );
    assert_eq!(p.layers[1].level, before.layers[1].level);

    let p = change_sound(&before, &json!({"layers": [{}, {"remove": true}]})).unwrap();
    assert_eq!(p.layers, before.layers[..1]);
    let p = change_sound(
        &p,
        &json!({"layers": [{}, {"voice": {"type": "organ"}, "level": 30}]}),
    )
    .unwrap();
    assert_eq!(p.layers.len(), 2);
}

#[test]
fn useless_changes_are_explained() {
    let error = |change: Value| change_sound(&velvet(), &change).unwrap_err();
    for (change, words) in [
        (
            json!({"macros": {"brightness": 20}}),
            ["brightness", "tone, drive"],
        ),
        (json!({"tone": 20}), ["\"tone\"", "macros"]),
        (
            json!({"shape": {"amp": "fridge"}}),
            ["shape.amp", "suitcase"],
        ),
        (json!({"shape": {"lows": 3}}), ["lows", "midHz"]),
        (
            json!({"macros": {"tone": "bright"}}),
            ["macros.tone", "0 to 100"],
        ),
        (
            json!({"layers": [{"voice": {"cutoff": 3}}]}),
            ["cutoff", "bell"],
        ),
        (json!({"layers": [{}, {}, {}]}), ["at most", "two"]),
        (json!({"motion": "wobble"}), ["motion must be", "autoPan"]),
        (json!({}), ["changes nothing", "absolute"]),
        (json!("darker"), ["object", "tone"]),
    ] {
        let e = error(change);
        assert!(words.iter().all(|w| e.contains(w)), "{e}");
    }
}

#[test]
fn names_follow_the_house_style() {
    let named = |name: &str| {
        let mut p = velvet();
        p.name = name.into();
        sanitize(&mut p);
        p.name
    };
    for (given, wanted) in [
        ("  Low\n Tide ", "Low Tide"),
        ("\"Low Tide\"", "Low Tide"),
        ("low tide", "Low tide"),
        ("", "New Sound"),
        ("***", "New Sound"),
        ("Smoky Rhodes", "Smoky Tines"),
        (
            "A Name That Goes On And On Without Any End In Sight",
            "A Name That Goes On And On",
        ),
        ("\u{590f}\u{591c}", "\u{590f}\u{591c}"),
    ] {
        assert_eq!(named(given), wanted);
    }
}

#[test]
fn ids_are_stable_slugs() {
    let a = read_sound(&upright()).unwrap();
    assert_eq!(a.id, read_sound(&upright()).unwrap().id);
    assert!(
        a.id.starts_with("sawdust-upright-") && a.id.len() == "sawdust-upright-".len() + 4,
        "{}",
        a.id
    );
    let mut b = a.clone();
    b.macros[2] = 0.9;
    assert_ne!(new_id(&b), a.id);
    b.name = "\u{590f}\u{591c}".into();
    assert!(new_id(&b).starts_with("sound-"));
    assert!(rh_dsp::factory_patches().iter().all(|p| p.id != new_id(p)));
}

#[test]
fn replies_are_level_and_named_apart() {
    let mut one = upright();
    one["name"] = json!("Velvet Room");
    let mut two = one.clone();
    two["macros"]["tone"] = json!(90);
    let reply = read_reply(
        &json!({"say": "Two\nof them.", "sounds": [one, two, {"layers": []}]}).to_string(),
    )
    .unwrap();
    assert_eq!(reply.say, "Two of them.");
    let names: Vec<&str> = reply.sounds.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Velvet Room 2", "Velvet Room 3"]);
    let [a, b] = [0, 1].map(|i| listen::hear(&reply.sounds[i]).loudness);
    assert!((a - b).abs() < 1.5, "{a} {b}");

    let silent = json!({"layers": [{"voice": {"type": "grand"}, "level": 0}]}).to_string();
    let e = read_reply(&silent).unwrap_err();
    assert!(
        e.problem.contains("sounds[0]") && e.problem.contains("silent"),
        "{}",
        e.problem
    );
    assert_eq!(e.to_string(), crate::provider::UNREADABLE);
    let nameless = read_reply(&json!({"sounds": [upright()]}).to_string()).unwrap();
    assert_eq!(nameless.say, "Sawdust Upright: Worn piano.");
}

#[test]
fn unknown_recordings_become_modelled_voices() {
    let mut p = velvet();
    p.layers[0].voice = VoiceParams::Sampled(SampledParams {
        instrument: "no-such-thing".into(),
        ..Default::default()
    });
    sanitize(&mut p);
    assert!(!matches!(p.layers[0].voice, VoiceParams::Sampled(_)));
    assert_safe(&p);
}

#[test]
fn sanitize_mends_anything() {
    let mut p = velvet();
    p.gain_db = f32::NAN;
    p.macros = [f32::NAN, f32::INFINITY, -3.0, 7.0, 0.5, f32::NEG_INFINITY];
    p.shape.mid_hz = f32::NAN;
    p.shape.low = -9.0;
    p.play.velocity_curve = 0.0;
    p.layers[0].level = f32::NAN;
    p.layers[0].transpose = -128;
    p.layers.extend(p.layers.clone());
    sanitize(&mut p);
    assert_safe(&p);
    assert_eq!(
        (p.macros[0], p.macros[3], p.gain_db, p.shape.mid_hz),
        (0.5, 1.0, 0.0, 900.0)
    );
    p.layers.clear();
    p.category = Category::Bass;
    sanitize(&mut p);
    assert_safe(&p);
    // A kit cannot share a sound with notes.
    p.layers.push(Layer {
        voice: VoiceParams::Drums(Default::default()),
        level: 1.0,
        transpose: 0,
        pan: 0.0,
    });
    sanitize(&mut p);
    assert_eq!((p.layers.len(), p.category), (1, Category::Drums));
    p.layers[0].voice = VoiceParams::Grand(Default::default());
    sanitize(&mut p);
    assert_eq!(p.category, Category::Keys);
}

/// Small, fast and the same every time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        ((self.0 >> 33) as usize) % sides.max(1)
    }
}

/// Any place in a JSON value, chosen at random.
fn somewhere<'a>(value: &'a mut Value, dice: &mut Dice) -> &'a mut Value {
    let size = match value {
        Value::Object(o) => o.len(),
        Value::Array(a) => a.len(),
        _ => 0,
    };
    if size == 0 || dice.roll(6) == 0 {
        return value;
    }
    let i = dice.roll(size);
    let inner = match value {
        Value::Object(o) => o.values_mut().nth(i),
        Value::Array(a) => a.get_mut(i),
        _ => None,
    };
    somewhere(inner.unwrap(), dice)
}

#[test]
fn mangled_answers_never_do_harm() {
    let strange = [
        json!(null),
        json!(true),
        json!(-1),
        json!(1e308),
        json!(-1e308),
        json!(0.5),
        json!(u64::MAX),
        json!(""),
        json!("NaN"),
        json!("drums"),
        json!("sampled"),
        json!("\u{0}\n\u{202e}"),
        json!([]),
        json!({}),
        json!([[[]]]),
        json!({"type": "synth"}),
        json!("999999999999"),
        json!("x".repeat(5000)),
    ];
    let mut dice = Dice(7);
    let mut good = 0;
    let mut heard = Vec::new();
    for round in 0..6000 {
        let factory = rh_dsp::factory_patches();
        let pick = |dice: &mut Dice| write_sound(&factory[dice.roll(factory.len())]);
        let mut answer = json!({"say": "Hm.", "sounds": [pick(&mut dice), pick(&mut dice)]});
        for _ in 0..1 + dice.roll(5) {
            let with = strange[dice.roll(strange.len())].clone();
            *somewhere(&mut answer, &mut dice) = with;
        }
        let mut text: Vec<char> = answer.to_string().chars().collect();
        // Every second one is damaged as text, too.
        for _ in 0..(round % 2) * (1 + dice.roll(8)) {
            if text.is_empty() {
                break;
            }
            let at = dice.roll(text.len());
            match dice.roll(4) {
                0 => text.truncate(at.max(1)),
                1 => drop(text.remove(at)),
                2 => text.insert(
                    at,
                    ['{', '}', '[', ']', '"', ',', ':', '\\', '-', '9'][dice.roll(10)],
                ),
                _ => text[at] = ['{', '}', '"', ',', 'e', '.', '\u{e9}'][dice.roll(7)],
            }
        }
        let text: String = text.into_iter().collect();
        let Ok(found) = find_answer(&text) else {
            continue;
        };
        for sound in &found.sounds {
            if let Ok(p) = read_sound(sound) {
                assert_safe(&p);
                good += 1;
                if round % 200 == 1 {
                    heard.push(p);
                }
            }
            let _ = change_sound(&factory[0], sound);
        }
    }
    assert!(good > 3000, "only {good} could be read");
    assert!(heard.len() > 10);
    for p in heard {
        let phrase = listen::phrase(&p);
        assert!(
            phrase
                .left
                .iter()
                .chain(&phrase.right)
                .all(|v| v.is_finite() && v.abs() < 50.0),
            "{p:?}"
        );
    }
}
