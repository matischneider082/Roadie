//! Listening to a microphone or audio input.
//!
//! A [`Listener`] on a thread of its own opens an input and hands what arrives to a [`Sink`]. There are two:
//!
//! * the tuner's [`Ear`], which exists only while the tuner is open with the microphone chosen. The sound goes
//!   straight into a [`PitchFinder`], which looks at the last third of a second and forgets the rest. Only
//!   [`Heard`], four numbers at a time, leaves the thread.
//! * the guitar input, see [`guitar`](super::guitar), for sounds that are made from it.
//!
//! Making either of them opens the input and dropping it closes it again, so that the system shows its
//! microphone symbol for exactly that long. Sound is never stored, written or sent anywhere.
//!
//! ```ignore
//! let mut ear = Ear::open(chosen_input_id, waker);
//! let (low, high) = tuner.range();
//! ear.listen_between(low, high);
//! // Every frame:
//! while let Some(report) = ear.next_report() { /* remember it for the interface */ }
//! while let Some((heard, at)) = ear.next_heard() { tuner.hear_sound(&heard, seconds(at)); }
//! ```
//!
//! Other programs can keep using the same input. When an input disappears or cannot be opened, the thread
//! keeps trying and says why in plain words. [`wasapi`] opens inputs on Windows, [`portable`] elsewhere.

#[cfg(any(not(windows), feature = "portable-audio"))]
mod portable;
#[cfg(not(any(not(windows), feature = "portable-audio")))]
mod wasapi;

#[cfg(any(not(windows), feature = "portable-audio"))]
use portable as backend;
#[cfg(not(any(not(windows), feature = "portable-audio")))]
use wasapi as backend;

use super::{
    system::{self, NAME},
    wake::Waker,
};
use rh_tuner::{Heard, PitchFinder};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// How long to wait before trying an input again that could not be opened.
const RETRY: Duration = Duration::from_secs(2);
/// An input that delivers nothing for this long has stopped working.
const STALLED: Duration = Duration::from_secs(2);
/// Not even the quietest room is this silent for this long, so something is switched off.
const DEAD_SILENCE: Duration = Duration::from_millis(1500);
/// Channels compared to find the one the guitar is plugged into.
const MOST_CHANNELS: usize = 16;

/// Open the page of the system's settings about microphones. Linux has none.
pub fn open_privacy_settings() -> io::Result<()> {
    let page = if cfg!(windows) {
        "ms-settings:privacy-microphone"
    } else {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
    };
    system::open(page)
}

/// Where that page is, for when it does not open by itself.
pub const PRIVACY_PAGE: &str = if cfg!(target_os = "macos") {
    "Open System Settings, then Privacy & Security, then Microphone."
} else {
    "Open the Windows settings, then Privacy & security, then Microphone."
};

/// A microphone or the input of an audio interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    /// Stays the same when the device is unplugged and comes back; for [`Ear::open`].
    pub id: String,
    pub name: String,
    /// The one the system uses unless told otherwise.
    pub is_default: bool,
}

/// News for the interface. Rare, so it may carry text.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// Everything that can be listened to. Sent first, and again when something is plugged in.
    Inputs(Vec<Input>),
    /// This input is open.
    Listening(Input),
    /// True when the input delivers perfect silence: muted, or held back by the system. See
    /// [`SILENT`]. False when there is sound after all.
    Silent(bool),
    Failed(Trouble),
}

/// Shown while [`Report::Silent`] is true.
pub const SILENT: &str = if cfg!(target_os = "macos") {
    "This input is completely silent. Check that the microphone is not muted, and that Roadie is \
     switched on in System Settings under Privacy & Security, Microphone."
} else if cfg!(windows) {
    "This input is completely silent. Check that the microphone is not muted, \
     and that Windows lets desktop apps use it."
} else {
    "This input is completely silent. Check that the microphone is not muted, \
     and that it is the one chosen in your sound settings."
};

/// Why an input cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// There is no microphone at all.
    Nothing,
    /// The chosen input is not plugged in any more.
    Gone,
    /// The privacy settings forbid it. Offer [`open_privacy_settings`] when [`Trouble::is_privacy`].
    Blocked,
    /// Another program has it to itself.
    Busy,
    /// The system's sound service is not running.
    NoService,
    Other(i32),
}

