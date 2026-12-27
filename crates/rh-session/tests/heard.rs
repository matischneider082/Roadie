//! The player hears the song later than the engine makes it, by a few milliseconds on a wire and by a
//! good part of a second with wireless headphones in a browser. Whatever they play has to end up where
//! they heard the song, and nothing about a recording may depend on how late that was.

mod common;

use common::{assert_same, check_project, Rng, BAR};
use rh_engine::{prepare, Engine};
use rh_model::*;
use rh_session::Session;

const RATE: f64 = 48_000.0;

/// How late the player hears, in seconds; how many frames of sound are made at once; and how many of
/// these blocks go by between two looks of the interface at what has happened.
const ROOMS: [(f64, usize, usize); 9] = [
    (0.0, 64, 1),
    (0.008, 480, 1),
    (0.029, 480, 2),
    (0.029, 128, 6),
    (0.12, 128, 6),
    (0.2, 441, 1),
    (0.35, 1024, 1),
    // The window is being dragged around, and nobody looks for a while.
    (0.029, 480, 70),
    (0.35, 128, 150),
];

#[derive(Clone, Debug)]
enum Deed {
    // Keep frequent note and bend events small even when an action carries a full rig.
    Press(Box<Action>),
    On(u8),
    Off(u8),
    Bend(u8, f32),
}
use Deed::*;

/// A studio, and somebody who plays in it.
struct Room {
    s: Session,
    engine: Engine,
    late: f64,
    block: usize,
    looks_after: usize,
    unseen: usize,
    frames: usize,
    /// The frame at which the song set off.
    began: usize,
}

impl Room {
    fn new((late, block, looks_after): (f64, usize, usize)) -> Self {
        let mut room = Self {
            s: Session::new(),
            engine: Engine::new(RATE as f32),
            late,
            block,
            looks_after,
            unseen: 0,
            frames: 0,
            began: 0,
        };
        let cmds = room.s.full_sync();
        room.send(cmds);
        room.press(Action::SetTempo { bpm: 120.0 });
        while room.frames < 48_000 {
            room.make_sound();
        }
        room
    }

    fn send(&mut self, cmds: Vec<EngineCmd>) {
        for cmd in cmds {
            drop(self.engine.apply(prepare(cmd, RATE as f32)));
        }
    }

    /// Without a word about when.
    fn press(&mut self, action: Action) {
        self.look();
        let cmds = self.s.dispatch(action);
        self.send(cmds);
        check_project(&self.s.view().project);
    }

    fn make_sound(&mut self) {
        let (mut l, mut r) = ([0.0; 1024], [0.0; 1024]);
        self.engine
            .process(&mut l[..self.block], &mut r[..self.block]);
        while self.engine.take_garbage().is_some() {}
        self.frames += self.block;
        self.unseen += 1;
        if self.unseen >= self.looks_after {
            self.look();
        }
    }

    /// The interface takes note of what has happened.
    fn look(&mut self) {
        self.unseen = 0;
        while let Some(event) = self.engine.poll_event() {
            let cmds = self.s.on_event(event);
            check_project(&self.s.view().project);
            self.send(cmds);
        }
        let status = self.engine.status();
        self.s.on_status(&status);
    }

    /// The player hears what was made `secs` after the song had set off, and does this.
    fn at(&mut self, secs: f64, deed: Deed) {
        let now = self.began as f64 / RATE + secs + self.late;
        while (self.frames as f64) < now * RATE - 1e-6 {
            self.make_sound();
        }
        let waited = self.frames as f64 / RATE - now;
        self.engine.set_hearing_delay(self.late + waited);
        self.act(deed);
    }

    // Dispatch each test event at the simulated hearing time.
    fn act(&mut self, deed: Deed) {
        // Hold playing technique fixed so only the event timing varies.
        let string = 0;
        let vel = 100;
        match deed {
            Press(action) => self.press(*action),
            On(key) => self.send(vec![EngineCmd::TouchOn {
                id: key.into(),
                key,
                vel,
                string,
            }]),
            Off(key) => self.send(vec![EngineCmd::TouchOff { id: key.into() }]),
            Bend(key, semis) => self.send(vec![EngineCmd::TouchBend {
                id: key.into(),
                semis,
            }]),
        }
    }

    /// The song sets off with this.
    fn starts_with(&mut self, deed: Deed) {
        self.look();
        self.engine.set_hearing_delay(self.late);
        self.began = self.frames;
        self.act(deed);
    }

    fn plays(&mut self, deeds: &[(f64, Deed)]) {
        for (secs, deed) in deeds {
            self.at(*secs, deed.clone());
        }
    }

