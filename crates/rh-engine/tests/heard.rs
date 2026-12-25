//! People play to what they hear, and they hear the song a while after the engine has made it. A
//! pretend player with ears and hands stands in for them: what they play has to be recorded where they
//! heard the song, however late that is.

mod common;
use common::*;
use rh_model::*;

/// From wireless headphones in a browser down to nothing at all, in seconds.
const DELAYS: [f64; 6] = [0.0, 0.008, 0.029, 0.12, 0.35, 0.9];
const BLOCKS: [usize; 3] = [128, 441, 1024];
const SECOND: f64 = RATE as f64;
/// Ticks at 120 bpm.
const TICKS_PER_SEC: f64 = 1920.0;

/// Somebody at the guitar. The engine is asked for sound in blocks; every block is heard `delay` seconds
/// after it was made, and what the player does reaches the engine before the next block.
struct Player {
    rig: Rig,
    delay: f64,
    block: usize,
    /// The frame at which the song set off.
    began: usize,
}

impl Player {
    fn new(project: EngineProject, delay: f64, block: usize) -> Self {
        let rig = Rig::new(project);
        let (began, delay) = (0, delay);
        let mut player = Self {
            rig,
            delay,
            block,
            began,
        };
        player.rig.run_in(48_000 / block * block, block);
        player
    }

    /// The player is hearing what the engine made `secs` after the song had set off.
    fn hears(&mut self, secs: f64) {
        // By the clock on the wall.
        let now = self.began as f64 / SECOND + secs + self.delay;
        while (self.rig.frames as f64) < now * SECOND {
            self.rig.run_in(self.block, self.block);
        }
        let waited = self.rig.frames as f64 / SECOND - now;
        self.rig.engine.set_hearing_delay(self.delay + waited);
    }

    fn sets_off(&mut self, cmd: EngineCmd) {
        self.rig.engine.set_hearing_delay(self.delay);
        self.rig.cmd(cmd);
        self.began = self.rig.frames;
    }

    fn at(&mut self, secs: f64, cmd: EngineCmd) {
        self.hears(secs);
        self.rig.cmd(cmd);
    }

    fn strikes(&mut self, secs: f64, key: u8) {
        self.hears(secs);
        self.rig.engine.midi(&[0x90, key, 100]);
    }

    fn lets_go(&mut self, secs: f64, key: u8) {
        self.hears(secs);
        self.rig.engine.midi(&[0x80, key, 0]);
    }

    fn plays(&mut self, from: f64, to: f64, key: u8) {
        self.strikes(from, key);
        self.lets_go(to, key);
    }

    fn story(&mut self) -> Vec<String> {
        let told = |e: &EngineEvent| !matches!(e, EngineEvent::ModeChanged { .. });
        let events: Vec<_> = self.rig.events().into_iter().filter(told).collect();
        story(&events)
    }
}

/// Every way of being late.
fn everybody(mut test: impl FnMut(f64, usize)) {
    for delay in DELAYS {
        for block in BLOCKS {
            test(delay, block);
        }
    }
}

fn with_click(on: bool, count_in_bars: u8) -> EngineProject {
    let mut project = project(vec![track(1, vec![])]);
    project.metronome = Metronome {
        on: false,
        on_while_recording: on,
        count_in_bars,
        volume: 0.6,
    };
    project
}

fn cycle(start: Tick, end: Tick) -> EngineCmd {
    let on = true;
    EngineCmd::SetCycle {
        cycle: Cycle { on, start, end },
    }
}

/// Seconds from frame `from` on at which something begins to sound after a silence.
fn onsets(heard: &[f32], from: usize) -> Vec<f64> {
    let mut quiet = 48_000;
    let mut onsets = vec![];
    for (i, sample) in heard[from..].iter().enumerate() {
        if sample.abs() < 2e-3 {
            quiet += 1;
        } else {
            if quiet > 2_000 {
                onsets.push(i as f64 / SECOND);
            }
            quiet = 0;
        }
    }
    onsets
}

