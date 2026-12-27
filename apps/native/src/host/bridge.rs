//! The lock-free seam between the UI thread and the audio thread.
//!
//! ```text
//! UiEnd    --commands-->  AudioEnd   prepared EngineMsgs, tagged with the engine they are for
//!          <--garbage---             memory to free, because freeing on the audio thread stalls it
//!          <--events----             facts the session must not miss
//!          <--status----             a snapshot for drawing, about 90 times a second
//! MIDI     --bytes----->  AudioEnd
//! network  --notes----->  AudioEnd   other people in a live session, see GuestLine
//! input    --feeds----->  AudioEnd   a guitar on an audio input, see guitar.rs
//! ```
//!
//! Nothing here is dropped when a ring is full. Commands wait on the UI side, events wait inside the
//! engine, and a command is only taken once there is room to return the memory it replaces.
//!
//! Whoever plays, plays to what they hear, and that was made a while ago. So everything the player does carries
//! the moment at which it arrived, and with that and the delay of the speakers, see [`AudioEnd::heard_in`], the
//! engine knows which moment of the song they were hearing.

use super::{
    feed::{Feed, MOST_FRAMES},
    guitar::Socket,
    wake::Waker,
};
use rh_engine::{prepare, Engine, EngineMsg, Garbage};
use rh_model::{EngineCmd, EngineEvent, EngineStatus, PerfEvent, TransportState};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
    time::{Duration, Instant},
};

const COMMANDS: usize = 1024;
const GARBAGE: usize = 1024;
const EVENTS: usize = 4096;
const STATUSES: usize = 4;
const MIDI: usize = 4096;
/// Free slots kept in the MIDI ring so continuous bend and expression floods never drop notes or
/// controls.
const MIDI_SHAPE_RESERVE: usize = 512;
/// Free slots kept in the MIDI ring so note bursts never drop releases or unplug events.
const MIDI_RELEASE_RESERVE: usize = 64;
const GUEST_NOTES: usize = 4096;
/// Notes of guests carried out at once, so that a flood does not hold up the sound.
const GUEST_NOTES_AT_ONCE: usize = 256;
/// More than this many waiting means that nobody plays them.
const MOST_WAITING: usize = 8192;
const FEEDS: usize = 4;
/// Status snapshots per second of rendered audio.
const STATUS_HZ: f32 = 90.0;

/// A MIDI message small enough to copy and when it came, or the news that the device is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiPacket {
    Message {
        len: u8,
        bytes: [u8; 3],
        at: Instant,
    },
    Disconnected {
        at: Instant,
    },
}

impl MidiPacket {
    /// A message that has just come. `None` for system exclusive and anything else that is not a short one.
    pub fn from_bytes(message: &[u8]) -> Option<Self> {
        Self::that_came(message, Instant::now())
    }

    /// The device was unplugged or switched away from just now.
    pub fn disconnected() -> Self {
        Self::Disconnected { at: Instant::now() }
    }

    #[cfg(test)]
    fn disconnected_at(at: Instant) -> Self {
        Self::Disconnected { at }
    }

    fn that_came(message: &[u8], at: Instant) -> Option<Self> {
        if message.is_empty() || message.len() > 3 || message[0] < 0x80 || message[0] == 0xF0 {
            return None;
        }
        let mut bytes = [0; 3];
        bytes[..message.len()].copy_from_slice(message);
        Some(Self::Message {
            len: message.len() as u8,
            bytes,
            at,
        })
    }

    /// Free slots left behind after this packet is admitted, so continuous streams cannot crowd out
    /// notes, note bursts cannot crowd out releases, and `Disconnected` keeps the last slot.
    fn headroom(self) -> usize {
        match self {
            Self::Disconnected { .. } => 0,
            Self::Message { len, bytes, .. } => {
                let status = bytes[0];
                let release = (status & 0xF0 == 0x80 && len == 3)
                    || (status & 0xF0 == 0x90 && len == 3 && bytes[2] == 0)
                    || (status & 0xF0 == 0xB0
                        && len == 3
                        && ((bytes[1] == 64 && bytes[2] < 64) || matches!(bytes[1], 120 | 123)));
                if release {
                    return 1;
                }
                let disposable = status >= 0xF0
                    || matches!(status & 0xF0, 0xA0 | 0xD0 | 0xE0)
                    || (status & 0xF0 == 0xB0 && len == 3 && matches!(bytes[1], 7 | 11 | 71));
                if disposable {
                    MIDI_SHAPE_RESERVE
                } else {
                    MIDI_RELEASE_RESERVE
                }
            }
        }
    }

    /// Put the packet into `out` unless the ring is too full for its priority. Real-time safe.
    pub fn push_to(self, out: &mut Producer<Self>) -> bool {
        let slots = out.slots();
        let reserve = self.headroom();
        if slots <= reserve {
            // Even the release reserve ran out. Silence the MIDI source in order
            // instead of leaving an indefinitely held note or sustain pedal.
            if slots == 1 && reserve == 1 {
                if let Self::Message { at, .. } = self {
                    let _ = out.push(Self::Disconnected { at });
                }
            }
            return false;
        }
        out.push(self).is_ok()
    }
}

