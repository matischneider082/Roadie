//! Footswitches, and changing a part of the chain for another, without a click.

use super::parts::smoothstep;
use crate::MAX_BLOCK;

/// How long both fades take: as quick as a switch feels, and slow enough not to tick.
const FADE_SECS: f32 = 0.008;

type Pair = [[f32; MAX_BLOCK]; 2];

fn copy(l: &[f32], r: &[f32]) -> Pair {
    let mut pair = [[0.0; MAX_BLOCK]; 2];
    pair[0][..l.len()].copy_from_slice(l);
    pair[1][..r.len()].copy_from_slice(r);
    pair
}

/// Glide over from `from` to what `l` and `r` hold. `at` is how far it has got, 0..=1.
fn blend(from: &Pair, l: &mut [f32], r: &mut [f32], at: &mut f32, step: f32) {
    let was = from[0].iter().zip(&from[1]);
    for ((x, y), (a, b)) in l.iter_mut().zip(r).zip(was) {
        *at = (*at + step).clamp(0.0, 1.0);
        let share = smoothstep(*at);
        *x = a + (*x - a) * share;
        *y = b + (*y - b) * share;
    }
}

/// A footswitch: what it controls is heard, or passed by.
pub struct Switch {
    on: bool,
    level: f32,
    step: f32,
}

impl Switch {
    pub fn new(sample_rate: f32, on: bool) -> Self {
        Self {
            on,
            level: on as u8 as f32,
            step: 1.0 / (FADE_SECS * sample_rate),
        }
    }

    pub fn set(&mut self, on: bool) {
        self.on = on;
    }

    /// Finish the fade at once. Only for use in silence.
    pub fn snap(&mut self) {
        self.level = self.on as u8 as f32;
    }

    /// False when it is off for good: there is nothing left to compute.
    pub fn heard(&self) -> bool {
        self.on || self.level > 0.0
    }

    /// Let `l` and `r` go through `play`, or past it. `play` is told when it has been off until now
    /// and should forget what it remembers.
    pub fn through(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        play: impl FnOnce(&mut [f32], &mut [f32], bool),
    ) {
        if !self.heard() {
            return;
        }
        if self.on && self.level == 1.0 {
            return play(l, r, false);
        }
        let past = copy(l, r);
        play(l, r, self.level == 0.0);
        let step = if self.on { self.step } else { -self.step };
        blend(&past, l, r, &mut self.level, step);
    }
}

/// Something in the chain that can be exchanged for another of its sort.
pub trait Part {
    /// `pluck` is the instrument as it was before the pedals, for parts that listen to the hand.
    fn play(&mut self, l: &mut [f32], r: &mut [f32], pluck: &[f32]);
    /// If turning knobs is enough to become like `other`, do so and return true.
    fn follow(&mut self, other: &Self) -> bool;
    /// Finish pending changes at once. Only for use in silence.
    fn settle(&mut self);
    /// Forget past sound.
    fn clear(&mut self);
}

/// A place in the chain for one part or none. A new part fades in while the old one fades out; the
/// old one is kept until somebody takes it away, because nothing may be freed on the audio thread.
pub struct Swap<T> {
    now: Option<T>,
    /// What `now` replaced.
    old: Option<T>,
    /// What comes after the fade, if `waiting`.
    next: Option<T>,
    waiting: bool,
    /// How much of `now` is heard against `old`.
    share: f32,
    step: f32,
}

impl<T: Part> Swap<T> {
    pub fn new(sample_rate: f32, part: Option<T>) -> Self {
        Self {
            now: part,
            old: None,
            next: None,
            waiting: false,
            share: 1.0,
            step: 1.0 / (FADE_SECS * sample_rate),
        }
    }

    /// There is nothing here and nothing fading.
    pub fn is_empty(&self) -> bool {
        self.now.is_none() && self.share == 1.0
    }

    /// Become like `new`: by turning knobs if that will do, else by exchanging the part, with a fade if
    /// it is `heard`. `new` is left with what is no longer needed.
    pub fn take(&mut self, new: &mut Self, heard: bool) {
        let coming = if self.waiting {
            &mut self.next
        } else {
            &mut self.now
        };
        let same = match (coming, &new.now) {
            (None, None) => true,
            (Some(mine), Some(theirs)) => mine.follow(theirs),
            _ => false,
        };
        if same {
            return;
        }
        if self.share < 1.0 && heard {
            // Two exchanges in a hundredth of a second: the second has to wait.
            std::mem::swap(&mut self.next, &mut new.now);
            self.waiting = true;
            return;
        }
        std::mem::swap(&mut self.now, &mut new.now);
        self.waiting = false;
        self.share = 1.0;
        if heard {
            std::mem::swap(&mut self.old, &mut new.now);
            self.share = 0.0;
        }
    }