/// The whole promise at once: the player listens to the click and plays with it. Played back, the take
/// and the click are one.
#[test]
fn whoever_plays_with_the_click_is_recorded_with_the_click() {
    everybody(|delay, block| {
        // What there is to hear while nobody plays.
        let mut listener = Player::new(with_click(true, 1), delay, block);
        listener.sets_off(EngineCmd::Record);
        listener.rig.run_in(48_000 * 6, block);
        let clicks = onsets(&listener.rig.heard, listener.began);
        assert_eq!(clicks.len(), 12, "one bar ahead and two more");

        let mut player = Player::new(with_click(true, 1), delay, block);
        player.sets_off(EngineCmd::Record);
        for (i, click) in clicks[4..].iter().enumerate() {
            player.plays(*click, click + 0.2, 60 + i as u8);
        }
        player.at(6.0, EngineCmd::Stop);
        let (mut events, mut ends) = (vec![], vec![]);
        for event in player.rig.events() {
            match event {
                EngineEvent::Performed {
                    tick,
                    recording,
                    ev,
                    ..
                } => {
                    assert!(recording);
                    let tick = tick.round() as Tick;
                    events.push(SeqEvent { tick, ev });
                }
                EngineEvent::RecordStarted { tick } | EngineEvent::RecordStopped { tick } => {
                    ends.push(tick);
                }
                _ => {}
            }
        }
        assert_eq!(ends, [0, 8 * 960], "{delay} s late, {block} at once");
        for (i, pair) in events.chunks(2).enumerate() {
            let beat = i as Tick * 960;
            let (on, off) = (pair[0].tick - beat, pair[1].tick - beat - 384);
            // A tick is half a millisecond, and the ear needs one to notice the click.
            assert!(
                on.abs() <= 2 && off.abs() <= 2,
                "{delay} s late, {block} at once, beat {i}: {on} and {off} ticks off"
            );
        }

        // Now both from the speaker.
        let play = |project: EngineProject| {
            let mut rig = Rig::new(project);
            rig.cmd(EngineCmd::Play);
            rig.run_in(48_000 * 4, block);
            onsets(&rig.heard, 0)
        };
        let mut click = with_click(true, 0);
        click.metronome.on = true;
        let mut take = with_click(false, 0);
        take.tracks[0].events = events;
        let (click, take) = (play(click), play(take));
        assert_eq!((click.len(), take.len()), (8, 8));
        for (click, note) in click.iter().zip(&take) {
            let apart = (click - note).abs() * 1000.0;
            assert!(apart < 2.0, "{apart} ms apart, {delay} s late");
        }
    });
}

#[test]
fn knowing_how_late_the_player_is_changes_nothing_that_sounds() {
    let play = |known: bool| {
        let mut rig = Rig::new(with_click(true, 1));
        for step in 0..600 {
            if known {
                rig.engine.set_hearing_delay((step % 7) as f64 * 0.05);
            }
            match step % 50 {
                0 => rig.cmd(cycle(0, 1920)),
                10 => rig.cmd(EngineCmd::Record),
                12 | 30 => rig.touch(1, 60 + (step % 12) as u8),
                13 => rig.cmd(EngineCmd::TouchBend { id: 1, semis: 0.7 }),
                25 | 47 => rig.lift(1),
                40 => rig.cmd(EngineCmd::SetTempo {
                    bpm: 90.0 + (step / 5) as f32,
                }),
                49 => rig.cmd(EngineCmd::Stop),
                _ => {}
            }
            rig.run_in(480, 480);
        }
        rig.heard
    };
    let heard = play(false);
    assert!(rh_lab::peak(&heard) > 0.1);
    assert!(heard == play(true), "to the last bit");
}

