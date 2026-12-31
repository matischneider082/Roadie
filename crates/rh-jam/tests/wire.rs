//! The JSON itself: exactly what pages of this version expect, and nothing breaks on anything else.

#[allow(dead_code)]
#[path = "../src/dice.rs"]
mod dice;
#[allow(dead_code)]
#[path = "../src/fixtures.rs"]
mod fixtures;

use dice::Dice;
use rh_jam::*;
use rh_model::*;
use serde_json::{json, Value};

/// If one of these has to change, pages that are open during an update will misunderstand it. Then
/// raise [`PROTOCOL`].
#[test]
fn messages_look_exactly_like_this() {
    let hello = json!({ "type": "hello", "protocol": 1, "secret": "ab", "name": "Ana", "sound": null,
        "app": "web 1", "makesSound": true, "ticket": null });
    let controller_hello = json!({ "type": "hello", "protocol": 1, "secret": "ab", "name": "iPad", "sound": null,
        "app": "web 1", "makesSound": false, "ticket": null, "controller": true });
    let on = json!({ "type": "on", "note": 1, "key": 60, "vel": 90, "string": 6 });
    let from_guests = [
        hello,
        controller_hello,
        json!({ "type": "wish", "id": 3, "action": { "type": "playStop" } }),
        json!({ "type": "notes", "track": 2, "notes": [{ "tick": 960.5, "ev": on }] }),
        json!({ "type": "notes", "track": 2, "notes": [{ "tick": 960.5, "ev": on }], "run": 3 }),
        json!({ "type": "ping", "n": 1, "t0": 12.5, "link": { "delayMs": 20.0, "jitterMs": 2.0 } }),
        json!({ "type": "makesSound", "on": false }),
        json!({ "type": "leave" }),
    ];
    for message in from_guests {
        let read: GuestMsg = serde_json::from_value(message.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), message);
    }

    let player = json!({ "id": 2, "name": "Ana", "color": "#9fdcd0", "track": 2, "rights": "play",
        "muted": false, "makesSound": true, "link": "good", "delayMs": 12, "later": false });
    let settings =
        json!({ "rights": "change", "everyoneTransport": true, "timing": "oneLoopLater" });
    let transport = json!({ "state": "playing", "at": 1000.5, "tick": 960.0, "tempo": 120.0,
        "timeSig": { "num": 4, "den": 4 }, "cycle": { "on": true, "start": 0, "end": 3840 }, "run": 3 });
    let from_the_host = [
        json!({ "type": "waiting", "host": "Mira" }),
        json!({ "type": "welcome", "protocol": 1, "you": 2, "ticket": "cd", "players": [player],
            "settings": settings, "seq": 7, "project": {}, "view": {}, "transport": transport }),
        json!({ "type": "players", "players": [player], "settings": settings }),
        json!({ "type": "answer", "id": 3, "refused": null }),
        json!({ "type": "answer", "id": 3, "refused": { "why": "notYours", "text": "No." } }),
        json!({ "type": "change", "seq": 8, "by": 1, "cmds": [{ "type": "setTempo", "bpm": 90.0 }],
            "edits": [
                { "op": "set", "path": ["project", "tracks", 0, "name"], "value": "Bass" },
                { "op": "remove", "path": ["view", "x"] },
                { "op": "splice", "path": ["project", "tracks"], "at": 1, "remove": 2, "insert": [] },
            ] }),
        json!({ "type": "transport", "transport": transport }),
        json!({ "type": "notes", "player": 3, "track": 2, "later": true, "notes": [] }),
        json!({ "type": "silence", "player": 3 }),
        json!({ "type": "pong", "n": 1, "t0": 12.5, "t1": 1000.0, "t2": 1000.25 }),
        json!({ "type": "closed", "why": "sessionEnded", "text": "Bye.", "comeBack": false }),
    ];
    for message in from_the_host {
        let read: HostMsg = serde_json::from_value(message.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), message);
    }
}

/// Pages from before notes named the run they were heard in, and pages from later on.
#[test]
fn notes_may_say_less_or_more() {
    let old = json!({ "type": "notes", "track": 2, "notes": [] });
    let new = json!({ "type": "notes", "track": 2, "notes": [], "run": 7, "mood": "blue" });
    for (message, expected) in [(old, None), (new, Some(7))] {
        let read: GuestMsg = serde_json::from_value(message).unwrap();
        assert!(matches!(read, GuestMsg::Notes { run, .. } if run == expected));
    }
    let engine = json!({ "type": "guest", "player": 2, "track": 1, "tick": 0.0, "later": false,
        "ev": { "type": "off", "note": 1 } });
    let read: EngineCmd = serde_json::from_value(engine).unwrap();
    let as_now = |cmd: &EngineCmd| matches!(cmd, EngineCmd::Guest { hearing, .. } if *hearing == Hearing::Now);
    assert!(as_now(&read));
}

