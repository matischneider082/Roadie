//! What Roadie does to the music itself: timing, and effects that are built from a description. Everything here is
//! asked the way a player asks, and what counts is the sound that comes out.

use rh_ai::{
    listen::{hear, Heard},
    roadie::{run, Event, Workstation},
};
use rh_model::*;
use rh_session::{heard, Session};

struct Desk(Session);
impl Workstation for Desk {
    fn session(&self) -> &Session {
        &self.0
    }
    fn dispatch(&mut self, action: Action) {
        self.0.dispatch(action);
    }
}

impl Desk {
    fn new() -> Self {
        Self(Session::new())
    }
    fn ask(&mut self, request: &str) -> String {
        let events = run(self, 1, request, true);
        let lines: Vec<&str> = events.iter().filter_map(Event::line).collect();
        lines.join(" ")
    }
    fn track(&self) -> &Track {
        &self.0.view().project.tracks[0]
    }
    fn patch(&self) -> &Patch {
        &self.track().patch
    }
}

#[test]
fn a_description_becomes_units_on_the_pedalboard() {
    let mut desk = Desk::new();
    let before = desk.0.to_json();
    let told =
        desk.ask("Build an effect: warm tape echo with a little spring reverb and heavy fuzz");
    let patch = desk.patch().clone();
    assert_eq!(
        (patch.shape.echo_kind, patch.macros[4]),
        (EchoKind::Tape, 0.4)
    );
    assert_eq!(patch.shape.space_kind, SpaceKind::Spring);
    assert!((patch.macros[3] - 0.225).abs() < 0.001);
    assert_eq!(patch.dirt.kind, DirtKind::Fuzz);
    assert!(patch.dirt.amount > 0.8 && patch.shape.high < 0.0);
    for unit in [
        "Fuzz 90%",
        "Tape echo 40%",
        "Spring space 22%",
        "Pedalboard",
    ] {
        assert!(told.contains(unit), "{unit}: {told}");
    }
    // It is an ordinary sound: it goes through a file, and one Undo takes all of it off.
    let mut again = Session::new();
    again.dispatch(Action::LoadProject {
        json: desk.0.to_json(),
    });
    assert_eq!(again.view().project.tracks[0].patch, patch);
    desk.ask("Undo");
    assert_eq!(desk.0.to_json(), before);
}

#[test]
fn it_builds_onto_what_is_there_and_takes_away_what_is_not_wanted() {
    let mut desk = Desk::new();
    desk.ask("Add chorus and a digital delay");
    desk.ask("Add some plate reverb");
    let patch = desk.patch();
    assert_eq!(
        (patch.motion, patch.shape.echo_kind),
        (MotionKind::Chorus, EchoKind::Digital)
    );
    assert_eq!(patch.shape.space_kind, SpaceKind::Plate);
    // Only what is new is told, not what the sound had already.
    let told = desk.ask("Make it dark with some fuzz");
    assert!(
        told.contains("Fuzz") && !told.contains("Chorus") && !told.contains("No more"),
        "{told}"
    );
    let told = desk.ask("Remove the chorus and no echo");
    assert!(told.contains("No more chorus, digital echo."), "{told}");
    assert_eq!(
        (desk.patch().motion, desk.patch().macros[4]),
        (MotionKind::None, 0.0)
    );
    assert_eq!(desk.patch().shape.space_kind, SpaceKind::Plate);
}

#[test]
fn it_says_what_it_left_out_and_leaves_questions_alone() {
    let mut desk = Desk::new();
    let told = desk.ask("Build an effect with tape echo and sidechain pumping");
    assert!(told.contains("sidechain, pumping"), "{told}");
    let before = desk.0.to_json();
    for other in [
        "Build a granular vocoder",
        "How do I add reverb?",
        "What is tape echo",
        "Reverb",
        "Add tremolo and laser beams",
    ] {
        let told = desk.ask(other);
        assert_eq!(desk.0.to_json(), before, "{other}: {told}");
        assert!(!told.is_empty());
    }
}

#[test]
fn it_reaches_the_track_that_is_named() {
    let mut desk = Desk::new();
    desk.ask("Play backing");
    let lead = desk.patch().clone();
    let told = desk.ask("Add room reverb to the drums");
    let drums = &desk.0.view().project.tracks[1];
    assert_eq!(drums.patch.shape.room, 0.5, "{told}");
    assert_eq!(desk.patch(), &lead);
}

#[test]
fn small_steps_stay_small_steps() {
    let mut desk = Desk::new();
    let space = desk.patch().macros[3];
    desk.ask("More space");
    assert!((desk.patch().macros[3] - space - 0.1).abs() < 0.001);
    desk.ask("Less echo");
    desk.ask("Echo 40");
    assert!((desk.patch().macros[4] - 0.4).abs() < 0.001);
    let tone = desk.patch().macros[0];
    desk.ask("Make it brighter");
    assert!((desk.patch().macros[0] - tone - 0.12).abs() < 0.001);
}

