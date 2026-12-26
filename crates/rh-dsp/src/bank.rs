//! Polyphony shared by every instrument.

use crate::MAX_BLOCK;
use rh_model::{NoteId, PlayStyle};

/// Per-block controls handed to a voice.
#[derive(Clone, Copy, Debug)]
pub struct VoiceMods {
    /// Sounding pitch as a fractional MIDI key at the first frame, bend and glide included.
    pub key: f32,
    /// The same at the end of the block; interpolate between them.
    pub key_end: f32,
    /// Per-note expression at the first frame, depth applied, from 0 to 1 (full and neutral).
    pub expr: f32,
    /// Expression at the end of the block so the voice can follow the same ramp as its gain.
    pub expr_end: f32,
    /// Tone macro, 0..=1, smoothed.
    pub tone: f32,
    /// Sustain macro, 0..=1, smoothed.
    pub sustain: f32,
}

impl VoiceMods {
    /// Expression `along` (0..=1) the block. Anything that is not a number counts as full.
    #[inline]
    pub fn expr_at(&self, along: f32) -> f32 {
        // Bound the interpolated value so invalid controls cannot poison the voice's filters.
        let x = self.expr + (self.expr_end - self.expr) * along;
        if x.is_finite() {
            x.clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

/// What all notes of an instrument share: a soundboard, strings that ring along, the wires under a
/// snare, the thump of a pedal. It hears the sum of all voices and adds its own part.
///
/// Everything but its construction runs on the audio thread.
pub trait Body: Send {
    /// A note was struck. `vel` is 0..=1.
    fn strike(&mut self, key: f32, vel: f32, seed: u32);
    /// A key was let go, or a finger lifted.
    fn lift(&mut self, _key: f32) {}
    fn pedal(&mut self, _down: bool) {}
    /// Every key was let go at once, because the music stopped.
    fn release_all(&mut self) {}
    /// Turn the sum of all voices into what leaves the instrument.
    fn process(&mut self, tone: f32, sustain: f32, l: &mut [f32], r: &mut [f32]);
    /// Nothing rings any more, so without voices `process` need not be called.
    fn silent(&self) -> bool;
    /// Forget everything that rings.
    fn clear(&mut self);
}

/// One note of one instrument. Implement this to add a new kind of sound.
pub trait VoiceCore: Send {
    type Params: Clone + Send;
    /// What the notes of this instrument share, if anything. Allocates; called once per bank.
    fn body(_params: &Self::Params, _sample_rate: f32) -> Option<Box<dyn Body>>
    where
        Self: Sized,
    {
        None
    }
    /// Allocate everything here; nothing else may allocate.
    fn new(sample_rate: f32) -> Self
    where
        Self: Sized;
    /// Begin a note. The voice may still hold state from an earlier one. `vel` is 0..=1 after the
    /// patch's velocity curve. `seed` differs per note, for natural variation.
    fn start(&mut self, params: &Self::Params, key: f32, vel: f32, seed: u32);
    /// The key of this voice was let go, still rings, and is struck once more. Return true to carry
    /// on from the motion that is left, or false to let a fresh voice take the new note.
    fn strike_again(&mut self, _p: &Self::Params, _key: f32, _vel: f32, _seed: u32) -> bool {
        false
    }
    /// The key was let go (and the pedal is up). Ring out naturally.
    fn release(&mut self, params: &Self::Params, mods: &VoiceMods);
    /// Overwrite `l` and `r`. Return false once inaudible so the slot can be reused.
    fn render(
        &mut self,
        params: &Self::Params,
        mods: &VoiceMods,
        l: &mut [f32],
        r: &mut [f32],
    ) -> bool;
}

/// Object-safe face of an instrument, used by `TrackSound`.
pub trait Bank: Send {
    fn note_on(&mut self, note: NoteId, key: f32, vel: f32);
    fn note_off(&mut self, note: NoteId);
    fn bend(&mut self, note: NoteId, semis: f32);
    fn expression(&mut self, note: NoteId, value: f32);
    fn pedal(&mut self, down: bool);
    fn set_macros(&mut self, tone: f32, sustain: f32);
    fn release_all(&mut self);
    /// Fade out within a few milliseconds.
    fn kill(&mut self);
    /// Mix into `l` and `r`, at most [`MAX_BLOCK`] frames.
    fn render_add(&mut self, l: &mut [f32], r: &mut [f32], gain_l: f32, gain_r: f32);
    fn active_voices(&self) -> usize;
}

const NONE: NoteId = NoteId::MAX;

/// Extra slots where stolen notes fade out. One full strum can be stolen at the same instant.
const SPARE: usize = 6;
/// How long a stolen or killed note takes to fade out.
const FADE_SECS: f32 = 0.004;
/// Fingers a mono sound keeps track of: more than there are strings and hands.
const MAX_FINGERS: usize = 16;

struct Slot<V> {
    core: V,
    note: NoteId,
    /// Where the note is heading, and where its glide has got to.
    key: f32,
    key_now: f32,
    /// The same for the bend. Kept apart, so bends stay quick on a slow glide.
    bend: f32,
    bend_now: f32,
    expr: f32,
    expr_now: f32,
    held: bool,
    pedalled: bool,
    released: bool,
    active: bool,
    /// Counts down while a stolen or killed voice fades.
    fade: f32,
    fading: bool,
    age: u64,
}

impl<V> Slot<V> {
    /// Play this note from now on with the voice that is already sounding: the pitch slides over
    /// from wherever it is. The new note's bend counts at once, as the string is bent already.
    fn hand_over(&mut self, to: Finger, clock: u64) {
        self.note = to.note;
        self.key = to.key;
        self.key_now += self.bend_now - to.bend;
        self.bend = to.bend;
        self.bend_now = to.bend;
        self.expr = to.expr;
        self.age = clock;
    }
}

/// A note held on a mono sound, whether it is the one that sounds or waits underneath.
#[derive(Clone, Copy)]
struct Finger {
    note: NoteId,
    key: f32,
    bend: f32,
    expr: f32,
}

/// The held notes of a mono sound, latest last. Pulling off the latest returns to the one before,
/// as on a guitar string.
struct Fingers {
    list: [Finger; MAX_FINGERS],
    len: usize,
}

impl Fingers {
    fn new() -> Self {
        let nobody = Finger {
            note: NONE,
            key: 60.0,
            bend: 0.0,
            expr: 1.0,
        };
        Self {
            list: [nobody; MAX_FINGERS],
            len: 0,
        }
    }

    fn put(&mut self, finger: Finger) {
        self.lift(finger.note);
        if self.len == MAX_FINGERS {
            self.lift(self.list[0].note);
        }
        self.list[self.len] = finger;
        self.len += 1;
    }

    fn lift(&mut self, note: NoteId) {
        if let Some(i) = self.list[..self.len].iter().position(|f| f.note == note) {
            self.list.copy_within(i + 1..self.len, i);
            self.len -= 1;
        }
    }

    fn find(&mut self, note: NoteId) -> Option<&mut Finger> {
        self.list[..self.len].iter_mut().find(|f| f.note == note)
    }

    fn latest(&self) -> Option<Finger> {
        self.list[..self.len].last().copied()
    }
}

/// The last few milliseconds of notes whose voice is needed at once: rendered ahead of time, so
/// that they end in a fade although the voice already plays something else.
struct Remains {
    l: Box<[f32]>,
    r: Box<[f32]>,
    at: usize,
    /// Frames until everything in here has been played.
    left: usize,
}

impl Remains {
    fn new(frames: usize) -> Self {
        Self {
            l: vec![0.0; frames].into_boxed_slice(),
            r: vec![0.0; frames].into_boxed_slice(),
            at: 0,
            left: 0,
        }
    }

    /// Add to what will be played `ahead` frames from now.
    #[inline]
    fn add(&mut self, ahead: usize, l: f32, r: f32) {
        let i = (self.at + ahead) % self.l.len();
        self.l[i] += l;
        self.r[i] += r;
        self.left = self.left.max(ahead + 1);
    }

    fn play_add(&mut self, l: &mut [f32], r: &mut [f32], gain_l: f32, gain_r: f32) {
        for (a, b) in l.iter_mut().zip(r).take(self.left) {
            *a += std::mem::take(&mut self.l[self.at]) * gain_l;
            *b += std::mem::take(&mut self.r[self.at]) * gain_r;
            self.at = (self.at + 1) % self.l.len();
            self.left -= 1;
        }
    }
}

/// The instrument's [`Body`] and the sum of the voices it listens to.
struct Shared {
    body: Box<dyn Body>,
    l: [f32; MAX_BLOCK],
    r: [f32; MAX_BLOCK],
    /// 1, except while a kill fades it out.
    level: f32,
    fading: bool,
}

impl Shared {
    fn new(body: Box<dyn Body>) -> Self {
        Self {
            body,
            l: [0.0; MAX_BLOCK],
            r: [0.0; MAX_BLOCK],
            level: 1.0,
            fading: false,
        }
    }

    /// Let the body answer to what the voices left in `l` and `r`, and mix the result.
    fn play_add(&mut self, m: &Mix, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let (own_l, own_r) = (&mut self.l[..n], &mut self.r[..n]);
        self.body.process(m.tone, m.sustain, own_l, own_r);
        for i in 0..n {
            let step = if self.fading {
                -m.fade_step
            } else {
                m.fade_step
            };
            self.level = (self.level + step).clamp(0.0, 1.0);
            l[i] += own_l[i] * self.level * m.gain_l;
            r[i] += own_r[i] * self.level * m.gain_r;
        }
        // A misbehaving voice must not leave the body ringing with nonsense for ever.
        let broken = !(own_l[n - 1].is_finite() && own_r[n - 1].is_finite());
        if broken || self.level == 0.0 {
            self.body.clear();
            self.level = 1.0;
            self.fading = false;
        }
    }
}

/// How one block of a bank is mixed.
struct Mix {
    tone: f32,
    sustain: f32,
    gain_l: f32,
    gain_r: f32,
    fade_step: f32,
}

/// `VoiceCore`s with allocation, stealing, bends, glide, pedal and expression.
pub struct Poly<V: VoiceCore> {
    params: V::Params,
    shared: Option<Box<Shared>>,
    play: PlayStyle,
    slots: Vec<Slot<V>>,
    /// Only used by mono sounds.
    fingers: Fingers,
    remains: Remains,
    sr: f32,
    pedal: bool,
    tone: f32,
    tone_target: f32,
    sustain: f32,
    sustain_target: f32,
    clock: u64,
    buf_l: [f32; MAX_BLOCK],
    buf_r: [f32; MAX_BLOCK],
}

impl<V: VoiceCore> Poly<V> {
    /// `voices` is the number of simultaneous notes; a few extra slots absorb stolen tails.
    pub fn new(sample_rate: f32, voices: usize, params: V::Params, play: PlayStyle) -> Self {
        let slots = (0..voices.max(1) + SPARE)
            .map(|_| Slot {
                core: V::new(sample_rate),
                note: NONE,
                key: 60.0,
                key_now: 60.0,
                bend: 0.0,
                bend_now: 0.0,
                expr: 1.0,
                expr_now: 1.0,
                held: false,
                pedalled: false,
                released: true,
                active: false,
                fade: 1.0,
                fading: false,
                age: 0,
            })
            .collect();
        Self {
            shared: V::body(&params, sample_rate).map(|body| Box::new(Shared::new(body))),
            params,
            play,
            slots,
            fingers: Fingers::new(),
            remains: Remains::new((FADE_SECS * sample_rate) as usize + 1),
            sr: sample_rate,
            pedal: false,
            tone: 0.5,
            tone_target: 0.5,
            sustain: 0.5,
            sustain_target: 0.5,
            clock: 0,
            buf_l: [0.0; MAX_BLOCK],
            buf_r: [0.0; MAX_BLOCK],
        }
    }

    /// The newest voice playing `note`. Looped sequences reuse ids, so the tail of an earlier pass
    /// may still be ringing under the same one.
    fn slot_of(&mut self, note: NoteId) -> Option<&mut Slot<V>> {
        self.slots
            .iter_mut()
            .filter(|s| s.active && !s.fading && s.note == note)
            .max_by_key(|s| s.age)
    }

    fn pick_slot(&mut self) -> usize {
        // Keep some slots for tails: steal before the pool is completely full.
        let budget = self.slots.len() - SPARE;
        let sounding = self.slots.iter().filter(|s| s.active && !s.fading).count();
        if sounding >= budget {
            let victim = self
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.active && !s.fading)
                .min_by_key(|(_, s)| (s.held, s.pedalled, s.age))
                .map(|(i, _)| i);
            if let Some(i) = victim {
                let s = &mut self.slots[i];
                s.fading = true;
                if let Some(shared) = self.shared.as_mut().filter(|_| s.held) {
                    // Its own note-off will find nobody.
                    shared.body.lift(s.key);
                }
            }
        }
        if let Some(i) = self.slots.iter().position(|s| !s.active) {
            return i;
        }
        // Every slot is busy: take the one that has faded furthest.
        let i = self
            .slots
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (!a.fading, a.fade)
                    .partial_cmp(&(!b.fading, b.fade))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map_or(0, |(i, _)| i);
        self.finish_early(i);
        i
    }

    /// Render the rest of a voice's fade now, because its slot is needed.
    fn finish_early(&mut self, i: usize) {
        let s = &mut self.slots[i];
        let step = 1.0 / (FADE_SECS * self.sr);
        // Freeze both gain and timbre at the current expression while the stolen note fades.
        let depth = self.play.expression.clamp(0.0, 1.0);
        let level = 1.0 - depth + depth * s.expr_now;
        let mods = VoiceMods {
            key: s.key_now + s.bend_now,
            key_end: s.key_now + s.bend_now,
            expr: level,
            expr_end: level,
            tone: self.tone,
            sustain: self.sustain,
        };
        let frames = ((s.fade / step) as usize).min(self.remains.l.len());
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAX_BLOCK);
            let (l, r) = (&mut self.buf_l[..n], &mut self.buf_r[..n]);
            let alive = s.core.render(&self.params, &mods, l, r);
            for (k, (l, r)) in l.iter().zip(r).enumerate() {
                s.fade = (s.fade - step).max(0.0);
                let gain = level * s.fade;
                self.remains.add(done + k, *l * gain, *r * gain);
            }
            done += n;
            if !alive {
                break;
            }
        }
    }

