//! The starting points the prompt teaches, built and listened to. When one of them changes in
//! `prompt.rs`, change it here as well.
//!
//! `cargo test -p rh-ai --test recipes -- --nocapture` prints what each one sounds like.

use rh_ai::{listen, listen::Heard, prompt, reply};
use serde_json::{json, Value};

/// Build a sound from its unusual parts, level it and listen.
fn hear(name: &str, category: &str, sound: Value) -> Heard {
    let mut whole = json!({
        "name": name, "blurb": "x", "category": category,
        "shape": {"room": 25, "squash": 20},
        "motion": "none",
        "macros": {"tone": 50, "drive": 0, "motion": 0, "space": 20, "echo": 0, "sustain": 50},
    });
    for (key, value) in sound.as_object().unwrap() {
        match whole.get_mut(key).and_then(Value::as_object_mut) {
            Some(old) => old.extend(value.as_object().unwrap().clone()),
            None => whole[key] = value.clone(),
        }
    }
    let mut patch = reply::read_sound(&whole).unwrap();
    listen::level(&mut patch).unwrap();
    let heard = listen::hear(&patch);
    println!("{name} ({:+.1} dB): {}", patch.gain_db, heard.describe());
    assert!(
        patch.gain_db.abs() < 15.0,
        "{name} needs {} dB",
        patch.gain_db
    );
    assert!(heard.peak_db < 1.0, "{name} peaks at {}", heard.peak_db);
    heard
}

fn one(voice: Value) -> Value {
    json!([{"voice": voice, "level": 100, "transpose": 0, "pan": 0}])
}

