//! Reading sound files and changing sample rates. Quality before speed: this runs once.

use crate::Result;
use std::{f64::consts::PI, path::Path};

/// A recording in memory: one or more sides of equal length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Audio {
    pub rate: f32,
    pub sides: Vec<Vec<f32>>,
}

impl Audio {
    pub fn len(&self) -> usize {
        self.sides.first().map_or(0, Vec::len)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn secs(&self) -> f32 {
        self.len() as f32 / self.rate
    }
    /// Sides added up, for measuring.
    pub fn mono(&self) -> Vec<f32> {
        let share = 1.0 / self.sides.len().max(1) as f32;
        (0..self.len())
            .map(|i| self.sides.iter().map(|s| s[i]).sum::<f32>() * share)
            .collect()
    }

    /// Read a file; its contents say what kind it is.
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let audio = match bytes.get(..4) {
            Some(b"RIFF") => wav(bytes),
            Some(b"FORM") => aiff(bytes),
            Some(b"fLaC") => flac(bytes),
            Some(b"OggS") => ogg(bytes),
            _ => Err("this kind of sound file is not supported".into()),
        }?;
        if audio.is_empty() || audio.sides.iter().any(|s| s.iter().any(|x| !x.is_finite())) {
            return Err("there is no sound in it".into());
        }
        Ok(audio)
    }

    /// At another sample rate. Everything above the new limit is removed first.
    pub fn at_rate(&self, rate: f32) -> Self {
        if (rate - self.rate).abs() < 0.5 {
            return self.clone();
        }
        let step = self.rate as f64 / rate as f64;
        let count = (self.len() as f64 / step) as usize;
        let sides = self
            .sides
            .iter()
            .map(|s| resample(s, step, count))
            .collect();
        Self { rate, sides }
    }
}

/// Reads `side` every `step` samples through a windowed sinc of 64 zero crossings.
fn resample(side: &[f32], step: f64, count: usize) -> Vec<f32> {
    // The top 4 % of the band is given up for a clean cut.
    let edge = 0.48 / step.max(1.0);
    let reach = 32.0 / (2.0 * edge);
    (0..count)
        .map(|i| {
            let at = i as f64 * step;
            let (first, last) = ((at - reach).ceil() as i64, (at + reach).floor() as i64);
            let (mut sum, mut weight) = (0.0, 0.0);
            for j in first..=last {
                let t = j as f64 - at;
                let angle = 2.0 * PI * edge * t;
                let sinc = if angle.abs() < 1e-9 {
                    1.0
                } else {
                    angle.sin() / angle
                };
                let window = 0.5 + 0.5 * (PI * t / reach).cos();
                let tap = sinc * window * window;
                weight += tap;
                sum += tap * side.get(j as usize).copied().unwrap_or(0.0) as f64;
            }
            (sum / weight) as f32
        })
        .collect()
}

/// Walks through the chunks of a RIFF or AIFF file.
struct Chunks<'a> {
    rest: &'a [u8],
    big_endian: bool,
}

impl<'a> Iterator for Chunks<'a> {
    type Item = (&'a [u8], &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let size = self.rest.get(4..8)?.try_into().ok()?;
        let size = if self.big_endian {
            u32::from_be_bytes(size)
        } else {
            u32::from_le_bytes(size)
        };
        let (name, body) = (&self.rest[..4], &self.rest[8..]);
        // Files cut short by a crashed recorder, or written as a stream, claim more than they have.
        let size = (size as usize).min(body.len());
        self.rest = body.get(size + (size & 1)..).unwrap_or(&[]);
        Some((name, &body[..size]))
    }
}

/// How samples are written down.
#[derive(Clone, Copy)]
struct Samples {
    bits: usize,
    float: bool,
    big_endian: bool,
}

impl Samples {
    fn read(self, data: &[u8], channels: usize, rate: f32) -> Result<Audio> {
        let bytes = self.bits.div_ceil(8);
        if channels == 0 || rate <= 0.0 || !(1..=8).contains(&bytes) {
            return Err("the file does not say what it holds".into());
        }
        let count = data.len() / (bytes * channels);
        let sample = |at: usize| {
            let raw = &data[at..at + bytes];
            let mut word = [0u8; 8];
            for (i, byte) in raw.iter().enumerate() {
                // Left-aligned, so that every width reads the same.
                let place = if self.big_endian { i } else { bytes - 1 - i };
                word[place] = *byte;
            }
            let bits = u64::from_be_bytes(word);
            match (self.float, bytes) {
                (true, 4) => f32::from_bits((bits >> 32) as u32),
                (true, _) => f64::from_bits(bits) as f32,
                // 8-bit WAV counts from 0, everything else around 0.
                (false, 1) if !self.big_endian => (raw[0] as f32 - 128.0) / 128.0,
                _ => (bits as i64 as f64 / (1u64 << 63) as f64) as f32,
            }
        };
        let side = |c: usize| {
            (0..count)
                .map(|i| sample((i * channels + c) * bytes))
                .collect()
        };
        Ok(Audio {
            rate,
            sides: (0..channels.min(2)).map(side).collect(),
        })
    }
}