    /// The voice still ringing on `key` after it was let go. Held notes do not count: two strings of
    /// a guitar can sound the same pitch.
    fn left_ringing(&self, key: f32) -> Option<usize> {
        let near = |s: &Slot<V>| (s.key_now + s.bend_now - key).abs() < 0.3;
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.active && !s.fading && !s.held && near(s))
            .max_by_key(|(_, s)| s.age)
            .map(|(i, _)| i)
    }

    /// The one held voice of a mono sound.
    fn mono_voice(&mut self) -> Option<&mut Slot<V>> {
        self.slots
            .iter_mut()
            .find(|s| s.active && !s.fading && s.held)
    }
}

impl<V: VoiceCore> Bank for Poly<V> {
    fn note_on(&mut self, note: NoteId, key: f32, vel: f32) {
        self.clock += 1;
        let clock = self.clock;
        if self.play.mono {
            // Legato: a held note hands its voice over and the pitch glides.
            let mut finger = Finger {
                note,
                key,
                bend: 0.0,
                expr: 1.0,
            };
            if let Some(s) = self.mono_voice() {
                // A hammer-on is no new pick: the string keeps the loudness it has.
                finger.expr = s.expr;
                s.hand_over(finger, clock);
                return self.fingers.put(finger);
            }
            self.fingers.put(finger);
            for s in &mut self.slots {
                if s.active {
                    s.fading = true;
                }
            }
        } else {
            // Starting an id again ends its earlier note, whose own note-off can no longer arrive.
            self.note_off(note);
        }
        let vel = vel.clamp(0.0, 1.0);
        let seed = ((clock as u32).wrapping_mul(0x9E37_79B9) ^ note.rotate_left(16)) | 1;
        if let Some(shared) = &mut self.shared {
            shared.fading = false;
            shared.body.strike(key, vel, seed);
        }
        let ringing = self.left_ringing(key).filter(|i| {
            self.slots[*i]
                .core
                .strike_again(&self.params, key, vel, seed)
        });
        let i = match ringing {
            Some(i) => i,
            None => {
                let i = self.pick_slot();
                self.slots[i].core.start(&self.params, key, vel, seed);
                i
            }
        };
        let s = &mut self.slots[i];
        s.note = note;
        s.key = key;
        s.key_now = key;
        s.bend = 0.0;
        s.bend_now = 0.0;
        s.expr = 1.0;
        s.expr_now = 1.0;
        s.held = true;
        s.pedalled = false;
        s.released = false;
        s.active = true;
        s.fade = 1.0;
        s.fading = false;
        s.age = clock;
    }

