//! What pianos and electric pianos ask of the tool, tried on made-up recordings.

use rh_dsp::samples::{Part, Zone};
use rh_pack::{
    audio::{write_wav, Audio},
    build::{self, Built},
};
use std::{f64::consts::TAU, fs, path::PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rh-pack-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, audio: &Audio) {
        write_wav(&self.0.join(name), audio).unwrap();
    }
    fn build(&self, more: &str) -> Built {
        let recipe = r#"{ "id": "keys", "name": "Keys", "category": "keys", "blurb": "For tests.",
            "author": "Nobody", "licence": "CC0", "home": "https://example.org", "sources": [],
            "maps": [{ "files": "(?<key>\\d+)_(?<layer>soft|hard)", "layers": ["soft", "hard"] }]
            MORE }"#;
        let recipe = serde_json::from_str(&recipe.replace("MORE", more)).unwrap();
        build::build(&recipe, &self.0, &|_| {}).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A note that falls by `fall` dB per second, with hiss at `hiss`; the right side is `right` times the left.
fn note(key: f64, level: f64, fall: f64, secs: f64, hiss: f64, right: f64) -> Audio {
    let rate = 44_100.0;
    let hz = 440.0 * ((key - 69.0) / 12.0).exp2();
    let mut seed = key as u32 | 1;
    let left: Vec<f64> = (0..(secs * rate) as usize)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let t = i as f64 / rate;
            let wave: f64 = (1..=6)
                .map(|h| h as f64)
                .map(|h| h.powi(-2) * (TAU * hz * h * t).sin())
                .sum();
            level * wave * 10f64.powf(-fall * t / 20.0)
                + hiss * ((seed >> 8) as f64 / 8_388_608.0 - 1.0)
        })
        .collect();
    let side = |by: f64| left.iter().map(|x| (x * by) as f32).collect();
    let sides = if right == 1.0 {
        vec![side(1.0)]
    } else {
        vec![side(1.0), side(right)]
    };
    Audio {
        rate: rate as f32,
        sides,
    }
}

fn played(zones: &[Zone], key: u8) -> usize {
    let fits = |z: &&Zone| z.part == Part::Note && (z.keys[0]..=z.keys[1]).contains(&key);
    zones.iter().filter(fits).count()
}

