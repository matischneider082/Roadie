use crate::{sample, Audio, MAX_RATE, MAX_SECONDS};
use nanomp3::{Options, SliceReader};

pub const MAX_FILE_BYTES: usize = 96 << 20;

#[derive(Clone, Copy)]
enum Error {
    BigFile,
    LongAudio,
    BadWave,
    BadMp3,
    Format,
    SampleRate,
    Empty,
}

impl Error {
    fn message(self) -> &'static str {
        match self {
            Self::BigFile => "Choose an audio file up to 96 MiB.",
            Self::LongAudio => "Choose a recording up to seven minutes long.",
            Self::BadWave => "Could not read this WAV file. Try an uncompressed PCM or float WAV.",
            Self::BadMp3 => "Could not read this MP3 file.",
            Self::Format => "Choose an MP3 or WAV audio file.",
            Self::SampleRate => "This audio sample rate is unsupported.",
            Self::Empty => "This audio file has no samples.",
        }
    }
}

/// Decode local WAV or MP3 audio, downmixing to mono and capping playback at 24 kHz.
pub fn decode(bytes: &[u8]) -> Result<Audio, String> {
    let result = if bytes.len() > MAX_FILE_BYTES {
        Err(Error::BigFile)
    } else if bytes.starts_with(b"RIFF") {
        wav(bytes)
    } else if nanomp3::detect(bytes) {
        mp3(bytes)
    } else {
        Err(Error::Format)
    };
    result.map_err(|error| error.message().to_owned())
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    let data = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(data))
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let data = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(data))
}

fn wav(bytes: &[u8]) -> Result<Audio, Error> {
    let len = u32_at(bytes, 4).ok_or(Error::BadWave)? as usize;
    let riff = bytes
        .get(8..8usize.saturating_add(len))
        .ok_or(Error::BadWave)?;
    if !riff.starts_with(b"WAVE") {
        return Err(Error::BadWave);
    }

    let mut left = &riff[4..];
    let mut format = None;
    let mut data = None;
    while left.len() >= 8 {
        let len = u32_at(left, 4).ok_or(Error::BadWave)? as usize;
        let payload = left
            .get(8..8usize.saturating_add(len))
            .ok_or(Error::BadWave)?;
        match &left[..4] {
            b"fmt " if format.is_none() => format = Some(payload),
            b"data" if data.is_none() => data = Some(payload),
            _ => {}
        }
        if format.is_some() && data.is_some() {
            break;
        }
        left = left.get(8 + len + len % 2..).ok_or(Error::BadWave)?;
    }

    let format = format.ok_or(Error::BadWave)?;
    let mut codec = u16_at(format, 0).ok_or(Error::BadWave)?;
    let channels = u16_at(format, 2).ok_or(Error::BadWave)? as usize;
    let rate = u32_at(format, 4).ok_or(Error::BadWave)?;
    let stride = u16_at(format, 12).ok_or(Error::BadWave)? as usize;
    let bits = u16_at(format, 14).ok_or(Error::BadWave)?;
    if codec == 0xfffe {
        // WAVE_FORMAT_EXTENSIBLE with the standard PCM / IEEE float subformat GUID.
        let guid_tail = [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71];
        if format.get(26..40) != Some(guid_tail.as_slice()) {
            return Err(Error::BadWave);
        }
        codec = u16_at(format, 24).ok_or(Error::BadWave)?;
    }

    let width = (bits / 8) as usize;
    if !(1..=8).contains(&channels) || stride != channels * width {
        return Err(Error::BadWave);
    }
    let read: fn(&[u8]) -> f32 = match (codec, bits) {
        (1, 8) => |x| (f32::from(x[0]) - 128.0) / 128.0,
        (1, 16) => |x| f32::from(i16::from_le_bytes([x[0], x[1]])) / 32_768.0,
        (1, 24) => |x| i32::from_le_bytes([0, x[0], x[1], x[2]]) as f32 / 2_147_483_648.0,
        (1, 32) => |x| i32::from_le_bytes(x.try_into().unwrap()) as f32 / 2_147_483_648.0,
        (3, 32) => |x| sample(f32::from_le_bytes(x.try_into().unwrap())),
        (3, 64) => |x| sample(f64::from_le_bytes(x.try_into().unwrap()) as f32),
        _ => return Err(Error::BadWave),
    };

    let data = data.ok_or(Error::BadWave)?;
    if data.len() % stride != 0 {
        return Err(Error::BadWave);
    }
    let mut mono = Mono::new(rate, Some(data.len() / stride))?;
    for frame in data.chunks_exact(stride) {
        let sum = frame.chunks_exact(width).map(read).sum::<f32>();
        mono.push(sum / channels as f32)?;
    }
    mono.finish()
}

fn mp3(bytes: &[u8]) -> Result<Audio, Error> {
    let mut reader = SliceReader::<f32>::with_options(bytes, Options::default().skip_scan(true));
    let channels = reader.channels().ok_or(Error::BadMp3)?.num() as usize;
    let expected = reader
        .total_samples()
        .map(|len| len.min(usize::MAX as u64) as usize);
    let mut mono = Mono::new(reader.sample_rate(), expected)?;
    while let Some(data) = reader.read_frame().map_err(|_| Error::BadMp3)? {
        for frame in data.chunks_exact(channels) {
            let sum = frame.iter().copied().map(sample).sum::<f32>();
            mono.push(sum / channels as f32)?;
        }
    }
    mono.finish()
}

/// Average the part of each input frame belonging to an output frame. Keeps fractional phase
/// across calls, so a chunk boundary never changes the number or position of decoded samples.
struct Mono {
    audio: Audio,
    input_rate: u32,
    max_frames: usize,
    frames: usize,
    remaining: u32,
    sum: f64,
}

impl Mono {
    fn new(input_rate: u32, expected: Option<usize>) -> Result<Self, Error> {
        if !(8_000..=192_000).contains(&input_rate) {
            return Err(Error::SampleRate);
        }
        let rate = input_rate.min(MAX_RATE);
        let max_frames = input_rate as usize * MAX_SECONDS;
        let capacity = match expected {
            Some(frames) if frames > max_frames => return Err(Error::LongAudio),
            Some(frames) => {
                (frames as u64 * u64::from(rate)).div_ceil(u64::from(input_rate)) as usize
            }
            None => 0,
        };
        Ok(Self {
            audio: Audio {
                samples: Vec::with_capacity(capacity),
                rate,
            },
            input_rate,
            max_frames,
            frames: 0,
            remaining: input_rate,
            sum: 0.0,
        })
    }

    fn push(&mut self, value: f32) -> Result<(), Error> {
        if self.frames == self.max_frames {
            return Err(Error::LongAudio);
        }
        self.frames += 1;
        let value = f64::from(value);
        let weight = self.audio.rate.min(self.remaining);
        self.sum += value * f64::from(weight);
        self.remaining -= weight;
        if self.remaining == 0 {
            self.audio
                .samples
                .push((self.sum / f64::from(self.input_rate)) as f32);
            let tail = self.audio.rate - weight;
            self.remaining = self.input_rate - tail;
            self.sum = value * f64::from(tail);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Audio, Error> {
        if self.remaining < self.input_rate {
            let weight = self.input_rate - self.remaining;
            self.audio
                .samples
                .push((self.sum / f64::from(weight)) as f32);
        }
        if self.audio.samples.is_empty() {
            return Err(Error::Empty);
        }
        Ok(self.audio)
    }
}