/// A host with one player in on track 2, one at the door, and one who has said nothing yet.
struct Setting {
    host: Host,
    view: SessionView,
    now: Ms,
    step: u64,
    /// Beginnings of notes heard in the song as it goes, before it stopped, and apart from it.
    heard: [u32; 3],
    /// In, at the door, silent.
    conns: [ConnId; 3],
}

const SECRET: &str = "09090909090909090909090909090909";

fn hello(secret: &str) -> Value {
    json!({ "type": "hello", "protocol": PROTOCOL, "secret": secret, "name": "Ana", "sound": "x",
        "app": "", "makesSound": true, "ticket": null })
}

impl Setting {
    fn new() -> Self {
        let mut host = Host::new(Secret::new([9; 16]), "Host", JamSettings::default());
        let view = fixtures::view();
        host.follow_song(0.0, HOST, &[], &view);
        for conn in [1, 2, 3] {
            assert!(host.connect(0.0, conn, [127, 0, 0, 1].into()));
        }
        for conn in [1, 2] {
            host.receive(0.0, conn, &hello(SECRET).to_string(), &view.project);
        }
        let entry = Entry {
            ticket: [1; 16],
            track: Some(2),
            view: &view,
        };
        host.let_in(0.0, 1, entry).unwrap();
        let mut setting = Self {
            host,
            view,
            now: 0.0,
            step: 0,
            heard: [0; 3],
            conns: [1, 2, 3],
        };
        setting.check_events();
        setting
    }

    /// Say this on every connection and look at what comes of it.
    fn throw(&mut self, text: &str) {
        self.now += 20.0;
        self.step += 1;
        // Meanwhile the song starts, jumps and stops again and again. Every odd run is a moving one.
        let status = EngineStatus {
            state: match self.step / 2 % 3 {
                0 => TransportState::Stopped,
                1 => TransportState::CountIn,
                _ => TransportState::Recording,
            },
            tick: (self.step * 37 % 20_000) as f64,
            ..EngineStatus::default()
        };
        self.host
            .follow_transport(self.now, &status, &self.view.project);
        for conn in self.conns {
            self.host.receive(self.now, conn, text, &self.view.project);
        }
        self.host.tick(self.now);
        self.check_events();
        for conn in self.conns {
            while let Some(out) = self.host.next_message(self.now, conn) {
                if let Outgoing::Text(text) = out {
                    serde_json::from_str::<HostMsg>(&text).expect("the host always makes sense");
                }
            }
        }
    }

    /// Whatever was sent, what comes out is in range and within a player's rights.
    fn check_events(&mut self) {
        while let Some(event) = self.host.next_event() {
            match event {
                Event::Engine(EngineCmd::Guest {
                    player,
                    track,
                    tick,
                    later,
                    hearing,
                    ev,
                }) => {
                    assert_eq!((player, track), (2, 2));
                    assert!(tick.is_finite() && tick >= 0.0);
                    match ev {
                        PerfEvent::On {
                            key, vel, string, ..
                        } => {
                            assert!(!later || hearing == Hearing::Now);
                            self.heard[hearing as usize] += 1;
                            assert!(key <= 127 && (1..=127).contains(&vel) && string <= 6)
                        }
                        PerfEvent::Bend { semis, .. } => assert!(semis.abs() <= 48.0),
                        PerfEvent::Expr { value, .. } => assert!((0.0..=1.0).contains(&value)),
                        PerfEvent::Off { .. } => {}
                    }
                }
                Event::Wish { action, .. } => assert!(is_harmless(&action), "{action:?}"),
                Event::Back { .. } => panic!("nobody has a ticket"),
                _ => {}
            }
        }
    }
}

/// Track 2, its region 21, or nothing at all.
fn is_harmless(action: &Action) -> bool {
    let value = serde_json::to_value(action).unwrap();
    let is = |key: &str, id: u64| value.get(key).and_then(Value::as_u64) == Some(id);
    *action == Action::EndGesture || is("track", 2) || is("region", 21)
}