/// Memory on its way to the UI thread to be freed there.
enum Trash {
    Replaced(#[allow(dead_code)] Garbage),
    /// A command for an engine that no longer exists.
    Stale(#[allow(dead_code)] EngineMsg),
    /// An audio input that has been closed.
    Silent(#[allow(dead_code)] Box<Feed>),
}

/// A command and the engine it was prepared for. A new engine is built when the sample rate
/// changes; commands still in flight for the old one are thrown away.
struct Packet {
    epoch: u32,
    msg: EngineMsg,
    /// When somebody wanted it.
    at: Instant,
}

/// All ends of the seam.
pub struct Ends {
    pub ui: UiEnd,
    pub audio: AudioEnd,
    pub midi: Producer<MidiPacket>,
    pub guests: GuestLine,
    pub input: Socket,
}

pub fn bridge(waker: Waker) -> Ends {
    let (commands_tx, commands_rx) = RingBuffer::new(COMMANDS);
    let (garbage_tx, garbage_rx) = RingBuffer::new(GARBAGE);
    let (events_tx, events_rx) = RingBuffer::new(EVENTS);
    let (status_tx, status_rx) = RingBuffer::new(STATUSES);
    let (midi_tx, midi_rx) = RingBuffer::new(MIDI);
    let (guests_tx, guests_rx) = RingBuffer::new(GUEST_NOTES);
    let (feeds_tx, feeds_rx) = RingBuffer::new(FEEDS);
    // At least a second of headroom even at 192 kHz. A slow encoder must never stall audio.
    let (mix_tx, mix_rx) = RingBuffer::new(192_000);
    let tapping = Arc::new(AtomicBool::new(false));
    let (practice, guide) = super::practice::pair();
    let ui = UiEnd {
        practice,
        mix: mix_rx,
        tapping: tapping.clone(),
        commands: commands_tx,
        waiting: VecDeque::new(),
        garbage: garbage_rx,
        events: events_rx,
        status: status_rx,
        engine: None,
    };
    let audio = AudioEnd {
        guide,
        mix: mix_tx,
        tapping,
        commands: commands_rx,
        garbage: garbage_tx,
        events: events_tx,
        status: status_tx,
        midi: midi_rx,
        guests: guests_rx,
        feeds: feeds_rx,
        input: [None, None],
        heard: vec![0.0; MOST_FRAMES],
        delay: 0.0,
        waker,
        until_status: 0.0,
        was_moving: false,
    };
    Ends {
        ui,
        audio,
        midi: midi_tx,
        guests: GuestLine(Arc::new(Mutex::new(Queue {
            notes: guests_tx,
            waiting: VecDeque::new(),
        }))),
        input: Socket::new(feeds_tx),
    }
}

/// A snapshot and when it was taken. The position in it is that of the sound made last, which is heard only
/// when it has made its way to the speakers.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    pub status: EngineStatus,
    pub at: Instant,
}

/// True while something on screen should be moving.
pub fn is_moving(s: &EngineStatus) -> bool {
    s.state != TransportState::Stopped
        || s.voices > 0
        || s.keys != [0; 4]
        || s.strings.iter().any(|x| x.on)
        || s.master_peak.iter().any(|p| *p > 1e-4)
}

// ---------------------------------------------------------------- UI thread

pub struct UiEnd {
    pub practice: super::practice::Player,
    mix: Consumer<i16>,
    tapping: Arc<AtomicBool>,
    commands: Producer<Packet>,
    /// Commands that did not fit into the ring, oldest first.
    waiting: VecDeque<Packet>,
    garbage: Consumer<Trash>,
    events: Consumer<EngineEvent>,
    status: Consumer<Sight>,
    engine: Option<EngineId>,
}

/// Which engine is running: they are numbered from 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineId {
    pub epoch: u32,
    pub sample_rate: f32,
}

impl UiEnd {
    pub fn tap_mix(&mut self, on: bool) {
        if on {
            while self.mix.pop().is_ok() {}
        }
        self.tapping.store(on, Ordering::Release);
    }

    pub fn read_mix(&mut self, bytes: &mut Vec<u8>) -> bool {
        let mut buffer = [0; 1024];
        loop {
            let (samples, rest) = self.mix.pop_partial_slice(&mut buffer);
            bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
            if !rest.is_empty() {
                break;
            }
        }
        self.tapping.load(Ordering::Acquire)
    }

    /// From now on talk to this engine. It knows nothing yet, so send a full sync next.
    pub fn attach(&mut self, engine: EngineId) {
        self.waiting.clear();
        self.engine = Some(engine);
    }

    pub fn engine(&self) -> Option<EngineId> {
        self.engine
    }

    /// Prepare and send. Without an engine this does nothing, as the full sync will cover it.
    pub fn send(&mut self, cmds: impl IntoIterator<Item = EngineCmd>) {
        // Preparing a sound can take longer than a note.
        self.send_as_of(Instant::now(), cmds);
    }

    fn send_as_of(&mut self, at: Instant, cmds: impl IntoIterator<Item = EngineCmd>) {
        let Some(EngineId { epoch, sample_rate }) = self.engine else {
            return;
        };
        for cmd in cmds {
            self.waiting.push_back(Packet {
                epoch,
                msg: prepare(cmd, sample_rate),
                at,
            });
        }
        self.flush();
    }

