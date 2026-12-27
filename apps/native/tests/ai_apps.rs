//! The whole way of an AI app: the real `roadie-mcp.exe`, started with pipes as Claude or Antigravity
//! would, talks to a studio without sound or window.

use eframe::egui;
use rh_model::*;
use roadie::{
    files::Places,
    host::bridge::{AudioEnd, EngineId, Rig},
    studio::{agents::LinkState, Studio},
};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(60);

/// A studio in a folder of its own, and an AI app's end of the link program.
struct Bench {
    studio: Option<Studio>,
    end: AudioEnd,
    rig: Rig,
    folder: PathBuf,
    link: Child,
    to_link: Option<ChildStdin>,
    from_link: mpsc::Receiver<Value>,
    last_id: u64,
    notices: Vec<String>,
}

/// Start the real program with pipes, and hear what it says.
fn start_link(group: String) -> (Child, mpsc::Receiver<Value>) {
    let mut link = Command::new(env!("CARGO_BIN_EXE_roadie-mcp"))
        .env("ROADIE_LINK", group)
        .env("ROADIE_APP", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = BufReader::new(link.stdout.take().unwrap());
    let (say, from_link) = mpsc::channel();
    std::thread::spawn(move || {
        for line in out.lines().map_while(Result::ok) {
            let message = serde_json::from_str(&line).expect("only messages of the protocol");
            if say.send(message).is_err() {
                return;
            }
        }
    });
    (link, from_link)
}

impl Bench {
    fn new(test: &str, allowed: bool) -> Self {
        let folder =
            std::env::temp_dir().join(format!("roadie-link-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let places = Places::under(&folder);
        let group = places.link_name.clone();
        let (mut studio, end) = Studio::detached(egui::Context::default(), places);
        let id = EngineId {
            epoch: 1,
            sample_rate: 48_000.0,
        };
        studio.attach(id);
        studio.allow_agents(allowed);
        let (mut link, from_link) = start_link(group);
        Self {
            studio: Some(studio),
            end,
            rig: Rig::new(id),
            folder,
            to_link: link.stdin.take(),
            link,
            from_link,
            last_id: 0,
            notices: Vec::new(),
        }
    }

    fn studio(&mut self) -> &mut Studio {
        self.studio.as_mut().unwrap()
    }

    /// One frame.
    fn tick(&mut self) {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        self.end.render(&mut self.rig, &mut l, &mut r);
        if let Some(studio) = &mut self.studio {
            studio.tick();
            while let Some(notice) = studio.take_notice() {
                self.notices.push(notice);
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }

    fn until(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < PATIENCE, "waited too long for {what}");
            self.tick();
        }
    }

    fn send(&mut self, message: &Value) {
        let input = self.to_link.as_mut().unwrap();
        writeln!(input, "{message}").unwrap();
        input.flush().unwrap();
    }

    fn answer(&mut self) -> Value {
        let start = Instant::now();
        loop {
            if let Ok(message) = self.from_link.try_recv() {
                return message;
            }
            assert!(start.elapsed() < PATIENCE, "the link program said nothing");
            self.tick();
        }
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.last_id += 1;
        let id = self.last_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let answer = self.answer();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }

    fn introduce(&mut self) {
        let hello = self.ask(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "claude-ai", "version": "1"},
            }),
        );
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    }

    /// The text a tool answers with, and whether it is an error.
    fn call(&mut self, tool: &str, args: Value) -> (String, bool) {
        let answer = self.ask("tools/call", json!({"name": tool, "arguments": args}));
        let result = &answer["result"];
        assert!(result.is_object(), "{answer}");
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (text, result["isError"] == true)
    }

    fn sound(&mut self) -> rh_model::Patch {
        let view = self.studio().view();
        let track = view
            .project
            .tracks
            .iter()
            .find(|t| Some(t.id) == view.armed);
        track.unwrap().patch.clone()
    }
}

/// How a chord is played: ticks off its beat, ticks from string to string, and its keys.
type Strum = (Tick, Tick, [u8; 4]);

