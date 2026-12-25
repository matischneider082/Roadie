//! Hearing the string that was just plucked although the ones before are still ringing.
//!
//! Nobody damps every string while tuning. But a note minus itself one period later is silent, so
//! taking away the sound of one old period ago removes an old note with nearly all of its partials.
//! The new note stays: changed in colour, but repeating at its own period, which is all it takes to
//! recognise it.

use super::rough::LONGEST;

/// Old notes that are kept in mind.
pub const MOST: usize = 3;
/// Examinations until an old note is surely gone: ten seconds.
const GONE: u32 = 500;
/// If less than this share of the power remains, there was no other note: the same string was
/// plucked again, or one whose partials all coincide with it.
const NOTHING_ELSE: f32 = 0.25;

pub struct Leftover {
    /// Frequencies of the old notes, latest first, and for how long they have been old.
    old: [(f64, u32); MOST],
    count: usize,
    sound: Box<[f32]>,
}

impl Leftover {
    pub fn new() -> Self {
        Self {
            old: [(0.0, 0); MOST],
            count: 0,
            sound: vec![0.0; 2 * LONGEST].into(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn forget(&mut self) {
        self.count = 0;
    }

    /// A note is followed by another one, and may ring on.
    pub fn add(&mut self, hz: f64) {
        self.remove(hz);
        self.count = (self.count + 1).min(MOST);
        self.old[..self.count].rotate_right(1);
        self.old[0] = (hz, 0);
    }

    /// An old note was plucked again.
    pub fn remove(&mut self, hz: f64) {
        let same = |old: &(f64, u32)| (old.0 / hz - 1.0).abs() < 0.02;
        if let Some(at) = self.old[..self.count].iter().position(same) {
            self.old[at..self.count].rotate_left(1);
            self.count -= 1;
        }
    }

    /// Let time pass, once per examination.
    pub fn age(&mut self) {
        for old in &mut self.old[..self.count] {
            old.1 += 1;
        }
        // The oldest is last.
        while self.count > 0 && self.old[self.count - 1].1 > GONE {
            self.count -= 1;
        }
    }

    /// Whether a partial at `hz` could belong to an old note.
    pub fn owns(&self, hz: f64) -> bool {
        self.old[..self.count].iter().any(|(old, _)| {
            let number = (hz / old).round().max(1.0);
            (hz - number * old).abs() < (0.012 * hz).max(4.0)
        })
    }

    /// The newest part of `sound` without the old notes.
    pub fn without<'a>(&'a mut self, sound: &'a [f32], rate: f32) -> &'a [f32] {
        if self.count == 0 {
            return sound;
        }
        let mut len = sound.len().min(self.sound.len());
        self.sound[..len].copy_from_slice(&sound[sound.len() - len..]);
        for (hz, _) in &self.old[..self.count] {
            len = take_away(&mut self.sound[..len], rate / *hz as f32);
        }
        &self.sound[..len]
    }
}

/// Subtract from `sound` what it was one `period` ago. The result starts a period later, so it is
/// shorter; returns its length. Leaves the sound alone if hardly anything would remain.
fn take_away(sound: &mut [f32], period: f32) -> usize {
    let whole = period as usize;
    let part = period - whole as f32;
    let Some(count) = sound.len().checked_sub(whole + 1).filter(|n| *n > whole) else {
        return sound.len();
    };
    let difference = |i: usize| {
        // Straight between the two samples around the moment one period ago.
        let echo = sound[i + 1] + part * (sound[i] - sound[i + 1]);
        sound[i + whole + 1] - echo
    };
    let left: f32 = (0..count).map(|i| difference(i).powi(2)).sum();
    let all: f32 = sound[whole + 1..].iter().map(|x| x * x).sum();
    if left <= NOTHING_ELSE * all {
        return sound.len();
    }
    for i in 0..count {
        let echo = sound[i + 1] + part * (sound[i] - sound[i + 1]);
        sound[i] = sound[i + whole + 1] - echo;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(period: f32) -> impl Fn(usize) -> f32 {
        move |i| {
            let turn = std::f32::consts::TAU * (i as f32 / period).fract();
            turn.sin() + 0.5 * (3.0 * turn).cos()
        }
    }

    #[test]
    fn removes_old_notes_and_keeps_the_new_one() {
        let (first, second, new) = (tone(146.3), tone(109.7), tone(82.0));
        let mut leftover = Leftover::new();
        leftover.add(12_000.0 / 146.3);
        leftover.add(12_000.0 / 109.7);
        let sound: Vec<f32> = (0..3000).map(|i| first(i) + second(i) + new(i)).collect();
        let left = leftover.without(&sound, 12_000.0);
        assert!(left.len() > 2700);
        // Whatever is left repeats like the new note.
        let off = (0..2000).map(|i| (left[i] - left[i + 82]).abs());
        assert!(off.fold(0.0, f32::max) < 0.1);
    }

    #[test]
    fn the_same_note_again_is_left_alone() {
        let sound: Vec<f32> = (0..3000).map(tone(146.3)).collect();
        let mut leftover = Leftover::new();
        leftover.add(12_000.0 / 146.3);
        assert_eq!(leftover.without(&sound, 12_000.0), &sound[..]);
        assert_eq!(leftover.without(&sound[..50], 12_000.0), &sound[..50]);
        assert!(leftover.without(&[], 12_000.0).is_empty());
    }

    #[test]
    fn old_notes_are_listed_once_and_forgotten_in_time() {
        let mut leftover = Leftover::new();
        for hz in [82.4, 110.0, 82.5, 146.8, 196.0] {
            leftover.age();
            leftover.add(hz);
        }
        let listed = |l: &Leftover| l.old[..l.count].iter().map(|o| o.0).collect::<Vec<_>>();
        assert_eq!(listed(&leftover), [196.0, 146.8, 82.5]);
        assert!(leftover.owns(247.3) && !leftover.owns(330.0 * 1.06));
        for _ in 0..=GONE {
            leftover.age();
        }
        assert!(listed(&leftover).is_empty());
    }
}
