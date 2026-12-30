//! The heart of the engine: transport commands, and rendering in blocks cut exactly where notes
//! begin and end.

use crate::{
    guests::{Guests, LastRun, LastTake},
    live::Live,
    message::{Garbage, Preview, Tracks},
    mixer::{Mixer, Tail, TailId},
    queue::EventQueue,
    transport::{Heard, Transport},
};
use rh_dsp::MAX_BLOCK;
use rh_model::*;

/// Sounds that can ring out at once: a whole song replaced, and more.
const MAX_TAILS: usize = 2 * MAX_TRACKS;
/// Freed memory kept for the host to collect.
const MAX_GARBAGE: usize = 64;
/// Bends and expression may be up to this many frames late, so that dense ones do not chop the
/// audio into slivers. Sounds smooth them over a longer time anyway.
const CONTROL_FRAMES: u64 = 32;
/// Counting back from the engine to the ear leaves less than this, in ticks.
const DUST: f64 = 1e-6;
/// Nobody plays to what they hear later than this.
const LONGEST_DELAY_SECS: f64 = 1.0;

/// The recording that is open.
pub(crate) struct Take {
    pub start: Tick,
    /// It has gone round the cycle since.
    pub went_round: bool,
    /// What was played before this place is not a part of it.
    pub earliest: f64,
}

pub(crate) struct Core {
    pub sample_rate: f32,
    pub transport: Transport,
    pub bpm: f32,
    /// Frames since the engine was made.
    elapsed: u64,
    /// Frames between the one that is made next and the one that the player heard when they did what the
    /// engine is told now. See [`crate::Engine::set_hearing_delay`].
    behind: f64,
    /// How far the player has heard the engine, in frames since it was made. Never goes back.
    heard_up_to: f64,
    /// How late the player was when the song set off. While there is nothing to play along with, that is
    /// left out, or the time after the first note would be too short by so much.
    late_start: f64,
    /// `RecordStarted` has been sent and `RecordStopped` has not.
    pub take_open: bool,
    /// The one that is open, or the last one.
    pub take: Take,
    pub last_take: Option<LastTake>,
    /// Never grows past [`MAX_TRACKS`].
    pub tracks: Tracks,
    pub preview: Option<Box<Preview>>,
    /// Never grows past [`MAX_TAILS`].
    pub tails: Vec<Tail>,
    pub next_tail: TailId,
    pub live: Live,
    pub guests: Guests,
    pub mixer: Mixer,
    pub events: EventQueue,
    /// Never grows past [`MAX_GARBAGE`].
    garbage: Vec<Garbage>,
}

impl Core {
    pub fn new(sample_rate: f32) -> Self {
        let bpm = 120.0;
        let mut mixer = Mixer::new(sample_rate);
        mixer.set_click_volume(Metronome::default().volume);
        Self {
            sample_rate,
            transport: Transport::new(sample_rate, bpm),
            bpm,
            elapsed: 0,
            behind: 0.0,
            heard_up_to: 0.0,
            late_start: 0.0,
            take_open: false,
            take: Take {
                start: 0,
                went_round: false,
                earliest: f64::MIN,
            },
            last_take: None,
            tracks: Vec::with_capacity(MAX_TRACKS),
            preview: None,
            tails: Vec::with_capacity(MAX_TAILS),
            next_tail: 0,
            live: Live::new(),
            guests: Guests::new(),
            mixer,
            events: EventQueue::new(),
            garbage: Vec::with_capacity(MAX_GARBAGE),
        }
    }

    /// Seconds since the engine was made.
    pub fn seconds(&self) -> f64 {
        self.elapsed as f64 / self.sample_rate as f64
    }

    /// Frames since the engine was made.
    pub fn elapsed(&self) -> u64 {
        self.elapsed
    }

    pub fn untouched(&self) -> bool {
        self.elapsed == 0
    }

    // ------------------------------------------------------------ what the player hears