/// Two chords in a bar, on beats 1 and 3, by somebody who is not yet sure of them.
const SLOPPY: [Strum; 6] = [
    (90, 12, [45, 60, 64, 67]),
    (-80, 20, [50, 60, 66, 69]),
    (130, 8, [43, 59, 62, 66]),
    (-60, 25, [48, 59, 64, 67]),
    (100, 15, [42, 57, 60, 64]),
    (70, 10, [47, 57, 63, 66]),
];
const BEAT: Tick = PPQ;

impl Bench {
    /// Record [`SLOPPY`] from bar 2 on, with fingers on the screen, through the engine.
    fn record_a_take(&mut self) {
        let metronome = Metronome {
            count_in_bars: 0,
            on_while_recording: false,
            ..Metronome::default()
        };
        self.studio().dispatch(Action::SetMetronome { metronome });
        self.studio().dispatch(Action::SetTempo { bpm: 120.0 });
        // When, which finger, and the key it goes down on, or none when it is lifted.
        let mut fingers: Vec<(Tick, u32, Option<u8>)> = vec![];
        for (i, (off, strum, keys)) in SLOPPY.into_iter().enumerate() {
            let start = 4 * BEAT + i as Tick * 2 * BEAT + off;
            for (n, key) in keys.into_iter().enumerate() {
                let finger = (i * 4 + n) as u32;
                fingers.push((start + n as Tick * strum, finger, Some(key)));
                fingers.push((start + 1400, finger, None));
            }
        }
        fingers.sort();
        self.studio().dispatch(Action::ToggleRecord);
        let mut waiting = fingers.into_iter().peekable();
        let start = Instant::now();
        let end = 16 * BEAT;
        while self.studio().status().tick < end as f64 {
            assert!(start.elapsed() < PATIENCE, "the song does not go on");
            let now = self.studio().status().tick as Tick;
            while let Some((_, finger, key)) = waiting.next_if(|f| f.0 <= now) {
                match key {
                    Some(key) => self.studio().touch_on(finger, key, 80, 0),
                    None => self.studio().touch_off(finger),
                }
            }
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            self.end.render(&mut self.rig, &mut l, &mut r);
            self.studio().tick();
        }
        self.studio().dispatch(Action::ToggleRecord);
        self.until("the take", |b| b.studio().view().recording.is_none());
        self.until("the end of the song", |b| {
            b.studio().status().state == TransportState::Stopped
        });
    }

    fn project(&mut self) -> Project {
        self.studio().view().project.clone()
    }

    fn done(&mut self, tool: &str, args: Value) -> String {
        let (text, error) = self.call(tool, args);
        assert!(!error, "{tool}: {text}");
        text
    }

