//! A mono guide rendered at the device rate on a worker, heard equally in both speakers.
//! It follows output frames, including the count-in. A pause fades over 5 ms and holds
//! the cursor. The guide is mixed after the clip tap, with headroom for live notes.
//! Only the UI drops a finished guide. MIDI during a run goes to the judge instead
//! of the song, including messages that would normally start a recording.
use super::bridge::MidiPacket;
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::Instant,
};

#[derive(Default)]
pub struct Clock {
    pub paused: AtomicBool,
    pub stop: AtomicBool,
    restart: AtomicBool,
    frames: AtomicUsize,
}

impl Clock {
    /// Reuse the prepared guide when repeating the same bars.
    pub fn rewind(&self) {
        self.restart.store(true, Ordering::Release);
    }

    pub fn seconds(&self, rate: u32) -> f64 {
        if self.restart.load(Ordering::Acquire) {
            return 0.0;
        }
        self.frames.load(Ordering::Acquire) as f64 / rate.max(1) as f64
    }
}

struct Guide {
    samples: Vec<f32>,
    rate: u32,
    clock: Arc<Clock>,
    cursor: usize,
    gain: f32,
}

pub struct Player {
    pub isolated: Arc<AtomicBool>,
    start: Producer<Guide>,
    retired: Consumer<Guide>,
    pub notes: Consumer<(Instant, u8)>,
}

pub(super) struct Output {
    isolated: Arc<AtomicBool>,
    waiting: Consumer<Guide>,
    retired: Producer<Guide>,
    notes: Producer<(Instant, u8)>,
    live: Option<Guide>,
}

pub(super) fn pair() -> (Player, Output) {
    let isolated = Arc::new(AtomicBool::new(false));
    let (start, waiting) = RingBuffer::new(2);
    let (send, retired) = RingBuffer::new(2);
    let (tx, notes) = RingBuffer::new(256);
    (
        Player {
            isolated: isolated.clone(),
            start,
            retired,
            notes,
        },
        Output {
            isolated,
            waiting,
            retired: send,
            notes: tx,
            live: None,
        },
    )
}

impl Player {
    pub fn start(&mut self, samples: Vec<f32>, rate: u32) -> Option<Arc<Clock>> {
        self.collect();
        while self.notes.pop().is_ok() {}
        let clock = Arc::new(Clock::default());
        self.start
            .push(Guide {
                samples,
                rate,
                clock: clock.clone(),
                cursor: 0,
                gain: 0.0,
            })
            .ok()?;
        Some(clock)
    }

    pub fn collect(&mut self) {
        while self.retired.pop().is_ok() {}
    }
}

impl Output {
    pub(super) fn route(&mut self, packet: MidiPacket) -> bool {
        let isolated = self.isolated.load(Ordering::Acquire);
        let Some(guide) = &self.live else {
            return isolated;
        };
        if guide.clock.stop.load(Ordering::Acquire) {
            return isolated;
        }
        if let MidiPacket::Message {
            len: 3,
            bytes: [status, key, velocity],
            at,
        } = packet
        {
            if status & 0xf0 == 0x90
                && velocity > 0
                && key < 128
                && !guide.clock.paused.load(Ordering::Acquire)
            {
                let _ = self.notes.push((at, key));
            }
        }
        true
    }

    pub(super) fn mix(&mut self, rate: f32, delay: f64, left: &mut [f32], right: &mut [f32]) {
        if self.live.is_none() {
            self.live = self.waiting.pop().ok();
        }
        let Some(guide) = &mut self.live else { return };
        if guide.clock.restart.load(Ordering::Acquire) {
            guide.cursor = 0;
            guide.gain = 0.0;
            guide.clock.frames.store(0, Ordering::Release);
            guide.clock.restart.store(false, Ordering::Release);
        }
        let stop = guide.clock.stop.load(Ordering::Acquire) || rate as u32 != guide.rate;
        let pause = guide.clock.paused.load(Ordering::Acquire);
        let step = 1.0 / (rate * 0.005).max(1.0);
        for (l, r) in left.iter_mut().zip(right) {
            if stop || pause {
                guide.gain = (guide.gain - step).max(0.0);
                if guide.gain == 0.0 {
                    break;
                }
            } else {
                guide.gain = (guide.gain + step).min(1.0);
            }
            let source = guide.samples.get(guide.cursor).copied().unwrap_or(0.0);
            let fade =
                (guide.samples.len().saturating_sub(guide.cursor) as f32 * step).min(guide.gain);
            let level = 1.0 - 0.45 * fade;
            let add = if source.is_finite() {
                source.clamp(-1.0, 1.0) * fade * 0.45
            } else {
                0.0
            };
            *l = *l * level + add;
            *r = *r * level + add;
            guide.cursor = guide.cursor.saturating_add(1);
        }
        let heard = guide
            .cursor
            .saturating_sub((delay * f64::from(rate)) as usize);
        guide.clock.frames.store(heard, Ordering::Release);
        if stop && guide.gain == 0.0 && !self.retired.is_full() {
            if let Some(old) = self.live.take() {
                if let Err(rtrb::PushError::Full(old)) = self.retired.push(old) {
                    self.live = Some(old);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_is_finite_and_independent_of_callback_size() {
        for rate in [44_100, 48_000, 96_000] {
            let signal = (0..2048)
                .map(|i| {
                    if i == 900 {
                        f32::NAN
                    } else {
                        (i as f32 * 0.1).sin()
                    }
                })
                .collect::<Vec<_>>();
            let render = |block| {
                let (mut player, mut output) = pair();
                let clock = player.start(signal.clone(), rate).unwrap();
                let mut left = vec![0.15; signal.len()];
                let mut right = vec![-0.15; signal.len()];
                for (a, b) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
                    output.mix(rate as f32, 0.0, a, b);
                }
                assert_eq!(clock.seconds(rate), signal.len() as f64 / f64::from(rate));
                assert!(left
                    .iter()
                    .chain(&right)
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0));
                (left, right)
            };
            assert_eq!(render(2048), render(97));
        }
    }

    #[test]
    fn guide_follows_device_frames_and_releases_midi_when_stopped() {
        let (mut player, mut output) = pair();
        player.isolated.store(true, Ordering::Release);
        assert!(output.route(MidiPacket::from_bytes(&[0xb0, 1, 127]).unwrap()));
        player.isolated.store(false, Ordering::Release);
        let clock = player.start(vec![0.75; 6000], 48000).unwrap();
        let mut left = [0.0; 480];
        let mut right = left;
        output.mix(48000.0, 0.005, &mut left, &mut right);
        assert_eq!(clock.seconds(48000), 0.005);
        assert!(left[470] > 0.2 && left == right);
        let note = MidiPacket::from_bytes(&[0x90, 66, 90]).unwrap();
        assert!(output.route(note));
        assert_eq!(player.notes.pop().unwrap().1, 66);
        clock.paused.store(true, Ordering::Release);
        output.mix(48000.0, 0.005, &mut left, &mut right);
        let hold = clock.seconds(48000);
        output.mix(48000.0, 0.005, &mut left, &mut right);
        assert_eq!(hold, clock.seconds(48000));
        clock.paused.store(false, Ordering::Release);
        clock.rewind();
        assert_eq!(clock.seconds(48000), 0.0);
        output.mix(48000.0, 0.005, &mut left, &mut right);
        assert_eq!(clock.seconds(48000), 0.005);
        clock.stop.store(true, Ordering::Release);
        output.mix(48000.0, 0.005, &mut left, &mut right);
        assert!(!output.route(note));
        player.collect();
        assert_eq!(Arc::strong_count(&clock), 1);
    }
}