#[test]
fn a_layer_that_stops_early_leaves_the_high_keys_alone() {
    let folder = Folder::new("early");
    for key in [48, 54, 60, 66, 72, 78] {
        let soft = note(key as f64, 0.1, 12.0, 2.0, 0.0, 1.0);
        folder.write(&format!("{key}_soft.wav"), &soft);
        if key <= 60 {
            let hard = note(key as f64, 0.5, 12.0, 2.0, 0.0, 1.0);
            folder.write(&format!("{key}_hard.wav"), &hard);
        }
    }
    let zones = folder.build("").set.zones;
    for key in 0..128u8 {
        // Both layers change hands between the same two keys.
        assert_eq!(played(&zones, key), if key <= 62 { 2 } else { 1 }, "{key}");
    }
    let zones = folder
        .build(r#", "leaveOut": ["54_soft", "78_"]"#)
        .set
        .zones;
    assert_eq!(zones.len(), 7);
    assert_eq!(played(&zones, 54), 2, "its neighbours take over");
}

#[test]
fn a_recording_that_was_cut_off_rings_on() {
    let folder = Folder::new("cut");
    for key in [57, 61, 65] {
        folder.write(
            &format!("{key}_soft.wav"),
            &note(key as f64, 0.5, 9.0, 1.2, 0.0, 1.0),
        );
        folder.write(
            &format!("{key}_hard.wav"),
            &note(key as f64, 0.5, 30.0, 2.5, 0.0, 1.0),
        );
    }
    let zones = folder.build("").set.zones;
    let (rung_out, cut): (Vec<_>, Vec<_>) = zones.iter().partition(|z| z.vels[1] == 127);
    assert!(cut
        .iter()
        .all(|z| z.looped.is_some() && (z.fall - 9.0).abs() < 1.5));
    assert!(rung_out.iter().all(|z| z.looped.is_none()));
}

#[test]
fn quiet_recordings_take_less_room_and_stay_clean() {
    let folder = Folder::new("quiet");
    for key in [57, 61, 65] {
        for layer in ["soft", "hard"] {
            let audio = note(key as f64, 0.02, 12.0, 4.0, 1e-4, 1.0);
            folder.write(&format!("{key}_{layer}.wav"), &audio);
        }
    }
    let full = folder.build("");
    let small = folder.build(r#", "sound": { "saveBits": true }"#);
    let (before, after) = (full.pack.len(), small.pack.len());
    assert!(10 * after < 9 * before, "{before} to {after} bytes");
    for (a, b) in full.set.zones.iter().zip(&small.set.zones) {
        let real = |z: &Zone| -> Vec<f32> {
            let level = z.gain / 32_768.0;
            z.frames.iter().map(|x| *x as f32 * level).collect()
        };
        let (a, b) = (real(a), real(b));
        let off: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).collect();
        let below = rh_pack::db(rh_lab::rms(&off)) - rh_pack::db(rh_lab::peak(&a));
        assert!(below < -58.0, "rounding is {below} dB below the note");
    }
}

#[test]
fn a_humming_room_is_taken_out_from_under_the_notes() {
    let folder = Folder::new("hum");
    for key in [69, 73, 77] {
        for layer in ["soft", "hard"] {
            let mut audio = note(key as f64, 0.3, 6.0, 3.0, 0.0, 1.0);
            let rate = audio.rate as f64;
            for (i, x) in audio.sides[0].iter_mut().enumerate() {
                *x += (0.02 * (TAU * 50.0 * i as f64 / rate).sin()) as f32;
            }
            folder.write(&format!("{key}_{layer}.wav"), &audio);
        }
    }
    let hum = |zones: &[Zone]| -> f32 {
        let hum = |z: &Zone| {
            // After the attack, which keeps its thump.
            let x = z.frames[z.sample_rate as usize..].iter();
            let (mut re, mut im, mut count) = (0.0, 0.0, 0.0);
            for (i, x) in x.enumerate() {
                let turn = TAU * 50.0 * i as f64 / z.sample_rate as f64;
                re += *x as f64 * turn.cos();
                im += *x as f64 * turn.sin();
                count += 1.0;
            }
            let level = 2.0 * (re * re + im * im).sqrt() / count / 32_768.0;
            rh_pack::db(level as f32 * z.gain)
        };
        zones.iter().map(hum).fold(f32::MIN, f32::max)
    };
    let before = hum(&folder.build("").set.zones);
    let after = hum(&folder
        .build(r#", "sound": { "quietBelow": true }"#)
        .set
        .zones);
    assert!(after < before - 30.0, "{before} to {after} dB");
}

#[test]
fn sides_and_single_recordings_can_be_put_right() {
    let folder = Folder::new("sides");
    for key in [57, 61, 65] {
        for layer in ["soft", "hard"] {
            let audio = note(key as f64, 0.3, 12.0, 2.0, 0.0, -0.25);
            folder.write(&format!("{key}_{layer}.wav"), &audio);
        }
    }
    let zones = folder.build(r#", "sound": { "balance": 1 }"#).set.zones;
    for zone in &zones {
        let sides: Vec<&[i16]> = zone.sides().collect();
        let near = |(l, r): (&i16, &i16)| (*l as i32 - *r as i32).abs() < 40;
        assert!(sides[0].iter().zip(sides[1]).all(near));
    }
    let plain = folder.build("").set.zones;
    let skipped = folder
        .build(r#", "fixes": [{ "files": "57_soft", "skipMs": 500, "gainDb": 3 }]"#)
        .set
        .zones;
    let of = |zones: &[Zone]| zones.iter().map(Zone::len).collect::<Vec<_>>();
    let (a, b) = (of(&plain), of(&skipped));
    let changed: Vec<usize> = (0..a.len()).filter(|i| a[*i] != b[*i]).collect();
    assert_eq!(changed.len(), 1, "only one file is touched");
}
