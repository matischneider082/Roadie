//! Sound on macOS and Linux, through the `cpal` library: CoreAudio on the one, ALSA on the other. On most Linux
//! desktops ALSA in turn leads to PipeWire or PulseAudio, so one program plays on all of them.
//!
//! The system asks for sound on a thread of its own, see [`voice`](super::voice). The audio thread here opens
//! the stream, watches over it, and opens another when the device changes or cannot keep up.
//!
//! The usual portion is 128 frames, about 2.7 ms. *Fast response* starts with 32 frames and takes the smallest
//! number that works. Other programs keep sounding either way, so it can stay on for as long as it is wanted.

use super::{
    keep_playing, lock,
    plan::{Grown, Portions, Rates},
    voice::{Flow, Voice},
    Gauges, Refusal, Report, Stage, Stopped, StreamInfo,
};
use crate::host::{
    system::{NAME, SOUND_SETTINGS},
    timing::Dropouts,
};
use cpal::{
    device_description::DeviceType,
    traits::{DeviceTrait, HostTrait, StreamTrait},
    BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig,
    SupportedBufferSize,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};

/// Fast response only takes smaller portions. Nobody else notices.
pub const FAST_SILENCES_OTHERS: bool = false;
/// The delay is the way of the first frame of a portion.
pub const DELAY_COUNTS_THE_PORTION: bool = false;

/// How often to look at a stream that has nothing to say.
const LOOK: Duration = Duration::from_millis(100);
/// A device that asks for no sound for this long has stopped, for example because the computer slept.
const STALLED: Duration = Duration::from_secs(2);
/// More than any device needs to play what it holds.
const LONGEST_FAREWELL: Duration = Duration::from_millis(150);
/// How long opening a device may take.
const OPENING: Duration = Duration::from_secs(3);

/// Requests from other threads.
pub struct Control {
    /// The audio thread, to wake it from whatever it is waiting for.
    player: OnceLock<Thread>,
    stop: AtomicBool,
    reopen: AtomicBool,
    fast: AtomicBool,
}