    /// Move waiting commands into the ring. Returns true once none are left.
    pub fn flush(&mut self) -> bool {
        while !self.commands.is_full() {
            let Some(packet) = self.waiting.pop_front() else {
                return true;
            };
            if let Err(rtrb::PushError::Full(packet)) = self.commands.push(packet) {
                self.waiting.push_front(packet);
                break;
            }
        }
        self.waiting.is_empty()
    }

    pub fn free_garbage(&mut self) {
        while self.garbage.pop().is_ok() {}
    }

    pub fn next_event(&mut self) -> Option<EngineEvent> {
        self.events.pop().ok()
    }

    /// The newest snapshot since the last call, with the loudest peaks of those it skips.
    pub fn latest_status(&mut self) -> Option<Sight> {
        let mut latest: Option<Sight> = None;
        while let Ok(mut sight) = self.status.pop() {
            if let Some(older) = latest {
                keep_peaks(&mut sight.status, &older.status);
            }
            latest = Some(sight);
        }
        latest
    }
}

fn keep_peaks(newer: &mut EngineStatus, older: &EngineStatus) {
    for (n, o) in newer.master_peak.iter_mut().zip(older.master_peak) {
        *n = n.max(o);
    }
    for (n, o) in newer.tracks.iter_mut().zip(older.tracks) {
        if n.id == o.id {
            n.peak = n.peak.max(o.peak);
        }
    }
}

// ---------------------------------------------------------------- network thread

/// The way for other people's notes, straight from the network to the engine without waiting for a picture.
/// The interface's commands take their own way, so a note may overtake them. That does no harm: the engine
/// leaves out notes for a track it does not have yet.
#[derive(Clone)]
pub struct GuestLine(Arc<Mutex<Queue>>);

struct Queue {
    notes: Producer<EngineMsg>,
    /// What did not fit into the ring, oldest first.
    waiting: VecDeque<EngineMsg>,
}

impl GuestLine {
    /// Hand over [`EngineCmd::Guest`] or [`EngineCmd::GuestLeft`]. Anything else is not for this way.
    pub fn send(&self, cmd: EngineCmd) {
        if !matches!(cmd, EngineCmd::Guest { .. } | EngineCmd::GuestLeft { .. }) {
            debug_assert!(false, "{cmd:?} belongs into the other ring");
            return;
        }
        let shapes = matches!(
            cmd,
            EngineCmd::Guest {
                ev: PerfEvent::Bend { .. } | PerfEvent::Expr { .. },
                ..
            }
        );
        let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        queue.flush();
        if shapes && queue.waiting.len() > MOST_WAITING / 2 {
            return;
        }
        if queue.waiting.len() >= MOST_WAITING {
            // Nobody plays. Whoever does later on begins with everybody's hands off the strings.
            queue.waiting.clear();
            let left = (1..=15).map(|player| prepare_note(EngineCmd::GuestLeft { player }));
            queue.waiting.extend(left);
        }
        queue.waiting.push_back(prepare_note(cmd));
        queue.flush();
    }

    /// Try again with what is waiting. Call it now and then.
    pub fn flush(&self) {
        let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        queue.flush();
    }
}

/// The sample rate makes no difference to a note.
fn prepare_note(cmd: EngineCmd) -> EngineMsg {
    prepare(cmd, 48_000.0)
}

impl Queue {
    fn flush(&mut self) {
        while !self.notes.is_full() {
            let Some(msg) = self.waiting.pop_front() else {
                return;
            };
            if let Err(rtrb::PushError::Full(msg)) = self.notes.push(msg) {
                return self.waiting.push_front(msg);
            }
        }
    }
}

// ---------------------------------------------------------------- audio thread

/// An engine with its number.
pub struct Rig {
    pub engine: Engine,
    pub id: EngineId,
}

impl Rig {
    /// Allocates; not for use while a stream is running.
    pub fn new(id: EngineId) -> Self {
        Self {
            engine: Engine::new(id.sample_rate),
            id,
        }
    }
}

pub struct AudioEnd {
    guide: super::practice::Output,
    mix: Producer<i16>,
    tapping: Arc<AtomicBool>,
    commands: Consumer<Packet>,
    garbage: Producer<Trash>,
    events: Producer<EngineEvent>,
    status: Producer<Sight>,
    midi: Consumer<MidiPacket>,
    guests: Consumer<EngineMsg>,
    feeds: Consumer<Box<Feed>>,
    /// The audio input that is open, and the one before it while that fades out.
    input: [Option<Box<Feed>>; 2],
    /// What comes from there.
    heard: Vec<f32>,
    /// Seconds until the next frame to be made is heard.
    delay: f64,
    waker: Waker,
    /// Seconds of audio to render before the next snapshot.
    until_status: f32,
    was_moving: bool,
}

/// Tell the engine what the player was hearing when they did what is carried out next. `delay` is how long the
/// next frame takes to be heard, and `waited` how long ago they did it.
fn as_of(engine: &mut Engine, delay: f64, waited: Duration) {
    engine.set_hearing_delay(delay + waited.as_secs_f64());
}

impl AudioEnd {
    /// The first frame of the next [`render`](Self::render) will be heard in so many milliseconds. Zero while
    /// nobody hears anything.
    pub fn heard_in(&mut self, millis: f32) {
        self.delay = f64::from(millis.max(0.0)) / 1000.0;
    }