fn wav(bytes: &[u8]) -> Result<Audio> {
    let chunks = Chunks {
        rest: bytes.get(12..).unwrap_or(&[]),
        big_endian: false,
    };
    let mut format = None;
    for (name, body) in chunks {
        let half = |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?));
        if name == b"fmt " {
            let word = || Some(u32::from_le_bytes(body.get(4..8)?.try_into().ok()?));
            let kind = match half(0) {
                // "Extensible": the real kind is further on.
                Some(0xFFFE) => half(24),
                kind => kind,
            };
            let float = match kind {
                Some(1) => false,
                Some(3) => true,
                _ => return Err("this kind of WAV file is not supported".into()),
            };
            let (channels, rate, bits) = (half(2), word(), half(14));
            let (Some(channels), Some(rate), Some(bits)) = (channels, rate, bits) else {
                return Err("the WAV file is damaged".into());
            };
            let samples = Samples {
                bits: bits as usize,
                float,
                big_endian: false,
            };
            format = Some((samples, channels as usize, rate as f32));
        } else if name == b"data" {
            let (samples, channels, rate) = format.ok_or("the WAV file is damaged")?;
            return samples.read(body, channels, rate);
        }
    }
    Err("the WAV file is damaged".into())
}

fn aiff(bytes: &[u8]) -> Result<Audio> {
    let compressed = match bytes.get(8..12) {
        Some(b"AIFF") => false,
        Some(b"AIFC") => true,
        _ => return Err("this kind of AIFF file is not supported".into()),
    };
    let chunks = || Chunks {
        rest: bytes.get(12..).unwrap_or(&[]),
        big_endian: true,
    };
    let damaged = "the AIFF file is damaged";
    let find = |wanted: &[u8]| chunks().find(|(name, _)| *name == wanted).map(|c| c.1);
    let about = find(b"COMM").filter(|c| c.len() >= 18).ok_or(damaged)?;
    let sound = find(b"SSND").filter(|c| c.len() >= 8).ok_or(damaged)?;
    let half = |at: usize| u16::from_be_bytes([about[at], about[at + 1]]);
    // The sample rate is an 80-bit number: a sign and exponent, then the digits.
    let digits = u64::from_be_bytes(about[10..18].try_into().map_err(|_| damaged)?);
    let rate = digits as f64 * ((half(8) & 0x7FFF) as f64 - 16383.0 - 63.0).exp2();
    let (float, big_endian) = match about.get(18..22).filter(|_| compressed) {
        None | Some(b"NONE") | Some(b"twos") => (false, true),
        Some(b"sowt") => (false, false),
        Some(b"fl32") | Some(b"FL32") | Some(b"fl64") | Some(b"FL64") => (true, true),
        Some(_) => return Err("this kind of AIFF file is not supported".into()),
    };
    let samples = Samples {
        bits: half(6) as usize,
        float,
        big_endian,
    };
    let offset = u32::from_be_bytes([sound[0], sound[1], sound[2], sound[3]]) as usize;
    let data = sound.get(8 + offset..).ok_or(damaged)?;
    samples.read(data, half(0) as usize, rate as f32)
}

fn flac(bytes: &[u8]) -> Result<Audio> {
    let mut reader = claxon::FlacReader::new(bytes).map_err(|e| e.to_string())?;
    let about = reader.streaminfo();
    let scale = 1.0 / (1u64 << (about.bits_per_sample - 1)) as f32;
    let mut sides = vec![vec![]; about.channels.min(2) as usize];
    let mut blocks = reader.blocks();
    let mut buffer = vec![];
    while let Some(block) = blocks.read_next_or_eof(buffer).map_err(|e| e.to_string())? {
        for (c, side) in sides.iter_mut().enumerate() {
            side.extend(block.channel(c as u32).iter().map(|x| *x as f32 * scale));
        }
        buffer = block.into_buffer();
    }
    Ok(Audio {
        rate: about.sample_rate as f32,
        sides,
    })
}

fn ogg(bytes: &[u8]) -> Result<Audio> {
    let mut reader = lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(bytes))
        .map_err(|e| e.to_string())?;
    let channels = reader.ident_hdr.audio_channels as usize;
    let mut sides = vec![vec![]; channels.min(2)];
    while let Some(packet) = reader
        .read_dec_packet_generic::<Vec<Vec<f32>>>()
        .map_err(|e| e.to_string())?
    {
        for (side, part) in sides.iter_mut().zip(packet) {
            side.extend(part);
        }
    }
    Ok(Audio {
        rate: reader.ident_hdr.audio_sample_rate as f32,
        sides,
    })
}