    fn settles(&mut self) {
        for _ in 0..(RATE as usize / self.block) {
            self.make_sound();
        }
        self.look();
    }

    /// `(start, len, key)` on the armed track.
    fn notes(&self) -> Vec<(Tick, Tick, u8)> {
        let view = self.s.view();
        let track = view.project.tracks.iter();
        let track = track.filter(|t| Some(t.id) == view.armed);
        let regions = track.flat_map(|t| &t.regions);
        let notes = regions.flat_map(|r| r.notes.iter().map(|n| (r.start + n.start, n.len, n.key)));
        let mut notes: Vec<_> = notes.collect();
        notes.sort_unstable();
        notes
    }
}

/// Schedule a metronome change to exercise count-in latency.
fn metronome(on: bool, count_in_bars: u8) -> Deed {
    press(Action::SetMetronome {
        metronome: Metronome {
            on,
            on_while_recording: on,
            count_in_bars,
            volume: 0.6,
        },
    })
}

/// Schedule a loop to exercise playback across the wrap point.
fn cycle(start: Tick, end: Tick) -> Deed {
    // Enable the loop immediately so the transport wraps during the take.
    let on = true;
    press(Action::SetCycle {
        cycle: Cycle { on, start, end },
    })
}

/// Construct the boxed action outside the engine so test events stay compact.
fn press(action: Action) -> Deed {
    Press(Box::new(action))
}

/// Make a fresh record toggle for each scripted transport change.
fn record() -> Deed {
    press(Action::ToggleRecord)
}

/// A note from here to there.
fn note(key: u8, from: f64, to: f64) -> [(f64, Deed); 2] {
    [(from, On(key)), (to, Off(key))]
}

fn sorted(notes: impl IntoIterator<Item = [(f64, Deed); 2]>) -> Vec<(f64, Deed)> {
    let mut deeds: Vec<_> = notes.into_iter().flatten().collect();
    deeds.sort_by(|a, b| a.0.total_cmp(&b.0));
    deeds
}

fn assert_near(room: &Room, have: &[(Tick, Tick, u8)], want: &[(Tick, Tick, u8)]) {
    let near = |a: &(Tick, Tick, u8), b: &(Tick, Tick, u8)| {
        (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 2 && a.2 == b.2
    };
    let same = have.len() == want.len() && have.iter().zip(want).all(|(a, b)| near(a, b));
    let Room { late, block, .. } = room;
    assert!(
        same,
        "{late} s late, {block} frames at once:\nrecorded {have:?}\nexpected {want:?}"
    );
}

/// At 120 bpm a beat is half a second, and a millisecond 1.92 ticks.
#[test]
fn a_take_stands_where_the_player_heard_the_click() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.starts_with(record());
        // A bar of count-in, and then a note on every beat.
        let beats =
            (0..8).map(|i| note(60 + i, 2.0 + f64::from(i) * 0.5, 2.25 + f64::from(i) * 0.5));
        room.plays(&sorted(beats));
        // The last one is still held when the recording ends.
        room.plays(&[(6.0, On(72)), (6.5, record()), (6.6, Off(72))]);
        room.settles();
        let mut expected: Vec<_> = (0..8).map(|i| (Tick::from(i) * 960, 480, 60 + i)).collect();
        expected.push((2 * BAR, 960, 72));
        assert_near(&room, &room.notes(), &expected);
        assert!(!room.s.view().can_capture, "it is all in the take");
        assert!(room.s.view().recording.is_none());
    }
}

/// Everything that can happen around a loop point, in every pass, and each pass can be undone by itself.
#[test]
fn passes_of_a_cycle_get_what_was_played_in_them() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.act(metronome(true, 0));
        room.act(cycle(0, 2 * BAR));
        room.starts_with(record());
        // Two bars are four seconds.
        let deeds = sorted([
            note(40, 0.0, 0.5),
            // Held to the end of the pass, and over it.
            note(41, 3.0, 4.3),
            // Two in the last moment of the pass, one of which is the first beat of the next.
            note(42, 3.95, 3.98),
            note(43, 3.985, 4.5),
            // Let go of just before the end.
            note(44, 3.5, 3.99),
            // And the same again.
            note(50, 5.0, 5.5),
            note(51, 7.9, 7.996),
            note(52, 7.995, 8.25),
            note(53, 8.004, 8.25),
            note(54, 11.0, 11.96),
        ]);
        room.plays(&deeds);
        // Stopped before the pass is over, with a note held that never gets to its loop point.
        room.at(11.97, On(55));
        room.at(11.985, record());
        room.at(12.2, Off(55));
        room.settles();
        let first = [
            (0, 960, 40),
            (5760, 1920, 41),
            (6720, 941, 44),
            (7584, 58, 42),
        ];
        let second = [
            // 29 ticks early, it was struck for the first beat.
            (0, 960, 43),
            (1920, 960, 50),
            (7488, 184, 51),
        ];
        let third = [(0, 480, 52), (8, 472, 53), (5760, 1843, 54), (7622, 29, 55)];
        let sum = |parts: &[&[(Tick, Tick, u8)]]| {
            let mut all = parts.concat();
            all.sort_unstable();
            all
        };
        assert_near(&room, &room.notes(), &sum(&[&first, &second, &third]));
        assert!(!room.s.view().can_capture);
        room.press(Action::Undo);
        assert_near(&room, &room.notes(), &sum(&[&first, &second]));
        room.press(Action::Undo);
        assert_near(&room, &room.notes(), &sum(&[&first]));
        room.press(Action::Undo);
        assert_eq!(room.notes(), []);
        room.press(Action::Redo);
        room.press(Action::Redo);
        assert_near(&room, &room.notes(), &sum(&[&first, &second]));
    }
}