    /// One audio callback: take commands and MIDI, render, hand back events and status.
    /// Real-time safe.
    pub fn render(&mut self, rig: &mut Rig, l: &mut [f32], r: &mut [f32]) {
        self.render_as_of(Instant::now(), rig, l, r);
    }

    fn render_as_of(&mut self, now: Instant, rig: &mut Rig, l: &mut [f32], r: &mut [f32]) {
        self.take_commands(now, rig);
        self.take_midi(now, None, &mut rig.engine);
        self.take_guests(&mut rig.engine);
        self.take_feeds();
        self.process(rig, l, r);
        if self.tapping.load(Ordering::Acquire) {
            let mut mono = [0; 512];
            for (left, right) in l.chunks(512).zip(r.chunks(512)) {
                for (out, (a, b)) in mono.iter_mut().zip(left.iter().zip(right)) {
                    *out = ((a + b) * 16383.5) as i16;
                }
                if !self
                    .mix
                    .push_partial_slice(&mono[..left.len()])
                    .1
                    .is_empty()
                {
                    // Discard a broken clip instead of silently losing sync.
                    self.tapping.store(false, Ordering::Release);
                    break;
                }
            }
        }
        self.guide.mix(rig.id.sample_rate, self.delay, l, r);
        self.return_garbage(&mut rig.engine);
        let news = self.return_events(&mut rig.engine);
        self.until_status -= l.len() as f32 / rig.id.sample_rate;
        if self.until_status <= 0.0 {
            self.until_status = 1.0 / STATUS_HZ;
            self.return_status(&mut rig.engine);
        }
        if news {
            self.waker.wake();
        }
    }

    /// Say goodbye to an engine that is about to be replaced, so the session learns that a
    /// recording ended. Not real-time safe.
    pub fn retire(&mut self, mut rig: Rig) {
        drop(
            rig.engine
                .apply(prepare(EngineCmd::Stop, rig.id.sample_rate)),
        );
        self.return_events(&mut rig.engine);
        self.waker.wake();
    }

    fn take_commands(&mut self, now: Instant, rig: &mut Rig) {
        while !self.garbage.is_full() {
            let Ok(Packet { epoch, msg, at }) = self.commands.pop() else {
                return;
            };
            let trash = if epoch == rig.id.epoch {
                // A note from before somebody pressed Stop still belongs to the recording.
                self.take_midi(now, Some(at), &mut rig.engine);
                as_of(
                    &mut rig.engine,
                    self.delay,
                    now.saturating_duration_since(at),
                );
                Trash::Replaced(rig.engine.apply(msg))
            } else {
                Trash::Stale(msg)
            };
            let _ = self.garbage.push(trash);
        }
    }

    /// Everything that has come, or what came before a moment.
    fn take_midi(&mut self, now: Instant, before: Option<Instant>, engine: &mut Engine) {
        while let Ok(packet) = self.midi.peek().copied() {
            let came = match packet {
                MidiPacket::Message { at, .. } | MidiPacket::Disconnected { at } => at,
            };
            if before.is_some_and(|before| came >= before) {
                return;
            }
            let _ = self.midi.pop();
            if self.guide.route(packet) {
                continue;
            }
            let waited = now.saturating_duration_since(came);
            as_of(engine, self.delay, waited);
            match packet {
                MidiPacket::Message { len, bytes, .. } => {
                    engine.midi_at(&bytes[..len as usize], waited.as_secs_f64())
                }
                MidiPacket::Disconnected { .. } => engine.midi_disconnected(),
            }
        }
    }

    /// Notes of guests replace nothing, but the engine may use the occasion to hand something back.
    fn take_guests(&mut self, engine: &mut Engine) {
        for _ in 0..GUEST_NOTES_AT_ONCE {
            if self.garbage.is_full() {
                return;
            }
            let Ok(msg) = self.guests.pop() else {
                return;
            };
            let garbage = engine.apply(msg);
            if !garbage.is_empty() {
                let _ = self.garbage.push(Trash::Replaced(garbage));
            }
        }
    }

    /// Inputs that were opened, and those that have ended.
    fn take_feeds(&mut self) {
        for place in &mut self.input {
            if self.garbage.is_full() {
                return;
            }
            if let Some(over) = place.take_if(|feed| feed.is_over()) {
                let _ = self.garbage.push(Trash::Silent(over));
            }
            if place.is_none() {
                *place = self.feeds.pop().ok();
            }
        }
    }

    fn process(&mut self, rig: &mut Rig, l: &mut [f32], r: &mut [f32]) {
        if self.input.iter().all(Option::is_none) {
            return rig.engine.process(l, r);
        }
        let pieces = l.chunks_mut(MOST_FRAMES).zip(r.chunks_mut(MOST_FRAMES));
        for (l, r) in pieces {
            let heard = &mut self.heard[..l.len()];
            heard.fill(0.0);
            for feed in self.input.iter_mut().flatten() {
                feed.add_to(heard, rig.id.sample_rate);
            }
            rig.engine.process_with_input([heard, heard], l, r);
        }
    }

