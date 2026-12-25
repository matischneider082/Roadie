//! Writes the small pack that other crates and the web app test with. Run it after changing the
//! pack format:
//!
//! `cargo test -p rh-pack --test fixture -- --ignored`

use rh_pack::{
    audio::{write_wav, Audio},
    build,
};
use std::{f64::consts::TAU, fs, path::Path};

#[test]
#[ignore = "writes a file"]
fn write_the_tiny_pack() {
    let folder = std::env::temp_dir().join(format!("rh-pack-tiny-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    for (key, hz) in [(57, 220.0), (69, 440.0)] {
        let side = |turn: f64| -> Vec<f32> {
            (0..12_000)
                .map(|i| i as f64 / 24_000.0)
                .map(|t| (0.5 * (TAU * hz * t + turn).sin() * (-6.0 * t).exp()) as f32)
                .collect()
        };
        let audio = Audio {
            rate: 24_000.0,
            sides: vec![side(0.0), side(0.3)],
        };
        write_wav(&folder.join(format!("{key}.wav")), &audio).unwrap();
    }
    let recipe = serde_json::from_str(
        r#"{ "id": "tiny", "name": "Tiny", "category": "keys", "blurb": "Two notes, for tests.",
             "author": "Nobody", "licence": "CC0", "home": "https://example.org", "sources": [],
             "maps": [{ "files": "(?<key>\\d+)\\.wav" }] }"#,
    )
    .unwrap();
    let built = build::build(&recipe, &folder, &|_| {});
    fs::remove_dir_all(&folder).unwrap();
    let to = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rh-dsp/tests/data/tiny.rhpack");
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::write(to, built.unwrap().pack).unwrap();
}