    pub fn set_hearing_delay(&mut self, secs: f64) {
        let secs = if secs.is_finite() { secs } else { 0.0 };
        self.behind = secs.clamp(0.0, LONGEST_DELAY_SECS) * f64::from(self.sample_rate);
    }

    /// How many frames ago the engine made what the player hears now.
    pub fn frames_behind(&mut self) -> f64 {
        let now = self.elapsed as f64;
        self.heard_up_to = self.heard_up_to.max(now - self.behind);
        now - self.heard_up_to
    }

    /// When the player heard what they hear now, as if it had not taken any time: in seconds since the
    /// engine was made.
    pub fn heard_secs(&mut self) -> f64 {
        self.frames_behind();
        self.heard_up_to / f64::from(self.sample_rate)
    }

    /// Where the song is in the player's ears, give or take the frames they are let off.
    pub fn heard(&mut self, let_off: f64) -> Heard {
        let frames = (self.frames_behind() - let_off).max(0.0);
        self.transport.heard(frames)
    }

    /// Frames of delay that do not count, because the player hears nothing but themselves.
    pub fn let_off(&self) -> f64 {
        let click = self.transport.click_audible() && self.transport.metronome.volume > 0.0;
        let mut tracks = self.tracks.iter();
        if click || tracks.any(|t| !t.strip.mix.mute && !t.player.sequence.is_empty()) {
            0.0
        } else {
            self.late_start
        }
    }

    /// The song sets off from a new place. As long as it is silent, the player only has themselves.
    pub fn start_alone(&mut self) {
        self.late_start = self.frames_behind();
    }

    /// Somebody else plays as well, so there is something to play along with.
    pub fn in_company(&mut self) {
        self.late_start = 0.0;
    }

    /// Frames from here to the last event of any track.
    pub fn song_frames(&self) -> usize {
        let end = self
            .tracks
            .iter()
            .map(|t| t.player.sequence.end())
            .max()
            .unwrap_or(0);
        self.transport.clock.frames_until(end) as usize
    }

    /// How much later than a track by itself the mix comes out, in frames.
    pub fn delay(&self) -> usize {
        self.mixer.delay()
    }

    /// Stop scheduling new preview hits and release held notes so ringing tails finish cleanly.
    pub(crate) fn stop_preview(&mut self) {
        if let Some(preview) = &mut self.preview {
            if preview.playing {
                preview.playing = false;
                preview.track.release();
            }
        }
    }

    pub fn take_garbage(&mut self) -> Option<Garbage> {
        self.preview
            .take_if(|p| !p.playing && p.track.instrument.as_ref().is_none_or(|i| i.resting()))
            .map(Garbage::of)
            .or_else(|| self.garbage.pop())
    }

    // ------------------------------------------------------------ transport commands

    pub fn play(&mut self) {
        if self.transport.rolling() {
            return;
        }
        if self.transport.holding() {
            self.close_take();
            self.transport.place(self.transport.start);
        }
        self.leave_place();
        self.transport.state = TransportState::Playing;
        self.transport.set_off();
        self.start_alone();
        self.locate();
    }

    pub fn stop(&mut self) {
        if self.transport.state == TransportState::Stopped {
            return;
        }
        self.close_take();
        self.leave_place();
        if self.transport.holding() {
            self.transport.place(self.transport.start);
        }
        // The position to hold is the one shown, even on the very frame of a cycle's end.
        self.transport.wrap_if_due();
        self.transport.state = TransportState::Stopped;
        for track in &mut self.tracks {
            track.release();
        }
        self.tails.iter_mut().for_each(Tail::leave_song);
        self.pulse_pedal();
    }

    pub fn record(&mut self) {
        match self.transport.state {
            TransportState::CountIn | TransportState::Recording => {}
            TransportState::Playing => self.punch_in(),
            TransportState::Stopped | TransportState::Waiting => {
                self.transport.place(self.transport.tick().round() as Tick);
                if self.transport.metronome.count_in_bars > 0 {
                    self.transport.begin_count_in();
                    self.late_start = 0.0;
                } else {
                    self.start_alone();
                    self.begin_recording();
                }
            }
        }
    }