#[test]
fn starting_points_sound_as_promised() {
    let felt = hear(
        "Felt piano",
        "keys",
        json!({
            "layers": one(json!({"type": "grand", "felt": 75, "noise": 45, "shimmer": 30, "width": 50, "decaySecs": 11})),
            "shape": {"high": -20}, "macros": {"tone": 45},
        }),
    );
    let grand = hear(
        "Concert grand",
        "keys",
        json!({
            "layers": one(json!({"type": "grand", "felt": 15, "noise": 15, "shimmer": 40, "width": 85, "decaySecs": 15})),
            "macros": {"tone": 62},
        }),
    );
    assert!(felt.brightness_hz < 0.8 * grand.brightness_hz);

    let stage = hear(
        "Stage electric piano",
        "keys",
        json!({
            "layers": one(json!({"type": "electric", "bell": 45, "bark": 50, "offset": 65, "felt": 35, "decaySecs": 10})),
            "shape": {"amp": "suitcase"}, "motion": "autoPan", "macros": {"motion": 40, "drive": 20},
        }),
    );
    let lofi = hear(
        "Lo-fi keys",
        "keys",
        json!({
            "layers": one(json!({"type": "electric", "bell": 25, "bark": 20, "offset": 75, "felt": 70})),
            "shape": {"amp": "tape", "high": -45, "low": -10, "squash": 40}, "motion": "chorus",
            "macros": {"tone": 38, "drive": 20, "motion": 30},
        }),
    );
    assert!(stage.movement_db > 1.0 && lofi.brightness_hz < stage.brightness_hz);

    let mut high = one(
        json!({"type": "electric", "bell": 95, "bark": 0, "offset": 35, "felt": 5, "decaySecs": 4}),
    );
    high[0]["transpose"] = json!(12);
    let music_box = hear(
        "Music box",
        "keys",
        json!({"layers": high, "shape": {"high": 15}, "macros": {"sustain": 40, "space": 35}}),
    );
    assert!(
        music_box.brightness_hz > grand.brightness_hz
            && music_box.decay_secs < stage.decay_secs + 0.5
    );

    let marimba = hear(
        "Marimba",
        "keys",
        json!({
            "layers": one(json!({"type": "electric", "bell": 10, "bark": 0, "offset": 90, "felt": 75, "decaySecs": 1.5})),
            "macros": {"sustain": 35},
        }),
    );
    assert!(marimba.decay_secs < 1.0 && marimba.attack_ms < 25.0);

    let gospel = hear(
        "Gospel organ",
        "organ",
        json!({
            "layers": one(json!({"type": "organ", "drawbars": "888800008", "percussion": 0, "click": 35, "attackMs": 5})),
            "shape": {"amp": "tweed"}, "motion": "rotary", "macros": {"motion": 70, "drive": 30},
        }),
    );
    assert!(gospel.decay_secs > 5.0 && gospel.movement_db > 0.5);

    let nylon = hear(
        "Nylon guitar",
        "guitar",
        json!({
            "layers": one(json!({"type": "plucked", "material": "nylon", "pickPosition": 45, "body": 60, "attack": 20, "decaySecs": 6})),
        }),
    );
    let muted = hear(
        "Muted guitar",
        "guitar",
        json!({
            "layers": one(json!({"type": "plucked", "material": "steel", "pickPosition": 35, "decaySecs": 0.8, "attack": 60})),
            "macros": {"sustain": 20},
        }),
    );
    assert!(muted.decay_secs < 0.6 * nylon.decay_secs);

    let shimmer = hear(
        "Shimmering guitar",
        "guitar",
        json!({
            "layers": [
                {"voice": {"type": "plucked", "material": "steel", "pickPosition": 35, "body": 5, "attack": 45, "decaySecs": 9}, "level": 100},
                {"voice": {"type": "synth", "shape": 30, "spread": 60, "cutoff": 60, "attackMs": 300, "sustain": 80, "releaseMs": 1500}, "level": 25, "transpose": 12},
            ],
            "shape": {"amp": "clean", "squash": 35}, "motion": "chorus",
            "macros": {"motion": 35, "echo": 25, "space": 45},
        }),
    );
    assert!(shimmer.width > 10.0 && shimmer.release_secs > 0.6);

    let bass = |voice: Value| {
        let mut layers = one(voice);
        layers[0]["transpose"] = json!(-12);
        layers
    };
    let finger = hear(
        "Finger bass",
        "bass",
        json!({
            "layers": bass(json!({"type": "plucked", "material": "bassFlat", "pickPosition": 50, "attack": 15, "decaySecs": 5})),
            "shape": {"amp": "bass", "squash": 35, "room": 0}, "macros": {"space": 0},
        }),
    );
    let slap = hear(
        "Slap bass",
        "bass",
        json!({
            "layers": bass(json!({"type": "plucked", "material": "bassRound", "pickPosition": 15, "attack": 95, "decaySecs": 4})),
            "shape": {"squash": 55, "mid": -35, "midHz": 500, "high": 45, "room": 0}, "macros": {"tone": 65, "space": 0},
        }),
    );
    assert!(finger.low_end > 30.0 && slap.brightness_hz > 2.0 * finger.brightness_hz);
    let synth = hear(
        "Synth bass",
        "bass",
        json!({
            "layers": bass(json!({"type": "synth", "shape": 40, "spread": 0, "sub": 40, "cutoff": 34, "envAmount": 30, "attackMs": 4, "sustain": 70, "releaseMs": 180})),
            "shape": {"room": 0}, "macros": {"space": 0}, "play": {"mono": true, "glideMs": 60},
        }),
    );
    assert!(synth.low_end > 60.0 && synth.width < 5.0);

    let sliding = hear(
        "Sliding low bass",
        "bass",
        json!({
            "layers": bass(json!({"type": "synth", "shape": 12, "spread": 0, "sub": 0, "cutoff": 45, "envAmount": 30, "attackMs": 2, "decayMs": 3500, "sustain": 25, "releaseMs": 350, "drop": 60, "dropMs": 45})),
            "shape": {"room": 0}, "macros": {"drive": 35, "space": 0}, "play": {"mono": true, "glideMs": 90},
        }),
    );
    let log = hear(
        "Log drum",
        "bass",
        json!({
            "layers": bass(json!({"type": "synth", "shape": 5, "spread": 0, "sub": 0, "cutoff": 50, "resonance": 20, "envAmount": 35, "attackMs": 1, "decayMs": 700, "sustain": 0, "releaseMs": 180, "drop": 30, "dropMs": 70, "glass": 30, "glassRatio": 1})),
            "shape": {"squash": 40}, "macros": {"space": 10},
        }),
    );
    assert!(sliding.low_end > 60.0 && sliding.attack_ms < 25.0);
    assert!(log.low_end > 30.0 && log.decay_secs < 0.5 * sliding.decay_secs);

    let bells = hear(
        "Digital bell piano",
        "keys",
        json!({
            "layers": one(json!({"type": "synth", "shape": 0, "spread": 25, "sub": 0, "cutoff": 75, "envAmount": 10, "attackMs": 1, "decayMs": 4500, "sustain": 0, "releaseMs": 350, "glass": 55, "glassRatio": 7})),
            "motion": "chorus", "macros": {"motion": 30, "space": 30},
        }),
    );
    assert!(bells.brightness_hz > lofi.brightness_hz && bells.attack_ms < 25.0);
    assert!((1.0..8.0).contains(&bells.decay_secs));

    let pad = hear(
        "Breathy pad",
        "pads",
        json!({
            "layers": one(json!({"type": "synth", "shape": 22, "spread": 55, "sub": 0, "noise": 28, "cutoff": 48, "envAmount": 12, "attackMs": 350, "sustain": 85, "releaseMs": 1600})),
            "motion": "chorus", "macros": {"motion": 25, "space": 55}, "play": {"velocityCurve": 0.6, "expression": 50},
        }),
    );
    let strings = hear(
        "String section",
        "pads",
        json!({
            "layers": one(json!({"type": "synth", "shape": 63, "spread": 72, "sub": 0, "cutoff": 52, "envAmount": 16, "attackMs": 190, "sustain": 85, "releaseMs": 1100, "vibrato": 28})),
            "motion": "chorus", "macros": {"motion": 25, "space": 50},
        }),
    );
    assert!((80.0..700.0).contains(&pad.attack_ms) && strings.attack_ms > 40.0);
    assert!(pad.noise > strings.noise);

    let flute = hear(
        "Flute-like lead",
        "leads",
        json!({
            "layers": one(json!({"type": "synth", "shape": 15, "spread": 0, "sub": 0, "noise": 60, "cutoff": 52, "attackMs": 45, "sustain": 85, "vibrato": 40})),
            "macros": {"echo": 22, "space": 35}, "play": {"mono": true, "glideMs": 60},
        }),
    );
    let singing = hear(
        "Singing lead",
        "leads",
        json!({
            "layers": one(json!({"type": "synth", "shape": 45, "spread": 0, "sub": 0, "cutoff": 44, "envAmount": 25, "attackMs": 12, "sustain": 85, "releaseMs": 300, "vibrato": 30})),
            "macros": {"echo": 22, "space": 35}, "play": {"mono": true, "glideMs": 50, "expression": 60},
        }),
    );
    assert!(flute.noise > singing.noise + 10.0);
}