    fn note_off(&mut self, note: NoteId) {
        let pedal = self.pedal;
        if self.play.mono {
            self.fingers.lift(note);
            if let Some(below) = self.fingers.latest() {
                self.clock += 1;
                let clock = self.clock;
                // Pulled off: back to the latest note that is still held. Letting go of one that
                // waits underneath changes nothing.
                if let Some(s) = self.mono_voice().filter(|s| s.note == note) {
                    s.hand_over(below, clock);
                }
                return;
            }
        }
        if let Some(s) = self.slot_of(note).filter(|s| s.held) {
            s.held = false;
            s.pedalled = pedal;
            let key = s.key;
            if let Some(shared) = self.shared.as_mut().filter(|_| !pedal) {
                shared.body.lift(key);
            }
        }
    }

    fn bend(&mut self, note: NoteId, semis: f32) {
        let semis = semis.clamp(-48.0, 48.0);
        if let Some(finger) = self.fingers.find(note) {
            finger.bend = semis;
        }
        if let Some(s) = self.slot_of(note) {
            s.bend = semis;
        }
    }

    fn expression(&mut self, note: NoteId, value: f32) {
        let value = value.clamp(0.0, 1.0);
        if let Some(finger) = self.fingers.find(note) {
            finger.expr = value;
        }
        if let Some(s) = self.slot_of(note) {
            s.expr = value;
        }
    }