    /// Sounds that have finished ringing out. What does not fit stays in the engine until next time.
    fn return_garbage(&mut self, engine: &mut Engine) {
        while !self.garbage.is_full() {
            let Some(garbage) = engine.take_garbage() else {
                return;
            };
            let _ = self.garbage.push(Trash::Replaced(garbage));
        }
    }

    fn return_events(&mut self, engine: &mut Engine) -> bool {
        let mut any = false;
        while !self.events.is_full() {
            let Some(event) = engine.poll_event() else {
                break;
            };
            any |= self.events.push(event).is_ok();
        }
        any
    }

    fn return_status(&mut self, engine: &mut Engine) {
        // Reading the status resets the peak meters, so leave it alone while there is no room.
        if self.status.is_full() {
            return;
        }
        let status = engine.status();
        let moving = is_moving(&status);
        let at = Instant::now();
        let _ = self.status.push(Sight { status, at });
        // While things move, the interface looks by itself for every picture the screen shows. It only has to be
        // told when that begins, and once more to draw the resting state.
        if moving != self.was_moving {
            self.waker.wake();
        }
        self.was_moving = moving;
    }
}

#[cfg(test)]
mod tests {
    use super::super::wake::WakeThread;
    use super::*;

    const FRAMES: usize = 128;

    struct Setup {
        ui: UiEnd,
        audio: AudioEnd,
        midi: Producer<MidiPacket>,
        guests: GuestLine,
        input: Socket,
        rig: Rig,
        _wake: WakeThread,
    }

    impl Setup {
        fn new() -> Self {
            let wake = WakeThread::start(|| {});
            let Ends {
                mut ui,
                audio,
                midi,
                guests,
                input,
            } = bridge(wake.waker());
            let id = EngineId {
                epoch: 1,
                sample_rate: 48_000.0,
            };
            ui.attach(id);
            Self {
                ui,
                audio,
                midi,
                guests,
                input,
                rig: Rig::new(id),
                _wake: wake,
            }
        }
        fn render(&mut self) {
            let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
            self.audio.render(&mut self.rig, &mut l, &mut r);
        }
        fn status(&mut self) -> EngineStatus {
            // Those from before are still there when nobody has looked for a while.
            self.ui.latest_status();
            // More than one status interval, so a fresh snapshot is certain.
            for _ in 0..8 {
                self.render();
            }
            self.ui.latest_status().expect("a snapshot").status
        }
    }

    #[test]
    fn only_short_messages_become_packets() {
        let at = Instant::now();
        assert_eq!(
            MidiPacket::that_came(&[0x90, 60, 100], at),
            Some(MidiPacket::Message {
                len: 3,
                bytes: [0x90, 60, 100],
                at
            })
        );
        assert_eq!(
            MidiPacket::that_came(&[0xF8], at),
            Some(MidiPacket::Message {
                len: 1,
                bytes: [0xF8, 0, 0],
                at
            })
        );
        for junk in [&[][..], &[0xF0, 1, 0xF7], &[60, 100], &[0x90, 60, 100, 0]] {
            assert_eq!(MidiPacket::from_bytes(junk), None, "{junk:?}");
        }
    }

    /// Three times more commands than the ring holds, while the audio thread is stalled: the last
    /// one must win, which it only does if none are lost or reordered.
    #[test]
    fn a_flood_of_commands_arrives_complete_and_in_order() {
        let mut s = Setup::new();
        let last = COMMANDS as i64 * 3;
        s.ui.send((1..=last).map(|tick| EngineCmd::Seek { tick }));
        assert!(!s.ui.flush(), "the rest waits on this side");
        while !s.ui.flush() {
            s.render();
            s.ui.free_garbage();
        }
        assert_eq!(s.status().tick as i64, last);
    }

    #[test]
    fn commands_wait_while_their_garbage_has_nowhere_to_go() {
        let mut s = Setup::new();
        s.ui.send((1..=GARBAGE as i64 + 5).map(|tick| EngineCmd::Seek { tick }));
        for _ in 0..4 {
            s.ui.flush();
            s.render();
        }
        assert_eq!(
            s.status().tick as usize,
            GARBAGE,
            "stopped when the garbage ring was full"
        );
        s.ui.free_garbage();
        assert_eq!(
            s.status().tick as usize,
            GARBAGE + 5,
            "and carried on afterwards"
        );
    }

    #[test]
    fn commands_for_a_replaced_engine_are_discarded() {
        let mut s = Setup::new();
        s.ui.send([EngineCmd::Seek { tick: 111 }]);
        let id = EngineId {
            epoch: 2,
            sample_rate: 44_100.0,
        };
        s.rig = Rig::new(id);
        assert_eq!(s.status().tick, 0.0);
        s.ui.attach(id);
        s.ui.send([EngineCmd::Seek { tick: 222 }]);
        assert_eq!(s.status().tick, 222.0);
    }

    #[test]
    fn midi_reaches_the_engine_and_unplugging_ends_its_notes() {
        let mut s = Setup::new();
        s.midi
            .push(MidiPacket::from_bytes(&[0x90, 64, 100]).unwrap())
            .unwrap();
        assert_ne!(s.status().keys, [0; 4]);
        s.midi.push(MidiPacket::disconnected()).unwrap();
        assert_eq!(s.status().keys, [0; 4]);
    }

