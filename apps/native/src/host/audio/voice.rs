//! What happens when the system asks for sound on a thread of its own.
//!
//! On macOS and Linux the system calls us, through `cpal`, instead of us waiting for it. [`Voice`] is what it
//! calls: it borrows the [`Stage`] for as long as the stream runs, and never waits, allocates or panics.
//! [`Flow`] is how it and the audio thread talk meanwhile, with nothing but atomic numbers.

use super::{Stage, FADE_IN_SECS};
use crate::host::{
    format::{interleave, Ramp},
    timing::LoadMeter,
};
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex, TryLockError,
    },
    thread::Thread,
    time::Instant,
};

/// Rendered at once. The system may ask for more, or for a different number each time.
const CHUNK: usize = 1024;
/// The delay comes with every call and trembles. More than this many milliseconds is a change.
const CHANGED_MS: f32 = 20.0;

/// Between a running stream and the audio thread, which it wakes when there is news.
pub struct Flow {
    listener: Thread,
    /// Asked of the stream: fade out, then be silent.
    pub leave: AtomicBool,
    /// The last of the sound has been heard.
    pub gone: AtomicBool,
    /// The engine panicked. The stream is silent from then on.
    pub broke: AtomicBool,
    /// Times the system has asked for sound.
    pub calls: AtomicU32,
    /// Times the sound ran out.
    pub gaps: AtomicU32,
    /// Times rendering took longer than the audio it produced.
    pub overruns: AtomicU32,
    /// Milliseconds until what is written now will be heard, as a float.
    delay: AtomicU32,
}

impl Flow {
    /// For the thread that will look after the stream.
    pub fn new(listener: Thread) -> Self {
        Self {
            listener,
            leave: AtomicBool::new(false),
            gone: AtomicBool::new(false),
            broke: AtomicBool::new(false),
            calls: AtomicU32::new(0),
            gaps: AtomicU32::new(0),
            overruns: AtomicU32::new(0),
            delay: AtomicU32::new(0),
        }
    }

    pub fn wake(&self) {
        self.listener.unpark();
    }

    pub fn delay_ms(&self) -> f32 {
        f32::from_bits(self.delay.load(Ordering::Relaxed))
    }
}

