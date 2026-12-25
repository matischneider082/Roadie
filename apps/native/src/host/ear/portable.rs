//! Microphones on macOS and Linux, through `cpal`.
//!
//! The system hands over sound on a thread of its own, which only puts it into a ring. The listening thread
//! takes it from there. Nobody tells us here when a microphone is plugged in, so the list is looked at every
//! few seconds while the tuner is open.

use super::{Control, Input, Inputs, Listener, Mix, Trouble, Wish, STALLED};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    BufferSize, DeviceId, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig,
    SupportedBufferSize,
};
use rtrb::{Consumer, RingBuffer};
use std::{
    str::FromStr,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

/// Read at once, and room for this many of them.
const CHUNK: usize = 1024;
const ROOM: usize = 64;
/// How often to look whether something was plugged in.
const LOOK: Duration = Duration::from_secs(3);
const OPENING: Duration = Duration::from_secs(3);
/// Frames to ask for at a time when somebody plays through the input, about 3 ms.
const QUICK: u32 = 128;

/// Opens nothing.
pub(super) fn inputs() -> Vec<Input> {
    cpal::host_from_id(cpal::ALL_HOSTS[0]).map_or_else(|_| vec![], |host| list(&host))
}

/// The listening thread.
pub(super) fn run(listener: &mut Listener) {
    let host = match cpal::host_from_id(cpal::ALL_HOSTS[0]) {
        Ok(host) => host,
        Err(e) => return listener.report(super::Report::Failed(Trouble::from(&e))),
    };
    let control = listener.control.clone();
    listener.keep_listening(&Devices { host, control });
}

impl From<&cpal::Error> for Trouble {
    fn from(e: &cpal::Error) -> Self {
        match e.kind() {
            ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => Self::Gone,
            ErrorKind::DeviceBusy => Self::Busy,
            ErrorKind::PermissionDenied => Self::Blocked,
            ErrorKind::HostUnavailable => Self::NoService,
            ErrorKind::UnsupportedConfig => Self::Other(1),
            ErrorKind::UnsupportedOperation => Self::Other(2),
            _ => Self::Other(3),
        }
    }
}

struct Devices {
    host: cpal::Host,
    control: Arc<Control>,
}

impl Inputs for Devices {
    type Stream = Stream;

    fn list(&self) -> Vec<Input> {
        list(&self.host)
    }

    fn open(&self, wish: &Wish) -> Result<(Stream, Input), Trouble> {
        let wanted = wish.input.as_deref();
        if forbidden() {
            return Err(Trouble::Blocked);
        }
        let device = match wanted {
            None => self.host.default_input_device().ok_or(Trouble::Nothing)?,
            Some(id) => DeviceId::from_str(id)
                .ok()
                .and_then(|id| self.host.device_by_id(&id))
                .ok_or(Trouble::Gone)?,
        };
        let config = device.default_input_config().map_err(|e| {
            let trouble = Trouble::from(&e);
            // Without a microphone, ALSA still names a usual one.
            if wanted.is_none() && trouble == Trouble::Gone {
                Trouble::Nothing
            } else {
                trouble
            }
        })?;
        let open = match config.sample_format() {
            SampleFormat::F32 => Stream::open::<f32>,
            SampleFormat::F64 => Stream::open::<f64>,
            SampleFormat::I32 => Stream::open::<i32>,
            SampleFormat::I24 => Stream::open::<cpal::I24>,
            SampleFormat::I16 => Stream::open::<i16>,
            SampleFormat::U16 => Stream::open::<u16>,
            SampleFormat::I8 => Stream::open::<i8>,
            SampleFormat::U8 => Stream::open::<u8>,
            _ => return Err(Trouble::Other(1)),
        };
        let quick = match *config.buffer_size() {
            SupportedBufferSize::Range { min, max } if wish.quick => Some(StreamConfig {
                buffer_size: BufferSize::Fixed(QUICK.clamp(min.max(1), max.max(min).max(1))),
                ..config.config()
            }),
            _ => None,
        };
        // Not every device means what it says about portions.
        let stream = quick
            .and_then(|quick| open(&device, quick, self.control.clone(), wish).ok())
            .map_or_else(
                || open(&device, config.config(), self.control.clone(), wish),
                Ok,
            )
            .map_err(|e| Trouble::from(&e))?;
        let input = Input {
            id: device.id().map(|id| id.to_string()).unwrap_or_default(),
            name: device
                .description()
                .map_or_else(|_| "Microphone".into(), |d| d.name().to_owned()),
            is_default: wanted.is_none(),
        };
        Ok((stream, input))
    }
}

fn list(host: &cpal::Host) -> Vec<Input> {
    let preferred = host.default_input_device();
    let preferred = preferred.and_then(|d| d.id().ok());
    let all = host.input_devices().into_iter().flatten();
    let found = all.filter_map(|device| {
        let id = device.id().ok()?;
        Some(Found {
            name: device.description().ok()?.name().trim().to_owned(),
            is_default: preferred.as_ref() == Some(&id),
            id: id.to_string(),
        })
    });
    tidy(cfg!(target_os = "linux"), found.collect())
}

/// An input as the system describes it.
struct Found {
    id: String,
    name: String,
    is_default: bool,
}

/// What to offer, the preferred one first. ALSA lists every microphone up to eight times, once for each way to
/// open it. Only the way that converts whatever is needed is of use, besides the usual one.
fn tidy(alsa: bool, found: Vec<Found>) -> Vec<Input> {
    const USUAL: &str = "alsa:default";
    const CONVERTS: &str = "alsa:plughw:CARD=";
    let mut inputs: Vec<Input> = vec![];
    if alsa {
        inputs.push(Input {
            id: USUAL.into(),
            name: "The system's usual input".into(),
            is_default: true,
        });
    }
    // The number of a card changes with the order things were plugged in; its name does not.
    let numbered = |id: &str| {
        let card = id.strip_prefix(CONVERTS).unwrap_or(id);
        card.starts_with(|c: char| c.is_ascii_digit())
    };
    let (by_name, by_number): (Vec<_>, Vec<_>) = found.into_iter().partition(|f| !numbered(&f.id));
    for found in by_name.into_iter().chain(by_number) {
        let useful = !alsa || found.id.starts_with(CONVERTS);
        let known = alsa && inputs.iter().any(|i| i.name == found.name);
        if useful && !known && !found.name.is_empty() {
            inputs.push(Input {
                id: found.id,
                name: found.name,
                is_default: found.is_default,
            });
        }
    }
    inputs.sort_by(|a, b| (b.is_default, &a.name).cmp(&(a.is_default, &b.name)));
    inputs
}

/// Whether the player has said no to macOS' question about the microphone. Without this we would get silence
/// and not know why. The question itself appears when the input is opened for the first time.
#[cfg(target_os = "macos")]
fn forbidden() -> bool {
    use objc2::{class, msg_send};
    use objc2_foundation::NSString;
    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}
    const RESTRICTED: isize = 1;
    const DENIED: isize = 2;
    // The value of `AVMediaTypeAudio`.
    let sound = NSString::from_str("soun");
    // SAFETY: a documented class method that takes a string and returns an `NSInteger`.
    let answer: isize =
        unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: &*sound] };
    matches!(answer, RESTRICTED | DENIED)
}
#[cfg(not(target_os = "macos"))]
fn forbidden() -> bool {
    false
}