    #[test]
    fn continuous_midi_flood_never_drops_notes_or_disconnect() {
        let mut s = Setup::new();
        let at = Instant::now();
        let bend = MidiPacket::that_came(&[0xE1, 0, 64], at).unwrap();
        let expr = MidiPacket::that_came(&[0xB1, 11, 90], at).unwrap();
        for i in 0..MIDI {
            let packet = if i % 2 == 0 { bend } else { expr };
            let _ = packet.push_to(&mut s.midi);
        }
        assert_eq!(s.midi.slots(), MIDI_SHAPE_RESERVE);
        assert!(!bend.push_to(&mut s.midi));
        assert!(!expr.push_to(&mut s.midi));

        let note_on = MidiPacket::that_came(&[0x90, 64, 100], at).unwrap();
        let note_off = MidiPacket::that_came(&[0x80, 64, 0], at).unwrap();
        let pedal_up = MidiPacket::that_came(&[0xB0, 64, 0], at).unwrap();
        assert!(note_on.push_to(&mut s.midi));
        assert!(note_off.push_to(&mut s.midi));
        assert!(pedal_up.push_to(&mut s.midi));
        assert!(MidiPacket::disconnected_at(at).push_to(&mut s.midi));
    }

    #[test]
    fn note_burst_still_leaves_room_for_releases_and_disconnect() {
        let mut s = Setup::new();
        let at = Instant::now();
        let note_on = MidiPacket::that_came(&[0x90, 60, 100], at).unwrap();
        for _ in 0..MIDI {
            let _ = note_on.push_to(&mut s.midi);
        }
        assert_eq!(s.midi.slots(), MIDI_RELEASE_RESERVE);
        assert!(!note_on.push_to(&mut s.midi));

        let note_off = MidiPacket::that_came(&[0x90, 60, 0], at).unwrap();
        for _ in 0..MIDI_RELEASE_RESERVE - 1 {
            assert!(note_off.push_to(&mut s.midi));
        }
        assert_eq!(s.midi.slots(), 1);
        assert!(!note_off.push_to(&mut s.midi));
        assert!(!MidiPacket::disconnected_at(at).push_to(&mut s.midi));
        assert_eq!(s.midi.slots(), 0);
        assert_eq!(s.status().keys, [0; 4]);
    }

    #[test]
    fn disconnect_keeps_its_timestamp_relative_to_commands() {
        let mut s = Setup::new();
        let start = Instant::now();
        let t_note = start;
        let t_unplug = start + Duration::from_millis(2);
        let t_replug_note = start + Duration::from_millis(4);
        let t_panic = start + Duration::from_millis(6);
        let t_render = start + Duration::from_millis(10);

        s.midi
            .push(MidiPacket::that_came(&[0x90, 60, 100], t_note).unwrap())
            .unwrap();
        s.midi.push(MidiPacket::disconnected_at(t_unplug)).unwrap();
        s.midi
            .push(MidiPacket::that_came(&[0x90, 64, 100], t_replug_note).unwrap())
            .unwrap();
        s.ui.send_as_of(t_panic, [EngineCmd::Panic]);

        let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
        s.audio.render_as_of(t_render, &mut s.rig, &mut l, &mut r);
        assert_eq!(
            s.rig.engine.status().keys,
            [0; 4],
            "disconnect and replug note happened before Panic"
        );
    }

    /// A clock on the wall that a test moves, speakers that take their time, and a thread for the sound that is
    /// called every now and then, but not to the millisecond.
    struct Room {
        s: Setup,
        session: rh_session::Session,
        start: Instant,
        /// Seconds since then.
        now: f64,
        /// Blocks made so far.
        blocks: usize,
        delay: f64,
        /// Left side of all that was made.
        made: Vec<f32>,
    }

    impl Room {
        const RATE: f64 = 48_000.0;
        const FRAMES: usize = 480;

        fn new(delay: f64) -> Self {
            let mut s = Setup::new();
            let session = rh_session::Session::new();
            s.ui.send(session.full_sync());
            let mut room = Self {
                s,
                session,
                start: Instant::now(),
                now: 0.0,
                blocks: 0,
                delay,
                made: vec![],
            };
            room.press(rh_model::Action::SetTempo { bpm: 120.0 });
            room.wait(1.5);
            room
        }

        /// When the thread is woken to make a block: 10 ms after the last one, or up to 7 ms later than that.
        fn woken(block: usize) -> f64 {
            block as f64 * 0.01 + (block * 5 % 8) as f64 * 0.001
        }

        fn wait(&mut self, until: f64) {
            while Self::woken(self.blocks) < until {
                let woken = Self::woken(self.blocks);
                self.blocks += 1;
                let (mut l, mut r) = ([0.0; Self::FRAMES], [0.0; Self::FRAMES]);
                // The speakers play evenly, whenever the block was made.
                let heard = self.blocks as f64 * 0.01 + self.delay;
                self.s.audio.heard_in((heard - woken) as f32 * 1000.0);
                let at = self.start + Duration::from_secs_f64(woken);
                self.s
                    .audio
                    .render_as_of(at, &mut self.s.rig, &mut l, &mut r);
                self.made.extend(l);
                // The interface looks 60 times a second.
                if self.blocks % 5 < 3 {
                    self.look(woken);
                }
            }
            self.now = until;
        }