    /// Whether anything in here, or on its way in or out, is of such a kind.
    pub fn any(&self, kind: impl Fn(&T) -> bool) -> bool {
        let old = self.old.as_ref().filter(|_| self.share < 1.0);
        let next = self.next.as_ref().filter(|_| self.waiting);
        [self.now.as_ref(), old, next]
            .into_iter()
            .flatten()
            .any(kind)
    }

    /// Everything that is or will be heard.
    pub fn each(&mut self, change: impl FnMut(&mut T)) {
        let next = self.next.as_mut().filter(|_| self.waiting);
        self.now.as_mut().into_iter().chain(next).for_each(change);
    }

    pub fn settle(&mut self) {
        if self.waiting {
            std::mem::swap(&mut self.now, &mut self.next);
            self.waiting = false;
        }
        self.share = 1.0;
        self.each(T::settle);
    }

    pub fn clear(&mut self) {
        self.each(T::clear);
        if self.share < 1.0 {
            self.old.iter_mut().for_each(T::clear);
        }
    }

    pub fn play(&mut self, l: &mut [f32], r: &mut [f32], pluck: &[f32]) {
        if self.share == 1.0 {
            if let Some(part) = &mut self.now {
                part.play(l, r, pluck);
            }
            return;
        }
        let mut before = copy(l, r);
        if let Some(part) = &mut self.now {
            part.play(l, r, pluck);
        }
        if let Some(part) = &mut self.old {
            let [a, b] = &mut before;
            part.play(&mut a[..l.len()], &mut b[..r.len()], pluck);
        }
        blend(&before, l, r, &mut self.share, self.step);
        if self.share == 1.0 && self.waiting {
            // What had faded out goes where the next one was, to be taken away from there.
            std::mem::swap(&mut self.old, &mut self.now);
            std::mem::swap(&mut self.now, &mut self.next);
            self.waiting = false;
            self.share = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    /// Multiplies, and counts how often it had to work.
    struct Times(f32, usize);
    impl Part for Times {
        fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
            self.1 += 1;
            l.iter_mut().chain(r).for_each(|x| *x *= self.0);
        }
        fn follow(&mut self, other: &Self) -> bool {
            self.0 == other.0
        }
        fn settle(&mut self) {}
        fn clear(&mut self) {}
    }

    fn level(run: impl FnMut(&mut [f32], &mut [f32]), blocks: usize) -> Vec<f32> {
        let mut run = run;
        let (mut l, mut r) = (vec![1.0; 64 * blocks], vec![1.0; 64 * blocks]);
        for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            run(l, r);
        }
        assert_eq!(l, r);
        l
    }

    #[test]
    fn a_switch_fades_within_ten_milliseconds_and_then_costs_nothing() {
        let (mut switch, mut part) = (Switch::new(SR, true), Times(0.0, 0));
        switch.set(false);
        let y = level(
            |l, r| switch.through(l, r, |l, r, _| part.play(l, r, &[])),
            20,
        );
        assert!(lab::max_step(&y) < 0.01 && y[0] < 0.01);
        assert_eq!(y[480], 1.0);
        assert_eq!(part.1, 6);
        assert!(!switch.heard());
        // And back, told to start afresh once.
        let mut fresh = 0;
        switch.set(true);
        let y = level(
            |l, r| {
                switch.through(l, r, |l, r, new| {
                    fresh += new as usize;
                    part.play(l, r, &[]);
                })
            },
            20,
        );
        assert!(lab::max_step(&y) < 0.01);
        assert_eq!((y[480], fresh), (0.0, 1));
    }

    #[test]
    fn parts_are_exchanged_smoothly_even_in_a_hurry() {
        let new = |x: f32| Swap::new(SR, Some(Times(x, 0)));
        let mut swap = new(1.0);
        swap.take(&mut new(0.0), true);
        let mut taken = Vec::new();
        let mut y = level(|l, r| swap.play(l, r, &[]), 2);
        // Two more in the middle of the fade: only the last one counts.
        for x in [5.0, 2.0] {
            let mut coming = new(x);
            swap.take(&mut coming, true);
            taken.push(coming.now.map(|t| t.0));
        }
        assert_eq!(taken, [None, Some(5.0)]);
        y.extend(level(|l, r| swap.play(l, r, &[]), 20));
        assert!(lab::max_step(&y) < 0.02, "{}", lab::max_step(&y));
        assert_eq!(*y.last().unwrap(), 2.0);
        // The next visitor takes the oldest leftover along.
        let mut coming = Swap::new(SR, None);
        swap.take(&mut coming, true);
        assert!(coming.now.is_some());
        assert_eq!(*level(|l, r| swap.play(l, r, &[]), 20).last().unwrap(), 1.0);
        assert!(swap.is_empty());
    }
}
