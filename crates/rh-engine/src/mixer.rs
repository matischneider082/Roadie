//! Levels, panning, the shared reverb and the master chain.

use crate::sequencer::CarriedNotes;
use rh_dsp::{samples, Click, Limiter, Reverb, TrackSound, MAX_BLOCK};
use rh_model::{fader_gain, Mix, OrganParams, Patch, Tick, TrackId, VoiceParams};
use std::sync::Arc;

/// Time constant of gain changes; three of these is about 15 ms.
const GLIDE_SECS: f32 = 0.005;
/// About -100 dB: nobody hears this under a guitar.
const INAUDIBLE: f32 = 1e-5;
/// Longer than any gap between echo repeats, so nothing falls asleep mid-tail.
const SLEEP_SECS: f32 = 4.0;

/// Working buffers for up to [`MAX_BLOCK`] frames: a stereo signal and its reverb send.
pub struct Frames {
    pub l: [f32; MAX_BLOCK],
    pub r: [f32; MAX_BLOCK],
    pub send_l: [f32; MAX_BLOCK],
    pub send_r: [f32; MAX_BLOCK],
}

impl Frames {
    pub fn new() -> Self {
        let silence = [0.0; MAX_BLOCK];
        Self {
            l: silence,
            r: silence,
            send_l: silence,
            send_r: silence,
        }
    }

    fn clear(&mut self, n: usize) {
        for buf in [&mut self.l, &mut self.r, &mut self.send_l, &mut self.send_r] {
            buf[..n].fill(0.0);
        }
    }

    /// Largest magnitude, or infinity if any sample is not a finite number.
    fn peak(&self, n: usize) -> f32 {
        [&self.l, &self.r, &self.send_l, &self.send_r]
            .into_iter()
            .map(|b| peak(&b[..n]))
            .fold(0.0, f32::max)
    }
}

fn peak(x: &[f32]) -> f32 {
    let (mut most, mut finite) = (0.0f32, true);
    for v in x {
        let v = v.abs();
        finite &= v <= f32::MAX;
        most = if v > most { v } else { most };
    }
    if finite {
        most
    } else {
        f32::INFINITY
    }
}

/// How long a signal has been inaudible. Skipping work after that also keeps filters and delay
/// lines from decaying into denormal numbers, which are slow to compute with.
#[derive(Clone, Copy)]
struct Quiet {
    frames: f32,
    limit: f32,
}

impl Quiet {
    fn new(sample_rate: f32) -> Self {
        Self {
            frames: f32::MAX,
            limit: SLEEP_SECS * sample_rate,
        }
    }
    fn wake(&mut self) {
        self.frames = 0.0;
    }
    fn hear(&mut self, peak: f32, n: usize) {
        self.frames = if peak < INAUDIBLE {
            self.frames + n as f32
        } else {
            0.0
        };
    }
    fn asleep(&self) -> bool {
        self.frames >= self.limit
    }
}

/// A gain on its way to a target.
#[derive(Clone, Copy)]
struct Glide {
    now: f32,
    target: f32,
}

impl Glide {
    fn at(value: f32) -> Self {
        Self {
            now: value,
            target: value,
        }
    }
    /// Gain at the start and end of the next block. `keep` is the share of the distance left.
    fn next(&mut self, keep: f32) -> (f32, f32) {
        let from = self.now;
        self.now = self.target + (from - self.target) * keep;
        if (self.now - self.target).abs() < INAUDIBLE {
            self.now = self.target;
        }
        (from, self.now)
    }
}

/// Add `src` to `dst` with a gain moving in a straight line. Returns the peak added.
fn add_ramped(src: &[f32], dst: &mut [f32], (from, to): (f32, f32)) -> f32 {
    if from == 0.0 && to == 0.0 {
        return 0.0;
    }
    let step = (to - from) / src.len().max(1) as f32;
    let mut most = 0.0f32;
    for (i, (d, s)) in dst.iter_mut().zip(src).enumerate() {
        let v = s * (from + step * (i + 1) as f32);
        *d += v;
        most = most.max(v.abs());
    }
    most
}

/// Layers a sound can have.
pub const LAYERS: usize = 2;
pub type Recordings = [usize; LAYERS];

/// A track's instrument: the sound, the patch it was made from, and whether it can rest.
pub struct Instrument {
    pub sound: TrackSound,
    patch: Patch,
    /// Which recordings each layer found in the library, by address; 0 where a modelled voice stands
    /// in for recordings that have not been loaded yet.
    recordings: Recordings,
    /// False if it was only made to hand its pedalboard to a sound with the voices that `patch` asks for;
    /// its own are cheap ones.
    pub whole: bool,
    quiet: Quiet,
    /// How much of the audio input it hears.
    ear: Glide,
}