/// What went wrong while listening.
const FINE: u8 = 0;
const GONE: u8 = 1;
const FAILED: u8 = 2;

struct Stream {
    stream: cpal::Stream,
    /// All channels, one after the other.
    ring: Consumer<f32>,
    fault: Arc<AtomicU8>,
    control: Arc<Control>,
    rate: u32,
    channels: usize,
    mix: Mix,
    frames: Vec<f32>,
    mono: Vec<f32>,
    heard: Instant,
    looked: Instant,
}

impl Stream {
    fn open<T: SizedSample + Send + 'static>(
        device: &cpal::Device,
        config: StreamConfig,
        control: Arc<Control>,
        wish: &Wish,
    ) -> Result<Self, cpal::Error>
    where
        f32: FromSample<T>,
    {
        let channels = usize::from(config.channels).max(1);
        let (mut out, ring) = RingBuffer::new(CHUNK * ROOM * channels);
        let fault = Arc::new(AtomicU8::new(FINE));
        let told = fault.clone();
        let (reader, waiting) = (thread::current(), thread::current());
        let take = move |sound: &[T], _: &cpal::InputCallbackInfo| {
            // Whole portions or nothing, or the channels would change places.
            if out.slots() >= sound.len() {
                for sample in sound {
                    let _ = out.push(f32::from_sample_(*sample));
                }
            }
            reader.unpark();
        };
        let trouble = move |e: cpal::Error| {
            let what = match e.kind() {
                ErrorKind::Xrun | ErrorKind::RealtimeDenied => return,
                ErrorKind::DeviceNotAvailable
                | ErrorKind::StreamInvalidated
                | ErrorKind::DeviceChanged => GONE,
                _ => FAILED,
            };
            told.store(what, Ordering::Release);
            waiting.unpark();
        };
        let stream = device.build_input_stream(config, take, trouble, Some(OPENING))?;
        Ok(Self {
            stream,
            ring,
            fault,
            control,
            rate: config.sample_rate,
            channels,
            mix: Mix::new(wish),
            frames: vec![0.0; CHUNK * channels],
            mono: vec![0.0; CHUNK],
            heard: Instant::now(),
            looked: Instant::now(),
        })
    }
}

