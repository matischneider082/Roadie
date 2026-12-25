//! A real guitar, or anything else plugged into an audio input, for sounds that are made from it.
//!
//! A [`GuitarIn`] exists only while somebody plays through such a sound and has switched the input on. Making one
//! opens the input and dropping it closes it. What arrives goes through a [`feed`] to the audio thread and is
//! heard there; it is not kept, written or sent anywhere.

use super::{
    ear::{self, Input, Listener, Listening, Report, Sink, Wish},
    feed::{self, Feed, Gauge, Tap},
    wake::Waker,
};
use rtrb::Producer;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc, Mutex, MutexGuard, PoisonError,
};

/// The way to the audio thread for an input that has just been opened. It outlives the inputs.
#[derive(Clone)]
pub struct Socket(Arc<Mutex<Producer<Box<Feed>>>>);

impl Socket {
    pub fn new(feeds: Producer<Box<Feed>>) -> Self {
        Self(Arc::new(Mutex::new(feeds)))
    }

    /// The feed comes back when there is no room, because nobody has taken the last ones yet.
    pub fn plug(&self, feed: Box<Feed>) -> Option<Box<Feed>> {
        let mut feeds: MutexGuard<_> = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match feeds.push(feed) {
            Ok(()) => None,
            Err(rtrb::PushError::Full(feed)) => Some(feed),
        }
    }
}

/// What the interface wants to know all the time.
#[derive(Default)]
struct Meter {
    /// The loudest sample since somebody looked, as a float.
    peak: AtomicU32,
    /// Milliseconds of sound that arrive at a time.
    portion_ms: AtomicU32,
    feed: Mutex<Option<Arc<Gauge>>>,
}

fn load(number: &AtomicU32) -> f32 {
    f32::from_bits(number.load(Ordering::Relaxed))
}

/// How inputs are found and opened.
#[derive(Clone, Copy)]
pub struct Way {
    run: fn(&mut Listener),
    inputs: fn() -> Vec<Input>,
}

impl Way {
    pub const SYSTEM: Self = Self {
        run: ear::run,
        inputs: ear::inputs,
    };

    /// Every input there is, the usual one first. Opens none of them. Takes a moment, so not on the interface's
    /// thread.
    pub fn inputs(self) -> Vec<Input> {
        (self.inputs)()
    }
}

/// Handle on an open input; dropping it closes the input.
pub struct GuitarIn {
    listening: Listening,
    meter: Arc<Meter>,
}

impl GuitarIn {
    /// Start listening. `wanted` is the [`Input::id`] chosen earlier; `None` follows the system. Never fails:
    /// look at the reports for the outcome.
    pub fn open(wanted: Option<String>, way: Way, socket: Socket, waker: Waker) -> Self {
        let meter = Arc::new(Meter::default());
        let sink = Box::new(ToEngine {
            socket,
            meter: meter.clone(),
            tap: None,
            waiting: None,
            rate: 48_000.0,
            told: 0.0,
        });
        let wish = Wish {
            input: wanted,
            quick: true,
        };
        Self {
            listening: Listening::start("guitar-input", wish, sink, waker, way.run),
            meter,
        }
    }

    pub fn next_report(&mut self) -> Option<Report> {
        self.listening.next_report()
    }

    /// Try again now, for example after the privacy settings were changed.
    pub fn retry(&self) {
        self.listening.retry();
    }

    /// The loudest sample since the last call, 0..=1.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.meter.peak.swap(0, Ordering::Relaxed)).min(1.0)
    }

    /// From the string to the engine, in milliseconds. The way from there to the speakers comes on top.
    pub fn delay_ms(&self) -> f32 {
        let feed = self
            .meter
            .feed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let waits = feed.as_ref().map_or(0.0, |gauge| gauge.wait_ms());
        waits + load(&self.meter.portion_ms)
    }
}

/// Hands what arrives to the audio thread.
struct ToEngine {
    socket: Socket,
    meter: Arc<Meter>,
    tap: Option<Tap>,
    /// A feed the audio thread had no time for yet.
    waiting: Option<Box<Feed>>,
    rate: f32,
    /// The level the interface was last woken for.
    told: f32,
}

impl Sink for ToEngine {
    fn begin(&mut self, rate: f32) {
        let (tap, feed) = feed::pair(rate);
        *self
            .meter
            .feed
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(feed.gauge());
        self.waiting = self.socket.plug(Box::new(feed));
        (self.tap, self.rate) = (Some(tap), rate.max(1.0));
    }

