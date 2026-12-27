//! Offline analysis and pitch-preserving playback preparation for local practice audio.
//! Call these functions away from the real-time audio thread.

mod analysis;
mod decode;
mod stretch;

pub use analysis::{analyse, Analysis, Estimate};
pub use decode::{decode, MAX_FILE_BYTES};
pub use stretch::stretch;

/// Mono PCM in the range -1 to 1.
#[derive(Clone, Debug)]
pub struct Audio {
    pub samples: Vec<f32>,
    pub rate: u32,
}

const MAX_RATE: u32 = 24_000;
const MAX_SECONDS: usize = 7 * 60;

fn sample(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}
