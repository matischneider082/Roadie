use rh_practice_audio::{analyse, decode, stretch, Audio};
use std::f32::consts::TAU;

fn synthetic(rate: u32, seconds: f32, mut wave: impl FnMut(f32) -> f32) -> Audio {
    Audio {
        samples: (0..(rate as f32 * seconds).round() as usize)
            .map(|i| wave(i as f32 / rate as f32))
            .collect(),
        rate,
    }
}

fn tone(key: u8, time: f32) -> f32 {
    (TAU * 440.0 * 2.0f32.powf((key as f32 - 69.0) / 12.0) * time).sin()
}

fn wav16(rate: u32, channels: u16, data: &[i16]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let size = (data.len() * 2) as u32;
    bytes.extend(b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * u32::from(channels) * 2).to_le_bytes());
    bytes.extend((channels * 2).to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for value in data {
        bytes.extend(value.to_le_bytes());
    }
    bytes
}

#[test]
fn reads_pcm_downmixes_and_retains_the_timeline() {
    let raw = wav16(48_000, 2, &[16_384, 0, 0, 16_384, -32_768, 0, 0, -32_768]);
    let audio = decode(&raw).unwrap();
    assert_eq!(audio.rate, 24_000);
    assert_eq!(audio.samples, [0.25, -0.5]);
    assert!(decode(&raw[..raw.len() - 1]).is_err());

    let raw = wav16(44_100, 1, &vec![4096; 4_410]);
    let audio = decode(&raw).unwrap();
    assert_eq!(audio.samples.len(), 2_400);
    assert!(audio.samples.iter().all(|n| (*n - 0.125).abs() < 0.0001));
    assert!(decode(b"ID3\0this file has no MPEG audio").is_err());
}

#[test]
fn recognises_notes_and_chords_but_leaves_silence_empty() {
    let audio = synthetic(44_100, 2.0, |time| match time {
        t if (0.3..0.75).contains(&t) => 0.4 * tone(57, t) + 0.19 * tone(69, t),
        t if (0.95..1.65).contains(&t) => {
            0.3 * tone(60, t) + 0.27 * tone(64, t) + 0.24 * tone(67, t)
        }
        _ => 0.0,
    });
    let analysis = analyse(&audio);
    let first = analysis.notes.iter().find(|n| n.key == 57).unwrap();
    assert!((first.time - 0.3).abs() < 0.1, "{analysis:?}");
    assert!((first.duration - 0.45).abs() < 0.14, "{analysis:?}");
    assert!(!analysis.notes.iter().any(|n| n.key == 69), "{analysis:?}");
    let chord: Vec<_> = analysis
        .notes
        .iter()
        .filter(|n| n.time < 1.2 && n.time + n.duration > 1.2)
        .map(|n| n.key)
        .collect();
    assert!(
        chord.contains(&60) && chord.contains(&64) && chord.contains(&67),
        "{analysis:?}"
    );
    let silent = analyse(&synthetic(8_000, 1.0, |_| 0.0));
    assert!(silent.notes.is_empty());
    assert_eq!(silent.offset, 0.0);
}

#[test]
fn finds_an_off_grid_beat_and_accepts_rhythm_without_notes() {
    let rate = 32_000;
    let offset = 0.24;
    let beat = 60.0 / 96.0;
    let mut noise = 42u32;
    let audio = synthetic(rate, 8.2, |time| {
        if time < offset {
            return 0.0;
        }
        let position = (time - offset) % beat;
        if position >= 0.018 {
            return 0.0;
        }
        // Distinct broadband impulses rather than pitched percussion.
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((noise >> 16) as f32 / 32_768.0 - 1.0) * (1.0 - position / 0.018)
    });
    let analysis = analyse(&audio);
    assert!((analysis.bpm - 96.0).abs() < 3.0, "{analysis:?}");
    assert!(
        (analysis.offset - f64::from(offset)).abs() < 0.055,
        "{analysis:?}"
    );
    assert!(analysis.notes.is_empty(), "{analysis:?}");
}

#[test]
fn preserves_pitch_when_slowed_or_sped_up() {
    for rate in [16_000, 24_000, 44_100] {
        let audio = synthetic(rate, 1.15, |time| 0.5 * tone(57, time));
        for speed in [0.5, 0.8, 1.1] {
            let output = stretch(&audio, speed);
            let expected = (audio.samples.len() as f64 / f64::from(speed)).round() as usize;
            assert_eq!(output.samples.len(), expected);
            let end = output.samples.len() - rate as usize / 10;
            let start = rate as usize / 10;
            let middle = &output.samples[start..end];
            let cycles = middle
                .windows(2)
                .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
                .count();
            let hz = cycles as f32 * rate as f32 / middle.len() as f32;
            assert!(
                (hz - 220.0).abs() < 4.0,
                "{rate} Hz, speed {speed}: {hz} Hz"
            );
        }
    }
}

#[test]
fn reads_silent_mpeg_frames_without_a_recording() {
    // MPEG-1 Layer III, 128 kb/s at 44.1 kHz, no padding. Zero side information
    // and spectral data produce silent granules without bundling a media file.
    let mut frame = [0u8; 417];
    frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
    let audio = decode(&frame.repeat(6)).unwrap();
    assert_eq!(audio.rate, 24_000);
    assert!(audio.samples.len() > 3_000);
    assert!(audio.samples.iter().all(|x| *x == 0.));
}
