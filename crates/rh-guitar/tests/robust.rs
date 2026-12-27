//! Nonsense in, no trouble out; and nothing on the audio path touches the heap.

mod common;
use common::*;
use rh_guitar::GuitarInput;
use rh_model::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Counts allocations and frees made by the current thread.
struct Counting;

thread_local! {
    static HEAP_CALLS: Cell<u64> = const { Cell::new(0) };
}

fn count() {
    let _ = HEAP_CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

// SAFETY: forwards to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

/// Bytes that look like MIDI often enough to get deep into the code.
fn random_message(random: &mut Random, buffer: &mut [u8; 4]) -> usize {
    let kind =
        [0x80, 0x90, 0x90, 0x90, 0xB0, 0xD0, 0xE0, 0xC0, 0xF0, 0xA0][random.below(10) as usize];
    let channels = if random.below(4) == 0 { 16 } else { 8 };
    buffer[0] = kind | random.below(channels) as u8;
    for byte in &mut buffer[1..] {
        let limit = if random.below(50) == 0 { 256 } else { 128 };
        *byte = random.below(limit) as u8;
    }
    if kind == 0xB0 && random.below(2) == 0 {
        let interesting = [6, 7, 11, 38, 64, 71, 98, 99, 100, 101, 120, 121, 123, 127];
        buffer[1] = interesting[random.below(interesting.len() as u32) as usize];
        if random.below(2) == 0 {
            buffer[2] = random.below(7) as u8;
        }
    }
    match random.below(20) {
        0 => random.below(5) as usize,
        1 => 4,
        _ if matches!(kind, 0xC0 | 0xD0) => 2,
        _ => 3,
    }
}

fn random_config(random: &mut Random) -> InputConfig {
    let pick = |random: &mut Random, n| random.below(n) as usize;
    let mut tuning = [64, 59, 55, 50, 45, 40];
    if random.below(4) == 0 {
        tuning = [0; 6].map(|_| random.below(256) as u8);
    }
    let ranges = [
        None,
        None,
        Some(12.0),
        Some(f32::NAN),
        Some(-3.0),
        Some(f32::INFINITY),
    ];
    let modes = [
        ModeSetting::Auto,
        ModeSetting::Single,
        ModeSetting::Multi,
        ModeSetting::Mpe,
    ];
    let cleanups = [
        Cleanup::Off,
        Cleanup::Light,
        Cleanup::Medium,
        Cleanup::Strong,
    ];
    let feels = [
        PickFeel::Auto,
        PickFeel::Soft,
        PickFeel::Natural,
        PickFeel::Firm,
        PickFeel::Even,
    ];
    InputConfig {
        mode: modes[pick(random, 4)],
        bend_range: ranges[pick(random, 6)],
        first_channel: random.below(20) as u8,
        string_order: [
            StringOrder::Auto,
            StringOrder::LowFirst,
            StringOrder::HighFirst,
        ][pick(random, 3)],
        tuning,
        cleanup: cleanups[pick(random, 4)],
        feel: feels[pick(random, 5)],
        transpose: random.below(256) as u8 as i8,
        envelope: random.below(4) != 0,
        sustain_pedal: random.below(4) != 0,
        fret_remote: random.below(2) == 0,
    }
}

#[test]
fn random_bytes_never_panic_or_leave_notes_hanging() {
    for seed in 0..200 {
        let mut random = Random(seed);
        let mut rig = Rig::new(GuitarMode::Mpe);
        let mut buffer = [0; 4];
        for _ in 0..1500 {
            match random.below(100) {
                0 => rig.configure(random_config(&mut random)),
                1 => rig.now += 2.0,
                3 => rig.input.set_tuner(random.below(2) == 0),
                2 => rig.now = [f64::NAN, f64::INFINITY, -1.0, 1e9][random.below(4) as usize],
                _ => rig.now += f64::from(random.below(30)) * 0.001,
            }
            if !rig.now.is_finite() {
                rig.send(&[0x90, 60, 60]);
                rig.now = 5.0;
            }
            let len = random_message(&mut random, &mut buffer);
            rig.send(&buffer[..len]);
            for string in rig.input.strings() {
                assert!(string.bend.is_finite() && (0.0..=1.0).contains(&string.level));
            }
            assert!((0.0..=97.0).contains(&rig.input.bend_range()));
        }
        let held: u32 = rig.input.keys().iter().map(|word| word.count_ones()).sum();
        assert!(held as usize <= rig.sounding().len());
        rig.finish();
    }
}

/// Exercise the matching pressure path and interleaved slide explicitly under the heap counter.
#[test]
fn expressive_members_never_touch_the_heap() {
    // Settle the wiring before measuring so only the performance path is under test.
    let mut input = GuitarInput::new();
    input.set_config(
        InputConfig {
            mode: ModeSetting::Mpe,
            ..InputConfig::default()
        },
        &mut |_| {},
    );
    // Sweep all values and verify the sink actually sees every distinct gain.
    let mut expressions = 0;
    let before = HEAP_CALLS.get();
    input.feed(&[0x93, 57, 70], 0.0, &mut |_| {});
    for value in 0..=127 {
        // Both controllers arrive in the same packet on the same member.
        let at = f64::from(value) * 0.001;
        input.feed(&[0xB3, 74, 127 - value], at, &mut |_| {});
        input.feed(&[0xA3, 57, value], at, &mut |event| {
            if matches!(event, rh_guitar::InputEvent::Play(PerfEvent::Expr { .. })) {
                expressions += 1;
            }
        });
    }
    input.release_all(&mut |_| {});
    assert_eq!(HEAP_CALLS.get() - before, 0);
    assert_eq!(expressions, 128);
}

#[test]
fn playing_never_touches_the_heap() {
    let mut input = GuitarInput::new();
    let mut random = Random(5);
    let configs: Vec<_> = (0..50).map(|_| random_config(&mut random)).collect();
    let excerpts = ["switch", "chords-iii", "arpeggio-ii", "melody-i"].map(recording::load);
    let mut buffer = [0; 4];
    let mut events = 0u32;
    let before = HEAP_CALLS.get();
    for i in 0..200_000u32 {
        if i % 4000 == 0 {
            input.set_config(configs[(i / 4000) as usize], &mut |_| events += 1);
        }
        let len = random_message(&mut random, &mut buffer);
        input.feed(&buffer[..len], f64::from(i) * 0.004, &mut |_| events += 1);
        if i % 5000 == 0 {
            input.set_tuner(i % 10_000 == 0);
        }
        std::hint::black_box((input.strings(), input.keys(), input.bend_range()));
    }
    let recorded: u32 = excerpts
        .iter()
        .flatten()
        .map(|message| {
            input.feed(&message.bytes, 1e6 + message.at, &mut |_| events += 1);
            1
        })
        .sum();
    input.release_all(&mut |_| events += 1);
    assert_eq!(HEAP_CALLS.get() - before, 0);
    assert!(recorded > 3500);
    assert!(
        events > 100_000,
        "the test must exercise the code: {events}"
    );
}
