//! The audio thread: owns the engine and feeds it to the default playback device.
//!
//! * [`wasapi`]: Windows, written by hand for the shortest delay Windows can do.
//! * [`portable`]: CoreAudio on macOS and ALSA on Linux, through the `cpal` library.
//!
//! What both have in common is here. When the default device changes, disappears or changes format, the stream
//! is reopened. While there is no device at all the engine keeps running silently in real time, so recording,
//! the transport and MIDI learning never get stuck.
//!
//! *Fast response* asks the device for a shorter delay. On Windows that means having it to ourselves, elsewhere
//! only taking smaller portions, see [`FAST_SILENCES_OTHERS`]. If the device refuses, the usual stream takes its
//! place and [`Report::FastRefused`] says why. Changing between the two keeps the engine, and with it the song.

#[cfg(any(not(windows), feature = "portable-audio", test))]
#[cfg_attr(not(any(not(windows), feature = "portable-audio")), allow(dead_code))]
mod plan;
#[cfg(any(not(windows), feature = "portable-audio"))]
mod portable;
#[cfg(not(any(not(windows), feature = "portable-audio")))]
mod sample;
#[cfg(any(not(windows), feature = "portable-audio", test))]
#[cfg_attr(not(any(not(windows), feature = "portable-audio")), allow(dead_code))]
mod voice;
#[cfg(not(any(not(windows), feature = "portable-audio")))]
mod wasapi;

#[cfg(any(not(windows), feature = "portable-audio"))]
use portable as backend;
#[cfg(not(any(not(windows), feature = "portable-audio")))]
use wasapi as backend;

use super::{
    bridge::{AudioEnd, EngineId, Rig},
    system,
    wake::Waker,
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    io,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Whether other programs make no sound while fast response is in effect. Only Windows needs that.
pub const FAST_SILENCES_OTHERS: bool = backend::FAST_SILENCES_OTHERS;

/// Whether [`open_settings`] knows the way. Linux has no one way.
pub const HAS_SETTINGS: bool = cfg!(any(windows, target_os = "macos"));

/// Open the page of the system's settings where the speakers are chosen.
pub fn open_settings() -> io::Result<()> {
    let page = if cfg!(windows) {
        "ms-settings:sound"
    } else {
        "x-apple.systempreferences:com.apple.preference.sound"
    };
    system::open(page)
}

/// Milliseconds until the end of the sound made last is heard, when the delay is `latency_ms`. Not every system
/// counts the portion itself.
pub fn ends_after(latency_ms: f32, stream: &StreamInfo) -> f32 {
    if backend::DELAY_COUNTS_THE_PORTION {
        latency_ms
    } else {
        latency_ms + 1000.0 * stream.period as f32 / stream.sample_rate.max(1) as f32
    }
}

/// Engine rate while there has never been a device.
const FALLBACK_RATE: u32 = 48_000;
/// Rates the engine runs at natively. Outside these (telephone-quality Bluetooth, 192 kHz) somebody converts.
const NATIVE_RATES: std::ops::RangeInclusive<u32> = 44_100..=96_000;
/// How often to look for a device while there is none.
const RETRY: Duration = Duration::from_secs(2);
/// How long a stream takes to fade in when it starts.
const FADE_IN_SECS: f32 = 0.005;
/// A device change usually settles within this time; only then is it worth reporting.
const PATIENCE: Duration = Duration::from_millis(1200);

/// Sent to the UI thread. Never sent from inside a running stream.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// A new, empty engine is running and wants a full sync.
    NewEngine(EngineId),
    Opened(StreamInfo),
    Failed {
        message: String,
    },
    /// The engine broke and is being replaced; a [`Report::NewEngine`] follows.
    EngineRestarted,
    /// Fast response was asked for, but the usual stream was opened instead.
    FastRefused(Refusal),
}

/// Why a device would not be opened for fast response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// This device cannot do it at all; another one may.
    Unsupported,
    /// It can, but the sound arrives no sooner than usual.
    NotFaster,
    /// A switch in the Windows sound settings forbids it.
    Forbidden,
    /// Another program would have to let go first.
    Busy,
    Other(i32),
}