impl super::Stream for Stream {
    fn rate(&self) -> f32 {
        self.rate as f32
    }

    fn start(&mut self) -> Result<(), Trouble> {
        self.stream.play().map_err(|e| Trouble::from(&e))
    }

    fn next(&mut self, each: &mut dyn FnMut(&[f32])) -> Result<(), Trouble> {
        match self.fault.load(Ordering::Acquire) {
            FINE => {}
            GONE => return Err(Trouble::Gone),
            _ => return Err(Trouble::Other(3)),
        }
        if self.looked.elapsed() > LOOK {
            self.looked = Instant::now();
            self.control.look_again.store(true, Ordering::Release);
        }
        if self.ring.slots() < self.channels {
            thread::park_timeout(Duration::from_millis(50));
        }
        while self.ring.slots() >= self.channels {
            let count = (self.ring.slots() / self.channels).min(CHUNK);
            let frames = &mut self.frames[..count * self.channels];
            frames.fill_with(|| self.ring.pop().unwrap_or(0.0));
            let mono = &mut self.mono[..count];
            self.mix.pick(frames, self.channels, mono);
            each(mono);
            self.heard = Instant::now();
        }
        if self.heard.elapsed() > STALLED {
            return Err(Trouble::Gone);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alsa_lists_each_microphone_once() {
        let found = |id: &str, name: &str| Found {
            id: format!("alsa:{id}"),
            name: name.into(),
            is_default: false,
        };
        let inputs = tidy(
            true,
            vec![
                found(
                    "default",
                    "Default ALSA Output (currently PipeWire Media Server)",
                ),
                found("sysdefault:CARD=PCH", "HDA Intel PCH, ALC257 Analog"),
                found("front:CARD=PCH,DEV=0", "HDA Intel PCH, ALC257 Analog"),
                found("hw:CARD=0,DEV=0", "HDA Intel PCH, ALC257 Analog"),
                found("plughw:CARD=0,DEV=0", "HDA Intel PCH, ALC257 Analog"),
                found("plughw:CARD=PCH,DEV=0", "HDA Intel PCH, ALC257 Analog"),
                found("plughw:CARD=2,DEV=0", "Scarlett Solo, USB Audio"),
            ],
        );
        let ids: Vec<&str> = inputs.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "alsa:default",
                "alsa:plughw:CARD=PCH,DEV=0",
                "alsa:plughw:CARD=2,DEV=0"
            ]
        );
        assert!(inputs[0].is_default && !inputs[1].is_default);
    }

    #[test]
    fn elsewhere_every_input_is_offered_as_it_is() {
        let found = |id: &str, name: &str, is_default| Found {
            id: id.into(),
            name: name.into(),
            is_default,
        };
        let inputs = tidy(
            false,
            vec![
                found("coreaudio:b", "USB microphone", false),
                found("coreaudio:c", "USB microphone", false),
                found("coreaudio:a", "Built-in microphone", true),
            ],
        );
        assert_eq!(inputs.len(), 3, "two of the same kind are two");
        assert_eq!(inputs[0].id, "coreaudio:a");
    }

    #[test]
    fn errors_are_told_apart() {
        for (kind, trouble) in [
            (ErrorKind::DeviceNotAvailable, Trouble::Gone),
            (ErrorKind::PermissionDenied, Trouble::Blocked),
            (ErrorKind::DeviceBusy, Trouble::Busy),
            (ErrorKind::BackendError, Trouble::Other(3)),
        ] {
            assert_eq!(Trouble::from(&cpal::Error::from(kind)), trouble);
        }
    }
}
