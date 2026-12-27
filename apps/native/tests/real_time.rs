//! The audio thread's side of the seam uses no heap, whatever arrives: commands, guests' notes, audio inputs that
//! come and go.

use rh_model::{Action, EngineCmd, PerfEvent, VoiceParams};
use roadie::host::{
    bridge::{bridge, EngineId, Rig},
    feed::{self, MOST_FRAMES},
    wake::WakeThread,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    static USES: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn count() {
    let _ = WATCHED.try_with(|on| {
        if on.get() {
            USES.with(|uses| uses.set(uses.get() + 1));
        }
    });
}

// SAFETY: hands everything on to the system's allocator and only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

#[test]
fn rendering_uses_no_heap() {
    let wake = WakeThread::start(|| {});
    let mut ends = bridge(wake.waker());
    let id = EngineId {
        epoch: 1,
        sample_rate: 48_000.0,
    };
    let mut rig = Rig::new(id);
    ends.ui.attach(id);
    let mut session = rh_session::Session::new();
    let mut patch = session.view().project.tracks[0].patch.clone();
    patch.layers[0].voice = VoiceParams::Live(Default::default());
    let track = session.view().armed.unwrap();
    session.dispatch(Action::SetSound { track, patch });
    ends.ui.send(session.full_sync());
    let (mut l, mut r) = (vec![0.0; 3 * MOST_FRAMES], vec![0.0; 3 * MOST_FRAMES]);
    ends.audio.render(&mut rig, &mut l, &mut r);

    let guest = |ev| EngineCmd::Guest {
        player: 3,
        track,
        tick: 0.0,
        later: false,
        hearing: Default::default(),
        ev,
    };
    let mut tap = None;
    let mut heard = 0.0f32;
    let practice = ends.ui.practice.start(vec![0.01; 48000], 48000).unwrap();
    for round in 0..600u32 {
        if round == 12 {
            practice
                .stop
                .store(true, std::sync::atomic::Ordering::Release);
        }
        ends.ui.practice.collect();
        if round % 100 == 5 {
            // Dropping the one before ends it.
            let rate = if round % 200 == 5 { 44_100.0 } else { 96_000.0 };
            let (new, feed) = feed::pair(rate);
            assert!(ends.input.plug(Box::new(feed)).is_none());
            tap = Some(new);
        }
        // Now and then nothing arrives.
        if let Some(tap) = tap.as_mut().filter(|_| round % 70 != 0) {
            let tone: Vec<f32> = (0..960).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
            feed::Tap::push(tap, &tone);
        }
        for note in 0..40 {
            let note = round * 40 + note;
            let on = PerfEvent::On {
                note,
                key: 40 + (note % 50) as u8,
                vel: 90,
                string: 0,
            };
            ends.guests.send(guest(on));
            ends.guests
                .send(guest(PerfEvent::Bend { note, semis: 0.5 }));
            ends.guests.send(guest(PerfEvent::Off { note }));
        }
        if round % 50 == 0 {
            ends.guests.send(EngineCmd::GuestLeft { player: 3 });
            ends.ui.send([EngineCmd::Play]);
        }
        let frames = [48, 480, 128, 3 * MOST_FRAMES][round as usize % 4];
        WATCHED.set(true);
        ends.audio
            .render(&mut rig, &mut l[..frames], &mut r[..frames]);
        WATCHED.set(false);
        heard = l[..frames].iter().fold(heard, |p, x| p.max(x.abs()));
        ends.ui.free_garbage();
        while ends.ui.next_event().is_some() {}
    }
    assert!(heard > 0.01, "something was played");
    assert_eq!(USES.get(), 0);
}
