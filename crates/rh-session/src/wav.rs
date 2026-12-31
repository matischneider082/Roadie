//! 24-bit stereo WAV.

const CHANNELS: u32 = 2;
const BYTES: u32 = 3;
const FULL_SCALE: f32 = 8_388_607.0;
const HEADER: usize = 44;
/// Louder samples do not fit into a file.
pub const LOUDEST: f32 = 1.0;
/// Louder material is turned down to this peak, a third of a decibel below full scale.
pub const CEILING: f32 = 0.965;

/// `samples` are interleaved left and right, nominally -1..=1.
pub fn write(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let peak = samples
        .iter()
        .filter(|s| s.is_finite())
        .fold(0.0f32, |m, s| m.max(s.abs()));
    let gain = if peak > CEILING { CEILING / peak } else { 1.0 };
    let samples = &samples[..samples.len() / 2 * 2];
    let mut out = Vec::new();
    begin(&mut out, samples.len() / 2, sample_rate);
    for sample in samples {
        push(&mut out, sample * gain);
    }
    out
}

/// Size of a file with so many frames.
pub fn file_bytes(frames: usize) -> u64 {
    HEADER as u64 + frames as u64 * u64::from(CHANNELS * BYTES)
}

/// Make room in `out`, which is empty, and write what comes before the first of `frames` frames.
pub fn begin(out: &mut Vec<u8>, frames: usize, sample_rate: u32) {
    let size = frames as u32 * CHANNELS * BYTES;
    out.reserve_exact(HEADER + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((CHANNELS as u16).to_le_bytes());
    out.extend(sample_rate.to_le_bytes());
    out.extend((sample_rate * CHANNELS * BYTES).to_le_bytes());
    out.extend(((CHANNELS * BYTES) as u16).to_le_bytes());
    out.extend((BYTES as u16 * 8).to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
}

/// Write the next sample, left and right in turn. One that is no number becomes silence.
#[inline]
pub fn push(out: &mut Vec<u8>, sample: f32) {
    let sample = if sample.is_finite() { sample } else { 0.0 };
    let value = (sample.clamp(-1.0, 1.0) * FULL_SCALE).round() as i32;
    let [a, b, c, _] = value.to_le_bytes();
    out.extend([a, b, c]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(wav: &[u8], i: usize) -> f32 {
        let at = 44 + i * 3;
        let value = i32::from_le_bytes([0, wav[at], wav[at + 1], wav[at + 2]]) >> 8;
        value as f32 / FULL_SCALE
    }

    #[test]
    fn header_and_samples() {
        let wav = write(&[0.0, 0.5, -0.5, 0.25], 48_000);
        assert_eq!(wav.len(), 44 + 12);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 48_000);
        assert_eq!(
            u32::from_le_bytes(wav[28..32].try_into().unwrap()),
            48_000 * 6
        );
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 12);
        for (i, expected) in [0.0, 0.5, -0.5, 0.25].into_iter().enumerate() {
            assert!((sample(&wav, i) - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn loud_or_broken_audio_does_not_clip() {
        let wav = write(&[2.0, -1.0, f32::NAN, f32::INFINITY], 44_100);
        assert!((sample(&wav, 0) - CEILING).abs() < 1e-5);
        assert!((sample(&wav, 1) + CEILING / 2.0).abs() < 1e-5);
        assert_eq!((sample(&wav, 2), sample(&wav, 3)), (0.0, 0.0));
    }
}