impl Trouble {
    /// What went wrong and what to do about it.
    pub fn explain(self) -> String {
        match self {
            Self::Nothing => "No microphone was found. Plug one in, or connect the guitar to an audio input.".into(),
            Self::Gone => "The chosen microphone is not connected. Plug it in again, or choose another one.".into(),
            Self::Blocked if cfg!(windows) => "Windows does not let this app use the microphone. In the Windows settings, open Privacy & security, then Microphone, and switch on \"Let desktop apps access your microphone\".".into(),
            Self::Blocked if cfg!(target_os = "macos") => "macOS does not let this app use the microphone. In System Settings, open Privacy & Security, then Microphone, and switch on Roadie.".into(),
            Self::Blocked => "Your account on this computer may not use the microphone. Ask whoever looks after the computer to add it to the group \"audio\", then sign in again.".into(),
            Self::Busy => "Another program is using this microphone all by itself. Close it, then try again.".into(),
            Self::NoService if cfg!(windows) => "The Windows audio service is not running. Restarting the computer usually helps.".into(),
            Self::NoService => "The sound system is not running. Restarting the computer usually helps.".into(),
            Self::Other(_) => format!("{NAME} could not open the microphone. Try another one, or restart the computer."),
        }
    }

    /// Whether [`open_privacy_settings`] would help.
    pub fn is_privacy(self) -> bool {
        self == Self::Blocked && !cfg!(target_os = "linux")
    }
}

/// Handle on a listening thread; dropping it closes the input.
pub(super) struct Listening {
    control: Arc<Control>,
    reports: Consumer<Report>,
    thread: Option<JoinHandle<()>>,
}

impl Listening {
    /// Never fails: look at the reports for the outcome. `run` is that of the backend, or a test's own.
    pub(super) fn start(
        name: &str,
        wish: Wish,
        sink: Box<dyn Sink>,
        waker: Waker,
        run: impl FnOnce(&mut Listener) + Send + 'static,
    ) -> Self {
        let control = Arc::new(Control::default());
        let (reports_tx, reports) = RingBuffer::new(32);
        let mut listener = Listener {
            control: control.clone(),
            wish,
            sink,
            reports: reports_tx,
            waker,
        };
        let thread = thread::Builder::new()
            .name(name.into())
            .spawn(move || run(&mut listener))
            .expect("start a listening thread");
        Self {
            control,
            reports,
            thread: Some(thread),
        }
    }

    pub(super) fn next_report(&mut self) -> Option<Report> {
        self.reports.pop().ok()
    }

    /// Try again now, for example after the privacy settings were changed.
    pub(super) fn retry(&self) {
        self.control.look_again.store(true, Ordering::Release);
        self.wake_thread();
    }

    fn wake_thread(&self) {
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Release);
        self.wake_thread();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Every input there is, the preferred one first. Opens none of them. Takes a moment, so not on the interface's
/// thread.
pub fn inputs() -> Vec<Input> {
    backend::inputs()
}

/// Opens inputs the way this system does it.
pub(super) fn run(listener: &mut Listener) {
    backend::run(listener);
}

/// The tuner's ear.
pub struct Ear {
    listening: Listening,
    range: Arc<Range>,
    heard: Consumer<(Heard, Instant)>,
}

impl Ear {
    /// Start listening. `wanted` is the [`Input::id`] chosen earlier; `None` follows the system. Never
    /// fails: look at the reports for the outcome.
    pub fn open(wanted: Option<String>, waker: Waker) -> Self {
        Self::open_with(wanted, waker, run)
    }

    fn open_with(
        wanted: Option<String>,
        waker: Waker,
        run: impl FnOnce(&mut Listener) + Send + 'static,
    ) -> Self {
        // Readings for a second and a half, in case the interface is busy.
        let (heard_tx, heard) = RingBuffer::new(75);
        let range = Arc::new(Range::default());
        let sink = Box::new(Pitches {
            range: range.clone(),
            heard: heard_tx,
            finder: None,
        });
        let wish = Wish {
            input: wanted,
            quick: false,
        };
        Self {
            listening: Listening::start("tuner-ear", wish, sink, waker, run),
            range,
            heard,
        }
    }

    pub fn next_report(&mut self) -> Option<Report> {
        self.listening.next_report()
    }

    /// What was heard and when, about 50 times a second, for `Tuner::hear_sound`.
    pub fn next_heard(&mut self) -> Option<(Heard, Instant)> {
        self.heard.pop().ok()
    }