impl Refusal {
    /// For the user, who asked for fast response and does not get it.
    pub fn explain(self) -> &'static str {
        match self {
            Self::Unsupported => "These speakers or headphones cannot do fast response. They play with the usual delay.",
            Self::NotFaster => "On these speakers or headphones fast response is no faster than usual, so it is off again.",
            Self::Forbidden => "Windows does not let one program have these speakers to itself, so fast response is off. You can allow it in the Windows sound settings.",
            Self::Busy => "Another program will not let go of the speakers, so fast response is off. Close that program, then switch it on again.",
            Self::Other(_) => "Windows would not start fast response, so it is off. You can switch it on again to retry.",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StreamInfo {
    pub device: String,
    pub sample_rate: u32,
    pub channels: u16,
    /// Frames the system takes at a time.
    pub period: u32,
    /// True when that is less than the usual 10 ms. Many Realtek drivers offer nothing shorter.
    pub low_latency: bool,
    /// True while fast response is in effect. On Windows no other program can use the device then.
    pub exclusive: bool,
    /// Whether this device could be opened that way.
    pub can_be_exclusive: bool,
    /// Whether the sound comes out into the room, where a microphone would hear it, rather than into somebody's
    /// ears. `None` when the system does not say.
    pub speakers: Option<bool>,
}

/// Numbers the running stream keeps up to date.
#[derive(Default)]
struct Gauges {
    latency_ms: AtomicU32,
    underruns: AtomicU32,
}

/// Handle on the audio thread; dropping it stops the sound.
pub struct AudioHost {
    control: Arc<backend::Control>,
    gauges: Arc<Gauges>,
    reports: Consumer<Report>,
    thread: Option<JoinHandle<()>>,
}

impl AudioHost {
    /// The error is a sentence for the user.
    pub fn start(end: AudioEnd, waker: Waker) -> Result<Self, String> {
        Self::start_with(end, waker, false)
    }

    /// Like [`AudioHost::start`], asking for fast response right away.
    pub fn start_with(end: AudioEnd, waker: Waker, fast: bool) -> Result<Self, String> {
        let control = Arc::new(backend::Control::new(fast)?);
        let gauges = Arc::new(Gauges::default());
        let (reports_tx, reports) = RingBuffer::new(64);
        let stage = Stage {
            end,
            rig: None,
            epochs: 0,
            gauges: gauges.clone(),
            reports: reports_tx,
            waker,
        };
        let theirs = control.clone();
        let thread = thread::Builder::new()
            .name("audio".into())
            .spawn(move || backend::run(stage, theirs))
            .map_err(|why| {
                eprintln!("no audio thread: {why}");
                "The sound could not be started. Restarting the computer usually helps."
            })?;
        Ok(Self {
            control,
            gauges,
            reports,
            thread: Some(thread),
        })
    }

    pub fn next_report(&mut self) -> Option<Report> {
        self.reports.pop().ok()
    }

    /// Look for a device again, now.
    pub fn retry(&self) {
        self.control.reopen();
    }

    /// Ask for a faster response, or for the usual one again. The sound pauses for a moment; the engine and
    /// the song carry on.
    pub fn set_fast(&self, fast: bool) {
        self.control.set_fast(fast);
    }

    /// From the engine to the speaker. Windows measures it; elsewhere it is what the system says.
    pub fn latency_ms(&self) -> f32 {
        f32::from_bits(self.gauges.latency_ms.load(Ordering::Relaxed))
    }

    /// Times the sound ran out since the program started.
    pub fn underruns(&self) -> u32 {
        self.gauges.underruns.load(Ordering::Relaxed)
    }
}

impl Drop for AudioHost {
    fn drop(&mut self) {
        self.control.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---------------------------------------------------------------- the engine and its connections

/// The engine and everything it is connected to. Whoever plays it borrows this.
struct Stage {
    end: AudioEnd,
    rig: Option<Rig>,
    /// Engines built so far.
    epochs: u32,
    gauges: Arc<Gauges>,
    reports: Producer<Report>,
    waker: Waker,
}

impl Stage {
    /// Not real-time safe while the ring is full of text, so never called from inside a stream.
    fn report(&mut self, report: Report) {
        // Reserve the last slots so NewEngine and EngineRestarted are never lost during device churn.
        let droppable = matches!(
            report,
            Report::Opened(_) | Report::Failed { .. } | Report::FastRefused(_)
        );
        if droppable && self.reports.slots() <= 4 {
            return;
        }
        let _ = self.reports.push(report);
        self.waker.wake();
    }

    /// The engine panicked. Its state cannot be trusted, so the next one starts fresh.
    fn engine_broke(&mut self) {
        self.rig = None;
        self.report(Report::EngineRestarted);
    }

    /// The rate of the engine there is, if there is one.
    fn rate(&self) -> Option<u32> {
        self.rig.as_ref().map(|r| r.id.sample_rate as u32)
    }

    /// Make sure an engine for this rate exists. Keeps the current one when the rate matches, so a
    /// device change does not even stop the song.
    fn rig_for(&mut self, rate: u32) -> &mut Rig {
        let sample_rate = rate as f32;
        let fits = |r: &Rig| r.id.sample_rate == sample_rate;
        if !self.rig.as_ref().is_some_and(fits) {
            if let Some(old) = self.rig.take() {
                self.end.retire(old);
            }
            self.epochs += 1;
            let id = EngineId {
                epoch: self.epochs,
                sample_rate,
            };
            self.rig = Some(Rig::new(id));
            self.report(Report::NewEngine(id));
        }
        self.rig.as_mut().expect("just made sure of it")
    }

    /// Run the engine in real time without a device, for `duration` or less. Returns true when the
    /// user or the system asked to look for a device again.
    fn run_silently(&mut self, control: &backend::Control, duration: Duration) -> bool {
        const STEP: usize = 480;
        let rate = self.rate().unwrap_or(FALLBACK_RATE);
        self.rig_for(rate);
        let Some(rig) = &mut self.rig else {
            return false;
        };
        let (mut l, mut r) = ([0.0; STEP], [0.0; STEP]);
        self.end.heard_in(0.0);
        let start = Instant::now();
        let mut rendered = 0usize;
        while start.elapsed() < duration && !control.stopping() {
            if control.take_reopen() {
                return true;
            }
            let due = (start.elapsed().as_secs_f64() * rate as f64) as usize;
            while rendered + STEP <= due {
                self.end.render(rig, &mut l, &mut r);
                rendered += STEP;
            }
            control.nap(Duration::from_millis(5));
        }
        false
    }
}

/// Only one thread at a time has anything to do with the stage, so this never waits.
fn lock(stage: &Mutex<Stage>) -> MutexGuard<'_, Stage> {
    // An engine that panicked is replaced; the connections around it are still good.
    stage.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a stream ended early.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stopped {
    /// Ready to show.
    NoSound(String),
    #[cfg_attr(
        not(any(not(windows), feature = "portable-audio", test)),
        allow(dead_code)
    )]
    EngineBroke,
}

/// A run of failures to open a device.
struct Trouble {
    since: Instant,
    reported: Option<String>,
}

impl Default for Trouble {
    fn default() -> Self {
        Self {
            since: Instant::now(),
            reported: None,
        }
    }
}

/// Play until told to stop. `play` opens the default device and returns when its stream has ended, for whatever
/// reason; then it is called again.
fn keep_playing(
    stage: &Mutex<Stage>,
    control: &backend::Control,
    mut play: impl FnMut() -> Result<(), Stopped>,
) {
    let mut trouble = Trouble::default();
    while !control.stopping() {
        let started = Instant::now();
        let outcome =
            catch_unwind(AssertUnwindSafe(&mut play)).unwrap_or(Err(Stopped::EngineBroke));
        if started.elapsed() > PATIENCE {
            // It had been playing until now, so whatever happened is new.
            trouble = Trouble::default();
        }
        let message = match outcome {
            Ok(()) => continue,
            Err(Stopped::NoSound(message)) => message,
            Err(Stopped::EngineBroke) => {
                lock(stage).engine_broke();
                "The sound engine keeps failing. Try another sound or a new song.".into()
            }
        };
        // At start-up say so at once; when a device vanishes, give its successor a moment.
        let settled = trouble.since.elapsed() >= PATIENCE || lock(stage).epochs == 0;
        if settled && trouble.reported.as_ref() != Some(&message) {
            lock(stage).report(Report::Failed {
                message: message.clone(),
            });
            trouble.reported = Some(message);
        }
        let pause = if settled { RETRY } else { PATIENCE / 6 };
        let silently = || lock(stage).run_silently(control, pause);
        match catch_unwind(AssertUnwindSafe(silently)) {
            // Whoever asked wants an answer, even if it is the same as before.
            Ok(true) => trouble.reported = None,
            Ok(false) => {}
            Err(_) => {
                lock(stage).engine_broke();
                thread::sleep(PATIENCE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{bridge, wake::WakeThread};
    use std::cell::RefCell;

    #[test]
    fn refusals_say_what_to_do() {
        for refusal in [
            Refusal::Unsupported,
            Refusal::NotFaster,
            Refusal::Forbidden,
            Refusal::Busy,
            Refusal::Other(-5),
        ] {
            let text = refusal.explain();
            assert!(
                text.ends_with('.') && text.contains("fast response"),
                "{text}"
            );
        }
    }

    pub(super) use super::lock as lock_stage;

    pub(super) fn stage() -> (Mutex<Stage>, Consumer<Report>, WakeThread) {
        let wake = WakeThread::start(|| {});
        let end = bridge::bridge(wake.waker()).audio;
        let (reports, theirs) = RingBuffer::new(64);
        let stage = Stage {
            end,
            rig: None,
            epochs: 0,
            gauges: Arc::default(),
            reports,
            waker: wake.waker(),
        };
        (Mutex::new(stage), theirs, wake)
    }

    #[test]
    fn a_missing_device_is_reported_once_and_the_engine_runs_on() {
        let (stage, mut reports, _wake) = stage();
        let control = backend::Control::new(false).unwrap();
        let tries = RefCell::new(0);
        keep_playing(&stage, &control, || {
            *tries.borrow_mut() += 1;
            // As if somebody pressed "Try again" the first time.
            match *tries.borrow() {
                1 | 2 => control.reopen(),
                _ => control.stop(),
            }
            Err(Stopped::NoSound("No speakers.".into()))
        });
        let failed = Report::Failed {
            message: "No speakers.".into(),
        };
        let told: Vec<Report> = std::iter::from_fn(|| reports.pop().ok()).collect();
        assert_eq!(told[0], failed, "at once at start-up: {told:?}");
        assert!(matches!(told[1], Report::NewEngine(id) if id.sample_rate == 48_000.0));
        assert_eq!(*tries.borrow(), 3);
        assert!(lock(&stage).rig.is_some(), "it runs without a device");
    }

    #[test]
    fn an_engine_that_panics_is_replaced() {
        let (stage, mut reports, _wake) = stage();
        let control = backend::Control::new(false).unwrap();
        let mut first = true;
        keep_playing(&stage, &control, || {
            let id = lock(&stage).rig_for(44_100).id;
            if std::mem::take(&mut first) {
                control.reopen();
                return Err(Stopped::EngineBroke);
            }
            assert!(id.epoch > 1, "not the broken one");
            control.stop();
            Ok(())
        });
        let told: Vec<Report> = std::iter::from_fn(|| reports.pop().ok()).collect();
        assert!(told.contains(&Report::EngineRestarted), "{told:?}");
    }

    #[test]
    fn droppable_reports_reserve_slots_for_engine_lifecycle() {
        let (stage, mut reports, _wake) = stage();
        for _ in 0..100 {
            lock(&stage).report(Report::Failed {
                message: "churn".into(),
            });
        }
        let id = EngineId {
            epoch: 2,
            sample_rate: 48_000.0,
        };
        lock(&stage).report(Report::EngineRestarted);
        lock(&stage).report(Report::NewEngine(id));
        let told: Vec<Report> = std::iter::from_fn(|| reports.pop().ok()).collect();
        assert!(told.contains(&Report::EngineRestarted), "{told:?}");
        assert!(told.contains(&Report::NewEngine(id)), "{told:?}");
    }

    /// The whole way through the system's own sound, in silence. With `--features portable-audio` Windows takes
    /// the way of the others: `cargo test -p roadie silence -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a sound device"]
    fn silence_plays_changes_over_and_stops() {
        let wake = WakeThread::start(|| {});
        let end = bridge::bridge(wake.waker()).audio;
        let mut host = AudioHost::start(end, wake.waker()).unwrap();
        let mut play = |fast: bool| {
            host.set_fast(fast);
            let start = Instant::now();
            let mut told = vec![];
            while start.elapsed() < Duration::from_millis(1500) {
                told.extend(std::iter::from_fn(|| host.next_report()));
                thread::sleep(Duration::from_millis(5));
            }
            let (ms, gaps) = (host.latency_ms(), host.underruns());
            println!("fast: {fast}, {ms:.1} ms, {gaps} gaps, {told:#?}");
            told
        };
        let first = play(false);
        assert!(matches!(first[0], Report::NewEngine(_)), "{first:?}");
        assert!(matches!(&first[1], Report::Opened(info) if !info.exclusive));
        // Whoever sits at this computer may be listening to something.
        if !FAST_SILENCES_OTHERS {
            let second = play(true);
            let new = |r: &Report| matches!(r, Report::NewEngine(_));
            assert!(!second.iter().any(new), "the song carries on");
            play(false);
        }
        let stopping = Instant::now();
        drop(host);
        assert!(stopping.elapsed() < Duration::from_millis(800));
    }
}