impl Instrument {
    /// Allocates; call off the audio thread.
    pub fn new(sample_rate: f32, patch: Patch) -> Self {
        // Looked up first: recordings that arrive while the sound is being built then count as
        // missing, and the next `SetPatch` puts that right.
        let recordings = recordings_for(&patch);
        Self {
            sound: TrackSound::new(sample_rate, &patch),
            patch,
            recordings,
            whole: true,
            quiet: Quiet::new(sample_rate),
            ear: Glide::at(0.0),
        }
    }

    /// Everything but the voices, for one that has them already. Many times cheaper than
    /// [`new`](Self::new).
    pub fn pedalboard(sample_rate: f32, patch: Patch, recordings: Recordings) -> Self {
        let mut cheap = patch.clone();
        for layer in &mut cheap.layers {
            if !matches!(layer.voice, VoiceParams::Live(_)) {
                layer.voice = VoiceParams::Organ(OrganParams::default());
            }
        }
        Self {
            sound: TrackSound::new(sample_rate, &cheap),
            patch,
            recordings,
            whole: false,
            quiet: Quiet::new(sample_rate),
            ear: Glide::at(0.0),
        }
    }

    /// True if [`become_like`](Self::become_like) can turn this into `other`, because the same
    /// instruments are played the same way.
    pub fn same_voices(&self, other: &Self) -> bool {
        self.recordings == other.recordings && TrackSound::can_retune(&self.patch, &other.patch)
    }

    /// True for the same settings but for the macros, whether or not the recordings they name were
    /// there when the sounds were made.
    pub fn same_patch(&self, other: &Self) -> bool {
        let (a, b) = (&self.patch, &other.patch);
        // Taken apart in full so that a new field cannot be forgotten here.
        let Patch {
            id: _,
            name: _,
            category: _,
            blurb: _,
            layers,
            dirt,
            shape,
            motion,
            bypass,
            macros: _,
            play,
            gain_db,
        } = a;
        *layers == b.layers
            && *dirt == b.dirt
            && *shape == b.shape
            && *motion == b.motion
            && *bypass == b.bypass
            && *play == b.play
            && *gain_db == b.gain_db
    }

    /// Take over the pedalboard, the levels and the macros of a sound with the same voices, which
    /// ring on. What is replaced ends up in `other`.
    pub fn become_like(&mut self, other: &mut Self) {
        if self.same_patch(other) {
            self.patch.macros = other.patch.macros;
            self.sound.set_macros(self.patch.macros);
        } else {
            self.sound.retune(&mut other.sound);
            std::mem::swap(&mut self.patch, &mut other.patch);
        }
        self.quiet.wake();
    }

    pub fn set_macro(&mut self, index: usize, value: f32) {
        if let Some(m) = self.patch.macros.get_mut(index) {
            *m = value;
            self.sound.set_macro(index, value);
            self.quiet.wake();
        }
    }

    pub(crate) fn resting(&self) -> bool {
        self.quiet.asleep() && self.sound.active_voices() == 0
    }

    /// Pass on what arrived at the audio input, if this sound is made from it. `hears` says whether
    /// it should; changing that fades over. `room` is overwritten.
    fn listen(&mut self, input: [&[f32]; 2], hears: bool, keep: f32, room: &mut Frames) {
        if !self.sound.wants_input() {
            return;
        }
        self.ear.target = f32::from(u8::from(hears));
        let gain = self.ear.next(keep);
        let n = input[0].len();
        let (l, r) = (&mut room.l[..n], &mut room.r[..n]);
        for (from, to) in input.into_iter().zip([&mut *l, &mut *r]) {
            to.fill(0.0);
            add_ramped(from, to, gain);
        }
        let loudest = peak(l).max(peak(r));
        if !loudest.is_finite() {
            return;
        }
        if loudest >= INAUDIBLE {
            self.quiet.wake();
        }
        if !self.resting() {
            self.sound.input(l, r);
        }
    }

    /// Overwrite the first `n` frames of `out`. Returns false, leaving `out` alone, when there is
    /// nothing to hear.
    fn render(&mut self, out: &mut Frames, n: usize) -> bool {
        if self.resting() {
            return false;
        }
        self.sound.render(
            &mut out.l[..n],
            &mut out.r[..n],
            &mut out.send_l[..n],
            &mut out.send_r[..n],
        );
        let peak = out.peak(n);
        if !peak.is_finite() {
            // Keep a broken voice away from the shared reverb and the speakers.
            self.sound.kill();
            return false;
        }
        self.quiet.hear(peak, n);
        true
    }
}