/// The engine is in the next lap already while the player still plays to the end of this one. A whole lap
/// is added to such a place for every loop point in between.
#[test]
fn around_the_loop_point_every_note_says_which_lap_it_was_heard_in() {
    everybody(|delay, block| {
        let mut player = Player::new(with_click(true, 0), delay, block);
        player.rig.cmd(cycle(960, 960 + 1920));
        player.rig.cmd(EngineCmd::Seek { tick: 960 });
        player.sets_off(EngineCmd::Record);
        player.plays(0.95, 0.975, 60);
        player.plays(0.99, 1.25, 62);
        player.plays(1.5, 1.6, 64);
        player.at(1.98, EngineCmd::Stop);
        // Of the places in the order they were played, how many laps lie between ear and engine?
        let laps = |secs: f64| {
            let wall = ((player.began as f64 + (secs + delay) * SECOND) / block as f64).ceil();
            let made = wall * block as f64 - player.began as f64;
            (made / SECOND).floor() as Tick - secs.floor() as Tick
        };
        let place = |secs: f64| {
            let tick = 960.0 + secs.fract() * TICKS_PER_SEC;
            tick.round() as Tick + laps(secs) * 1920
        };
        let mut expected = vec!["start @960".to_string()];
        let mut wraps = 0;
        let steps: [(f64, &str); 7] = [
            (0.95, "on 60"),
            (0.975, "off"),
            (0.99, "on 62"),
            (1.25, "off"),
            (1.5, "on 64"),
            (1.6, "off"),
            (1.98, "stop"),
        ];
        for (secs, what) in steps {
            let made = secs.floor() as Tick + laps(secs);
            (wraps..made).for_each(|_| expected.push("wrap".into()));
            wraps = made;
            let mark = if what == "stop" { "" } else { "*" };
            expected.push(format!("{what} @{}{mark}", place(secs)));
        }
        let story = player.story();
        let near = |a: &str, b: &str| {
            let split = |s: &str| {
                let (what, tick) = s.split_once('@').unwrap_or((s, "0"));
                let tick: Tick = tick.trim_end_matches('*').parse().unwrap();
                (what.to_owned(), tick, s.ends_with('*'))
            };
            let (a, b) = (split(a), split(b));
            a.0 == b.0 && (a.1 - b.1).abs() <= 1 && a.2 == b.2
        };
        let same =
            story.len() == expected.len() && story.iter().zip(&expected).all(|(a, b)| near(a, b));
        assert!(same, "{delay} s late: {story:?}\nexpected {expected:?}");
    });
}

/// A change of tempo is heard late as well. Until then the player goes on at the old one.
#[test]
fn a_change_of_tempo_counts_from_when_it_is_heard() {
    everybody(|delay, block| {
        let mut player = Player::new(with_click(true, 0), delay, block);
        player.sets_off(EngineCmd::Record);
        player.at(1.0, EngineCmd::SetTempo { bpm: 60.0 });
        // The frame at which the engine changed it is heard later than that.
        let changed = (player.rig.frames - player.began) as f64 / SECOND;
        let line = |secs: f64| {
            let slow = (secs - changed).max(0.0);
            (secs.min(changed) * 1920.0 + slow * 960.0).round() as Tick
        };
        player.rig.cmd(EngineCmd::SetTempo { bpm: 60.0 });
        let times = [changed - 0.002, changed + 0.002, changed + 0.5];
        for secs in times.into_iter().filter(|secs| *secs > 1.0) {
            player.strikes(secs, 60);
            let expected = format!("on 60 @{}*", line(secs));
            let story = player.story();
            assert_eq!(story.last(), Some(&expected), "{delay} s late");
            player.lets_go(secs, 60);
            player.story();
        }
    });
}

/// Somebody holds on to the tempo and pulls, with a new one for every picture on the screen.
#[test]
fn a_tempo_that_is_dragged_loses_nobody() {
    const STEP: usize = 800;
    for steps_late in [1, 6, 30, 53] {
        let mut player = Player::new(with_click(true, 0), 0.0, STEP);
        player.sets_off(EngineCmd::Record);
        let mut line = vec![0.0];
        for step in 0..400 {
            let bpm = 60.0 + (step * 7 % 200) as f64;
            player.rig.cmd(EngineCmd::SetTempo { bpm: bpm as f32 });
            player.rig.run_in(STEP, STEP);
            line.push(line[step] + STEP as f64 * bpm * 960.0 / 60.0 / SECOND);
        }
        let delay = (steps_late * STEP) as f64 / SECOND;
        player.rig.engine.set_hearing_delay(delay);
        player.rig.touch(1, 60);
        let expected = format!("on 60 @{:.0}*", line[400 - steps_late]);
        assert_eq!(player.story().last(), Some(&expected), "{delay} s late");
    }
}