/// 24-bit WAV, for listening to intermediate results and for tests.
pub fn write_wav(path: &Path, audio: &Audio) -> Result<()> {
    let channels = audio.sides.len();
    let bytes = audio.len() * channels * 3;
    let mut out = Vec::with_capacity(44 + bytes);
    out.extend(b"RIFF");
    out.extend((36 + bytes as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((channels as u16).to_le_bytes());
    out.extend((audio.rate as u32).to_le_bytes());
    out.extend((audio.rate as u32 * channels as u32 * 3).to_le_bytes());
    out.extend((channels as u16 * 3).to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend(b"data");
    out.extend((bytes as u32).to_le_bytes());
    for i in 0..audio.len() {
        for side in &audio.sides {
            let sample = (side[i].clamp(-1.0, 1.0) * 8_388_607.0) as i32;
            out.extend(&sample.to_le_bytes()[..3]);
        }
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f32, hz: f32, secs: f32) -> Audio {
        let wave = |phase: f32| {
            (0..(rate * secs) as usize)
                .map(|i| {
                    let turns = hz as f64 * i as f64 / rate as f64;
                    0.5 * (2.0 * PI * turns + phase as f64).sin() as f32
                })
                .collect()
        };
        Audio {
            rate,
            sides: vec![wave(0.0), wave(1.0)],
        }
    }
    fn close(a: &Audio, b: &Audio, by: f32) {
        assert_eq!(
            (a.rate, a.len(), a.sides.len()),
            (b.rate, b.len(), b.sides.len())
        );
        for (a, b) in a.sides.iter().flatten().zip(b.sides.iter().flatten()) {
            assert!((a - b).abs() < by, "{a} {b}");
        }
    }

    #[test]
    fn reads_wav_of_every_width() {
        let audio = tone(44_100.0, 440.0, 0.01);
        for (bits, kind) in [(8u16, 1u16), (16, 1), (24, 1), (32, 1), (32, 3), (64, 3)] {
            let mut data = vec![];
            for i in 0..audio.len() {
                for side in &audio.sides {
                    let x = side[i];
                    match (bits, kind) {
                        (8, _) => data.push((x * 127.0 + 128.0) as u8),
                        (16, _) => data.extend(((x * 32767.0) as i16).to_le_bytes()),
                        (24, _) => data.extend(&((x * 8_388_607.0) as i32).to_le_bytes()[..3]),
                        (32, 1) => data.extend(((x as f64 * 2_147_483_647.0) as i32).to_le_bytes()),
                        (32, _) => data.extend(x.to_le_bytes()),
                        _ => data.extend((x as f64).to_le_bytes()),
                    }
                }
            }
            let mut file = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
            file.extend(kind.to_le_bytes());
            file.extend(2u16.to_le_bytes());
            file.extend(44_100u32.to_le_bytes());
            file.extend([0; 6]);
            file.extend(bits.to_le_bytes());
            file.extend(b"data");
            // Some recorders never fill in the length.
            file.extend(u32::MAX.to_le_bytes());
            file.extend(data);
            close(
                &Audio::decode(&file).unwrap(),
                &audio,
                if bits == 8 { 0.02 } else { 1e-4 },
            );
        }
    }

    #[test]
    fn reads_aiff() {
        let audio = tone(44_100.0, 440.0, 0.01);
        let mut file = b"FORM\0\0\0\0AIFFCOMM\0\0\0\x12\0\x02".to_vec();
        file.extend((audio.len() as u32).to_be_bytes());
        file.extend([0, 16]);
        // 44100 as an 80-bit number.
        file.extend([0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
        file.extend(b"SSND");
        file.extend((8 + audio.len() as u32 * 4).to_be_bytes());
        file.extend([0; 8]);
        for i in 0..audio.len() {
            for side in &audio.sides {
                file.extend(((side[i] * 32767.0) as i16).to_be_bytes());
            }
        }
        close(&Audio::decode(&file).unwrap(), &audio, 1e-4);
    }

    #[test]
    fn resampling_keeps_the_sound_and_drops_what_no_longer_fits() {
        let (high, low) = (tone(96_000.0, 1_000.0, 0.2), tone(44_100.0, 1_000.0, 0.2));
        let made = high.at_rate(44_100.0);
        for i in 2_000..6_000 {
            assert!((made.sides[1][i] - low.sides[1][i]).abs() < 2e-3);
        }
        let gone = tone(96_000.0, 30_000.0, 0.2).at_rate(44_100.0);
        let left = rh_lab::peak(&gone.sides[0][1_000..8_000]);
        assert!(crate::db(left) < -80.0, "{}", crate::db(left));
    }

    #[test]
    fn nonsense_is_refused() {
        for file in [
            &b""[..],
            b"RIFF",
            b"RIFF\0\0\0\0WAVE",
            b"fLaC\0\0",
            b"OggSxxxx",
            b"FORM\0\0\0\0AIFF",
            b"MThd",
        ] {
            assert!(Audio::decode(file).is_err());
        }
    }
}