impl Control {
    /// Always works; the form is that of the other backend.
    pub fn new(fast: bool) -> Result<Self, String> {
        Ok(Self {
            player: OnceLock::new(),
            stop: AtomicBool::new(false),
            reopen: AtomicBool::new(false),
            fast: AtomicBool::new(fast),
        })
    }
    fn wake(&self) {
        if let Some(player) = self.player.get() {
            player.unpark();
        }
    }
    pub fn set_fast(&self, fast: bool) {
        if self.fast.swap(fast, Ordering::AcqRel) != fast {
            self.wake();
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.wake();
    }
    pub fn reopen(&self) {
        self.reopen.store(true, Ordering::Release);
        self.wake();
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    /// True once per request.
    pub fn take_reopen(&self) -> bool {
        self.reopen.swap(false, Ordering::AcqRel)
    }
    /// Wait this long, or until there is a request.
    pub fn nap(&self, time: Duration) {
        thread::park_timeout(time);
    }
}

/// The audio thread.
pub fn run(stage: Stage, control: Arc<Control>) {
    let _ = control.player.set(thread::current());
    let stage = Arc::new(Mutex::new(stage));
    let mut player = Player {
        stage: stage.clone(),
        control: control.clone(),
        portions: vec![],
        cannot_be_fast: vec![],
    };
    keep_playing(&stage, &control, || player.play_default_device());
}

struct Player {
    stage: Arc<Mutex<Stage>>,
    control: Arc<Control>,
    /// What each device has got away with so far.
    portions: Vec<(String, Portions)>,
    /// Devices that turned out to be unable to do fast response, so they are not asked again.
    cannot_be_fast: Vec<String>,
}

/// What went wrong with a running stream, as a number.
const FINE: u8 = 0;
/// There is a new default device, or the device has another rate now.
const CHANGED: u8 = 1;
const GONE: u8 = 2;
const FAILED: u8 = 3;

impl Player {
    fn play_default_device(&mut self) -> Result<(), Stopped> {
        self.control.take_reopen();
        let no_sound = |e: cpal::Error| Stopped::NoSound(plain_words(&e));
        let host = cpal::host_from_id(cpal::ALL_HOSTS[0]).map_err(no_sound)?;
        let device = host
            .default_output_device()
            .ok_or_else(|| no_sound(ErrorKind::DeviceNotAvailable.into()))?;
        let id = device.id().map(|id| id.to_string()).unwrap_or_default();
        let usual = device.default_output_config().map_err(no_sound)?;
        let ranges: Vec<(u32, u32)> = device
            .supported_output_configs()
            .map_err(no_sound)?
            .filter(|c| {
                (c.channels(), c.sample_format()) == (usual.channels(), usual.sample_format())
            })
            .map(|c| (c.min_sample_rate(), c.max_sample_rate()))
            .collect();
        let engine = lock(&self.stage).rate();
        let rates = Rates::choose(usual.sample_rate(), &ranges, engine)
            .ok_or_else(|| no_sound(ErrorKind::UnsupportedConfig.into()))?;

        // How much to hand over at a time.
        let at = match self.portions.iter().position(|(known, _)| *known == id) {
            Some(at) => at,
            None => {
                self.portions.push((id.clone(), Portions::default()));
                self.portions.len() - 1
            }
        };
        let portions = self.portions[at].1;
        let range = match *usual.buffer_size() {
            SupportedBufferSize::Range { min, max } => Some((min, max)),
            SupportedBufferSize::Unknown => None,
        };
        let refused_before = self.cannot_be_fast.contains(&id);
        let can_be_fast =
            !refused_before && range.is_some_and(|r| portions.can_be_fast(rates.device, r));
        let wanted = self.control.fast.load(Ordering::Acquire);
        if wanted && !can_be_fast && !refused_before {
            self.cannot_be_fast.push(id.clone());
            lock(&self.stage).report(Report::FastRefused(Refusal::Unsupported));
        }
        let fast = wanted && can_be_fast;
        let mut config = StreamConfig {
            channels: usual.channels(),
            sample_rate: rates.device,
            buffer_size: match range {
                Some(range) => BufferSize::Fixed(portions.frames(fast, rates.device, range)),
                None => BufferSize::Default,
            },
        };

        let mut stream = loop {
            match Stream::open(&device, config, usual.sample_format(), rates, &self.stage) {
                Ok(stream) => break stream,
                // Not every device means what it says about portions; step up before giving up.
                Err(e) if e.kind() == ErrorKind::UnsupportedConfig => {
                    let (BufferSize::Fixed(frames), Some(bounds)) = (config.buffer_size, range)
                    else {
                        return Err(no_sound(e));
                    };
                    match self.portions[at]
                        .1
                        .grow_past(fast, rates.device, Some(bounds), frames)
                    {
                        Grown::Larger => {
                            let next = self.portions[at].1.frames(fast, rates.device, bounds);
                            config.buffer_size = BufferSize::Fixed(next);
                        }
                        Grown::AsSlowAsUsual => {
                            self.not_faster(id);
                            return Ok(());
                        }
                        Grown::No => config.buffer_size = BufferSize::Default,
                    }
                }
                Err(e) => return Err(no_sound(e)),
            }
        };
        let portions = self.portions[at].1;
        let period = stream
            .stream
            .buffer_size()
            .unwrap_or(match config.buffer_size {
                BufferSize::Fixed(frames) => frames,
                BufferSize::Default => 0,
            });
        let as_slow = |r| period == 0 || period >= portions.frames(false, rates.device, r);
        if fast && range.is_some_and(as_slow) {
            // It took the small portions and gave us large ones.
            self.not_faster(id);
            return Ok(());
        }
        let gauges = {
            let mut stage = lock(&self.stage);
            stage.rig_for(rates.engine());
            let millis = 1000.0 * period as f32 / rates.device as f32;
            stage
                .gauges
                .latency_ms
                .store(millis.to_bits(), Ordering::Relaxed);
            stage.report(Report::Opened(StreamInfo {
                device: name_of(&device),
                sample_rate: rates.device,
                channels: config.channels,
                period,
                low_latency: period > 0 && millis < 9.0,
                exclusive: fast,
                can_be_exclusive: can_be_fast,
                speakers: is_speakers(&device),
            }));
            stage.gauges.clone()
        };
        let fixed_range = range.filter(|_| matches!(config.buffer_size, BufferSize::Fixed(_)));
        stream.stream.play().map_err(no_sound)?;
        let ended = self.watch(
            &stream,
            gauges,
            Running {
                rate: rates.device,
                range: fixed_range,
                period,
                wanted,
                fast,
            },
        );
        if !matches!(ended, Ended::Broke(_)) {
            stream.fade_out();
        }
        drop(stream);
        match ended {
            Ended::Asked => Ok(()),
            Ended::Broke(why) => Err(why),
            Ended::CannotKeepUp => {
                if self.portions[at]
                    .1
                    .grow_past(fast, rates.device, fixed_range, period)
                    == Grown::AsSlowAsUsual
                {
                    self.not_faster(id);
                }
                Ok(())
            }
        }
    }

    fn not_faster(&mut self, id: String) {
        self.cannot_be_fast.push(id);
        lock(&self.stage).report(Report::FastRefused(Refusal::NotFaster));
    }

    /// Look after a running stream until there is a reason to end it.
    fn watch(&self, stream: &Stream, gauges: Arc<Gauges>, mut run: Running) -> Ended {
        let (flow, control) = (&stream.flow, &self.control);
        let began = Instant::now();
        let (mut calls, mut called) = (0, began);
        let (mut gaps, mut overruns, mut dropouts) = (0, 0, Dropouts::default());
        let mut can_grow = true;
        let mut smooth: Option<f32> = None;
        #[cfg(target_os = "linux")]
        let mut hurried = false;
        loop {
            thread::park_timeout(LOOK);
            if control.stopping() || control.take_reopen() {
                return Ended::Asked;
            }
            let wish = control.fast.load(Ordering::Acquire);
            if (wish && !run.wanted) || (!wish && run.fast) {
                return Ended::Asked;
            }
            // Refused earlier and no longer wanted: nothing changes for the usual stream.
            run.wanted = wish;
            if flow.broke.load(Ordering::Acquire) {
                return Ended::Broke(Stopped::EngineBroke);
            }
            let gone = || {
                Ended::Broke(Stopped::NoSound(plain_words(
                    &ErrorKind::DeviceNotAvailable.into(),
                )))
            };
            match stream.fault.load(Ordering::Acquire) {
                FINE => {}
                // One that changes again right away gets a moment to settle.
                CHANGED if began.elapsed() > LOOK * 3 => return Ended::Asked,
                CHANGED | GONE => return gone(),
                _ => {
                    let why = plain_words(&ErrorKind::BackendError.into());
                    return Ended::Broke(Stopped::NoSound(why));
                }
            }
            #[cfg(target_os = "linux")]
            if !hurried && stream.thread.load(Ordering::Acquire) != 0 {
                hurried = true;
                crate::host::system::hurry(stream.thread.load(Ordering::Acquire));
            }

            let now = flow.calls.load(Ordering::Relaxed);
            if now != calls {
                (calls, called) = (now, Instant::now());
            } else if called.elapsed() > STALLED {
                return gone();
            }
            if calls > 0 {
                let ms = flow.delay_ms();
                let ms = smooth.map_or(ms, |s| s + (ms - s) * 0.2);
                smooth = Some(ms);
                gauges.latency_ms.store(ms.to_bits(), Ordering::Relaxed);
            }
            let now_gaps = flow.gaps.load(Ordering::Relaxed);
            let new_gaps = now_gaps.wrapping_sub(gaps);
            gaps = now_gaps;
            let now_overruns = flow.overruns.load(Ordering::Relaxed);
            let new_overruns = now_overruns.wrapping_sub(overruns);
            overruns = now_overruns;
            let new = new_gaps.max(new_overruns);
            let at = began.elapsed().as_secs_f64();
            // Starting up is always bumpy; judge the stream once it has settled.
            if new > 0 && at > 0.5 {
                gauges.underruns.fetch_add(new, Ordering::Relaxed);
                if dropouts.again(at) && can_grow {
                    let id = &stream.id;
                    let known = self.portions.iter().find(|(known, _)| known == id);
                    let mut next = known.map(|(_, p)| *p).unwrap_or_default();
                    can_grow =
                        next.grow_past(run.fast, run.rate, run.range, run.period) != Grown::No;
                    if can_grow {
                        return Ended::CannotKeepUp;
                    }
                }
            }
        }
    }
}

/// Parameters of the running stream needed while watching over it.
struct Running {
    rate: u32,
    range: Option<(u32, u32)>,
    period: u32,
    wanted: bool,
    fast: bool,
}

/// Why a stream ended.
enum Ended {
    /// Somebody wants it to, or the device is another one now.
    Asked,
    /// The sound keeps running out.
    CannotKeepUp,
    Broke(Stopped),
}

struct Stream {
    stream: cpal::Stream,
    id: String,
    flow: Arc<Flow>,
    fault: Arc<AtomicU8>,
    /// The thread the system calls us on, once it has.
    #[cfg(target_os = "linux")]
    thread: Arc<std::sync::atomic::AtomicI32>,
}

impl Stream {
    fn open(
        device: &cpal::Device,
        config: StreamConfig,
        format: SampleFormat,
        rates: Rates,
        stage: &Arc<Mutex<Stage>>,
    ) -> Result<Self, cpal::Error> {
        let open = match format {
            SampleFormat::F32 => Self::open_as::<f32>,
            SampleFormat::F64 => Self::open_as::<f64>,
            SampleFormat::I32 => Self::open_as::<i32>,
            SampleFormat::I24 => Self::open_as::<cpal::I24>,
            SampleFormat::I16 => Self::open_as::<i16>,
            SampleFormat::U16 => Self::open_as::<u16>,
            SampleFormat::I8 => Self::open_as::<i8>,
            SampleFormat::U8 => Self::open_as::<u8>,
            _ => return Err(ErrorKind::UnsupportedConfig.into()),
        };
        open(device, config, rates, stage)
    }

    fn open_as<T: SizedSample + FromSample<f32> + Send + 'static>(
        device: &cpal::Device,
        config: StreamConfig,
        rates: Rates,
        stage: &Arc<Mutex<Stage>>,
    ) -> Result<Self, cpal::Error> {
        let flow = Arc::new(Flow::new(thread::current()));
        let fault = Arc::new(AtomicU8::new(FINE));
        let mut voice = Voice::new(
            stage.clone(),
            flow.clone(),
            config.sample_rate,
            config.channels,
            rates.squeeze,
        );
        #[cfg(target_os = "linux")]
        let (thread, us) = {
            let thread = Arc::new(std::sync::atomic::AtomicI32::new(0));
            (thread.clone(), thread)
        };
        let fill = move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
            #[cfg(target_os = "linux")]
            if us.load(Ordering::Relaxed) == 0 {
                // SAFETY: a plain call that cannot fail.
                us.store(unsafe { libc::gettid() }, Ordering::Release);
            }
            let at = info.timestamp();
            let delay = at.playback.saturating_duration_since(at.callback);
            voice.fill(out, delay.as_secs_f32() * 1000.0, T::from_sample_);
        };
        // May be called on the thread that makes the sound, so it only leaves a note.
        let (news, told) = (flow.clone(), fault.clone());
        let trouble = move |e: cpal::Error| {
            let what = match e.kind() {
                ErrorKind::Xrun => {
                    news.gaps.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                ErrorKind::RealtimeDenied => return,
                ErrorKind::DeviceChanged | ErrorKind::StreamInvalidated => CHANGED,
                ErrorKind::DeviceNotAvailable => GONE,
                _ => FAILED,
            };
            told.fetch_max(what, Ordering::AcqRel);
            news.wake();
        };
        let stream = device.build_output_stream(config, fill, trouble, Some(OPENING))?;
        Ok(Self {
            stream,
            id: device.id().map(|id| id.to_string()).unwrap_or_default(),
            flow,
            fault,
            #[cfg(target_os = "linux")]
            thread,
        })
    }

    /// Ease the last of the sound down and let it reach the speakers, so that ending is not a click.
    fn fade_out(&mut self) {
        self.flow.leave.store(true, Ordering::Release);
        let start = Instant::now();
        while !self.flow.gone.load(Ordering::Acquire) {
            let Some(left) = LONGEST_FAREWELL.checked_sub(start.elapsed()) else {
                return;
            };
            thread::park_timeout(left.min(Duration::from_millis(5)));
        }
    }
}

/// CoreAudio and ALSA leave that to the name. macOS calls its own ones "MacBook Air Speakers" and "External
/// Headphones".
fn is_speakers(device: &cpal::Device) -> Option<bool> {
    let about = device.description().ok()?;
    match about.device_type() {
        DeviceType::Speaker => Some(true),
        DeviceType::Headphones | DeviceType::Headset | DeviceType::Handset => Some(false),
        _ => sounds_like_speakers(about.name()),
    }
}

fn sounds_like_speakers(name: &str) -> Option<bool> {
    let name = name.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if any(&["headphone", "headset", "airpods", "earbuds", "buds"]) {
        Some(false)
    } else {
        any(&["speaker"]).then_some(true)
    }
}

fn name_of(device: &cpal::Device) -> String {
    let id = device.id().ok();
    // ALSA's word for whatever the player has chosen in the system.
    if id.is_some_and(|id| id.id() == "default") {
        return "The system's usual output".into();
    }
    let name = device.description().map(|d| d.name().trim().to_owned());
    name.ok()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Speakers".into())
}

/// What went wrong and what to do about it.
fn plain_words(e: &cpal::Error) -> String {
    match e.kind() {
        ErrorKind::DeviceNotAvailable => format!(
            "No speakers or headphones were found. Plug some in, or choose them in {SOUND_SETTINGS}."
        ),
        ErrorKind::DeviceBusy => {
            "Another program is using the speakers all by itself. Close it, then try again.".into()
        }
        ErrorKind::PermissionDenied if cfg!(target_os = "linux") => {
            "This user may not use the sound device. Adding the user to the group \"audio\" usually helps.".into()
        }
        ErrorKind::PermissionDenied => format!("{NAME} did not allow access to the speakers."),
        ErrorKind::HostUnavailable => {
            "The sound system is not running. Restarting the computer usually helps.".into()
        }
        ErrorKind::UnsupportedConfig => {
            "These speakers or headphones only take a kind of sound this app cannot make. Try other ones.".into()
        }
        _ => format!("{NAME} could not start the sound. Try again, or restart the computer."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speakers_are_known_by_their_name() {
        for (name, speakers) in [
            ("MacBook Pro Speakers", Some(true)),
            ("External Headphones", Some(false)),
            ("AirPods Pro", Some(false)),
            (
                "Default ALSA Output (currently PipeWire Media Server)",
                None,
            ),
            ("Scarlett Solo USB", None),
        ] {
            assert_eq!(sounds_like_speakers(name), speakers, "{name}");
        }
    }

    #[test]
    fn errors_are_in_plain_words() {
        for kind in [
            ErrorKind::DeviceNotAvailable,
            ErrorKind::DeviceBusy,
            ErrorKind::PermissionDenied,
            ErrorKind::HostUnavailable,
            ErrorKind::UnsupportedConfig,
            ErrorKind::BackendError,
        ] {
            let text = plain_words(&kind.into());
            assert!(text.ends_with('.') && !text.contains("Kind"), "{text}");
        }
    }
}