#[test]
fn after_a_count_in_early_notes_are_judged_by_what_was_heard() {
    everybody(|delay, block| {
        let mut player = Player::new(with_click(true, 1), delay, block);
        player.sets_off(EngineCmd::Record);
        player.plays(1.0, 1.1, 50); // far too early: heard, but not recorded
        player.plays(1.8, 1.82, 52); // so is this, by a hair
        player.strikes(1.9, 60);
        player.lets_go(1.95, 60); // 50 ms long, over before the downbeat
        player.strikes(1.96, 62);
        player.lets_go(2.01, 62); // 50 ms long, across it
        player.plays(1.97 + 0.045, 2.5, 64);
        player.at(3.0, EngineCmd::Stop);
        let story = player.story();
        let taken: Vec<_> = story.iter().filter(|s| s.ends_with('*')).collect();
        let expected = [
            "on 60 @0*",
            "off @96*",
            "on 62 @0*",
            "off @77*",
            "on 64 @29*",
            "off @960*",
        ];
        assert_eq!(taken, expected, "{delay} s late, {block} at once");
        assert_eq!(story.last().unwrap(), "stop @1920");
        let first = story.iter().position(|s| s == "start @0").unwrap();
        assert!(story[..first].iter().all(|s| !s.ends_with('*')));
    });
}

/// Whoever begins without a count-in may play before they hear the song. It still counts.
#[test]
fn without_a_count_in_nothing_is_too_early() {
    let mut player = Player::new(with_click(true, 0), 0.3, 128);
    player.sets_off(EngineCmd::Record);
    // By the clock on the wall that is 50 ms after Record was pressed.
    player.plays(-0.25, -0.15, 60);
    player.plays(0.5, 1.0, 62);
    assert_eq!(
        player.story(),
        [
            "start @0",
            "on 60 @0*",
            "off @192*",
            "on 62 @960*",
            "off @1920*"
        ]
    );
}

#[test]
fn a_recording_that_starts_with_the_player_follows_the_click_from_then_on() {
    everybody(|delay, block| {
        let mut player = Player::new(with_click(true, 1), delay, block);
        player.rig.cmd(EngineCmd::RecordOnFirstNote);
        player.rig.run_in(block * 20, block);
        player.rig.engine.set_hearing_delay(delay);
        player.rig.engine.midi(&[0x90, 60, 100]);
        // The song begins with the note, and is heard as late as the note itself.
        player.began = player.rig.frames;
        player.lets_go(0.25, 60);
        player.plays(0.5, 0.75, 62);
        player.at(1.0, EngineCmd::Stop);
        // It lasts at least as long as it was held before anything was heard.
        let end = (0.25f64.max(delay) * TICKS_PER_SEC).round();
        let expected = [
            "start @0",
            "on 60 @0*",
            &format!("off @{end}*"),
            "on 62 @960*",
            "off @1440*",
            "stop @1920",
        ];
        assert_eq!(player.story(), expected, "{delay} s late");
    });
}

/// With no click and an empty song there is nothing to play to but the player's own beat, so the time from
/// the first note to the second has to stay what it was.
#[test]
fn alone_the_player_is_the_clock() {
    everybody(|delay, block| {
        let mut player = Player::new(with_click(false, 1), delay, block);
        player.rig.cmd(cycle(0, 3840));
        player.rig.cmd(EngineCmd::RecordOnFirstNote);
        player.rig.run_in(block * 20, block);
        let start = player.rig.frames as f64 / SECOND;
        // Times are by the clock on the wall here.
        let wall = |player: &mut Player, secs: f64, bytes: [u8; 3]| {
            while (player.rig.frames as f64) < ((start + secs) * SECOND).round() {
                player.rig.run_in(block, block);
            }
            let waited = player.rig.frames as f64 / SECOND - start - secs;
            player.rig.engine.set_hearing_delay(delay + waited);
            player.rig.engine.midi(&bytes);
        };
        wall(&mut player, 0.0, [0x90, 60, 100]);
        wall(&mut player, 0.3, [0x80, 60, 0]);
        wall(&mut player, 0.5, [0x90, 62, 100]);
        wall(&mut player, 0.7, [0x80, 62, 0]);
        let expected = [
            "start @0",
            "on 60 @0*",
            "off @576*",
            "on 62 @960*",
            "off @1344*",
        ];
        assert_eq!(player.story(), expected, "{delay} s late");
        // Once their first pass is in the song, that is what they play to.
        let events = vec![on(0, 1, 60), off(576, 1)];
        player.rig.cmd(EngineCmd::SetEvents { id: 1, events });
        player.began = (start * SECOND) as usize;
        player.strikes(2.5, 64);
        assert_eq!(player.story().last().unwrap(), "on 64 @960*", "{delay}");
    });
}