    /// Only listen for pitches between these, in hertz; see `Tuner::range`.
    pub fn listen_between(&self, low: f32, high: f32) {
        self.range.low.store(low.to_bits(), Ordering::Relaxed);
        self.range.high.store(high.to_bits(), Ordering::Relaxed);
        self.range.is_new.store(true, Ordering::Release);
    }

    /// Try again now, for example after the privacy settings were changed.
    pub fn retry(&self) {
        self.listening.retry();
    }
}

#[derive(Default)]
struct Range {
    is_new: AtomicBool,
    low: AtomicU32,
    high: AtomicU32,
}

/// Finds pitches in what arrives.
struct Pitches {
    range: Arc<Range>,
    heard: Producer<(Heard, Instant)>,
    finder: Option<PitchFinder>,
}

impl Sink for Pitches {
    fn begin(&mut self, rate: f32) {
        self.finder = Some(PitchFinder::new(rate));
        self.range.is_new.store(true, Ordering::Release);
    }

    fn take(&mut self, samples: &[f32]) -> bool {
        let Some(finder) = &mut self.finder else {
            return false;
        };
        if self.range.is_new.swap(false, Ordering::AcqRel) {
            let load = |bits: &AtomicU32| f32::from_bits(bits.load(Ordering::Relaxed));
            let (low, high) = (load(&self.range.low), load(&self.range.high));
            if low > 0.0 && high > low {
                finder.set_range(low, high);
            }
        }
        let (mut news, heard) = (false, &mut self.heard);
        finder.feed(samples, |found| {
            news |= heard.push((found, Instant::now())).is_ok();
        });
        news
    }
}

/// Requests to a listening thread, which looks at them every 10 ms or so.
#[derive(Default)]
pub(super) struct Control {
    stop: AtomicBool,
    /// Devices came or went, or the user asked to try again.
    look_again: AtomicBool,
}

impl Control {
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

// ---------------------------------------------------------------- the thread

/// Which input, and how.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Wish {
    /// The [`Input::id`] chosen earlier; `None` follows the system.
    pub input: Option<String>,
    /// Somebody plays through it, so it should arrive in portions as small as the device can do.
    pub quick: bool,
}

/// What becomes of the sound. Everything here happens on the listening thread.
pub(super) trait Sink: Send {
    /// An input is open, and from now on so many samples arrive each second.
    fn begin(&mut self, rate: f32);
    /// Some more of it, one channel. True when the interface should have a look.
    fn take(&mut self, samples: &[f32]) -> bool;
    /// The input is closed. Another one may follow.
    fn end(&mut self) {}
}

/// The inputs of this computer.
pub(super) trait Inputs {
    type Stream: Stream;
    /// Everything that is plugged in and switched on, the preferred one first.
    fn list(&self) -> Vec<Input>;
    /// Open the chosen one, or the one the system prefers.
    fn open(&self, wish: &Wish) -> Result<(Self::Stream, Input), Trouble>;
}

/// An open input. Dropping it closes it.
pub(super) trait Stream {
    fn rate(&self) -> f32;
    fn start(&mut self) -> Result<(), Trouble>;
    /// Wait for sound and pass on everything that has arrived, one channel of it. Returns without any when
    /// it is time to look at the requests.
    fn next(&mut self, each: &mut dyn FnMut(&[f32])) -> Result<(), Trouble>;
}

pub(super) struct Listener {
    control: Arc<Control>,
    wish: Wish,
    sink: Box<dyn Sink>,
    reports: Producer<Report>,
    waker: Waker,
}

impl Listener {
    pub(super) fn keep_listening(&mut self, devices: &impl Inputs) {
        let mut listed = None;
        let mut told = None;
        while !self.control.stopping() {
            self.control.look_again.store(false, Ordering::Release);
            let inputs = devices.list();
            if listed.as_ref() != Some(&inputs) {
                self.report(Report::Inputs(inputs.clone()));
                listed = Some(inputs.clone());
            }
            let outcome = self.listen(devices, &inputs);
            self.sink.end();
            let Err(trouble) = outcome else {
                // Stopped, or the inputs changed.
                told = None;
                continue;
            };
            if told != Some(trouble) {
                if let Trouble::Other(code) = trouble {
                    // A number helps nobody who wants to play, only whoever looks for the reason.
                    eprintln!("The microphone could not be opened: error {code:08X}");
                }
                self.report(Report::Failed(trouble));
                told = Some(trouble);
            }
            self.pause();
        }
    }