/// The numbers above are the ones in the prompt.
#[test]
fn starting_points_are_the_ones_taught() {
    let text = prompt::system(prompt::Detail::Full).replace('\n', " ");
    for taught in [
        "grand felt 75, noise 45, shimmer 30, width 50, decaySecs 11",
        "grand felt 15, noise 15, shimmer 40, width 85, decaySecs 15",
        "electric bell 45, bark 50, offset 65, felt 35, decaySecs 10",
        "electric bell 25, bark 20, offset 75, felt 70; amp tape, high -45, low -10",
        "electric bell 95, bark 0, offset 35, felt 5, decaySecs 4, transpose 12",
        "electric bell 10, bark 0, offset 90, felt 75, decaySecs 1.5",
        "organ 888800008, percussion 0, click 35, attackMs 5; amp tweed; rotary, motion 70",
        "plucked nylon, pickPosition 45, body 60, attack 20, decaySecs 6",
        "plucked steel, pickPosition 35, body 5, attack 45, decaySecs 9",
        "plucked bassRound, transpose -12, pickPosition 15, attack 95, decaySecs 4; squash 55, mid -35 at 500, high 45",
        "synth shape 40, spread 0, sub 40, cutoff 34, envAmount 30, attackMs 4, sustain 70, releaseMs 180",
        "synth shape 12, spread 0, sub 0, cutoff 45, envAmount 30, attackMs 2, decayMs 3500, sustain 25, releaseMs 350, drop 60, dropMs 45",
        "synth shape 5, spread 0, sub 0, cutoff 50, resonance 20, envAmount 35, attackMs 1, decayMs 700, sustain 0, releaseMs 180, drop 30, dropMs 70, glass 30, glassRatio 1",
        "synth shape 0, spread 25, sub 0, cutoff 75, envAmount 10, attackMs 1, decayMs 4500, sustain 0, releaseMs 350, glass 55, glassRatio 7",
        "synth shape 22, spread 55, noise 28, cutoff 48, envAmount 12, attackMs 350, sustain 85, releaseMs 1600",
        "synth shape 63, spread 72, cutoff 52, envAmount 16, attackMs 190, sustain 85, releaseMs 1100, vibrato 28",
        "synth shape 45, spread 0, cutoff 44, envAmount 25, attackMs 12, sustain 85, releaseMs 300, vibrato 30",
        "synth shape 15, spread 0, noise 60, cutoff 52, attackMs 45, vibrato 40",
    ] {
        assert!(text.contains(taught), "{taught}");
    }
}