pub fn recordings_for(patch: &Patch) -> Recordings {
    let mut found = [0; LAYERS];
    for (slot, id) in found.iter_mut().zip(samples::needed_by(patch)) {
        *slot = samples::installed(id).map_or(0, |set| Arc::as_ptr(&set) as usize);
    }
    found
}

/// Fader, pan, mute and solo of one track.
#[derive(Clone, Copy)]
pub struct Strip {
    pub mix: Mix,
    left: Glide,
    right: Glide,
    peak: f32,
}

impl Strip {
    pub fn new(mix: Mix) -> Self {
        Self {
            mix,
            left: Glide::at(0.0),
            right: Glide::at(0.0),
            peak: 0.0,
        }
    }

    /// Head for the gains the mix asks for, given whether any track is soloed.
    pub fn retarget(&mut self, any_solo: bool) {
        let audible = !self.mix.mute && (self.mix.solo || !any_solo);
        let gain = if audible {
            fader_gain(self.mix.volume)
        } else {
            0.0
        };
        // Constant power, scaled so that the centre is unity.
        let angle = (self.mix.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        self.left.target = gain * std::f32::consts::SQRT_2 * angle.cos();
        self.right.target = gain * std::f32::consts::SQRT_2 * angle.sin();
    }

    /// Jump to the target; for tracks that have not made a sound yet.
    pub fn snap(&mut self) {
        self.left.now = self.left.target;
        self.right.now = self.right.target;
    }

    pub fn take_peak(&mut self) -> f32 {
        std::mem::take(&mut self.peak)
    }
}

/// Sums tracks into the master output.
pub struct Mixer {
    sample_rate: f32,
    track: Frames,
    bus: Frames,
    wet: Frames,
    reverb: Reverb,
    reverb_quiet: Quiet,
    /// Falls to zero for a moment when everything must go silent.
    reverb_gain: Glide,
    limiter: Limiter,
    click: Click,
    click_gain: f32,
    master: Glide,
    peak: [f32; 2],
    /// Smoothing for the block being made; see [`Glide::next`].
    keep: f32,
}

impl Mixer {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            track: Frames::new(),
            bus: Frames::new(),
            wet: Frames::new(),
            reverb: Reverb::new(sample_rate),
            reverb_quiet: Quiet::new(sample_rate),
            reverb_gain: Glide::at(1.0),
            limiter: Limiter::new(sample_rate),
            click: Click::new(sample_rate),
            click_gain: 0.0,
            master: Glide::at(1.0),
            peak: [0.0; 2],
            keep: 0.0,
        }
    }

    pub fn set_master(&mut self, fader: f32) {
        self.master.target = fader_gain(fader);
    }

    pub fn snap_master(&mut self) {
        self.master.now = self.master.target;
    }

    /// So many frames after it is played, a note is heard.
    pub fn delay(&self) -> usize {
        self.limiter.delay()
    }

    pub fn set_click_volume(&mut self, volume: f32) {
        self.click_gain = volume;
    }

    pub fn click(&mut self, accent: bool) {
        self.click.trigger(accent);
    }

    /// Fade the reverb out at once and empty it.
    pub fn silence(&mut self) {
        self.reverb_gain.target = 0.0;
    }

    pub fn take_peak(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.peak)
    }

    /// Start a block of `n` frames.
    pub fn begin(&mut self, n: usize) {
        self.bus.clear(n);
        self.keep = (-(n as f32) / (GLIDE_SECS * self.sample_rate)).exp();
    }

    /// Let an instrument hear the block of audio input that goes with its next [`add`](Self::add).
    pub fn listen(&mut self, instrument: &mut Instrument, input: [&[f32]; 2], hears: bool) {
        instrument.listen(input, hears, self.keep, &mut self.track);
    }

    /// Render one instrument through its strip onto the bus. `fade` is an extra gain at the start
    /// and end of the block.
    pub fn add(
        &mut self,
        instrument: &mut Instrument,
        strip: &mut Strip,
        fade: (f32, f32),
        n: usize,
    ) {
        let (l0, l1) = strip.left.next(self.keep);
        let (r0, r1) = strip.right.next(self.keep);
        if !instrument.render(&mut self.track, n) {
            return;
        }
        let left = (l0 * fade.0, l1 * fade.1);
        let right = (r0 * fade.0, r1 * fade.1);
        let (from, to) = (&self.track, &mut self.bus);
        let peak_l = add_ramped(&from.l[..n], &mut to.l[..n], left);
        let peak_r = add_ramped(&from.r[..n], &mut to.r[..n], right);
        add_ramped(&from.send_l[..n], &mut to.send_l[..n], left);
        add_ramped(&from.send_r[..n], &mut to.send_r[..n], right);
        strip.peak = strip.peak.max(peak_l).max(peak_r);
    }

    /// Reverb and master volume; overwrites `l` and `r`.
    pub fn sum(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        self.add_reverb(n);
        l.fill(0.0);
        r.fill(0.0);
        let gain = self.master.next(self.keep);
        add_ramped(&self.bus.l[..n], l, gain);
        add_ramped(&self.bus.r[..n], r, gain);
    }

    /// Reverb, master volume, click and limiter; overwrites `l` and `r`.
    pub fn finish(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.sum(l, r);
        // After the master fader, so the click keeps its level, and before the limiter, which
        // must have the last word.
        self.click.render_add(l, r, self.click_gain);
        self.limiter.process(l, r);
        for (x, held) in [l, r].into_iter().zip(&mut self.peak) {
            let most = peak(x);
            if most.is_finite() {
                *held = held.max(most);
            } else {
                x.iter_mut()
                    .filter(|v| !v.is_finite())
                    .for_each(|v| *v = 0.0);
            }
        }
    }

    fn add_reverb(&mut self, n: usize) {
        if peak(&self.bus.send_l[..n]).max(peak(&self.bus.send_r[..n])) >= INAUDIBLE {
            self.reverb_quiet.wake();
        }
        let gain = self.reverb_gain.next(self.keep);
        if !self.reverb_quiet.asleep() {
            let (wet, bus) = (&mut self.wet, &mut self.bus);
            wet.clear(n);
            self.reverb.process_add(
                &bus.send_l[..n],
                &bus.send_r[..n],
                &mut wet.l[..n],
                &mut wet.r[..n],
            );
            let most = peak(&wet.l[..n]).max(peak(&wet.r[..n]));
            if most.is_finite() {
                self.reverb_quiet.hear(most, n);
                add_ramped(&wet.l[..n], &mut bus.l[..n], gain);
                add_ramped(&wet.r[..n], &mut bus.r[..n], gain);
            } else {
                self.reverb.reset();
            }
        } else {
            self.reverb.pass(n);
        }
        if self.reverb_gain.target == 0.0 && self.reverb_gain.now == 0.0 {
            self.reverb.reset();
            self.reverb_gain = Glide::at(1.0);
        }
    }
}