    /// While already playing there is nothing to wait for, so this punches in.
    pub fn record_on_first_note(&mut self) {
        match self.transport.state {
            TransportState::Waiting | TransportState::Recording => {}
            TransportState::Playing => self.punch_in(),
            TransportState::Stopped | TransportState::CountIn => {
                self.close_take();
                self.transport.place(self.transport.tick().round() as Tick);
                self.transport.state = TransportState::Waiting;
                self.transport.align();
            }
        }
    }

    fn punch_in(&mut self) {
        // On the very frame of a cycle's end, jump back first: that lap is not part of the take.
        self.step();
        self.transport.state = TransportState::Recording;
        // The take begins where the player hears the song. When that is in the lap before, it has gone
        // round already.
        let heard = self.heard(self.let_off());
        let place = self.transport.place_heard(heard);
        self.open_take((place + DUST).floor() as Tick);
        for _ in 0..heard.rounds {
            self.take_goes_round();
        }
    }

    pub fn punch_out(&mut self) {
        match self.transport.state {
            TransportState::Recording => {
                self.close_take();
                self.transport.state = TransportState::Playing;
            }
            // Nothing was playing yet, so there is nothing to keep playing.
            TransportState::CountIn | TransportState::Waiting => self.stop(),
            TransportState::Stopped | TransportState::Playing => {}
        }
    }

    /// Jumping ends a recording: a take is one unbroken stretch of the song.
    pub fn seek(&mut self, tick: Tick) {
        self.close_take();
        self.leave_place();
        self.transport.place(tick);
        match self.transport.state {
            TransportState::Stopped => {}
            TransportState::Waiting => self.transport.align(),
            TransportState::CountIn => self.transport.begin_count_in(),
            TransportState::Playing | TransportState::Recording => {
                self.transport.state = TransportState::Playing;
                self.start_alone();
                self.locate();
            }
        }
    }

    /// The song starts, stops or jumps, and does not come back to where it was by going round. Call it
    /// while it is still there.
    fn leave_place(&mut self) {
        self.end_rounds();
        if !self.transport.rolling() {
            return;
        }
        let heard = self.heard(self.let_off());
        let run = LastRun {
            end: self.transport.place_heard(heard),
            round: self.transport.round(),
            ended: self.heard_up_to,
        };
        // Late notes come from the run that ended last, so a take from before it is out of reach.
        self.last_take = self.last_take.filter(|take| take.run.is_none());
        if let Some(take) = &mut self.last_take {
            take.run = Some(run);
        }
    }

    /// Silence everything now. The transport is left alone.
    pub fn panic(&mut self) {
        self.end_live_notes();
        self.guests.clear();
        for track in &mut self.tracks {
            track.player.forget();
            if let Some(instrument) = &mut track.instrument {
                instrument.sound.kill();
            }
        }
        for tail in &mut self.tails {
            tail.hurry(0.005, self.sample_rate);
            tail.instrument.sound.kill();
        }
        self.mixer.silence();
    }

    pub fn set_tempo(&mut self, bpm: f32) {
        self.bpm = bpm;
        self.transport.clock.set_tempo(bpm);
        let sounds = self.tracks.iter_mut().filter_map(|t| t.instrument.as_mut());
        for instrument in sounds.chain(self.tails.iter_mut().map(|t| &mut t.instrument)) {
            instrument.sound.set_tempo(bpm);
        }
    }

    pub fn set_time_sig(&mut self, sig: TimeSig) {
        self.transport.time_sig = sig;
        self.transport.align();
        self.check_rounds();
    }

    pub fn set_cycle(&mut self, cycle: Cycle) {
        self.transport.cycle = cycle;
        self.transport.align();
        self.check_rounds();
    }

    pub fn set_metronome(&mut self, metronome: Metronome) {
        self.transport.metronome = metronome;
        self.mixer.set_click_volume(metronome.volume);
    }

    // ------------------------------------------------------------ takes