    fn pedal(&mut self, down: bool) {
        if let Some(shared) = self.shared.as_mut().filter(|_| down != self.pedal) {
            shared.body.pedal(down);
        }
        self.pedal = down;
        if !down {
            for s in &mut self.slots {
                s.pedalled = false;
            }
        }
    }

    fn set_macros(&mut self, tone: f32, sustain: f32) {
        self.tone_target = tone.clamp(0.0, 1.0);
        self.sustain_target = sustain.clamp(0.0, 1.0);
    }

    fn release_all(&mut self) {
        self.pedal = false;
        self.fingers.len = 0;
        for s in &mut self.slots {
            s.held = false;
            s.pedalled = false;
        }
        if let Some(shared) = &mut self.shared {
            shared.body.release_all();
        }
    }

    fn kill(&mut self) {
        self.release_all();
        for s in &mut self.slots {
            s.fading = s.active;
        }
        if let Some(shared) = &mut self.shared {
            shared.fading = true;
        }
    }

    fn render_add(&mut self, l: &mut [f32], r: &mut [f32], gain_l: f32, gain_r: f32) {
        let n = l.len().min(r.len()).min(MAX_BLOCK);
        if n == 0 {
            return;
        }
        let (l, r) = (&mut l[..n], &mut r[..n]);
        let secs = n as f32 / self.sr;
        let ease = 1.0 - (-secs / 0.02).exp();
        self.tone += (self.tone_target - self.tone) * ease;
        self.sustain += (self.sustain_target - self.sustain) * ease;
        let mix = Mix {
            tone: self.tone,
            sustain: self.sustain,
            gain_l,
            gain_r,
            fade_step: 1.0 / (FADE_SECS * self.sr),
        };
        let Some(mut shared) = self.shared.take() else {
            return self.render_voices(&mix, l, r);
        };
        let playing = self.remains.left > 0 || self.slots.iter().any(|s| s.active);
        if playing || !shared.body.silent() {
            let (own_l, own_r) = (&mut shared.l[..n], &mut shared.r[..n]);
            own_l.fill(0.0);
            own_r.fill(0.0);
            let plain = Mix {
                gain_l: 1.0,
                gain_r: 1.0,
                ..mix
            };
            self.render_voices(&plain, own_l, own_r);
            shared.play_add(&mix, l, r);
        }
        self.shared = Some(shared);
    }