#[test]
fn punching_in_and_out_happens_where_the_player_hears_it() {
    everybody(|delay, block| {
        let mut project = with_click(true, 0);
        project.metronome.on = true;
        let mut player = Player::new(project, delay, block);
        player.sets_off(EngineCmd::Play);
        player.strikes(0.9, 55); // held across the punch, so not part of the take
        player.at(1.0, EngineCmd::Record);
        player.plays(1.01, 1.5, 60);
        player.lets_go(1.6, 55);
        player.strikes(1.75, 62); // held when it ends
        player.at(2.0, EngineCmd::PunchOut);
        player.lets_go(2.2, 62);
        player.plays(2.3, 2.4, 64);
        let expected = [
            "on 55 @1728",
            "start @1920",
            "on 60 @1939*",
            "off @2880*",
            "off @3072",
            "on 62 @3360*",
            "stop @3840",
            "off @4224",
            "on 64 @4416",
            "off @4608",
        ];
        assert_eq!(player.story(), expected, "{delay} s late");
    });
}

/// The lap in which the player punches in is over for the engine. For the take it is the first one.
#[test]
fn punching_in_just_before_the_loop_point() {
    let mut player = Player::new(with_click(true, 0), 0.1, 480);
    player.rig.cmd(cycle(0, 1920));
    player.sets_off(EngineCmd::Play);
    player.at(0.95, EngineCmd::Record);
    player.plays(0.98, 1.1, 60);
    let expected = ["start @1824", "wrap", "on 60 @3802*", "off @192*"];
    assert_eq!(player.story(), expected);
}

#[test]
fn nothing_is_heard_from_before_the_song_set_off() {
    let mut player = Player::new(with_click(false, 0), 0.3, 480);
    player.rig.cmd(EngineCmd::SetMetronome {
        metronome: Metronome {
            on: true,
            ..Metronome::default()
        },
    });
    player.rig.cmd(EngineCmd::Seek { tick: 5000 });
    player.sets_off(EngineCmd::Play);
    player.plays(-0.2, -0.1, 60);
    player.plays(0.1, 0.2, 62);
    // After a jump the player still hears the old place, but nobody plays for that.
    player.at(0.5, EngineCmd::Seek { tick: 960 });
    player.rig.touch(1, 64);
    player.rig.cmd(EngineCmd::Stop);
    player.rig.touch(1, 65);
    let expected = [
        "on 60 @5000",
        "off @5000",
        "on 62 @5192",
        "off @5384",
        "on 64 @960",
        "off @960",
        "on 65 @960",
    ];
    assert_eq!(player.story(), expected);
}

/// The way to the ear changes when the headphones do. Time never runs backwards for that.
#[test]
fn a_changing_delay_never_turns_time_back() {
    let mut rig = Rig::new(with_click(true, 0));
    rig.cmd(EngineCmd::Record);
    let mut last = (f64::MIN, f64::MIN);
    let delays = [
        0.02,
        0.4,
        0.0,
        f64::NAN,
        5.0,
        -3.0,
        f64::INFINITY,
        0.1,
        1e-9,
    ];
    for step in 0..900 {
        rig.engine
            .set_hearing_delay(delays[step / 13 % delays.len()]);
        rig.touch(1, 60);
        rig.cmd(EngineCmd::TouchBend { id: 1, semis: 0.5 });
        rig.lift(1);
        for event in rig.events() {
            if let EngineEvent::Performed { time, tick, .. } = event {
                assert!(time >= last.0 && tick >= last.1 - 1e-6, "{step}");
                assert!(time * SECOND <= rig.frames as f64 + 1e-3);
                last = (time, tick);
            }
        }
        rig.run_in(480, 480);
    }
    assert!(last.1 > 15_000.0);
}