    /// Recording starts on the current frame, at `transport.start`.
    pub fn begin_recording(&mut self) {
        self.transport.from = self.transport.start;
        self.transport.state = TransportState::Recording;
        self.open_take(self.transport.start);
        self.locate();
    }

    /// Announce a take, once. A note played just ahead of the downbeat announces it early, so that
    /// `RecordStarted` always comes before the take's first note.
    pub fn open_take(&mut self, tick: Tick) {
        if !self.take_open {
            self.take_open = true;
            self.take = Take {
                start: tick,
                went_round: false,
                earliest: self.transport.earliest(tick),
            };
            self.live.forget_recorded();
            self.events.push(EngineEvent::RecordStarted { tick });
        }
    }

    fn take_goes_round(&mut self) {
        self.take.went_round = true;
        self.events.push(EngineEvent::CycleWrapped);
    }

    fn close_take(&mut self) {
        if self.take_open {
            self.take_open = false;
            let heard = self.heard(self.let_off());
            let Take {
                start, went_round, ..
            } = self.take;
            let end = self.transport.stop_tick(heard);
            let end = if went_round { end } else { end.max(start) };
            // One that was announced early and given up before the song began has nothing in it.
            self.last_take = self.transport.rolling().then_some(LastTake {
                start,
                end,
                went_round,
                ended: self.heard_up_to,
                run: None,
            });
            let tick = self.transport.counted_on(end as f64, heard.rounds) as Tick;
            self.events.push(EngineEvent::RecordStopped { tick });
        }
    }

    // ------------------------------------------------------------ rendering

    /// Continue every track from `transport.from`.
    fn locate(&mut self) {
        self.transport.align();
        for track in &mut self.tracks {
            track.locate(self.transport.from);
        }
        self.tails.iter_mut().for_each(Tail::leave_song);
    }

    /// Do everything that is due on the current frame. Doing it twice is harmless.
    pub fn step(&mut self) {
        if let Some(p) = self.preview.as_mut().filter(|p| p.playing) {
            if p.clock.due() >= p.ticks {
                // Carry the fractional tick across wraps to avoid drifting.
                p.clock.set(p.clock.tick() - p.ticks as f64);
                p.track.locate(0);
            }
            p.track.run(p.clock.due());
        }
        if self.transport.state == TransportState::Stopped {
            return;
        }
        if self.transport.count_in_done() {
            self.begin_recording();
        }
        if self.transport.wrap_if_due() {
            if self.transport.recording() {
                self.take_goes_round();
            }
            self.guests.next_round();
            self.locate();
        }
        if let Some(accent) = self.transport.take_click() {
            self.mixer.click(accent);
        }
        if self.transport.rolling() {
            let due = self.transport.clock.due();
            for track in &mut self.tracks {
                track.run(due);
            }
            for tail in &mut self.tails {
                tail.run(due);
            }
            self.run_guests(due);
            self.transport.from = due + 1;
        }
    }

    /// `input` is what arrived at the audio input, left and right, if anybody listens there.
    pub fn process(&mut self, input: Option<[&[f32]; 2]>, l: &mut [f32], r: &mut [f32]) {
        let mut at = 0;
        while at < l.len() {
            self.step();
            let n = self.next_block(l.len() - at);
            let now = at..at + n;
            let input = input.and_then(|[a, b]| Some([a.get(now.clone())?, b.get(now.clone())?]));
            self.render(input, &mut l[now.clone()], &mut r[now]);
            at += n;
        }
    }

    /// One track of a song that is playing, for [`crate::offline::render_track`]. It is cut into the blocks
    /// that [`process`](Self::process) cuts for all of them, because noise and bends depend on where those end.
    /// The other tracks only move on. Neither the click nor the limiter is in it.
    pub fn process_track(&mut self, id: TrackId, l: &mut [f32], r: &mut [f32]) {
        let mut at = 0;
        while at < l.len() {
            self.step();
            let n = self.next_block(l.len() - at);
            self.mixer.begin(n);
            if let Some(track) = self.tracks.iter_mut().find(|t| t.id == id) {
                if let Some(instrument) = &mut track.instrument {
                    self.mixer.add(instrument, &mut track.strip, (1.0, 1.0), n);
                }
            }
            self.mixer.sum(&mut l[at..at + n], &mut r[at..at + n]);
            self.advance(n);
            at += n;
        }
    }