    fn active_voices(&self) -> usize {
        self.slots.iter().filter(|s| s.active).count()
    }
}

impl<V: VoiceCore> Poly<V> {
    /// Render the notes with one expression ramp per voice so timbre and gain move together.
    fn render_voices(&mut self, mix: &Mix, l: &mut [f32], r: &mut [f32]) {
        let (n, secs) = (l.len(), l.len() as f32 / self.sr);
        // Bends track within ~4 ms; glide follows the patch.
        let bend_ease = 1.0 - (-secs / 0.004).exp();
        let glide = self.play.glide_ms.max(0.0) / 1000.0;
        let glide_ease = if self.play.mono && glide > 0.001 {
            1.0 - (-secs * 3.0 / glide).exp()
        } else {
            bend_ease
        };
        let expr_ease = 1.0 - (-secs / 0.012).exp();
        let depth = self.play.expression.clamp(0.0, 1.0);
        self.remains.play_add(l, r, mix.gain_l, mix.gain_r);
        for s in self.slots.iter_mut().filter(|s| s.active) {
            let start = s.key_now + s.bend_now;
            s.key_now += (s.key - s.key_now) * glide_ease;
            s.bend_now += (s.bend - s.bend_now) * bend_ease;
            let end = s.key_now + s.bend_now;
            // Apply expression depth once and share both endpoints with the gain ramp below.
            let from = 1.0 - depth + depth * s.expr_now;
            s.expr_now += (s.expr - s.expr_now) * expr_ease;
            let to = 1.0 - depth + depth * s.expr_now;
            let mods = VoiceMods {
                key: start,
                key_end: end,
                expr: from,
                expr_end: to,
                tone: mix.tone,
                sustain: mix.sustain,
            };
            if !s.held && !s.pedalled && !s.released {
                s.released = true;
                s.core.release(&self.params, &mods);
            }
            let alive = s.core.render(
                &self.params,
                &mods,
                &mut self.buf_l[..n],
                &mut self.buf_r[..n],
            );

            // Keep the original per-frame gain increments for sample-identical playback.
            let step = (to - from) / n as f32;
            let mut gain = from;
            for i in 0..n {
                gain += step;
                if s.fading {
                    s.fade = (s.fade - mix.fade_step).max(0.0);
                }
                let g = gain * s.fade;
                l[i] += self.buf_l[i] * g * mix.gain_l;
                r[i] += self.buf_r[i] * g * mix.gain_r;
            }
            if !alive || (s.fading && s.fade <= 0.0) {
                s.active = false;
                s.note = NONE;
            }
        }
    }
}

