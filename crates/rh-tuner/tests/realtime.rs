//! What runs in an audio callback must not allocate, and must leave a phone time for other things.

mod common;

use common::*;
use rh_model::{EngineStatus, GuitarMode, StringLive};
use rh_tuner::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: passes everything on to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations(f: impl FnOnce()) -> usize {
    let before = ALLOCATIONS.get();
    f();
    ALLOCATIONS.get() - before
}

/// Six strings after one another, then noise, silence and nonsense.
fn everything(rate: f64) -> Vec<f32> {
    let mut sound = silence(rate, 6.0);
    for (i, key) in [28.0, 40.0, 45.0, 50.0, 59.0, 76.0].iter().enumerate() {
        Pluck::at(hz_of(*key)).play(&mut sound, rate, 0.1 + 0.6 * i as f64);
    }
    let mut noise = Noise::new(3);
    for x in &mut sound[(4.0 * rate) as usize..(5.0 * rate) as usize] {
        *x = noise.next();
    }
    let mut sound: Vec<f32> = sound.iter().map(|x| *x as f32).collect();
    let end = sound.len();
    sound[end - 2000..end - 1000].fill(f32::NAN);
    sound[end - 1000..].fill(1e-38);
    sound
}

#[test]
fn listening_and_drawing_never_allocate() {
    let sound = everything(48_000.0);
    let mut finder = PitchFinder::new(48_000.0);
    let mut tuner = Tuner::default();
    let mut now = 0.0;
    let count = allocations(|| {
        for block in sound.chunks(128) {
            now += 128.0 / 48_000.0;
            finder.feed(block, |heard| tuner.hear_sound(&heard, now));
            let reading = tuner.reading(now);
            assert!(reading.cents.is_finite() && reading.level.is_finite());
        }
        let mut status = EngineStatus {
            mode: GuitarMode::Multi,
            ..EngineStatus::default()
        };
        for frame in 0..600 {
            now += 1.0 / 60.0;
            status.strings[frame / 100] = StringLive {
                on: frame % 100 < 90,
                key: 64 - (frame / 100) as u8 * 5,
                vel: 30,
                bend: 0.1 * (frame as f32 * 0.1).sin(),
                level: 1.0,
                ..StringLive::default()
            };
            tuner.hear_guitar(&status, now);
            tuner.configure(TunerConfig {
                reference: 430.0 + (frame % 20) as f32,
                ..TunerConfig::default()
            });
            tuner.reading(now);
        }
        finder.reset();
        finder.set_range(60.0, 700.0);
    });
    assert_eq!(count, 0);
}

#[test]
fn a_second_of_sound_takes_a_small_part_of_a_second() {
    let sound = everything(48_000.0);
    let mut finder = PitchFinder::new(48_000.0);
    let start = Instant::now();
    let mut longest = 0.0f64;
    for block in sound.chunks(128) {
        let block_start = Instant::now();
        finder.feed(block, |_| {});
        longest = longest.max(block_start.elapsed().as_secs_f64());
    }
    let share = start.elapsed().as_secs_f64() / 6.0;
    println!(
        "{:.2} % of one core, longest block {:.2} ms",
        share * 100.0,
        longest * 1e3
    );
    // Generous, as tests run on busy computers and without full optimisation.
    assert!(share < 0.2, "{share}");
}