    /// What `read_notes` answers.
    fn read(&mut self, args: Value) -> Value {
        serde_json::from_str(&self.done("read_notes", args)).unwrap()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.to_link = None;
        let _ = self.link.kill();
        let _ = self.link.wait();
        self.studio = None;
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The settings of a sound that comes with the app, in the model's own format, under another name.
fn a_sound(name: &str, id: &str) -> Value {
    let patch = rh_dsp::find_patch(id).unwrap();
    let mut sound = rh_ai::reply::write_sound(patch);
    sound["name"] = name.into();
    sound
}

/// Arguments for `set_sound`, whichever way its schema wants them.
fn set_sound_args(tools: &Value, sound: Value) -> Value {
    let tool = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "set_sound");
    let wrapped = tool.unwrap()["inputSchema"]["properties"]["sound"].is_object();
    if wrapped {
        json!({"sound": sound})
    } else {
        sound
    }
}

#[test]
fn an_ai_app_makes_a_sound_and_the_player_can_take_it_back() {
    let mut b = Bench::new("sound", true);
    b.introduce();
    b.until("the visitor", |b| {
        b.studio()
            .agents()
            .visitors()
            .iter()
            .any(|v| v.name == "Claude")
    });
    let list = b.ask("tools/list", json!({}));
    let tools = list["result"]["tools"].clone();
    assert!(tools.as_array().unwrap().len() > 8, "{list}");

    let (text, error) = b.call("get_studio", json!({}));
    assert!(
        !error && serde_json::from_str::<Value>(&text).unwrap().is_object(),
        "{text}"
    );

    let before = b.sound();
    let args = set_sound_args(&tools, a_sound("Smoky Cellar", "velvet-room"));
    let (text, error) = b.call("set_sound", args);
    assert!(!error, "{text}");
    assert_eq!(b.sound().name, "Smoky Cellar");
    assert!(
        b.notices
            .contains(&"Claude changed the sound: Smoky Cellar.".to_owned()),
        "{:?}",
        b.notices
    );

    let (text, error) = b.call("change_sound", json!({"change": {"macros": {"tone": 5}}}));
    assert!(!error, "{text}");
    assert!(
        (b.sound().macros[0] - 0.05).abs() < 1e-3,
        "{:?}",
        b.sound().macros
    );

    let (text, error) = b.call("undo", json!({}));
    assert!(!error, "{text}");
    assert_ne!(b.sound().macros[0], 0.05);
    let (text, error) = b.call("undo", json!({}));
    assert!(!error, "{text}");
    assert_eq!(b.sound(), before);

    // What the player does is theirs.
    b.studio().dispatch(rh_model::Action::RenameProject {
        name: "Mine".into(),
    });
    let (text, error) = b.call("undo", json!({}));
    assert!(error, "{text}");
    // Keeping a sound gives the track's sound a new name, but is nothing that could be undone.
    let (text, error) = b.call("save_sound", json!({"name": "Rainy Window"}));
    assert!(!error, "{text}");
    assert_eq!(b.studio().view().my_sounds[0].name, "Rainy Window");
    let (text, error) = b.call("undo", json!({}));
    assert!(error, "{text}");
    assert_eq!(b.studio().view().project.name, "Mine");

    // Its own change can still be taken back after keeping the sound.
    let (text, error) = b.call("set_macro", json!({"macro": "space", "value": 90}));
    assert!(!error, "{text}");
    let (text, error) = b.call("save_sound", json!({"name": "Rainier Window"}));
    assert!(!error, "{text}");
    let (text, error) = b.call("undo", json!({}));
    assert!(!error, "{text}");
    assert!(b.sound().macros[3] < 0.89, "{:?}", b.sound().macros);
    assert_eq!(b.studio().view().project.name, "Mine");
}

#[test]
fn it_can_listen_and_is_told_what_is_wrong() {
    let mut b = Bench::new("listen", true);
    // An app that speaks the newer protocol does not introduce itself first.
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "antigravity", "version": "2"},
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let found = b.ask("server/discover", json!({"_meta": meta}));
    assert_eq!(found["result"]["resultType"], "complete");
    let heard = b.ask(
        "tools/call",
        json!({"_meta": meta, "name": "listen_to_sound", "arguments": {"picture": true}}),
    );
    let result = &heard["result"];
    assert_eq!(result["isError"], false, "{heard}");
    assert!(result["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("loudness"));
    let picture = &result["content"][1];
    assert_eq!(picture["mimeType"], "image/png");
    let size = picture["data"].as_str().unwrap().len();
    assert!((1_000..400_000).contains(&size), "{size} characters");

    for (tool, args) in [
        ("set_macro", json!({"macro": "nonsense", "value": "loud"})),
        ("choose_sound", json!({"id": "no-such-sound"})),
        (
            "change_sound",
            json!({"track": 9999, "change": {"macros": {"tone": 5}}}),
        ),
        ("delete_sound", json!({"id": "velvet-room"})),
    ] {
        let revision = b.studio().view().revision;
        let (text, error) = b.call(tool, args);
        assert!(error && !text.is_empty(), "{tool}: {text}");
        assert_eq!(
            b.studio().view().revision,
            revision,
            "{tool} changed something"
        );
    }
    // The conversation goes on after nonsense.
    b.send(&json!([1, 2]));
    assert_eq!(b.answer()["error"]["code"], -32600);
    b.ask("tools/list", json!({"_meta": meta}));
}

#[test]
fn a_link_that_is_off_says_where_to_switch_it_on() {
    let mut b = Bench::new("off", false);
    b.introduce();
    let before = b.sound();
    let args = json!({"change": {"macros": {"tone": 5}}});
    let (text, error) = b.call("change_sound", args.clone());
    assert!(error && text.contains("switch it on"), "{text}");
    assert_eq!(b.sound(), before);
    b.until("the knock", |b| {
        b.studio().agents().waiting() == Some("Claude")
    });
    assert_eq!(*b.studio().agents().state(), LinkState::Off);

    b.studio().allow_agents(true);
    let (text, error) = b.call("change_sound", args.clone());
    assert!(!error, "{text}");
    b.studio().allow_agents(false);
    b.until("the goodbye", |b| b.studio().agents().visitors().is_empty());
    let (text, error) = b.call("change_sound", args);
    assert!(error, "{text}");
}

#[test]
fn closing_the_app_during_a_call_is_explained() {
    let mut b = Bench::new("closed", true);
    b.introduce();
    b.until("the visitor", |b| {
        !b.studio().agents().visitors().is_empty()
    });
    b.last_id += 1;
    let id = b.last_id;
    b.send(&json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": "get_studio", "arguments": {}}}));
    // No frame is drawn any more, so the call is still waiting when the window closes.
    std::thread::sleep(Duration::from_millis(200));
    b.studio = None;
    let answer = b.answer();
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("clos"), "{text}");

    // Nobody is there now, and this test forbids starting the real app.
    let (text, error) = b.call("get_studio", json!({}));
    assert!(error && text.contains("not open"), "{text}");

    b.to_link = None;
    let start = Instant::now();
    while b.link.try_wait().unwrap().is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "still there without its AI app"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The whole wish of a player: put my recording on time, and play it like somebody more relaxed.
#[test]
fn a_sloppy_take_is_read_tidied_and_played_by_somebody_more_relaxed() {
    let mut b = Bench::new("notes", true);
    b.introduce();
    b.record_a_take();
    let taken = b.project();
    let track = taken.tracks[0].id;
    let studio: Value = serde_json::from_str(&b.done("get_studio", json!({}))).unwrap();
    assert_eq!(studio["tracks"][0]["notes"], 24, "{studio}");
    assert_eq!(studio["tracks"][0]["bars"], json!([2, 4]));

    // Reading.
    let told = b.read(json!({"grid": "eighth"}));
    let chords: Vec<&str> = told["bars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bar| bar["chords"].as_str().unwrap())
        .collect();
    assert_eq!(
        chords,
        [
            "Am7 on 1, D7 on 3",
            "Gmaj7 on 1, Cmaj7 on 3",
            "F#m7b5 on 1, B7 on 3"
        ],
        "{told}"
    );
    assert!(told["timing"]["averageDistanceMs"].as_i64().unwrap() > 25);

    // On time, a little behind the beat.
    let text = b.done(
        "tidy_timing",
        json!({"grid": "eighth", "strength": 100, "behind": 20}),
    );
    assert!(text.starts_with("24 notes are tidied now."), "{text}");
    let name = &taken.tracks[0].name;
    let notice = format!("Claude tidied the timing of {name}.");
    assert!(b.notices.contains(&notice), "{:?}", b.notices);
    let tidied = b.project();
    let now = b.read(json!({"grid": "eighth"}));
    assert_eq!(now["timing"]["averageDistanceMs"], 20, "{now}");
    assert_eq!(now["timing"]["furthestMs"], 20);
    assert_eq!(b.studio().view().undo_label, "Tidy timing");

    // One slipped note, softer and a semitone up.
    let slip = now["bars"][0]["notes"][0].clone();
    let change = json!({"id": slip[0], "note": "Bb2", "velocity": 40});
    b.done("change_notes", json!({"notes": [change]}));
    let row = b.read(json!({}))["bars"][0]["notes"][0].clone();
    assert_eq!((&row[3], &row[6]), (&json!("Bb2"), &json!(40)));
    assert_eq!((&row[0], &row[1]), (&slip[0], &json!(1.0)));
    let changed = b.project();

    // A part of its own in place of the original.
    let mut notes = vec![];
    for bar in now["bars"].as_array().unwrap() {
        for n in bar["notes"].as_array().unwrap() {
            notes.push(json!({
                "bar": bar["bar"], "beat": n[1], "note": n[3], "length": 1.5, "velocity": 58,
            }));
        }
    }
    let text = b.done(
        "write_part",
        json!({"name": "Lazy Keys", "notes": notes, "mute": track, "behind": 30}),
    );
    assert!(
        text.contains("Lazy Keys") && text.contains("muted"),
        "{text}"
    );
    let written = b.project();
    assert_eq!(written.tracks.len(), 2);
    let (old, new) = (&written.tracks[0], &written.tracks[1]);
    assert_eq!(old.regions, changed.tracks[0].regions, "nothing is lost");
    assert!(old.mix.mute && !new.mix.mute);
    assert_eq!((new.name.as_str(), &new.patch), ("Lazy Keys", &old.patch));
    assert_eq!(b.studio().view().armed, Some(new.id));
    let new = new.id;
    let part = b.read(json!({"track": new}));
    assert_eq!(part["timing"]["averageDistanceMs"], 30, "{part}");
    assert_eq!(part["bars"][2]["chords"], "F#m7b5 on 1, B7 on 3");

    let text = b.done(
        "change_track",
        json!({"track": track, "name": "First take", "volume": 60}),
    );
    assert!(text.contains("renamed") && text.contains("60"), "{text}");
    assert_eq!(b.project().tracks[0].name, "First take");

    // Back, one step at a time, and no further than the player's own recording.
    for before in [&written, &changed, &tidied, &taken] {
        b.done("undo", json!({}));
        assert_eq!(b.project().tracks, before.tracks);
    }
    assert_eq!(b.studio().view().armed, Some(track));
    let (text, error) = b.call("undo", json!({}));
    assert!(error, "{text}");
    assert_eq!(b.project().tracks, taken.tracks);

    // The player's own button takes a whole call back as well.
    b.done("tidy_timing", json!({"grid": "eighth", "copy": true}));
    assert_eq!(b.project().tracks.len(), 2);
    b.studio().dispatch(Action::Undo);
    assert_eq!(b.project().tracks, taken.tracks);
}

#[test]
fn nobody_touches_the_notes_while_the_player_records() {
    let mut b = Bench::new("busy", true);
    b.introduce();
    b.studio().dispatch(Action::AddGroove {
        groove: rh_session::catalog().grooves[0].id.clone(),
        start: 0,
        bars: 1,
    });
    let track = b.project().tracks[1].id;
    let id = b.project().tracks[1].regions[0].notes[0].id;
    let calls = [
        (
            "tidy_timing",
            json!({"track": track, "grid": "eighth", "behind": 30}),
        ),
        (
            "change_notes",
            json!({"track": track, "notes": [{"id": id, "delete": true}]}),
        ),
        (
            "write_part",
            json!({"name": "Keys", "notes": [{"bar": 1, "beat": 1, "note": "C4"}]}),
        ),
        ("change_track", json!({"track": track, "mute": true})),
    ];
    b.studio().dispatch(Action::ToggleRecord);
    b.until("the recording", |b| b.studio().view().recording.is_some());
    let before = b.project();
    for (tool, args) in &calls {
        let (text, error) = b.call(tool, args.clone());
        assert!(error && text.contains("recording"), "{tool}: {text}");
    }
    assert_eq!(b.project(), before);
    // Reading does no harm.
    b.read(json!({ "track": track }));
    b.studio().dispatch(Action::ToggleRecord);
    b.until("the end", |b| {
        b.studio().status().state == TransportState::Stopped
            && b.studio().view().recording.is_none()
    });
    for (tool, args) in calls {
        b.done(tool, args);
    }

    // What cannot be done is explained, and changes nothing.
    let before = b.project();
    for (tool, args, words) in [
        ("read_notes", json!({"track": 999}), "get_studio"),
        (
            "tidy_timing",
            json!({"track": track, "grid": "eighth", "from": 900}),
            "no notes",
        ),
        (
            "change_notes",
            json!({"track": track, "notes": [{"id": 1, "velocity": 3}]}),
            "read_notes",
        ),
        (
            "write_part",
            json!({"name": "x", "mute": 999, "notes": [{"bar": 1, "beat": 1, "note": "C4"}]}),
            "no track 999",
        ),
        (
            "write_part",
            json!({"name": "x", "sound": "kazoo", "notes": [{"bar": 1, "beat": 1, "note": "C4"}]}),
            "list_sounds",
        ),
        (
            "change_track",
            json!({"track": track, "mute": true}),
            "changed nothing",
        ),
    ] {
        let (text, error) = b.call(tool, args);
        assert!(error && text.contains(words), "{tool}: {text}");
    }
    assert_eq!(b.project(), before);
}

/// The link program of another AI app, beside the one of the bench.
struct OtherApp {
    link: Child,
    to_link: Option<ChildStdin>,
    from_link: mpsc::Receiver<Value>,
}

impl OtherApp {
    fn new(b: &mut Bench, name: &str) -> Self {
        let (mut link, from_link) = start_link(Places::under(&b.folder).link_name);
        let mut app = Self {
            to_link: link.stdin.take(),
            link,
            from_link,
        };
        app.ask(
            b,
            "initialize",
            json!({
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": name, "version": "1"},
            }),
        );
        app
    }

    fn ask(&mut self, b: &mut Bench, method: &str, params: Value) -> Value {
        let input = self.to_link.as_mut().unwrap();
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        writeln!(input, "{message}").unwrap();
        input.flush().unwrap();
        let start = Instant::now();
        loop {
            if let Ok(answer) = self.from_link.try_recv() {
                return answer;
            }
            assert!(start.elapsed() < PATIENCE, "the other link said nothing");
            b.tick();
        }
    }

    /// Like [`Bench::call`].
    fn call(&mut self, b: &mut Bench, tool: &str, args: Value) -> (String, bool) {
        let answer = self.ask(b, "tools/call", json!({"name": tool, "arguments": args}));
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (text, result["isError"] == true)
    }
}

impl Drop for OtherApp {
    fn drop(&mut self) {
        self.to_link = None;
        let _ = self.link.kill();
        let _ = self.link.wait();
    }
}

#[test]
fn two_ai_apps_at_once_only_take_back_their_own() {
    let mut b = Bench::new("two", true);
    b.introduce();
    b.record_a_take();
    let taken = b.project();
    let mut other = OtherApp::new(&mut b, "cursor-vscode");
    b.done("tidy_timing", json!({"grid": "eighth"}));
    let tidied = b.project();
    let (text, error) = other.call(&mut b, "undo", json!({}));
    assert!(error && text.contains("Claude"), "{text}");
    assert_eq!(b.project(), tidied);

    let (text, error) = other.call(&mut b, "change_track", json!({"volume": 30}));
    assert!(!error, "{text}");
    let (text, error) = b.call("undo", json!({}));
    assert!(error && text.contains("Cursor"), "{text}");
    // One after the other, the latest first.
    let (text, error) = other.call(&mut b, "undo", json!({}));
    assert!(!error, "{text}");
    assert_eq!(b.project().tracks, tidied.tracks);
    b.done("undo", json!({}));
    assert_eq!(b.project().tracks, taken.tracks);

    // What one of them has read, the other does not know.
    let id = b.read(json!({}))["bars"][0]["notes"][0][0].clone();
    let args = json!({"notes": [{"id": id, "velocity": 40}]});
    let (text, error) = other.call(&mut b, "change_notes", args.clone());
    assert!(error && text.contains("read_notes"), "{text}");
    b.done("change_notes", args);
}

/// After Undo the notes of the next take get the ids of the last one. A model that still has the old ones in mind must
/// not change what it has never seen.
#[test]
fn ids_of_a_take_that_is_gone_do_not_touch_the_next_one() {
    let mut b = Bench::new("stale", true);
    b.introduce();
    b.record_a_take();
    let track = b.project().tracks[0].id;
    let id = b.read(json!({}))["bars"][0]["notes"][0][0].clone();
    b.studio().dispatch(Action::Undo);
    let (start, len) = (0, 4 * BEAT);
    b.studio().dispatch(Action::AddRegion { track, start, len });
    let region = b.project().tracks[0].regions[0].id;
    for i in 0..4 {
        let note = NewNote {
            start: i * BEAT + 50,
            len: 400,
            key: 72 + i as u8,
            vel: 90,
            string: 0,
        };
        b.studio().dispatch(Action::AddNote { region, note });
    }
    let new = b.project();
    let ids: Vec<NoteId> = new.tracks[0].regions[0]
        .notes
        .iter()
        .map(|n| n.id)
        .collect();
    let slip = json!({"notes": [{"id": ids[0], "note": "Bb2", "velocity": 40}]});
    assert!(
        id.as_u64().unwrap() <= u64::from(ids[3]),
        "the ids come again"
    );
    let (text, error) = b.call("change_notes", slip.clone());
    assert!(error && text.contains("read_notes"), "{text}");
    assert_eq!(b.project(), new);

    // Once it has read them, it can, also after its own changes. What the player moves meanwhile it has to read again.
    b.read(json!({}));
    b.done("tidy_timing", json!({"grid": "quarter"}));
    b.done("change_notes", slip.clone());
    b.done(
        "change_notes",
        json!({"notes": [{"id": ids[1], "bar": 1, "beat": 2.5}]}),
    );
    let mut moved = b.project().tracks[0].regions[0].notes[0].clone();
    moved.start += 200;
    let notes = vec![moved];
    b.studio().dispatch(Action::UpdateNotes { region, notes });
    let (text, error) = b.call("change_notes", slip);
    assert!(error && text.contains("read_notes"), "{text}");
    b.done(
        "change_notes",
        json!({"notes": [{"id": ids[1], "delete": true}]}),
    );
}

#[test]
fn too_much_at_once_is_explained_and_the_link_holds() {
    let mut b = Bench::new("much", true);
    b.introduce();
    let track = b.project().tracks[0].id;
    let before = b.project();
    for (many, words) in [(100_000, "smaller parts"), (1_001, "1 to 1000")] {
        let notes = vec![json!({"bar": 1, "beat": 1, "note": "C4"}); many];
        let (text, error) = b.call("write_part", json!({"name": "x", "notes": notes}));
        assert!(error && text.contains(words), "{text}");
    }
    assert_eq!(b.project(), before);
    // While another track plays solo, a new one is silent, which only the model can say.
    b.done("change_track", json!({"solo": true}));
    let note = json!({"bar": 1, "beat": 1, "note": "C4"});
    let text = b.done("write_part", json!({"name": "x", "notes": [note]}));
    assert!(
        text.starts_with("1 note is") && text.contains("solo"),
        "{text}"
    );
    let text = b.done(
        "write_part",
        json!({"name": "x", "notes": [note], "mute": track}),
    );
    assert!(
        !text.contains("solo"),
        "it takes the place of the solo track: {text}"
    );
}

// End-to-end check of MCP resources, local gear retrieval, tone matching, and sound profile import.
#[test]
fn retrieval_tools_derivation_import_and_resources_work_end_to_end() {
    let mut b = Bench::new("repro-mcp", true);
    b.introduce();

    // 1. Static MCP resources work directly in roadie-mcp (8 JSON + 3 MCP Apps HTML cards) and reject unknown URIs.
    let res_list = b.ask("resources/list", json!({}));
    let resources = res_list["result"]["resources"].as_array().unwrap();
    assert_eq!(resources.len(), 11, "{res_list}");
    for uri in [
        "roadie://encyclopedia",
        "roadie://encyclopedia/amps",
        "roadie://lock",
        "roadie://profiles/schema",
    ] {
        let got = b.ask("resources/read", json!({"uri": uri}));
        let text = got["result"]["contents"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).expect("valid JSON resource");
        assert!(parsed.is_object() || parsed.is_array(), "{uri}");
    }
    for uri in [
        "ui://roadie/amp-card",
        "ui://roadie/pedal-card",
        "ui://roadie/rig-card",
    ] {
        let got = b.ask("resources/read", json!({"uri": uri}));
        let content = &got["result"]["contents"][0];
        assert_eq!(content["mimeType"], "text/html;profile=mcp-app", "{uri}");
        assert!(
            content["text"].as_str().unwrap().contains("ui/initialize"),
            "{uri}"
        );
    }
    let missing = b.ask("resources/read", json!({"uri": "roadie://unknown"}));
    assert_eq!(missing["error"]["code"], -32002, "{missing}");

    // 2. `search_gear` finds encyclopedia entries, locked factory presets, and respects metric bounds.
    let amps: Value =
        serde_json::from_str(&b.done("search_gear", json!({"kind": "amp", "query": "tweed"})))
            .unwrap();
    assert_eq!(amps["results"][0]["id"], "tweed", "{amps}");

    let profiles: Value = serde_json::from_str(&b.done(
        "search_gear",
        json!({"kind": "profile", "minWarmth": 60, "maxBrightnessHz": 800, "limit": 5}),
    ))
    .unwrap();
    let profile_rows = profiles["results"].as_array().unwrap();
    assert!(!profile_rows.is_empty(), "{profiles}");
    for row in profile_rows {
        assert!(row["stats"]["warmth"].as_f64().unwrap() >= 60.0);
        assert!(row["metrics"]["brightnessHz"].as_f64().unwrap() <= 800.0);
    }

    // 3. `get_sound_profile` returns the locked derivation for an untouched factory preset and live-derives edits.
    let active_profile: Value =
        serde_json::from_str(&b.done("get_sound_profile", json!({}))).unwrap();
    assert_eq!(active_profile["format"], "roadie-derivation/v1");
    assert_eq!(active_profile["id"], b.sound().id);
    let factory_hash = active_profile["configHash"].as_str().unwrap().to_owned();
    assert!(factory_hash.starts_with("sha256:"));

    let by_id: Value =
        serde_json::from_str(&b.done("get_sound_profile", json!({"soundId": "copper-attic"})))
            .unwrap();
    assert_eq!(by_id["id"], "copper-attic");
    assert_eq!(by_id["stimulus"], "roadie-ref-v1");

    // 4. `match_tone` ranks top 3 factory presets and returns a concrete recommended rig.
    let matched: Value = serde_json::from_str(&b.done(
        "match_tone",
        json!({"brightnessHz": 650, "warmth": 80, "tags": ["blues", "warm"]}),
    ))
    .unwrap();
    assert_eq!(matched["presets"].as_array().unwrap().len(), 3, "{matched}");
    assert!(matched["recommendedRig"]["amp"].is_string());
    assert!(matched["recommendedRig"]["cab"].is_string());
    assert!(
        matched["recommendedRig"]["rationale"]
            .as_str()
            .unwrap()
            .len()
            > 10
    );

    // 5. `import_sound_profile` verifies, saves, equips, and reports drift on a valid derivation.
    let mut custom_derivation = by_id.clone();
    custom_derivation["source"] = json!({
        "label": "Studio Reference",
        "url": "https://example.com/tones/copper-attic"
    });
    let imported: Value = serde_json::from_str(&b.done(
        "import_sound_profile",
        json!({"profile": custom_derivation, "equip": true}),
    ))
    .unwrap();
    assert_eq!(imported["equipped"], true, "{imported}");
    assert_eq!(imported["drift"]["passed"], true, "{imported}");
    assert_eq!(
        imported["source"]["url"],
        "https://example.com/tones/copper-attic"
    );
    let saved_id = imported["saved"]["id"].as_str().unwrap().to_owned();
    assert!(saved_id.starts_with("my-"), "{saved_id}");
    assert_eq!(b.sound().id, saved_id);

    // Saved imported sound is now searchable as a `profile` in `search_gear` under `mySounds`.
    let own_search: Value =
        serde_json::from_str(&b.done("search_gear", json!({"kind": "profile", "id": saved_id})))
            .unwrap();
    assert_eq!(own_search["results"][0]["origin"], "mySounds");

    // 6. `import_sound_profile` rejects bad URLs, hash mismatches, and >512 KB payloads without mutating state.
    let rev_before = b.studio().view().revision;
    let own_before = b.studio().view().my_sounds.len();

    let mut bad_url = by_id.clone();
    bad_url["source"] = json!({"label": "Bad", "url": "javascript:alert(1)"});
    let (msg, err) = b.call("import_sound_profile", json!({"profile": bad_url}));
    assert!(err && msg.contains("http://"), "{msg}");

    let mut bad_hash = by_id.clone();
    bad_hash["configHash"] = json!(format!("sha256:{}", "f".repeat(64)));
    let (msg, err) = b.call("import_sound_profile", json!({"profile": bad_hash}));
    assert!(err && msg.contains("configHash"), "{msg}");

    let mut oversized = by_id;
    oversized["config"]["blurb"] = json!("a".repeat(600_000));
    let (msg, err) = b.call("import_sound_profile", json!({"profile": oversized}));
    assert!(err && msg.contains("exceeding"), "{msg}");

    assert_eq!(b.studio().view().revision, rev_before);
    assert_eq!(b.studio().view().my_sounds.len(), own_before);
}