/// The preview is what the player sees while they play.
#[test]
fn the_preview_shows_notes_where_they_were_heard() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.act(metronome(true, 0));
        room.act(cycle(0, BAR));
        room.starts_with(record());
        let shown = |room: &mut Room| -> Vec<(Tick, u8)> {
            room.look();
            let preview = room.s.view().recording.as_ref().expect("a recording");
            preview.notes.iter().map(|n| (n.start, n.key)).collect()
        };
        room.plays(&sorted([note(60, 0.0, 0.25), note(62, 0.5, 0.75)]));
        assert_eq!(shown(&mut room), [(0, 60), (960, 62)], "{kind:?}");
        // A hair before the loop point: the first note of the next pass is there at once.
        room.at(1.98, On(64));
        room.at(2.03, Bend(64, 1.0));
        room.at(2.25, Off(64));
        assert_eq!(shown(&mut room), [(0, 64)], "{kind:?}");
        let len = room.s.view().recording.as_ref().unwrap().notes[0].len;
        assert!((len - 480).abs() <= 1, "{len}");
        assert_near(&room, &room.notes(), &[(0, 480, 60), (960, 480, 62)]);
    }
}

#[test]
fn bends_keep_their_place_on_the_note_and_across_the_loop_point() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.act(metronome(true, 0));
        room.act(cycle(0, BAR));
        room.starts_with(record());
        room.plays(&[
            (1.5, On(60)),
            (1.75, Bend(60, 0.5)),
            // These come when the engine has gone round, but the player has not.
            (1.98, Bend(60, 1.0)),
            (1.99, Bend(60, 2.0)),
            (2.1, Bend(60, 0.0)),
            (2.2, Off(60)),
            (2.5, record()),
        ]);
        room.settles();
        let project = &room.s.view().project;
        let region = &project.tracks[0].regions[0];
        let [note] = &region.notes[..] else {
            panic!("{kind:?}: {:?}", region.notes)
        };
        let at = |tick: Tick| {
            let after = note.bends.iter().position(|p| p.at >= tick);
            let i = after.unwrap_or(note.bends.len() - 1);
            note.bends[i].value
        };
        assert_eq!((region.start + note.start, note.len), (2880, 960));
        assert!((at(480) - 0.5).abs() < 0.03, "{kind:?}: {:?}", note.bends);
        assert!((at(941) - 2.0).abs() < 0.03, "{kind:?}: {:?}", note.bends);
    }
}

#[test]
fn starting_with_the_first_note() {
    for kind in ROOMS {
        // With the click, the player joins in with what they hear.
        let mut room = Room::new(kind);
        room.act(metronome(true, 1));
        room.act(press(Action::RecordOnFirstNote));
        room.settles();
        room.starts_with(On(60));
        room.plays(&[
            (0.4, Off(60)),
            (0.5, On(62)),
            (1.0, Off(62)),
            (2.0, record()),
        ]);
        room.settles();
        let notes = room.notes();
        assert_eq!(notes.len(), 2);
        assert_near(&room, &notes[1..], &[(960, 960, 62)]);
        assert_eq!((notes[0].0, notes[0].2), (0, 60));

        // Alone they are their own clock: nothing is heard at the time of another thing, only later.
        let mut room = Room::new(kind);
        room.act(metronome(false, 1));
        room.act(press(Action::RecordOnFirstNote));
        room.settles();
        room.starts_with(On(60));
        let late = room.late;
        for (secs, deed) in [
            (0.4, Off(60)),
            (0.5, On(62)),
            (1.0, Off(62)),
            (2.0, record()),
        ] {
            room.at(secs - late, deed);
        }
        room.settles();
        assert_near(&room, &room.notes(), &[(0, 768, 60), (960, 960, 62)]);
    }
}