#[test]
fn a_track_that_is_not_there_is_not_exchanged_for_another() {
    let mut desk = Desk::new();
    let before = desk.0.to_json();
    for request in [
        "Build an effect: fuzz on the drums",
        "Add echo to track 7",
        "Fix the timing of the drums",
    ] {
        let told = desk.ask(request);
        assert!(told.contains("no such track"), "{request}: {told}");
    }
    assert_eq!(desk.0.to_json(), before);
}

/// Dry, and then with one effect.
fn change(preset: &str, request: &str) -> (Heard, Heard) {
    let mut desk = Desk::new();
    let track = desk.track().id;
    desk.dispatch(Action::SetPreset {
        track,
        preset: preset.into(),
    });
    let mut dry = desk.patch().clone();
    dry.shape = Shape::default();
    dry.motion = MotionKind::None;
    dry.dirt = Dirt::default();
    dry.macros = [0.5, 0.0, 0.0, 0.0, 0.0, 0.5];
    desk.dispatch(Action::SetSound { track, patch: dry });
    let before = hear(desk.patch());
    let told = desk.ask(request);
    assert!(told.starts_with("Built"), "{told}");
    let after = hear(desk.patch());
    println!(
        "{request:<38} {:>5.1} → {:>5.1} LUFS, peak {:>5.1} dB, {:>4.0} → {:>4.0} Hz, release {:.1} → {:.1} s, moves {:.1} → {:.1} dB, width {:.0} → {:.0}",
        before.loudness, after.loudness, after.peak_db, before.brightness_hz, after.brightness_hz,
        before.release_secs, after.release_secs, before.movement_db, after.movement_db, before.width, after.width,
    );
    (before, after)
}

#[test]
fn every_effect_is_heard_and_none_is_too_loud() {
    // What is driven gives back less than was put in, so it cannot be matched as closely as a reverb.
    let all = |request: &str| {
        let (dry, wet) = change("velvet-room", request);
        assert!(
            (wet.loudness - dry.loudness).abs() < 3.0,
            "{request} changes the loudness"
        );
        assert!(wet.peak_db < 0.0, "{request} clips");
        (dry, wet)
    };
    for echo in ["Add tape echo", "Build something dreamy"] {
        let (dry, wet) = all(echo);
        assert!(wet.release_secs > dry.release_secs + 0.3, "{echo}");
    }
    for space in [
        "Add a huge hall reverb",
        "Add shimmer reverb",
        "Add plate reverb",
    ] {
        let (dry, wet) = all(space);
        assert!(wet.width > dry.width + 8.0, "{space}");
    }
    let (dry, wet) = all("Add heavy tremolo");
    assert!(wet.movement_db > dry.movement_db + 2.0);
    let (dry, wet) = all("Build an effect: underwater");
    assert!(wet.brightness_hz < 0.9 * dry.brightness_hz);
    let (dry, wet) = all("Build a telephone effect");
    // Nothing is left below 120 Hz.
    assert!(wet.bands[0] < dry.bands[0] - 20.0);
    let (dry, wet) = all("Add distortion");
    assert!(wet.brightness_hz > 1.2 * dry.brightness_hz);
    for other in [
        "Build an effect: lo-fi",
        "Add psychedelic phaser",
        "Build a metal effect",
        "Build surf",
        "Make it wide and bright",
    ] {
        all(other);
    }
}

#[test]
fn it_fixes_the_timing_and_brings_the_playing_back() {
    let mut desk = Desk::new();
    let track = desk.track().id;
    assert!(desk.ask("Fix my timing").contains("nothing recorded"));
    desk.dispatch(Action::AddRegion {
        track,
        start: 0,
        len: 4 * 4 * PPQ,
    });
    let region = desk.track().regions[0].id;
    let late = [0, 55, -48, 20, 61, -35, 44, -52];
    for i in 0..32 {
        let start = (i * PPQ / 2 + late[i as usize % 8]).max(0);
        let note = NewNote {
            key: 60,
            vel: 90,
            start,
            len: 200,
            string: 0,
        };
        desk.dispatch(Action::AddNote { region, note });
    }
    let starts = |desk: &Desk| -> Vec<Tick> {
        heard(desk.track(), 86.0, 0, 16 * PPQ)
            .iter()
            .map(|n| n.start)
            .collect()
    };
    let played = starts(&desk);
    let told = desk.ask("Fix my timing");
    assert!(told.contains("eighths in 1 block"), "{told}");
    assert!(told.contains("ms off on average"), "{told}");
    let better = starts(&desk);
    let off = |all: &[Tick]| {
        all.iter()
            .map(|at| (at - (at + 240) / 480 * 480).abs())
            .sum::<Tick>()
    };
    assert!(off(&better) * 4 < off(&played));
    desk.ask("Tighten the rhythm completely");
    assert_eq!(off(&starts(&desk)), 0);
    desk.ask("Timing as I played it");
    assert_eq!(starts(&desk), played);
    assert!(desk
        .ask("Timing as I played it")
        .contains("the way you played it"));
}