    /// Wait before trying again, unless there is a reason to do so at once.
    fn pause(&self) {
        let until = Instant::now() + RETRY;
        while !self.control.stopping() && !self.control.look_again.load(Ordering::Acquire) {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return;
            };
            thread::park_timeout(left);
        }
    }

    fn report(&mut self, report: Report) {
        let _ = self.reports.push(report);
        self.waker.wake();
    }

    /// Listen to one input until told to stop, or until devices change.
    fn listen(&mut self, devices: &impl Inputs, inputs: &[Input]) -> Result<(), Trouble> {
        let (mut stream, opened) = devices.open(&self.wish)?;
        let known = inputs.iter().find(|input| input.id == opened.id).cloned();
        self.sink.begin(stream.rate());
        stream.start()?;
        self.report(Report::Listening(known.unwrap_or(opened)));
        // Headphones that come or go are no reason to interrupt.
        let unchanged = || devices.list() == inputs;
        self.follow(&mut stream, &unchanged)
    }

    fn follow(
        &mut self,
        stream: &mut impl Stream,
        unchanged: &dyn Fn() -> bool,
    ) -> Result<(), Trouble> {
        let mut silence = Silence::default();
        while !self.control.stopping() {
            if self.control.look_again.swap(false, Ordering::AcqRel) && !unchanged() {
                break;
            }
            let (mut news, mut sound) = (false, false);
            let sink = &mut self.sink;
            stream.next(&mut |samples| {
                sound |= samples.iter().any(|x| *x != 0.0);
                news |= sink.take(samples);
            })?;
            if news {
                self.waker.wake();
            }
            if let Some(silent) = silence.notice(sound, Instant::now()) {
                self.report(Report::Silent(silent));
            }
        }
        Ok(())
    }
}

/// Notices an input that delivers nothing but zeros.
#[derive(Default)]
struct Silence {
    since: Option<Instant>,
    told: bool,
}

impl Silence {
    /// Returns a change worth telling.
    fn notice(&mut self, sound: bool, now: Instant) -> Option<bool> {
        if sound {
            self.since = None;
            return std::mem::take(&mut self.told).then_some(false);
        }
        let since = *self.since.get_or_insert(now);
        if self.told || now.duration_since(since) < DEAD_SILENCE {
            return None;
        }
        self.told = true;
        Some(true)
    }
}

/// Picks the channel with the guitar in it. An audio interface has several inputs, and mixing them
/// would add the noise of the empty ones, or cancel two microphones against each other.
pub(super) struct Mix {
    /// Recent loudness of each channel, as power.
    power: [f32; MOST_CHANNELS],
    chosen: usize,
    /// What is left of it after a hundredth of a second.
    memory: f32,
}

impl Mix {
    /// Another channel must be this many times louder to take over, so that two microphones that
    /// hear the same do not take turns.
    const LOUDER: f32 = 4.0;

    fn new(wish: &Wish) -> Self {
        Self {
            power: [0.0; MOST_CHANNELS],
            chosen: 0,
            // For the tuner a second or so, longer than the gap between two plucks. Somebody who plays through
            // it rests for longer, and the first note after that should not come from somewhere else.
            memory: if wish.quick { 0.9995 } else { 0.99 },
        }
    }