        fn look(&mut self, now: f64) {
            self.s.ui.free_garbage();
            let at = self.start + Duration::from_secs_f64(now);
            while let Some(event) = self.s.ui.next_event() {
                let cmds = self.session.on_event(event);
                self.s.ui.send_as_of(at, cmds);
            }
            if let Some(sight) = self.s.ui.latest_status() {
                self.session.on_status(&sight.status);
            }
        }

        fn press(&mut self, action: rh_model::Action) {
            let cmds = self.session.dispatch(action);
            let at = self.start + Duration::from_secs_f64(self.now);
            self.s.ui.send_as_of(at, cmds);
        }

        fn guitar(&mut self, bytes: [u8; 3]) {
            let at = self.start + Duration::from_secs_f64(self.now);
            self.s
                .midi
                .push(MidiPacket::that_came(&bytes, at).unwrap())
                .unwrap();
        }

        /// By the clock on the wall, when something begins to sound in the room after a silence.
        fn heard_after(&self, from: f64) -> Vec<f64> {
            let (mut quiet, mut onsets) = (0, vec![]);
            for (i, sample) in self.made.iter().enumerate() {
                let at = i as f64 / Self::RATE + 0.01 + self.delay;
                if sample.abs() < 2e-3 {
                    quiet += 1;
                    continue;
                }
                if quiet > 2_000 && at > from {
                    onsets.push(at);
                }
                quiet = 0;
            }
            onsets
        }
    }

    /// The player has ears. They hear the click come out of the speakers, and play with it.
    #[test]
    fn whoever_plays_with_the_click_they_hear_is_recorded_on_the_beat() {
        for delay in [0.0, 0.008, 0.029, 0.12, 0.35] {
            use rh_model::Action;
            let mut listener = Room::new(delay);
            listener.press(Action::ToggleRecord);
            listener.wait(6.0);
            let clicks = listener.heard_after(1.5);
            assert!(clicks.len() >= 8, "{clicks:?}");

            let mut room = Room::new(delay);
            room.press(Action::ToggleRecord);
            // After a bar of count-in.
            for (i, click) in clicks[4..8].iter().enumerate() {
                room.wait(*click);
                room.guitar([0x90, 60 + i as u8, 90]);
                room.wait(click + 0.25);
                room.guitar([0x80, 60 + i as u8, 0]);
            }
            // The last note and Stop reach the engine together, and the note was first.
            let end = clicks[7] + 0.5;
            room.wait(end - 0.0002);
            room.guitar([0x90, 72, 90]);
            room.wait(end);
            room.press(Action::ToggleRecord);
            room.wait(end + 1.0);
            room.look(end + 1.0);
            let notes: Vec<_> = room.session.view().project.tracks[0]
                .regions
                .iter()
                .flat_map(|r| r.notes.iter().map(|n| (r.start + n.start, n.len, n.key)))
                .collect();
            assert_eq!(notes.len(), 5, "{delay} s late: {notes:?}");
            for (i, (start, len, key)) in notes[..4].iter().enumerate() {
                let beat = i as i64 * 960;
                // The ear needs a millisecond to notice a click, and that is two ticks.
                let near = (start - beat).abs() <= 2 && (len - 480).abs() <= 2;
                assert!(near && *key == 60 + i as u8, "{delay} s late: {notes:?}");
            }
            assert!((notes[4].0 - 3840).abs() <= 2, "{delay} s late: {notes:?}");
        }
    }

    fn guest(tick: f64, ev: PerfEvent) -> EngineCmd {
        EngineCmd::Guest {
            player: 2,
            track: 1,
            tick,
            later: false,
            hearing: Default::default(),
            ev,
        }
    }

    fn strike(note: u32) -> PerfEvent {
        PerfEvent::On {
            note,
            key: 60,
            vel: 100,
            string: 0,
        }
    }

    /// Not one call from the interface's side after the song has been loaded.
    #[test]
    fn a_guests_note_is_heard_without_the_interface() {
        let mut s = Setup::new();
        let session = rh_session::Session::new();
        let track = session.view().project.tracks[0].id;
        assert_eq!(track, 1);
        s.ui.send(session.full_sync());
        s.render();
        let from_the_network = s.guests.clone();
        std::thread::spawn(move || from_the_network.send(guest(0.0, strike(7))))
            .join()
            .unwrap();
        let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
        s.audio.render(&mut s.rig, &mut l, &mut r);
        assert!(l.iter().any(|x| *x != 0.0), "in the very next block");
        let news = std::iter::from_fn(|| s.ui.next_event());
        let theirs = |e: &EngineEvent| matches!(e, EngineEvent::Guest { player: 2, .. });
        assert_eq!(
            news.filter(theirs).count(),
            1,
            "the session hears of it too"
        );
        s.guests.send(guest(0.0, PerfEvent::Off { note: 7 }));
        (0..2000).for_each(|_| s.render());
        assert_eq!(s.status().voices, 0);
    }