/// Names a [`Tail`], so that a finger on a string can find the sound it is holding.
pub type TailId = u32;

/// What still holds notes in a sound that has been replaced.
#[derive(Default)]
pub struct Holds {
    /// Fingers on strings or on the screen.
    pub hands: bool,
    /// The sustain pedal.
    pub foot: bool,
    /// The song.
    pub song: CarriedNotes,
}

impl Holds {
    pub fn any(&self) -> bool {
        self.hands || self.foot || !self.song.is_empty()
    }
}

/// An instrument that no longer belongs to a track. Notes that are held go on in it until they are
/// let go; then it rings out and is thrown away.
pub struct Tail {
    pub id: TailId,
    /// The track it came from, whose fader it keeps following.
    pub track: TrackId,
    pub instrument: Box<Instrument>,
    pub strip: Strip,
    pub holds: Holds,
    /// Frames of ringing left before the fade, once nothing is held.
    ring: f32,
    fade: f32,
    fade_step: f32,
}

impl Tail {
    pub fn new(
        id: TailId,
        instrument: Box<Instrument>,
        track: TrackId,
        strip: Strip,
        holds: Holds,
        (ring_secs, fade_secs): (f32, f32),
        sample_rate: f32,
    ) -> Self {
        let mut tail = Self {
            id,
            track,
            instrument,
            strip,
            holds,
            ring: ring_secs * sample_rate,
            fade: 1.0,
            fade_step: 1.0 / (fade_secs * sample_rate).max(1.0),
        };
        tail.release_if_idle();
        tail
    }

    /// End the song's notes that are over at tick `due`.
    pub fn run(&mut self, due: Tick) {
        if !self.holds.song.is_empty() {
            self.holds.song.run(due, &mut self.instrument.sound);
            self.release_if_idle();
        }
    }

    /// The song has stopped or jumped: end every note of it.
    pub fn leave_song(&mut self) {
        self.run(Tick::MAX);
    }

    pub fn release_if_idle(&mut self) {
        if !self.holds.any() {
            self.instrument.sound.release_all();
        }
    }

