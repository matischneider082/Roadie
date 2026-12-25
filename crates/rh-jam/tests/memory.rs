//! However much guests send and however little they fetch, the host's memory stays small. Alone in
//! its file, since it counts everything this program holds.

#[allow(dead_code)]
#[path = "../src/dice.rs"]
mod dice;
#[allow(dead_code)]
#[path = "../src/fixtures.rs"]
mod fixtures;

use rh_jam::*;
use rh_model::EngineCmd;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

struct Counting;

static HELD: AtomicUsize = AtomicUsize::new(0);

// SAFETY: hands everything on to the system's allocator and only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HELD.fetch_add(layout.size(), Relaxed);
        // SAFETY: the caller keeps the promises of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, place: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Relaxed);
        // SAFETY: `place` came from `alloc` above, with this layout.
        unsafe { System.dealloc(place, layout) }
    }
}

#[global_allocator]
static MEMORY: Counting = Counting;

const SECRET: &str = "09090909090909090909090909090909";

fn hello() -> String {
    format!(
        r#"{{"type":"hello","protocol":{PROTOCOL},"secret":"{SECRET}","name":"Ana","app":"","makesSound":true}}"#
    )
}

#[test]
fn seven_floods_and_a_crowd_at_the_door_leave_memory_small() {
    let mut view = fixtures::view();
    for id in 4..=16 {
        view.project.tracks.push(fixtures::track(id, vec![]));
    }
    let before = HELD.load(Relaxed);
    let mut host = Host::new(Secret::new([9; 16]), "Host", JamSettings::default());
    let guests = 1..=7u64;
    for conn in guests.clone() {
        assert!(host.connect(0.0, conn, [127, 0, 0, 1].into()));
        host.receive(0.0, conn, &hello(), &view.project);
        let entry = Entry {
            ticket: [conn as u8; 16],
            track: Some(conn as u32 + 1),
            view: &view,
        };
        host.let_in(0.0, conn, entry).unwrap();
    }
    let mut most = 0;
    let mut conns = 100;
    // Twelve seconds, in which not one of them fetches anything: just short of being given up.
    for step in 0..600u32 {
        let now = step as f64 * 20.0;
        for conn in guests.clone() {
            let track = conn + 1;
            for i in 0..20 {
                let note = step * 20 + i;
                let ev = format!(r#"{{"type":"on","note":{note},"key":60,"vel":90,"string":0}}"#);
                let notes = format!(r#"[{{"tick":0,"ev":{ev}}}]"#);
                let text = format!(r#"{{"type":"notes","track":{track},"notes":{notes}}}"#);
                host.receive(now, conn, &text, &view.project);
            }
            let text = format!(
                r#"{{"type":"ping","n":1,"t0":0,"x":"{}"}}"#,
                "x".repeat(100_000)
            );
            host.receive(now, conn, &text, &view.project);
        }
        for _ in 0..20 {
            conns += 1;
            if host.connect(now, conns, [127, 0, 0, 1].into()) {
                host.receive(now, conns, &hello(), &view.project);
            }
        }
        view.project.name = "x".repeat(20_000 + step as usize);
        view.revision += 1;
        host.follow_song(now, HOST, &[EngineCmd::Panic], &view);
        host.tick(now);
        while host.next_event().is_some() {}
        most = most.max(HELD.load(Relaxed) - before);
    }
    let megabytes = most as f64 / 1e6;
    eprintln!("at most {megabytes:.1} MB");
    // Changes of the song are kept once, however many are waiting for them.
    assert!(megabytes < 40.0, "{megabytes} MB");
    drop(host);
}