/// Fractional MIDI key to hertz.
#[inline]
pub fn key_hz(key: f32) -> f32 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays its own pitch as a constant, rings for a while after release.
    struct Meter {
        ringing: bool,
    }

    impl VoiceCore for Meter {
        type Params = ();
        fn new(_: f32) -> Self {
            Self { ringing: false }
        }
        fn start(&mut self, _: &(), _: f32, _: f32, _: u32) {
            self.ringing = true;
        }
        fn release(&mut self, _: &(), _: &VoiceMods) {
            self.ringing = false;
        }
        fn render(&mut self, _: &(), mods: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
            l.fill(mods.key_end);
            r.fill(self.ringing as u8 as f32);
            true
        }
    }

    fn bank(voices: usize, mono: bool, glide_ms: f32) -> Poly<Meter> {
        Poly::new(
            48_000.0,
            voices,
            (),
            PlayStyle {
                mono,
                glide_ms,
                ..PlayStyle::default()
            },
        )
    }

    /// One 64-frame block: the last pitch reading and the number of voices still held.
    fn read(bank: &mut Poly<Meter>) -> (f32, f32) {
        let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
        bank.render_add(&mut l, &mut r, 1.0, 1.0);
        (l[63], r[63])
    }

    #[test]
    fn a_reused_note_id_never_hangs() {
        let mut b = bank(8, false, 0.0);
        for _ in 0..3 {
            b.note_on(7, 60.0, 1.0);
            read(&mut b);
            b.note_off(7);
            assert_eq!(read(&mut b).1, 0.0);
        }
        b.note_on(7, 60.0, 1.0);
        b.note_on(7, 60.0, 1.0);
        assert_eq!(read(&mut b).1, 1.0, "the second start ends the first");
        b.note_off(7);
        assert_eq!(read(&mut b).1, 0.0);
    }

    #[test]
    fn glides_run_all_the_way_without_a_final_snap() {
        let mut b = bank(4, true, 200.0);
        b.note_on(1, 60.0, 1.0);
        read(&mut b);
        b.note_on(2, 62.0, 1.0);
        let mut last = read(&mut b).0;
        let mut biggest = 0.0f32;
        for _ in 0..600 {
            let now = read(&mut b).0;
            biggest = biggest.max(now - last);
            last = now;
        }
        assert!((last - 62.0).abs() < 0.01);
        assert!(
            biggest < 0.05,
            "two semitones over 200 ms, yet one step of {biggest}"
        );
        b.bend(2, 1.0);
        (0..15).for_each(|_| last = read(&mut b).0);
        assert!((last - 63.0).abs() < 0.02, "bends stay quick: {last}");
    }

    #[test]
    fn pulling_off_returns_to_the_note_still_held() {
        let mut b = bank(4, true, 0.0);
        let settle = |b: &mut Poly<Meter>| (0..40).map(|_| read(b)).last().unwrap();
        b.note_on(1, 60.0, 1.0);
        b.note_on(2, 62.0, 1.0);
        b.note_on(3, 64.0, 1.0);
        assert_eq!(settle(&mut b).0.round(), 64.0);
        b.note_off(2);
        let (pitch, held) = settle(&mut b);
        assert!(
            (pitch - 64.0).abs() < 0.01 && held == 1.0,
            "nobody hears a finger underneath go"
        );
        b.bend(1, 0.5);
        b.note_off(3);
        let (pitch, held) = settle(&mut b);
        assert!(
            (pitch - 60.5).abs() < 0.01 && held == 1.0,
            "{pitch}, bend and all"
        );
        assert_eq!(b.active_voices(), 1, "one voice all the way");
        b.note_off(1);
        assert_eq!(settle(&mut b).1, 0.0, "and then it ends");
        // Even when the notes are let go in the order they came.
        b.note_on(4, 50.0, 1.0);
        b.note_on(5, 52.0, 1.0);
        b.note_off(4);
        b.note_off(5);
        assert_eq!(settle(&mut b).1, 0.0);
    }

    #[test]
    fn pulling_off_glides_and_never_jumps() {
        let mut b = bank(4, true, 120.0);
        b.note_on(1, 60.0, 1.0);
        b.note_on(2, 67.0, 1.0);
        (0..200).for_each(|_| _ = read(&mut b));
        b.bend(2, 1.0);
        (0..20).for_each(|_| _ = read(&mut b));
        let mut last = read(&mut b).0;
        assert!((last - 68.0).abs() < 0.02);
        b.note_off(2);
        for _ in 0..400 {
            let now = read(&mut b).0;
            assert!(now <= last && last - now < 0.35, "{last} to {now}");
            last = now;
        }
        assert!((last - 60.0).abs() < 0.01);
    }

    #[test]
    fn a_mono_sound_never_hangs() {
        let mut b = bank(4, true, 30.0);
        // More fingers than there is room for, and ids used twice.
        for round in 0..3u32 {
            (0..40).for_each(|n| b.note_on(n % 25, 40.0 + n as f32, 1.0));
            read(&mut b);
            (0..25).for_each(|n| b.note_off((n * 7 + round) % 25));
            assert_eq!(read(&mut b).1, 0.0, "round {round}");
        }
        b.note_on(1, 60.0, 1.0);
        b.note_on(2, 62.0, 1.0);
        b.release_all();
        assert_eq!(read(&mut b).1, 0.0);
        b.note_on(3, 64.0, 1.0);
        b.note_off(3);
        assert_eq!(read(&mut b).1, 0.0, "forgotten fingers do not come back");
    }

    #[test]
    fn even_a_flood_of_notes_ends_every_one_with_a_fade() {
        for mono in [false, true] {
            let mut b = bank(6, mono, 0.0);
            // Pitch doubles as level: every voice adds a steady 1.
            (0..if mono { 1 } else { 12 }).for_each(|n| b.note_on(n, 1.0, 1.0));
            let mut heard = vec![];
            let mut run = |b: &mut Poly<Meter>, blocks: usize| {
                for _ in 0..blocks {
                    let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
                    b.render_add(&mut l, &mut r, 1.0, 1.0);
                    heard.extend(l);
                }
            };
            run(&mut b, 10);
            (0..12).for_each(|n| b.note_off(n));
            // Four strums at once: far more notes than slots.
            for n in 100..124 {
                b.note_on(n, 0.0, 1.0);
                b.note_off(n);
            }
            run(&mut b, 10);
            let before = heard[600];
            let worst = heard[630..]
                .windows(2)
                .fold(0.0f32, |m, w| m.max(w[0] - w[1]));
            assert!(
                worst < before * 0.02,
                "mono {mono}: a drop of {worst} from {before}"
            );
            assert!(heard.last().unwrap().abs() < 1e-3);
        }
    }

    #[test]
    fn a_whole_strum_can_be_stolen_without_cutting_a_tail() {
        let mut b = bank(6, false, 0.0);
        (0..6).for_each(|n| b.note_on(n, 1.0, 1.0));
        read(&mut b);
        (6..12).for_each(|n| b.note_on(n, 0.0, 1.0));
        // Pitch doubles as level here: the six old notes must fade, not stop.
        let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
        b.render_add(&mut l, &mut r, 1.0, 1.0);
        assert!(l[0] > 5.5 && l[63] < l[0]);
        assert_eq!(b.active_voices(), 12);
        for _ in 0..4 {
            read(&mut b);
        }
        assert_eq!(b.active_voices(), 6);
    }
}