    fn take(&mut self, samples: &[f32]) -> bool {
        if let Some(feed) = self.waiting.take() {
            self.waiting = self.socket.plug(feed);
        }
        if let Some(tap) = &mut self.tap {
            tap.push(samples);
        }
        let ms = samples.len() as f32 / self.rate * 1000.0;
        self.meter.portion_ms.store(ms.to_bits(), Ordering::Relaxed);
        let loudest = samples.iter().fold(0.0f32, |p, x| p.max(x.abs()));
        let before = load(&self.meter.peak);
        if loudest > before {
            self.meter.peak.store(loudest.to_bits(), Ordering::Relaxed);
        }
        // Only what would move the meter is worth a picture.
        let news = (loudest - self.told).abs() > 0.004 + self.told * 0.1;
        if news {
            self.told = loudest;
        }
        news
    }

    fn end(&mut self) {
        // The feed notices, plays what is left and fades out.
        (self.tap, self.waiting) = (None, None);
        *self
            .meter
            .feed
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }
}

#[cfg(test)]
pub(crate) mod pretend {
    //! An input without any hardware: an A at 110 Hz that can be unplugged, in portions of 3 ms.

    use super::Way;
    use crate::host::ear::{Input, Inputs, Stream, Trouble, Wish};
    use std::{
        sync::atomic::{AtomicBool, AtomicU32, Ordering},
        thread,
        time::{Duration, Instant},
    };

    pub const HZ: f32 = 110.0;
    const RATE: f64 = 48_000.0;
    const PORTION: usize = 144;

    /// Of the tone, as a float.
    static LEVEL: AtomicU32 = AtomicU32::new(0);
    pub static UNPLUGGED: AtomicBool = AtomicBool::new(false);
    /// Inputs open now.
    pub static OPEN: AtomicU32 = AtomicU32::new(0);

    pub fn play(level: f32) {
        LEVEL.store(level.to_bits(), Ordering::Relaxed);
    }

    pub const WAY: Way = Way {
        run: |listener| listener.keep_listening(&Pretend),
        inputs: || Pretend.list(),
    };

    struct Pretend;

    struct Tone {
        began: Instant,
        sent: usize,
    }

    impl Inputs for Pretend {
        type Stream = Tone;
        fn list(&self) -> Vec<Input> {
            let input = |id: &str, name: &str, is_default| Input {
                id: id.into(),
                name: name.into(),
                is_default,
            };
            let mut all = vec![input("mic", "Microphone Array", true)];
            if !UNPLUGGED.load(Ordering::SeqCst) {
                all.push(input("box", "Line (audio interface)", false));
            }
            all
        }
        fn open(&self, wish: &Wish) -> Result<(Tone, Input), Trouble> {
            assert!(wish.quick);
            let wanted = wish.input.as_deref().unwrap_or("mic");
            let all = self.list();
            let input = all.into_iter().find(|i| i.id == wanted);
            let input = input.ok_or(Trouble::Gone)?;
            OPEN.fetch_add(1, Ordering::SeqCst);
            let tone = Tone {
                began: Instant::now(),
                sent: 0,
            };
            Ok((tone, input))
        }
    }

    impl Stream for Tone {
        fn rate(&self) -> f32 {
            RATE as f32
        }
        fn start(&mut self) -> Result<(), Trouble> {
            Ok(())
        }
        fn next(&mut self, each: &mut dyn FnMut(&[f32])) -> Result<(), Trouble> {
            if UNPLUGGED.load(Ordering::SeqCst) {
                return Err(Trouble::Gone);
            }
            let due = Duration::from_secs_f64((self.sent + PORTION) as f64 / RATE);
            thread::sleep(due.saturating_sub(self.began.elapsed()));
            let level = f32::from_bits(LEVEL.load(Ordering::Relaxed));
            let turn = f64::from(HZ) / RATE * std::f64::consts::TAU;
            let samples: Vec<f32> = (self.sent..self.sent + PORTION)
                .map(|i| (i as f64 * turn).sin() as f32 * level)
                .collect();
            self.sent += PORTION;
            each(&samples);
            Ok(())
        }
    }

    impl Drop for Tone {
        fn drop(&mut self) {
            OPEN.fetch_sub(1, Ordering::SeqCst);
        }
    }
}