fn samples() -> Vec<String> {
    let on = json!({ "type": "on", "note": 1, "key": 60, "vel": 90, "string": 6 });
    let bend = json!({ "type": "bend", "note": 1, "semis": 0.5 });
    let expr = json!({ "type": "expr", "note": 1, "value": 0.5 });
    let off = json!({ "type": "off", "note": 1 });
    let events = [on, bend, expr, off].map(|ev| json!({ "tick": 1.5, "ev": ev }));
    let mut samples = vec![
        hello("0"),
        json!({ "type": "notes", "track": 2, "notes": events }),
        json!({ "type": "notes", "track": 2, "notes": events, "run": 1 }),
        json!({ "type": "notes", "track": 2, "notes": events, "run": 3 }),
        json!({ "type": "ping", "n": 1, "t0": 12.5, "link": { "delayMs": 20.0, "jitterMs": 2.0 } }),
        json!({ "type": "makesSound", "on": false }),
        json!({ "type": "leave" }),
    ];
    let note = fixtures::note(120, 5);
    let actions = [
        json!({ "type": "setMacro", "track": 2, "index": 0, "value": 0.5 }),
        json!({ "type": "setMix", "track": 2, "mix": Mix::default() }),
        json!({ "type": "setSound", "track": 2, "patch": fixtures::patch("x") }),
        json!({ "type": "updateNotes", "region": 21, "notes": [note] }),
        json!({ "type": "deleteNotes", "region": 21, "notes": [120, 121] }),
        json!({ "type": "moveRegion", "region": 21, "toTrack": 2, "start": 960 }),
        json!({ "type": "duplicate", "what": { "type": "regions", "ids": [21] } }),
        json!({ "type": "cut", "what": { "type": "section", "id": 31 } }),
        json!({ "type": "moveRegions", "regions": [21], "lead": 21, "toTrack": 2, "start": 960 }),
        json!({ "type": "addSection", "at": 0, "name": "Verse" }),
        json!({ "type": "setTempo", "bpm": 120.0 }),
        json!({ "type": "loadProject", "json": "{}" }),
        json!({ "type": "endGesture" }),
    ];
    samples.extend(actions.map(|a| json!({ "type": "wish", "id": 1, "action": a })));
    samples.iter().map(Value::to_string).collect()
}

/// Change a message here and there. Sometimes it is still one.
fn mangled(dice: &mut Dice, text: &str) -> String {
    const PIECES: [&str; 24] = [
        "null",
        "true",
        "-1",
        "1e308",
        "-1e308",
        "1e999",
        "0.1",
        "4294967296",
        "256",
        "3",
        "21",
        "\"\"",
        "[]",
        "{}",
        "[[",
        "}",
        ",",
        ":",
        "\"type\"",
        "\"track\"",
        "\\u0000",
        "\\ud800",
        "\u{202e}",
        "18446744073709551616",
    ];
    let mut bytes = text.as_bytes().to_vec();
    for _ in 0..=dice.below(3) {
        let at = dice.below(bytes.len() as u64 + 1) as usize;
        let to = (at + dice.below(12) as usize).min(bytes.len());
        match dice.below(4) {
            0 => drop(bytes.drain(at..to)),
            1 => bytes.insert(at, dice.below(256) as u8),
            2 => {
                let piece = PIECES[dice.below(PIECES.len() as u64) as usize];
                bytes.splice(at..to, piece.bytes());
            }
            _ => swap_a_value(dice, &mut bytes, &PIECES),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Put something else in the place of a number or word, which leaves valid JSON more often.
fn swap_a_value(dice: &mut Dice, bytes: &mut Vec<u8>, pieces: &[&str]) {
    let colons: Vec<usize> = (0..bytes.len()).filter(|i| bytes[*i] == b':').collect();
    if colons.is_empty() {
        return;
    }
    let from = colons[dice.below(colons.len() as u64) as usize] + 1;
    let rest = &bytes[from..];
    let len = rest
        .iter()
        .position(|b| b",}]".contains(b))
        .unwrap_or(rest.len());
    let piece = pieces[dice.below(pieces.len() as u64) as usize];
    bytes.splice(from..from + len, piece.bytes());
}

#[test]
fn mangled_messages_do_no_harm() {
    let mut dice = Dice::new(77);
    let samples = samples();
    let rounds = std::env::var("RH_JAM_FUZZ")
        .ok()
        .and_then(|n| n.parse().ok());
    let mut heard = [0; 3];
    for _ in 0..rounds.unwrap_or(400) {
        let mut setting = Setting::new();
        // A few at a time: whoever sends much nonsense is shown out.
        for _ in 0..60 {
            let sample = &samples[dice.below(samples.len() as u64) as usize];
            let text = match dice.one_in(4) {
                true => sample.clone(),
                false => mangled(&mut dice, sample),
            };
            setting.throw(&text);
        }
        for (sum, more) in heard.iter_mut().zip(setting.heard) {
            *sum += more;
        }
    }
    assert!(heard.iter().all(|n| *n > 20), "{heard:?}");
}

#[test]
fn deep_wide_and_endless_messages_are_turned_down() {
    let mut setting = Setting::new();
    let deep = "[".repeat(100_000);
    let deep_object = r#"{"type":"#.repeat(20_000);
    let wide = format!("[{}0]", "0,".repeat(120_000));
    let many_notes = {
        let note = r#"{"tick":0,"ev":{"type":"on","note":1,"key":1,"vel":1,"string":0}}"#;
        format!(
            r#"{{"type":"notes","track":2,"notes":[{}{note}]}}"#,
            format!("{note},").repeat(3000)
        )
    };
    for text in [
        deep,
        deep_object,
        wide,
        many_notes,
        "\u{feff}".into(),
        String::new(),
    ] {
        setting.throw(&text);
    }
}