#[test]
fn a_new_tempo_in_the_middle_of_a_take() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.act(metronome(true, 0));
        room.starts_with(record());
        room.at(1.0, On(60));
        room.at(1.25, Off(60));
        room.at(1.5, press(Action::SetTempo { bpm: 60.0 }));
        // The change is made now, and heard a while later.
        let heard = (room.frames - room.began) as f64 / RATE;
        let place = |secs: f64| secs.min(heard) * 1920.0 + (secs - heard).max(0.0) * 960.0;
        room.at(heard - 0.0005, On(62));
        room.at(heard + 0.5, Off(62));
        room.at(heard + 1.0, On(64));
        room.at(heard + 1.5, Off(64));
        room.at(heard + 2.0, record());
        room.settles();
        let from_to = |from: f64, to: f64, key: u8| {
            let (from, to) = (place(from), place(to));
            (from.round() as Tick, (to - from).round() as Tick, key)
        };
        let expected = [
            (1920, 480, 60),
            from_to(heard - 0.0005, heard + 0.5, 62),
            from_to(heard + 1.0, heard + 1.5, 64),
        ];
        assert_near(&room, &room.notes(), &expected);
    }
}

#[test]
fn capture_puts_a_phrase_where_it_was_heard() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.act(metronome(true, 1));
        room.act(cycle(0, 2 * BAR));
        room.starts_with(press(Action::PlayStop));
        room.plays(&sorted([
            note(60, 2.0, 2.4),
            note(62, 3.5, 3.9),
            // Around the loop point there is no take to tell the passes apart, only the place.
            note(64, 3.96, 3.99),
            note(65, 4.5, 5.0),
        ]));
        room.at(5.5, press(Action::Capture));
        room.settles();
        let expected = [
            (960, 960, 65),
            (3840, 768, 60),
            (6720, 768, 62),
            (7603, 58, 64),
        ];
        assert_near(&room, &room.notes(), &expected);
    }
}

/// Freely played, with the song standing still, only the time between notes counts.
#[test]
fn capture_of_free_playing_keeps_its_rhythm() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.began = room.frames;
        room.plays(&sorted([
            note(60, 0.013, 0.4),
            note(62, 0.513, 1.0),
            note(64, 1.263, 1.5),
        ]));
        room.at(2.0, press(Action::Capture));
        assert_near(
            &room,
            &room.notes(),
            &[(0, 743, 60), (960, 935, 62), (2400, 455, 64)],
        );
    }
}

#[test]
fn punching_in_and_out_around_the_loop_point() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.act(metronome(true, 1));
        room.act(cycle(0, BAR));
        room.starts_with(press(Action::PlayStop));
        room.at(0.5, On(50));
        room.at(1.0, Off(50));
        room.at(1.96, record());
        // In the pass that is all but over, and in the next one.
        room.plays(&sorted([note(60, 1.965, 1.975), note(62, 2.5, 2.75)]));
        room.at(3.9, On(64));
        room.at(3.95, record());
        room.at(3.97, Off(64));
        room.at(4.2, On(66));
        room.at(4.4, Off(66));
        room.settles();
        let expected = [(960, 480, 62), (3648, 96, 64), (3773, 19, 60)];
        assert_near(&room, &room.notes(), &expected);
        room.press(Action::Undo);
        assert_near(&room, &room.notes(), &[(3773, 19, 60)]);
        room.press(Action::Undo);
        assert_eq!(room.notes(), []);
    }
}

/// Somebody who presses Record and strikes a chord at the same time is a little early with one of the two.
#[test]
fn a_note_from_just_before_the_recording_is_part_of_it_and_ends_where_it_ended() {
    for kind in ROOMS {
        let mut room = Room::new(kind);
        room.act(metronome(true, 1));
        room.act(cycle(0, BAR));
        room.starts_with(press(Action::PlayStop));
        room.at(0.3, On(50)); // long before, so it is none
        room.at(0.98, On(60));
        room.at(0.985, On(62));
        room.at(1.0, record());
        room.at(1.25, Off(62));
        // The next thing that happens is in the last moment of the pass.
        room.at(1.97, Off(60));
        room.at(1.98, Off(50));
        room.at(2.5, On(64));
        room.at(3.0, Off(64));
        room.at(3.5, record());
        room.settles();
        let expected = [(960, 960, 64), (1920, 480, 62), (1920, 1862, 60)];
        assert_near(&room, &room.notes(), &expected);
    }
}