    pub(super) fn pick(&mut self, frames: &[f32], channels: usize, mono: &mut [f32]) {
        let compared = channels.min(MOST_CHANNELS);
        let count = mono.len().max(1) as f32;
        let memory = self.memory.powf(count / 480.0);
        let heard_before = self.power[..compared].iter().any(|p| *p > 0.0);
        for (channel, power) in self.power[..compared].iter_mut().enumerate() {
            let own = frames.iter().skip(channel).step_by(channels);
            let now = own.map(|x| x * x).sum::<f32>() / count;
            *power = now.max(*power * memory);
        }
        let power = &self.power[..compared];
        let loudest = (0..compared).max_by(|a, b| power[*a].total_cmp(&power[*b]));
        let before = self.chosen;
        if let Some(loudest) = loudest {
            if self.chosen >= compared || power[loudest] > Self::LOUDER * power[self.chosen] {
                self.chosen = loudest;
            }
        }
        let own = frames.iter().skip(self.chosen).step_by(channels);
        for (out, x) in mono.iter_mut().zip(own) {
            *out = *x;
        }
        if self.chosen != before && before < channels && heard_before {
            // From one to the other without an edge.
            let left = frames.iter().skip(before).step_by(channels);
            for (i, (out, x)) in mono.iter_mut().zip(left).enumerate() {
                *out = x + (*out - x) * (i as f32 / count);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::wake::WakeThread;
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn troubles_are_in_plain_words() {
        for trouble in [
            Trouble::Nothing,
            Trouble::Gone,
            Trouble::Blocked,
            Trouble::Busy,
            Trouble::NoService,
            Trouble::Other(-5),
        ] {
            let text = trouble.explain();
            assert!(text.ends_with('.') && !text.contains("HRESULT"), "{text}");
            assert!(!text.contains("error"), "a number helps nobody: {text}");
            assert!(!text.contains("This user"), "that is who reads it: {text}");
            assert_eq!(trouble.is_privacy(), text.contains("Privacy"));
        }
    }

    #[test]
    fn the_channel_with_the_guitar_is_picked() {
        let mut mix = Mix::new(&Wish::default());
        let mut mono = [0.0; 480];
        // The guitar is in the third of four inputs.
        let frames: Vec<f32> = (0..4 * 480)
            .map(|i| [0.001, 0.0, 0.3, 0.02][i % 4])
            .collect();
        mix.pick(&frames, 4, &mut mono);
        assert_eq!(mono, [0.3; 480]);
        // A moment of silence does not hand over to another one.
        let quiet: Vec<f32> = (0..4 * 480)
            .map(|i| [0.01, 0.0, 0.0, 0.01][i % 4])
            .collect();
        mix.pick(&quiet, 4, &mut mono);
        assert_eq!(mix.chosen, 2);
        let mut steps = vec![];
        for _ in 0..1000 {
            mix.pick(&quiet, 4, &mut mono);
            steps.extend(mono.windows(2).map(|w| (w[1] - w[0]).abs()));
        }
        assert_ne!(mix.chosen, 2);
        assert!(steps.iter().all(|s| *s < 1e-4), "no edge when it changes");
        // Whoever plays through it can rest for longer.
        let quick = Wish {
            quick: true,
            ..Wish::default()
        };
        let mut mix = Mix::new(&quick);
        mix.pick(&frames, 4, &mut mono);
        for _ in 0..1000 {
            mix.pick(&quiet, 4, &mut mono);
        }
        assert_eq!(mix.chosen, 2);
    }

    #[test]
    fn one_channel_and_very_many_work_too() {
        let mut mix = Mix::new(&Wish::default());
        let mut mono = [0.0; 3];
        mix.pick(&[0.1, 0.2, 0.3], 1, &mut mono);
        assert_eq!(mono, [0.1, 0.2, 0.3]);
        let frames = [0.5; 32 * 3];
        mix.pick(&frames, 32, &mut mono);
        assert_eq!(mono, [0.5; 3]);
    }

    #[test]
    fn dead_silence_is_told_once() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut silence = Silence::default();
        assert_eq!(silence.notice(false, at(0)), None);
        assert_eq!(silence.notice(false, at(1000)), None);
        assert_eq!(silence.notice(false, at(1600)), Some(true));
        assert_eq!(silence.notice(false, at(3000)), None);
        assert_eq!(silence.notice(true, at(3010)), Some(false));
        assert_eq!(silence.notice(true, at(3020)), None);
    }

    /// Reads device names only; no input is opened.
    #[test]
    fn inputs_can_be_listed_without_opening_one() {
        let all = std::thread::spawn(inputs).join().unwrap();
        assert!(all.iter().filter(|i| i.is_default).count() <= 1);
        assert!(all.iter().all(|i| !i.id.is_empty() && !i.name.is_empty()));
    }

    /// Reads device names only; no input is opened.
    #[test]
    fn a_missing_input_is_reported_and_stopping_is_quick() {
        let waking = WakeThread::start(|| {});
        let mut ear = Ear::open(Some("no such input".into()), waking.waker());
        let start = Instant::now();
        let mut failed = None;
        while failed.is_none() && start.elapsed() < Duration::from_secs(5) {
            if let Some(Report::Failed(trouble)) = ear.next_report() {
                failed = Some(trouble);
            }
            thread::sleep(Duration::from_millis(5));
        }
        // A computer without any sound service cannot even look.
        let expected = [Trouble::Gone, Trouble::NoService, Trouble::Blocked];
        assert!(expected.contains(&failed.unwrap()), "{failed:?}");
        let stopping = Instant::now();
        drop(ear);
        assert!(stopping.elapsed() < Duration::from_millis(500));
    }

    /// Inputs without any hardware: an A at 110 Hz that can be unplugged.
    #[derive(Clone, Default)]
    struct Pretend(Arc<Mutex<bool>>);

    struct Tone(u32, Pretend);

    impl Inputs for Pretend {
        type Stream = Tone;
        fn list(&self) -> Vec<Input> {
            let input = Input {
                id: "a".into(),
                name: "Guitar input".into(),
                is_default: true,
            };
            let unplugged = *self.0.lock().unwrap();
            (!unplugged).then_some(input).into_iter().collect()
        }
        fn open(&self, _: &Wish) -> Result<(Tone, Input), Trouble> {
            let input = self.list().pop().ok_or(Trouble::Nothing)?;
            Ok((Tone(0, self.clone()), input))
        }
    }

    impl Stream for Tone {
        fn rate(&self) -> f32 {
            48_000.0
        }
        fn start(&mut self) -> Result<(), Trouble> {
            Ok(())
        }
        fn next(&mut self, each: &mut dyn FnMut(&[f32])) -> Result<(), Trouble> {
            thread::sleep(Duration::from_millis(1));
            if *self.1 .0.lock().unwrap() {
                return Err(Trouble::Gone);
            }
            let wave = |i: u32| (i as f32 * 110.0 / 48_000.0 * std::f32::consts::TAU).sin();
            let samples: Vec<f32> = (self.0..self.0 + 480).map(|i| wave(i) * 0.3).collect();
            self.0 += 480;
            each(&samples);
            Ok(())
        }
    }

    #[test]
    fn a_tone_is_heard_until_the_input_is_unplugged() {
        let waking = WakeThread::start(|| {});
        let inputs = Pretend::default();
        let theirs = inputs.clone();
        let run = move |listener: &mut Listener| listener.keep_listening(&theirs);
        let mut ear = Ear::open_with(None, waking.waker(), run);
        ear.listen_between(60.0, 400.0);
        let start = Instant::now();
        let mut pitch = None;
        while pitch.is_none() && start.elapsed() < Duration::from_secs(20) {
            let hz = ear.next_heard().map(|(heard, _)| heard.hz);
            pitch = hz.filter(|hz| *hz > 0.0);
        }
        assert!((pitch.unwrap() - 110.0).abs() < 1.0, "{pitch:?}");
        assert!(matches!(ear.next_report(), Some(Report::Inputs(all)) if all.len() == 1));
        assert!(matches!(ear.next_report(), Some(Report::Listening(i)) if i.id == "a"));
        *inputs.0.lock().unwrap() = true;
        let mut failed = false;
        while !failed && start.elapsed() < Duration::from_secs(20) {
            failed = matches!(ear.next_report(), Some(Report::Failed(Trouble::Gone)));
        }
        assert!(failed);
    }

    pub(super) fn try_out(mut ear: Ear, secs: f32) -> (Vec<Report>, Vec<Heard>) {
        let (mut reports, mut all) = (vec![], vec![]);
        let start = Instant::now();
        while start.elapsed().as_secs_f32() < secs {
            reports.extend(std::iter::from_fn(|| ear.next_report()));
            all.extend(std::iter::from_fn(|| ear.next_heard()).map(|(heard, _)| heard));
            thread::sleep(Duration::from_millis(10));
        }
        (reports, all)
    }

    /// Switches the microphone on for two seconds. Nothing is kept but the number of readings:
    /// `cargo test -p roadie ear -- --ignored microphone --nocapture`
    #[test]
    #[ignore = "switches the microphone on for two seconds"]
    fn microphone_delivers_fifty_readings_a_second() {
        let waking = WakeThread::start(|| {});
        let (reports, heard) = try_out(Ear::open(None, waking.waker()), 2.0);
        println!("{reports:?}\n{} readings", heard.len());
        assert!((70..=110).contains(&heard.len()), "{}", heard.len());
    }
}