    #[test]
    fn a_flood_from_guests_loses_no_end_of_a_note() {
        let mut s = Setup::new();
        s.ui.send(rh_session::Session::new().full_sync());
        s.render();
        for note in 0..GUEST_NOTES as u32 {
            s.guests.send(guest(0.0, strike(note)));
            s.guests.send(guest(0.0, PerfEvent::Off { note }));
        }
        assert!(!s.guests.0.lock().unwrap().waiting.is_empty());
        for _ in 0..200 {
            s.render();
            s.guests.flush();
            s.ui.free_garbage();
            while s.ui.next_event().is_some() {}
        }
        assert!(s.guests.0.lock().unwrap().waiting.is_empty());
        (0..4000).for_each(|_| s.render());
        assert_eq!(s.status().voices, 0);
    }

    /// Without sound for hours, and guests who go on playing.
    #[test]
    fn notes_nobody_plays_do_not_pile_up() {
        let mut s = Setup::new();
        for note in 0..100_000 {
            s.guests.send(guest(0.0, strike(note)));
            let bend = PerfEvent::Bend { note, semis: 1.0 };
            s.guests.send(guest(0.0, bend));
        }
        assert!(s.guests.0.lock().unwrap().waiting.len() <= MOST_WAITING);
        s.ui.send(rh_session::Session::new().full_sync());
        for _ in 0..200 {
            s.render();
            s.guests.flush();
            s.ui.free_garbage();
            while s.ui.next_event().is_some() {}
        }
    }

    /// A song whose armed track is played by whatever is plugged in.
    fn live_song() -> rh_session::Session {
        let mut session = rh_session::Session::new();
        let mut patch = session.view().project.tracks[0].patch.clone();
        patch.layers.truncate(1);
        patch.layers[0].voice = rh_model::VoiceParams::Live(Default::default());
        let track = session.view().armed.unwrap();
        session.dispatch(rh_model::Action::SetSound { track, patch });
        session
    }

    #[test]
    fn what_is_plugged_in_is_heard_through_a_live_sound_and_ends_quietly() {
        let mut s = Setup::new();
        s.ui.send(live_song().full_sync());
        s.render();
        let (mut tap, feed) = super::super::feed::pair(48_000.0);
        s.input.plug(Box::new(feed));
        let tone = |i: usize| (i as f32 * 0.03).sin() * 0.4;
        let mut sent = 0;
        let mut play = |s: &mut Setup, blocks: usize, plugged: bool| {
            let mut heard = vec![];
            for _ in 0..blocks {
                if plugged {
                    let samples: Vec<f32> = (sent..sent + FRAMES).map(tone).collect();
                    tap.push(&samples);
                    sent += FRAMES;
                }
                let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
                s.audio.render(&mut s.rig, &mut l, &mut r);
                heard.extend(l);
            }
            heard
        };
        let heard = play(&mut s, 400, true);
        let loudest = |heard: &[f32]| heard.iter().fold(0.0f32, |p, x| p.max(x.abs()));
        assert!(loudest(&heard[40_000..]) > 0.01, "{}", loudest(&heard));
        let mut rest = play(&mut s, 1, true);
        drop(tap);
        for _ in 0..3000 {
            let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
            s.audio.render(&mut s.rig, &mut l, &mut r);
            rest.extend(l);
        }
        assert!(s.audio.input.iter().all(Option::is_none), "given back");
        assert!(loudest(&rest[rest.len() - 1000..]) < 1e-3);
        let edge = rest.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs());
        let edge = edge.fold(0.0, f32::max);
        assert!(edge < 0.02, "{edge}");
    }

    /// The pace of the pictures is the interface's business, see `theme::keep_moving`.
    #[test]
    fn a_playing_song_wakes_the_interface_when_it_starts_and_when_it_ends() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let wakes = Arc::new(AtomicUsize::new(0));
        let seen = wakes.clone();
        let wake = WakeThread::start(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        let mut s = Setup::new();
        s.audio.waker = wake.waker();
        s.render();
        let count = |s: &mut Setup, blocks: usize| {
            for _ in 0..blocks {
                s.render();
                s.ui.latest_status();
                std::thread::sleep(std::time::Duration::from_micros(500));
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
            wakes.swap(0, Ordering::SeqCst)
        };
        assert_eq!(count(&mut s, 20), 0, "at rest");
        s.ui.send([EngineCmd::Play]);
        assert_eq!(count(&mut s, 300), 1, "it begins");
        s.ui.send([EngineCmd::Stop]);
        assert!((1..=2).contains(&count(&mut s, 300)), "it ends");
    }

    #[test]
    fn skipped_snapshots_leave_their_peaks_behind() {
        let mut newer = EngineStatus {
            master_peak: [0.1, 0.9],
            ..EngineStatus::default()
        };
        let mut older = EngineStatus {
            master_peak: [0.5, 0.2],
            ..EngineStatus::default()
        };
        (newer.tracks[0].id, newer.tracks[0].peak) = (3, 0.1);
        (older.tracks[0].id, older.tracks[0].peak) = (3, 0.8);
        (newer.tracks[1].id, newer.tracks[1].peak) = (4, 0.1);
        (older.tracks[1].id, older.tracks[1].peak) = (9, 0.8);
        keep_peaks(&mut newer, &older);
        assert_eq!(newer.master_peak, [0.5, 0.9]);
        assert_eq!(
            (newer.tracks[0].peak, newer.tracks[1].peak),
            (0.8, 0.1),
            "only for the same track"
        );
    }
}