    /// Let go of everything and fade out within `secs` from now.
    pub fn hurry(&mut self, secs: f32, sample_rate: f32) {
        self.holds = Holds::default();
        self.release_if_idle();
        self.ring = 0.0;
        self.fade_step = self.fade_step.max(1.0 / (secs * sample_rate).max(1.0));
    }

    pub fn finished(&self) -> bool {
        self.fade <= 0.0 || self.instrument.resting()
    }

    /// Gain at the start and end of the next `n` frames.
    pub fn next_fade(&mut self, n: usize) -> (f32, f32) {
        if self.holds.any() {
            return (self.fade, self.fade);
        }
        let from = self.fade;
        let fading = (n as f32 - self.ring).max(0.0);
        self.ring = (self.ring - n as f32).max(0.0);
        self.fade = (from - fading * self.fade_step).max(0.0);
        (from, self.fade)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gains(mix: Mix, any_solo: bool) -> (f32, f32) {
        let mut s = Strip::new(mix);
        s.retarget(any_solo);
        (s.left.target, s.right.target)
    }

    #[test]
    fn unity_in_the_middle_and_constant_power_across() {
        let (l, r) = gains(Mix::default(), false);
        assert!((l - 1.0).abs() < 1e-6 && (r - 1.0).abs() < 1e-6);
        for pan in [-1.0, -0.6, 0.2, 1.0] {
            let (l, r) = gains(
                Mix {
                    pan,
                    ..Mix::default()
                },
                false,
            );
            assert!((l * l + r * r - 2.0).abs() < 1e-5, "pan {pan}");
        }
        assert!(
            gains(
                Mix {
                    pan: -1.0,
                    ..Mix::default()
                },
                false
            )
            .1
            .abs()
                < 1e-6
        );
    }

    #[test]
    fn solo_silences_the_rest_and_mute_wins() {
        let solo = Mix {
            solo: true,
            ..Mix::default()
        };
        assert_eq!(gains(Mix::default(), true), (0.0, 0.0));
        assert!(gains(solo, true).0 > 0.99);
        assert_eq!(gains(Mix { mute: true, ..solo }, true), (0.0, 0.0));
    }

    #[test]
    fn gain_changes_settle_in_about_fifteen_milliseconds() {
        let mut g = Glide::at(0.0);
        g.target = 1.0;
        let sr = 48_000.0;
        let (mut at, n) = (0.0, 48);
        let keep = (-(n as f32) / (GLIDE_SECS * sr)).exp();
        while g.now < 0.95 {
            let (from, to) = g.next(keep);
            assert!(to >= from && to - from < 0.2);
            at += n as f32 / sr;
        }
        assert!((0.012..0.018).contains(&at), "{at}");
    }

    /// Sixteen tracks with every pedal on are more than one processor can do. All the more, those that have
    /// nothing to say must not take part.
    #[test]
    fn a_track_that_has_rung_out_costs_nothing_whatever_is_on_its_pedalboard() {
        const RATE: f32 = 48_000.0;
        let mut frames = Frames::new();
        for patch in rh_dsp::factory_patches().iter().step_by(9) {
            let mut patch = patch.clone();
            // Echo and Space.
            (patch.macros[4], patch.macros[3]) = (1.0, 1.0);
            let mut instrument = Instrument::new(RATE, patch);
            assert!(!instrument.render(&mut frames, MAX_BLOCK), "before a note");
            instrument.sound.note_on(1, 57, 100);
            instrument.quiet.wake();
            let mut blocks = |instrument: &mut Instrument, secs: f32| {
                let blocks = (secs * RATE) as usize / MAX_BLOCK;
                let rendered = |_: &usize| instrument.render(&mut frames, MAX_BLOCK);
                (0..blocks).take_while(rendered).count() * MAX_BLOCK
            };
            let name = instrument.patch.id.clone();
            assert!(blocks(&mut instrument, 0.5) > 20_000, "{name} sounds");
            instrument.sound.note_off(1);
            let secs = blocks(&mut instrument, 90.0) as f32 / RATE;
            assert!(secs < 80.0, "{name} is worked on for {secs} s");
            assert!(instrument.resting());
        }
    }

    #[test]
    fn a_bad_sample_is_noticed() {
        assert_eq!(peak(&[0.1, -0.5, 0.2]), 0.5);
        assert_eq!(peak(&[0.1, f32::NAN, 0.2]), f32::INFINITY);
        assert_eq!(peak(&[0.1, f32::NEG_INFINITY]), f32::INFINITY);
    }
}
