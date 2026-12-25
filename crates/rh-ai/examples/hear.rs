//! Listen to the factory sounds: `cargo run -p rh-ai --example hear --release [picture-folder]`.

use rh_ai::listen;
use std::time::Instant;

fn main() {
    let folder = std::env::args().nth(1);
    println!("{:<22} {:>6} {:>6} {:>6} {:>5} {:>5} {:>6} {:>6} {:>4} {:>4} {:>4} {:>4} {:>9} {:>5}  bands", "", "LUFS", "peak", "atk ms", "decay", "rel", "bright", "late", "warm", "low", "nois", "wide", "movement", "dyn");
    for patch in rh_dsp::factory_patches() {
        let start = Instant::now();
        let phrase = listen::phrase(patch);
        let played = start.elapsed();
        let h = listen::measure(&phrase);
        println!(
            "{:<22} {:>6.1} {:>6.1} {:>6.0} {:>5.1} {:>5.2} {:>6.0} {:>6.0} {:>4.0} {:>4.0} {:>4.0} {:>4.0} {:>4.1}@{:<4.1} {:>5.1}  {:?} {:?}+{:?}",
            patch.id, h.loudness, h.peak_db, h.attack_ms, h.decay_secs, h.release_secs, h.brightness_hz,
            h.late_brightness_hz, h.warmth, h.low_end, h.noise, h.width, h.movement_db, h.movement_hz,
            h.dynamics_db, h.bands, played, start.elapsed() - played,
        );
        println!("    {}", h.describe());
        if let Some(folder) = &folder {
            std::fs::write(
                format!("{folder}/{}.png", patch.id),
                listen::spectrogram(&phrase),
            )
            .unwrap();
        }
    }
}