/// Random playing, recorded by somebody who hears at once, and by others who hear later. All of them get
/// the same song.
#[test]
fn how_late_the_player_hears_makes_no_difference_to_the_song() {
    let seeds: u64 = match std::env::var("SEEDS") {
        Ok(n) => n.parse().expect("a number"),
        Err(_) => 12,
    };
    let everywhere = seeds > 12;
    // One that has failed, to look at it more closely.
    let first: u64 = std::env::var("SEED").map_or(0, |n| n.parse().expect("a number"));
    for seed in first..seeds.max(first + 1) {
        let mut rng = Rng(seed);
        let looped = !rng.chance(4);
        let bars = 1 + rng.below(2) as Tick;
        let from = rng.below(2) as Tick * BAR;
        let lap = bars as f64 * 2.0;
        let count_in = rng.below(2) as u8;
        let punch = rng.chance(3);
        let length = 2.0 + 3.0 * lap * f64::from(rng.unit());
        // Hands: a few keys, each struck and let go of in turn, often close to a loop point.
        let mut deeds: Vec<(f64, Deed)> = vec![];
        for key in 60..60 + 1 + rng.below(4) as u8 {
            let mut secs = 0.02 + f64::from(rng.unit());
            while secs < length {
                let on = secs;
                let held = match rng.below(4) {
                    0 => 0.004 + 0.05 * f64::from(rng.unit()),
                    1 => 1.5 * lap * f64::from(rng.unit()),
                    _ => 0.6 * f64::from(rng.unit()),
                };
                deeds.push((on, On(key)));
                if rng.chance(2) {
                    let mut bend = on;
                    while bend < on + held && rng.below(30) > 0 {
                        deeds.push((bend, Bend(key, (bend * 9.0).sin() as f32)));
                        bend += 0.011;
                    }
                }
                secs = on + held;
                deeds.push((secs, Off(key)));
                secs += 0.003 + 0.7 * f64::from(rng.unit()) * f64::from(rng.unit());
                if rng.chance(3) {
                    // Aim at a loop point, and miss it by a little.
                    let next = (secs / lap).ceil() * lap + 0.06 * (f64::from(rng.unit()) - 0.5);
                    secs = secs.max(next);
                }
            }
        }
        deeds.retain(|(secs, _)| *secs < length);
        deeds.sort_by(|a, b| a.0.total_cmp(&b.0));

        let play = |kind: (f64, usize, usize)| {
            let mut room = Room::new(kind);
            room.act(metronome(true, count_in));
            if looped {
                room.act(cycle(from, from + bars * BAR));
            }
            room.press(Action::Seek { tick: from });
            let lead = if punch || count_in == 0 { 0.0 } else { 2.0 };
            if punch {
                room.starts_with(press(Action::PlayStop));
            } else {
                room.starts_with(record());
            }
            let (start, stop) = (0.3 * length, 0.8 * length);
            let mut waiting = vec![];
            if punch {
                waiting = vec![(stop, record()), (start, record())];
            }
            for (secs, deed) in &deeds {
                while let Some((at, record)) = waiting.pop_if(|(at, _)| *at < *secs) {
                    room.at(at, record);
                }
                room.at(lead + secs, deed.clone());
            }
            room.at(lead + length, press(Action::PlayStop));
            room.settles();
            room
        };
        let reference = play(ROOMS[0]);
        for (i, kind) in ROOMS.iter().enumerate().skip(1) {
            if !everywhere && i as u64 % 4 != seed % 4 {
                continue;
            }
            let room = play(*kind);
            let (a, b) = (reference.notes(), room.notes());
            let near = |a: &(Tick, Tick, u8), b: &(Tick, Tick, u8)| {
                (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 2 && a.2 == b.2
            };
            // Notes that begin within a tick of each other may have changed places.
            let mut left = b.clone();
            let lost: Vec<_> = a
                .iter()
                .filter(|a| match left.iter().position(|b| near(a, b)) {
                    Some(i) => {
                        left.remove(i);
                        false
                    }
                    None => true,
                })
                .collect();
            assert!(
                lost.is_empty() && left.is_empty(),
                "seed {seed}, {kind:?}: without {lost:?}, but with {left:?}"
            );
        }
        let mut again = play(ROOMS[2]);
        let project = again.s.view().project.clone();
        let mut undone = 0;
        while again.s.view().can_undo && !again.notes().is_empty() {
            again.press(Action::Undo);
            undone += 1;
        }
        (0..undone).for_each(|_| again.press(Action::Redo));
        assert_same(&project, &again.s.view().project);
    }
}
