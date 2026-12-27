//! A host, several guests and a network that is as bad as real ones, all in one thread and with a
//! clock that only moves when told. The same seed gives the same evening.
//!
//! Guests check everything they receive the way a page does (`guest.rs`); the host's side checks
//! that nothing reaches the song or the engine that should not (`world.rs`).

#[allow(dead_code)]
#[path = "../../src/dice.rs"]
mod dice;
mod engine;
#[allow(dead_code)]
#[path = "../../src/fixtures.rs"]
mod fixtures;
mod guest;
mod session;
mod world;

use guest::{Guest, Nature};
use world::{Trouble, World};

const MINUTES: f64 = 1.5;

/// Set `RH_JAM_EVENINGS` to a few hundred for a thorough search.
fn seeds() -> std::ops::Range<u64> {
    let wanted = std::env::var("RH_JAM_EVENINGS");
    0..wanted.ok().and_then(|n| n.parse().ok()).unwrap_or(5)
}

fn honest(count: usize) -> Vec<Guest> {
    let far = [4.0, 18.0, 45.0, 90.0, 160.0];
    (0..count)
        .map(|i| Guest::new(Nature::Honest, far[i % far.len()], i))
        .collect()
}

/// Play for a while with everything going on, then let the dust settle and compare.
fn evening(seed: u64, guests: Vec<Guest>, trouble: Trouble) -> World {
    let mut world = World::new(seed, guests, trouble);
    world.run_for(MINUTES * 60_000.0);
    world.calm_down();
    world.run_for(25_000.0);
    world.check_everybody_agrees();
    world
}

#[test]
fn a_quiet_evening_among_friends() {
    let mut heard = 0;
    for seed in seeds() {
        let world = evening(seed, honest(4), Trouble::none());
        let lateness = world.lateness();
        heard += lateness.count;
        // The host's engine shows its position up to 10 ms late, 5 on average. Comparing clocks over
        // the network adds next to nothing to that.
        // When everyone starts and stops the song all evening, there may be nothing to compare.
        let usual = lateness.count < 10 || (4.0..6.0).contains(&lateness.mean);
        assert!(usual, "{lateness:?}");
        assert!(lateness.worst < 9.0, "{lateness:?}");
        assert!(world.told.wishes > 50, "{:?}", world.told);
        assert_eq!(world.told.refused_welcomes, 0);
    }
    assert!(heard > 300, "only {heard} notes to compare");
}

/// The host starts and stops all evening while everybody plays. One guest has a page from before notes
/// named the run they were heard in.
#[test]
fn whoever_presses_stop_cuts_off_nobody() {
    let mut before = 0;
    for seed in seeds() {
        let mut guests = honest(6);
        guests[1].old_page = true;
        guests[4].jitter = 1_500.0;
        let trouble = Trouble {
            stops_per_minute: 20.0,
            ..Trouble::none()
        };
        let world = evening(500 + seed, guests, trouble);
        let kept = &world.kept;
        assert!(kept.now > 300 && kept.apart > 50, "{kept:?}");
        before += kept.before;
    }
    assert!(before > 50, "only {before} notes were on their way");
}

#[test]
fn connections_that_break_and_come_back() {
    for seed in seeds() {
        let trouble = Trouble {
            cuts_per_minute: 6.0,
            ..Trouble::none()
        };
        let world = evening(100 + seed, honest(6), trouble);
        assert!(world.told.returns > 10, "{:?}", world.told);
        assert!(
            world.told.knocks <= 6 + 1,
            "nobody had to ask twice: {:?}",
            world.told
        );
    }
}

/// Everybody there is room for, with everything that can happen in one evening.
#[test]
fn a_full_band_plays_and_is_cut_off_and_comes_back() {
    for seed in seeds() {
        let trouble = Trouble {
            cuts_per_minute: 4.0,
            stops_per_minute: 8.0,
            ..Trouble::none()
        };
        let mut guests = honest(7);
        guests[6].jitter = 400.0;
        let world = evening(600 + seed, guests, trouble);
        assert!(world.told.returns > 10, "{:?}", world.told);
        assert!(
            world.told.knocks <= 7 + 1,
            "nobody had to ask twice: {:?}",
            world.told
        );
        assert!(world.kept.now > 100, "{:?}", world.kept);
    }
}

#[test]
fn a_host_who_changes_their_mind_all_the_time() {
    for seed in seeds() {
        let trouble = Trouble {
            cuts_per_minute: 2.0,
            decisions_per_minute: 60.0,
            stops_per_minute: 5.0,
        };
        evening(200 + seed, honest(5), trouble);
    }
}

#[test]
fn hostile_pages_get_nowhere_and_disturb_nobody() {
    for seed in seeds() {
        let mut guests = honest(3);
        guests.push(Guest::new(Nature::Hostile, 10.0, 8));
        guests.push(Guest::new(Nature::Hostile, 60.0, 9));
        guests.push(Guest::new(Nature::Stranger, 5.0, 10));
        let trouble = Trouble {
            cuts_per_minute: 2.0,
            decisions_per_minute: 20.0,
            ..Trouble::none()
        };
        let world = evening(300 + seed, guests, trouble);
        assert!(world.told.wishes > 20, "{:?}", world.told);
    }
}

#[test]
fn a_guest_on_a_thin_line_loses_nothing_that_matters() {
    for seed in seeds() {
        let mut guests = honest(4);
        guests[2].bytes_per_ms = 6.0;
        guests[2].bends = true;
        guests[1].bends = true;
        guests[0].bends = true;
        evening(400 + seed, guests, Trouble::none());
    }
}