pub struct Voice {
    stage: Arc<Mutex<Stage>>,
    flow: Arc<Flow>,
    /// Of the device.
    rate: f32,
    channels: usize,
    /// Engine frames for each one of the device; see [`super::plan::Rates`].
    squeeze: usize,
    ramp: Ramp,
    leaving: bool,
    /// Silent frames to go before the last of the sound has been heard.
    linger: usize,
    /// The delay without its trembling.
    delay: Option<f32>,
    load: LoadMeter,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Voice {
    pub fn new(
        stage: Arc<Mutex<Stage>>,
        flow: Arc<Flow>,
        rate: u32,
        channels: u16,
        squeeze: u32,
    ) -> Self {
        let room = CHUNK * squeeze.max(1) as usize;
        Self {
            stage,
            flow,
            rate: rate as f32,
            channels: usize::from(channels).max(1),
            squeeze: squeeze.max(1) as usize,
            ramp: Ramp::up((FADE_IN_SECS * rate as f32) as u32),
            leaving: false,
            linger: 0,
            delay: None,
            load: LoadMeter::default(),
            left: vec![0.0; room],
            right: vec![0.0; room],
        }
    }

    /// Fill `out` with sound that will be heard in `delay_ms`. Real-time safe.
    pub fn fill<T: Copy>(&mut self, out: &mut [T], delay_ms: f32, convert: impl Fn(f32) -> T) {
        self.flow.calls.fetch_add(1, Ordering::Relaxed);
        self.flow.delay.store(delay_ms.to_bits(), Ordering::Relaxed);
        let frames = out.len() / self.channels;
        if self.flow.leave.load(Ordering::Acquire) && !self.leaving {
            self.leaving = true;
            self.ramp
                .down((frames as u32).max((FADE_IN_SECS * self.rate) as u32));
            self.linger = (delay_ms.clamp(0.0, 500.0) / 1000.0 * self.rate) as usize;
        }
        if self.ramp.silent() || self.flow.broke.load(Ordering::Relaxed) {
            // Not from the engine, which should lose no time while nobody hears it.
            out.fill(convert(0.0));
            self.linger = self.linger.saturating_sub(frames);
            if self.linger == 0 {
                self.flow.gone.store(true, Ordering::Release);
                self.flow.wake();
            }
            return;
        }
        let delay = match self.delay {
            Some(ms) if (delay_ms - ms).abs() < CHANGED_MS => ms + (delay_ms - ms) * 0.05,
            _ => delay_ms,
        };
        self.delay = Some(delay);
        if !self.play(out, delay, &convert) {
            out.fill(convert(0.0));
        }
    }

    /// False when there is no engine to play.
    fn play<T: Copy>(&mut self, out: &mut [T], delay_ms: f32, convert: &impl Fn(f32) -> T) -> bool {
        // Free for as long as the stream runs. If it ever were not, a moment of silence beats waiting.
        let mut stage = match self.stage.try_lock() {
            Ok(stage) => stage,
            Err(TryLockError::Poisoned(stage)) => stage.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        let Stage { end, rig, .. } = &mut *stage;
        let Some(rig) = rig else {
            return false;
        };
        let started = Instant::now();
        let all = out.len() / self.channels;
        let mut done = 0;
        for piece in out.chunks_mut(CHUNK * self.channels) {
            let frames = piece.len() / self.channels;
            end.heard_in(delay_ms + 1000.0 * done as f32 / self.rate);
            done += frames;
            let made = frames * self.squeeze;
            let (left, right) = (&mut self.left[..made], &mut self.right[..made]);
            let render = AssertUnwindSafe(|| end.render(rig, left, right));
            if catch_unwind(render).is_err() {
                self.flow.broke.store(true, Ordering::Release);
                self.flow.wake();
                return false;
            }
            squeeze(&mut self.left[..made], self.squeeze);
            squeeze(&mut self.right[..made], self.squeeze);
            let (left, right) = (&mut self.left[..frames], &mut self.right[..frames]);
            self.ramp.apply(left, right);
            interleave(left, right, piece, self.channels, convert);
        }
        let spent = started.elapsed().as_secs_f64();
        let audio = self.record_timing(spent, all);
        rig.engine.set_load(self.load.update(spent, audio));
        true
    }

    fn record_timing(&self, spent: f64, frames: usize) -> f64 {
        let audio = frames as f64 / f64::from(self.rate);
        // Catch deadline misses even when a backend (such as CoreAudio) does not emit Xrun.
        if frames >= 16 && spent > audio {
            self.flow.overruns.fetch_add(1, Ordering::Relaxed);
        }
        audio
    }
}

/// Make one frame of every `by`, at the start of the buffer. Averaging them is good enough for a telephone.
fn squeeze(samples: &mut [f32], by: usize) {
    if by < 2 {
        return;
    }
    for i in 0..samples.len() / by {
        samples[i] = samples[i * by..][..by].iter().sum::<f32>() / by as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{lock_stage, stage};
    use super::*;
    use rh_model::EngineCmd;
    use std::thread;

    fn voice(channels: u16, squeeze: u32) -> (Voice, Arc<Flow>, crate::host::wake::WakeThread) {
        let (stage, _, wake) = stage();
        let stage = Arc::new(stage);
        lock_stage(&stage).rig_for(48_000);
        let flow = Arc::new(Flow::new(thread::current()));
        let voice = Voice::new(stage, flow.clone(), 48_000 / squeeze, channels, squeeze);
        (voice, flow, wake)
    }

    #[test]
    fn fills_whatever_it_is_given() {
        for (channels, squeeze) in [(1, 1), (2, 1), (6, 1), (2, 3)] {
            let (mut voice, flow, _wake) = voice(channels, squeeze);
            // More at once than is rendered at once, and an odd number.
            for frames in [1, 64, 2 * CHUNK + 77] {
                let mut out = vec![9i16; frames * channels as usize];
                voice.fill(&mut out, 5.0, |v| (v * 32_767.0) as i16);
                assert!(out.iter().all(|s| *s == 0), "nobody plays yet");
            }
            assert_eq!(flow.calls.load(Ordering::Relaxed), 3);
            assert_eq!(flow.delay_ms(), 5.0);
            assert!(!flow.broke.load(Ordering::Relaxed));
        }
    }

    #[test]
    fn leaves_only_when_the_last_sound_has_been_heard() {
        let (mut voice, flow, _wake) = voice(2, 1);
        let mut out = [0.0f32; 512];
        let mut fill = |times| (0..times).for_each(|_| voice.fill(&mut out, 10.0, |v| v));
        fill(4);
        flow.leave.store(true, Ordering::Release);
        fill(1);
        assert!(!flow.gone.load(Ordering::Acquire), "fading");
        // 10 ms are 480 frames, and each call brings 256.
        fill(1);
        assert!(!flow.gone.load(Ordering::Acquire), "still on its way");
        fill(2);
        assert!(flow.gone.load(Ordering::Acquire));
    }

    #[test]
    fn a_busy_stage_is_silent_instead_of_late() {
        let (mut voice, flow, _wake) = voice(2, 1);
        let stage = voice.stage.clone();
        let held = lock_stage(&stage);
        let mut out = [1.0f32; 128];
        voice.fill(&mut out, 1.0, |v| v);
        assert_eq!(out, [0.0; 128]);
        assert!(!flow.broke.load(Ordering::Relaxed));
        drop(held);
    }

    #[test]
    fn a_note_comes_out_on_both_sides() {
        let (mut voice, _, _wake) = voice(2, 1);
        {
            let mut stage = lock_stage(&voice.stage);
            let rate = stage.rate().unwrap() as f32;
            let rig = stage.rig.as_mut().unwrap();
            let session = rh_session::Session::new();
            for cmd in session.full_sync() {
                drop(rig.engine.apply(rh_engine::prepare(cmd, rate)));
            }
            let note = EngineCmd::TouchOn {
                id: 1,
                key: 60,
                vel: 100,
                string: 0,
            };
            drop(rig.engine.apply(rh_engine::prepare(note, rate)));
        }
        let mut peak = [0.0f32; 2];
        for _ in 0..40 {
            let mut out = [0.0f32; 512];
            voice.fill(&mut out, 5.0, |v| v);
            for frame in out.as_chunks::<2>().0 {
                (0..2).for_each(|i| peak[i] = peak[i].max(frame[i].abs()));
            }
        }
        assert!(peak.iter().all(|p| *p > 0.001), "{peak:?}");
    }

    #[test]
    fn squeezing_averages() {
        let mut samples = [1.0, 3.0, 5.0, 7.0, 9.0, 11.0];
        squeeze(&mut samples, 3);
        assert_eq!(samples[..2], [3.0, 9.0]);
        let mut same = [1.0, 2.0];
        squeeze(&mut same, 1);
        assert_eq!(same, [1.0, 2.0]);
    }

    #[test]
    fn callbacks_that_miss_their_budget_count_as_overruns() {
        let (voice, flow, _wake) = voice(2, 1);
        // 32 frames at 48 kHz is 0.667 ms.
        voice.record_timing(0.0003, 32);
        assert_eq!(flow.overruns.load(Ordering::Relaxed), 0);
        voice.record_timing(0.0008, 32);
        assert_eq!(flow.overruns.load(Ordering::Relaxed), 1);
        // Tiny callbacks do not cause false alarms.
        voice.record_timing(0.0001, 4);
        assert_eq!(flow.overruns.load(Ordering::Relaxed), 1);
    }
}