    /// Frames that can be rendered before something has to happen.
    fn next_block(&self, limit: usize) -> usize {
        let most = limit.min(MAX_BLOCK) as u64;
        if self.transport.state == TransportState::Stopped {
            if let Some(p) = self.preview.as_ref().filter(|p| p.playing) {
                let next = p.ticks.min(p.track.player.next_note());
                return most.min(p.clock.frames_until(next)).max(1) as usize;
            }
            return most as usize;
        }
        let (mut stop, mut control) = (self.transport.next_stop(), Tick::MAX);
        if self.transport.rolling() {
            for track in &self.tracks {
                stop = stop.min(track.player.next_note());
                control = control.min(track.player.next_step());
            }
            let (turn, shape) = self.guests.next();
            stop = stop.min(turn);
            control = control.min(shape);
        }
        let clock = &self.transport.clock;
        let mut frames = most.min(clock.frames_until(stop));
        if control < stop {
            frames = frames.min(clock.frames_until(control).max(CONTROL_FRAMES));
        }
        frames.max(1) as usize
    }

    fn render(&mut self, input: Option<[&[f32]; 2]>, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let listener = self.live.listener();
        self.mixer.begin(n);
        if let Some(p) = self.preview.as_mut() {
            if let Some(instrument) = &mut p.track.instrument {
                if p.playing || !instrument.resting() {
                    self.mixer
                        .add(instrument, &mut p.track.strip, (1.0, 1.0), n);
                }
            }
            if p.playing {
                p.clock.advance(n);
            }
        }
        for track in &mut self.tracks {
            if let Some(instrument) = &mut track.instrument {
                if let Some(input) = input {
                    let hears = listener == Some(track.id);
                    self.mixer.listen(instrument, input, hears);
                }
                self.mixer.add(instrument, &mut track.strip, (1.0, 1.0), n);
            }
        }
        for tail in &mut self.tails {
            if !tail.finished() {
                if let Some(input) = input {
                    self.mixer.listen(&mut tail.instrument, input, false);
                }
                let fade = tail.next_fade(n);
                self.mixer
                    .add(&mut tail.instrument, &mut tail.strip, fade, n);
            }
        }
        self.mixer.finish(l, r);
        self.discard_tails();
        self.advance(n);
    }

    fn advance(&mut self, n: usize) {
        self.elapsed += n as u64;
        if self.transport.state != TransportState::Stopped {
            self.transport.clock.advance(n);
        }
    }

    /// Hand finished sounds to the host. Without room they wait, silent, where they are.
    fn discard_tails(&mut self) {
        let mut i = 0;
        while i < self.tails.len() && self.garbage.len() < MAX_GARBAGE {
            if self.tails[i].finished() {
                let tail = self.tails.swap_remove(i);
                self.garbage.push(Garbage::of(tail.instrument));
            } else {
                i += 1;
            }
        }
    }

    pub fn fill_status(&mut self, status: &mut EngineStatus) {
        status.state = self.transport.state;
        status.tick = self.transport.tick();
        status.count_in = self.transport.count_in();
        status.previewing_groove = self.preview.as_ref().is_some_and(|p| p.playing);
        status.master_peak = self.mixer.take_peak();
        for (meter, track) in status.tracks.iter_mut().zip(&mut self.tracks) {
            *meter = TrackMeter {
                id: track.id,
                peak: track.strip.take_peak(),
            };
        }
        let sounds = self.tracks.iter().filter_map(|t| t.instrument.as_ref());
        let voices: usize = sounds
            .chain(
                self.tails
                    .iter()
                    .filter(|t| !t.finished())
                    .map(|t| &t.instrument),
            )
            .map(|i| i.sound.active_voices())
            .sum();
        status.voices = voices.min(u16::MAX as usize) as u16;
        self.live.fill_status(status);
    }
}
