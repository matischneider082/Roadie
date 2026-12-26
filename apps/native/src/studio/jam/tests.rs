//! A studio with its engine, and guests that come in through real WebSockets on this computer.

use super::*;
use crate::{
    host::jam::{
        pages::Pages,
        tests::{setup, site},
    },
    studio::tests::Bench,
};
use rh_jam::{
    Clock, ClosedWhy, GuestMsg, Hello, Hidden, HostMsg, LinkReport, PlayedNote, Welcome, Why,
    PROTOCOL,
};
use serde_json::json;
use std::{
    io,
    net::{SocketAddr, TcpStream},
    path::PathBuf,
};
use tokio_tungstenite::tungstenite::{
    self, client::IntoClientRequest, http::HeaderValue, Message, WebSocket,
};

mod full;
mod served;

struct Band {
    bench: Bench,
    at: SocketAddr,
    secret: String,
}

struct Guest {
    socket: WebSocket<TcpStream>,
    inbox: Vec<HostMsg>,
    /// The connection is over.
    closed: bool,
    started: Instant,
}

impl Band {
    /// A studio with an open link.
    fn new(name: &str) -> Self {
        assert!(site().is_dir());
        let mut bench = Bench::new(&format!("jam-{name}"));
        bench.studio().jam.setup = Some(setup(&format!("band-{name}")));
        let mut band = Self {
            bench,
            at: SocketAddr::from(([127, 0, 0, 1], 0)),
            secret: String::new(),
        };
        band.open();
        band
    }

    /// Start a session and take note of its link.
    fn open(&mut self) -> Invitation {
        self.studio().start_session(LinkKind::SameWifi);
        self.bench.until("the link", |s| {
            matches!(s.jam().link(LinkKind::SameWifi), LinkState::On(_))
        });
        let LinkState::On(invitation) = self.studio().jam().link(LinkKind::SameWifi).clone() else {
            unreachable!()
        };
        let (origin, secret) = invitation.address.split_once("/#join=").unwrap();
        let secret = secret.split('&').next().unwrap();
        assert_eq!(secret.len(), 32);
        self.at = origin.strip_prefix("http://").unwrap().parse().unwrap();
        self.secret = secret.to_owned();
        invitation
    }

    fn studio(&mut self) -> &mut Studio {
        self.bench.studio()
    }

    fn connect(&self) -> Guest {
        self.greet(TcpStream::connect(self.at).unwrap())
    }

    /// Like another device in the same network. All of 127.* is this computer.
    fn connect_from(&self, address: [u8; 4]) -> Guest {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        let connecting = async {
            let socket = tokio::net::TcpSocket::new_v4()?;
            socket.bind((address, 0).into())?;
            socket.connect(self.at).await?.into_std()
        };
        let runtime = runtime.enable_all().build().unwrap();
        let stream = runtime.block_on(connecting).unwrap();
        stream.set_nonblocking(false).unwrap();
        self.greet(stream)
    }

    fn greet(&self, stream: TcpStream) -> Guest {
        let mut request = format!("ws://{}/jam", self.at)
            .into_client_request()
            .unwrap();
        let origin = HeaderValue::from_str(&format!("http://{}", self.at)).unwrap();
        request.headers_mut().insert("Origin", origin);
        stream.set_nodelay(true).unwrap();
        let (mut socket, _) = tungstenite::client(request, stream).unwrap();
        socket.get_mut().set_nonblocking(true).unwrap();
        Guest {
            socket,
            inbox: vec![],
            closed: false,
            started: Instant::now(),
        }
    }

    fn hello(&self, name: &str) -> Hello {
        Hello {
            protocol: PROTOCOL,
            secret: Hidden(self.secret.clone()),
            name: name.into(),
            sound: None,
            app: "test".into(),
            makes_sound: true,
            ticket: None,
            controller: false,
        }
    }

    fn knock(&self, name: &str) -> Guest {
        let mut guest = self.connect();
        guest.say(&GuestMsg::Hello(self.hello(name)));
        guest
    }

    /// Come in and get everything that belongs to it.
    fn join(&mut self, name: &str) -> (Guest, Welcome) {
        let mut guest = self.knock(name);
        self.until("the knock", &mut [&mut guest], |s, _| {
            !s.jam().waiting().is_empty()
        });
        let knock = self.studio().jam().waiting()[0].id;
        self.studio().let_in(knock);
        let welcome = self.welcome(&mut guest);
        let you = welcome.you;
        self.until("their track", &mut [&mut guest], |s, _| {
            s.jam().player(you).is_some_and(|p| p.track.is_some())
        });
        (guest, welcome)
    }

    fn welcome(&mut self, guest: &mut Guest) -> Welcome {
        self.until("the welcome", &mut [guest], |_, g| {
            g[0].find(|m| matches!(m, HostMsg::Welcome(_)).then_some(()))
                .is_some()
        });
        guest
            .find(|m| match m {
                HostMsg::Welcome(welcome) => Some((**welcome).clone()),
                _ => None,
            })
            .unwrap()
    }

    /// Let time pass for everybody until something is true.
    fn until(
        &mut self,
        what: &str,
        guests: &mut [&mut Guest],
        done: impl Fn(&Studio, &[&mut Guest]) -> bool,
    ) {
        let start = Instant::now();
        loop {
            self.bench.run(1);
            guests.iter_mut().for_each(|g| g.listen());
            if done(self.bench.studio(), guests) {
                return;
            }
            let heard: Vec<_> = guests.iter().map(|g| &g.inbox).collect();
            let waited = start.elapsed();
            assert!(
                waited < Duration::from_secs(15),
                "waited too long for {what}: {heard:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn pass(&mut self, time: Duration, guests: &mut [&mut Guest]) {
        let start = Instant::now();
        self.until("time to pass", guests, |_, _| start.elapsed() >= time);
    }

    fn track(&mut self, name: &str) -> Option<Track> {
        let tracks = &self.studio().view().project.tracks;
        tracks.iter().find(|t| t.name == name).cloned()
    }
}

impl Guest {
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    fn say(&mut self, message: &GuestMsg) {
        self.shout(serde_json::to_string(message).unwrap());
    }

    fn shout(&mut self, text: impl Into<String>) {
        self.send(Message::text(text.into()));
    }

    /// Goes on until everything is sent or the connection is over.
    fn send(&mut self, message: Message) {
        let mut result = self.socket.send(message);
        let start = Instant::now();
        while let Err(tungstenite::Error::Io(e)) = &result {
            if e.kind() != io::ErrorKind::WouldBlock || start.elapsed() > Duration::from_secs(5) {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
            result = self.socket.flush();
        }
        self.closed |= result.is_err();
    }

    fn listen(&mut self) {
        while !self.closed {
            match self.socket.read() {
                Ok(Message::Text(text)) => {
                    let message = serde_json::from_str(&text).expect("a message we know");
                    self.inbox.push(message);
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(_) => self.closed = true,
            }
        }
    }

    fn find<T>(&self, wanted: impl Fn(&HostMsg) -> Option<T>) -> Option<T> {
        self.inbox.iter().find_map(wanted)
    }

    fn closed_because(&self) -> Option<ClosedWhy> {
        self.find(|m| match m {
            HostMsg::Closed(closed) => Some(closed.why),
            _ => None,
        })
    }

    /// Everything others played, in order.
    fn heard(&self) -> Vec<(PlayerId, TrackId, PlayedNote)> {
        let notes = self.inbox.iter().filter_map(|m| match m {
            HostMsg::Notes {
                player,
                track,
                notes,
                ..
            } => Some(notes.iter().map(|n| (*player, *track, *n))),
            _ => None,
        });
        notes.flatten().collect()
    }

    fn answer(&self, wish: u32) -> Option<Option<Why>> {
        self.find(|m| match m {
            HostMsg::Answer { id, refused } if *id == wish => Some(refused.as_ref().map(|r| r.why)),
            _ => None,
        })
    }
}

fn on(note: u32, key: u8) -> PerfEvent {
    let (vel, string) = (100, 0);
    PerfEvent::On {
        note,
        key,
        vel,
        string,
    }
}

fn played(track: TrackId, tick: f64, ev: PerfEvent) -> GuestMsg {
    let notes = vec![PlayedNote { tick, ev }];
    let run = None;
    GuestMsg::Notes { track, notes, run }
}

fn is_listening(at: SocketAddr) -> bool {
    TcpStream::connect_timeout(&at, Duration::from_millis(500)).is_ok()
}

#[test]
fn a_guest_comes_in_with_a_yes_and_gets_their_own_track() {
    let mut band = Band::new("join");
    let armed = band.studio().view().armed;
    let sound = band.studio().catalog().patches[3].clone();
    let mut ana = band.connect();
    let mut hello = band.hello("  Ana\u{202e}\n ");
    hello.sound = Some(sound.id.clone());
    ana.say(&GuestMsg::Hello(hello));
    band.until("the knock", &mut [&mut ana], |s, g| {
        !s.jam().waiting().is_empty() && !g[0].inbox.is_empty()
    });
    let waiting = band.studio().jam().waiting();
    assert_eq!((waiting.len(), waiting[0].name.as_str()), (1, "Ana"));
    assert!(matches!(ana.inbox[0], HostMsg::Waiting { .. }));
    assert_eq!(band.studio().jam().people(), 1);
    band.pass(Duration::from_millis(100), &mut [&mut ana]);
    assert_eq!(ana.inbox.len(), 1, "nothing about the song before the yes");
    assert!(band.track("Ana").is_none());

    let knock = band.studio().jam().waiting()[0].id;
    band.studio().let_in(knock);
    let welcome = band.welcome(&mut ana);
    let project = &band.studio().view().project;
    assert_eq!(welcome.project["name"], project.name);
    band.until("the track", &mut [&mut ana], |s, _| {
        s.jam().players().iter().any(|p| p.track.is_some())
    });
    let track = band.track("Ana").expect("a track with their name");
    assert_eq!(track.patch.id, sound.id);
    let studio = band.studio();
    assert_eq!(studio.view().armed, armed, "the guitar stays the host's");
    assert_eq!(studio.jam().people(), 2);
    assert!(studio.jam().waiting().is_empty());
    let player = studio.jam().player_on(track.id).unwrap().clone();
    assert_eq!((player.name.as_str(), player.id), ("Ana", welcome.you));
    assert_eq!(
        (player.sound, player.rights),
        (track.patch.name, Rights::Play)
    );

    // And the guest has heard of it too.
    band.until("the news", &mut [&mut ana], |_, g| {
        let has_track = |m: &HostMsg| match m {
            HostMsg::Players { players, .. } => players
                .iter()
                .find(|p| p.track == Some(track.id))
                .map(|_| ()),
            _ => None,
        };
        g[0].find(has_track).is_some()
    });
}

#[test]
fn a_guest_who_is_turned_away_gets_nothing() {
    let mut band = Band::new("refusal");
    let revision = band.studio().view().revision;
    let mut bo = band.knock("Bo");
    band.until("the knock", &mut [&mut bo], |s, _| {
        !s.jam().waiting().is_empty()
    });
    let knock = band.studio().jam().waiting()[0].id;
    band.studio().turn_away(knock);
    band.until("the goodbye", &mut [&mut bo], |_, g| g[0].closed);
    assert_eq!(bo.closed_because(), Some(ClosedWhy::NotNow));
    assert!(bo
        .find(|m| matches!(m, HostMsg::Welcome(_)).then_some(()))
        .is_none());
    assert_eq!(band.studio().view().revision, revision);

    // Somebody who does not wait for the answer leaves nothing behind.
    let cy = band.knock("Cy");
    band.until("the knock", &mut [], |s, _| !s.jam().waiting().is_empty());
    drop(cy);
    band.until("them to be gone", &mut [], |s, _| {
        s.jam().waiting().is_empty()
    });
}

#[test]
fn wishes_go_through_the_hosts_session_with_the_rights_they_have() {
    let mut band = Band::new("rights");
    let (mut ana, welcome) = band.join("Ana");
    let own = band.track("Ana").unwrap().id;
    let hosts = band.studio().view().armed.unwrap();
    let wish = |id, action| GuestMsg::Wish { id, action };
    let macro_on = |track| Action::SetMacro {
        track,
        index: 1,
        value: 0.75,
    };
    let answered = |band: &mut Band, ana: &mut Guest, id: u32| {
        band.until("an answer", &mut [ana], |_, g| g[0].answer(id).is_some());
        ana.answer(id).unwrap()
    };

    ana.say(&wish(1, macro_on(own)));
    assert_eq!(answered(&mut band, &mut ana, 1), None, "their own track");
    assert_eq!(band.track("Ana").unwrap().patch.macros[1], 0.75);
    let label = band.studio().view().undo_label.clone();
    assert!(label.starts_with("Ana: "), "{label}");
    assert_eq!(
        band.studio().jam().last_deed().unwrap().text,
        "Ana changed the sound"
    );

    let sound = band
        .studio()
        .jam()
        .player(welcome.you)
        .unwrap()
        .sound
        .clone();
    ana.say(&wish(
        5,
        Action::StepPreset {
            track: own,
            offset: 1,
        },
    ));
    assert_eq!(answered(&mut band, &mut ana, 5), None);
    band.pass(Duration::from_millis(20), &mut [&mut ana]);
    let now = band
        .studio()
        .jam()
        .player(welcome.you)
        .unwrap()
        .sound
        .clone();
    assert_ne!(now, sound, "the list shows the sound they play");
    assert_eq!(now, band.track("Ana").unwrap().patch.name);

    ana.say(&wish(2, macro_on(hosts)));
    assert_eq!(answered(&mut band, &mut ana, 2), Some(Why::NotYours));
    ana.say(&wish(3, Action::SetTempo { bpm: 77.0 }));
    assert_eq!(answered(&mut band, &mut ana, 3), Some(Why::ChangesTheSong));
    ana.say(&wish(4, Action::PlayStop));
    assert_eq!(answered(&mut band, &mut ana, 4), Some(Why::Transport));

    // Never, whatever they may do.
    band.studio().set_player_rights(welcome.you, Rights::Change);
    band.studio().let_everyone_start(true);
    for (id, action) in [
        (
            10,
            Action::NewProject {
                template: Template::Empty,
            },
        ),
        (11, Action::LoadProject { json: "{}".into() }),
        (
            12,
            Action::SetInput {
                config: InputConfig::default(),
            },
        ),
        (13, Action::ImportSounds { json: "[]".into() }),
        (14, Action::ArmTrack { track: own }),
        (15, Action::SetTuner { open: true }),
    ] {
        ana.say(&wish(id, action));
        assert_eq!(
            answered(&mut band, &mut ana, id),
            Some(Why::HostOnly),
            "{id}"
        );
    }
    ana.say(&wish(20, Action::SetTempo { bpm: 77.0 }));
    assert_eq!(answered(&mut band, &mut ana, 20), None);
    assert_eq!(band.studio().view().project.tempo, 77.0);
    assert_eq!(band.studio().view().undo_label, "Ana: change tempo");
    let preset = band.studio().catalog().patches[0].id.clone();
    ana.say(&wish(21, Action::AddTrack { preset }));
    assert_eq!(answered(&mut band, &mut ana, 21), None);
    assert_eq!(
        band.studio().view().armed,
        Some(hosts),
        "the guitar is still the host's"
    );
    ana.say(&wish(22, Action::PlayStop));
    assert_eq!(answered(&mut band, &mut ana, 22), None);
    band.until("the song to start", &mut [&mut ana], |s, _| {
        s.status().state == TransportState::Playing
    });
    let started = |m: &HostMsg| match m {
        HostMsg::Transport { transport } => transport.rolling().then_some(()),
        _ => None,
    };
    band.until("word of it", &mut [&mut ana], |_, g| {
        g[0].find(started).is_some()
    });

    band.studio().mute_player(welcome.you, true);
    ana.say(&wish(30, Action::SetTempo { bpm: 99.0 }));
    assert_eq!(answered(&mut band, &mut ana, 30), Some(Why::Muted));
}

/// Two people's edits stay apart, and Undo names whose it takes back.
#[test]
fn undo_knows_whose_step_it_is() {
    let mut band = Band::new("undo");
    let (mut ana, welcome) = band.join("Ana");
    band.studio().set_player_rights(welcome.you, Rights::Change);
    let mut tempo = |band: &mut Band, id: u32, bpm: f32| {
        ana.say(&GuestMsg::Wish {
            id,
            action: Action::SetTempo { bpm },
        });
        band.until("an answer", &mut [&mut ana], |_, g| {
            g[0].answer(id).is_some()
        });
    };
    band.studio().dispatch(Action::SetTempo { bpm: 90.0 });
    assert_eq!(band.studio().view().undo_label, "Change tempo");
    tempo(&mut band, 1, 100.0);
    tempo(&mut band, 2, 110.0);
    assert_eq!(band.studio().view().undo_label, "Ana: change tempo");
    band.studio().dispatch(Action::SetTempo { bpm: 120.0 });
    assert_eq!(band.studio().view().undo_label, "Change tempo");
    band.studio().dispatch(Action::Undo);
    assert_eq!(band.studio().view().project.tempo, 110.0);
    band.studio().dispatch(Action::Undo);
    let tempo = band.studio().view().project.tempo;
    assert_eq!(
        tempo, 90.0,
        "one drag of Ana's, and not together with the host's"
    );
}

/// Ana's track did not exist before she came. All the same, the host can take back what was done before that,
/// and she plays on.
#[test]
fn undo_goes_back_to_before_a_guest_came_in_and_keeps_their_track() {
    let mut band = Band::new("undo-track");
    let tempo = band.studio().view().project.tempo;
    band.studio().dispatch(Action::SetTempo { bpm: 90.0 });
    let (mut ana, welcome) = band.join("Ana");
    let track = band.track("Ana").unwrap().id;
    assert_eq!(band.studio().view().undo_label, "Change tempo");
    while band.studio().take_notice().is_some() {}
    for _ in 0..6 {
        band.studio().dispatch(Action::Undo);
        band.pass(Duration::from_millis(5), &mut [&mut ana]);
    }
    assert_eq!(band.studio().view().project.tempo, tempo);
    assert_eq!(band.studio().take_notice(), None);
    assert_eq!(band.track("Ana").unwrap().id, track);
    let theirs = band.studio().jam().player(welcome.you).unwrap().track;
    assert_eq!(theirs, Some(track));
    ana.say(&played(track, 0.0, on(1, 60)));
    band.until("their sound", &mut [&mut ana], |s, _| {
        let mut tracks = s.status().tracks.iter();
        tracks.any(|t| t.id == track && t.peak > 1e-3)
    });
    band.studio().dispatch(Action::Redo);
    assert_eq!(band.studio().view().project.tempo, 90.0);
}

/// The host's window may be busy, or minimised. A guest's note does not wait for it.
#[test]
fn a_guests_note_reaches_the_hosts_engine_without_a_picture() {
    let mut band = Band::new("at-once");
    let (mut ana, _) = band.join("Ana");
    let track = band.track("Ana").unwrap().id;
    band.pass(Duration::from_millis(50), &mut [&mut ana]);
    let mut took = vec![];
    for note in 0..10 {
        // A moment of silence first.
        while band.bench.render(128).iter().any(|x| x.abs() > 1e-5) {}
        let start = Instant::now();
        ana.say(&played(track, 0.0, on(note, 60)));
        // Only the audio thread runs, never the interface.
        while !band.bench.render(48).iter().any(|x| x.abs() > 1e-4) {
            assert!(start.elapsed() < Duration::from_secs(5), "it got lost");
            std::thread::yield_now();
        }
        took.push(start.elapsed());
        ana.say(&played(track, 0.0, PerfEvent::Off { note }));
        std::thread::sleep(Duration::from_millis(5));
    }
    took.sort();
    println!(
        "from Ana to the engine: median {:?}, slowest {:?}",
        took[5], took[9]
    );
    // A quick one is enough to see that nobody waits for a picture. A busy computer makes the middle one late.
    assert!(took[1] < Duration::from_millis(12), "{took:?}");
}

/// Guests go by what people in the host's room hear, not by what the engine is making for a moment later.
#[test]
fn guests_are_told_where_the_song_is_heard() {
    let mut band = Band::new("heard");
    let (mut ana, _) = band.join("Ana");
    let latency = 120.0;
    band.studio().audio = AudioState::Running {
        device: "Slow speakers".into(),
        latency_ms: latency,
        underruns: 0,
    };
    let project = band.studio().view().project.clone();
    let tempo = project.tempo;
    ana.inbox.clear();
    band.studio().dispatch(Action::PlayStop);
    // One block has one timestamp. A busy runner may pause us between any two
    // blocks, so counting blocks is not a reliable measure of wall time.
    band.bench.render(960);
    let rendered = band.studio().with_host(|_, now| now).unwrap();
    band.studio().tick();
    let made = band.studio().status().tick;
    let start = Instant::now();
    let told = loop {
        band.studio().tick();
        ana.listen();
        if let Some(transport) = ana.find(|m| match m {
            HostMsg::Transport { transport } if transport.rolling() => Some(*transport),
            _ => None,
        }) {
            break transport;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "no transport");
        std::thread::sleep(Duration::from_millis(2));
    };
    // The host advances the playhead if the UI wakes up late. Subtract that
    // advance from the elapsed time to recover the speaker delay.
    let advanced = ticks_to_secs(told.tick - made, tempo) * 1000.0;
    let behind = (told.at - rendered - advanced) as f32;
    assert!(
        (behind - latency).abs() < 35.0,
        "{behind} ms behind the engine"
    );
}

#[test]
fn the_song_goes_on_between_two_looks_at_it() {
    let cycle = Cycle {
        on: true,
        start: 1920,
        end: 3840,
    };
    let project = Project {
        cycle,
        tempo: 120.0,
        ..rh_session::Session::new().view().project.clone()
    };
    let at = |state, tick, ms| {
        let status = EngineStatus {
            state,
            tick,
            ..EngineStatus::default()
        };
        further_on(&project, &status, Duration::from_millis(ms)).round()
    };
    use TransportState::*;
    // 120 beats a minute are 0.96 ticks a millisecond, or whatever a beat has.
    let ticks = |ms: f64| secs_to_ticks(ms / 1000.0, 120.0);
    assert_eq!(at(Playing, 2000.0, 100), (2000.0 + ticks(100.0)).round());
    assert_eq!(at(Recording, 3830.0, 100), (1910.0 + ticks(100.0)).round());
    assert_eq!(at(Stopped, 2000.0, 100), 2000.0);
    assert_eq!(at(CountIn, 2000.0, 100), 2000.0);
    let behind = 5000.0;
    assert_eq!(at(Playing, behind, 100), (behind + ticks(100.0)).round());
}

#[test]
fn notes_reach_the_other_guests_at_once_and_where_they_were_played() {
    let mut band = Band::new("notes");
    let (mut ana, _) = band.join("Ana");
    let (mut bo, _) = band.join("Bo");
    let track = band.track("Ana").unwrap().id;
    band.studio().dispatch(Action::PlayStop);
    band.until("the song to start", &mut [&mut ana, &mut bo], |s, _| {
        s.status().tick > 0.0
    });

    let mut took = vec![];
    for i in 0..20u32 {
        let tick = band.studio().status().tick;
        let start = Instant::now();
        ana.say(&played(track, tick, on(i, 60)));
        // Without a single frame of the interface: Bo does not wait for the host's screen.
        while bo.heard().len() <= i as usize {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "note {i} got lost"
            );
            bo.listen();
            std::hint::spin_loop();
        }
        took.push(start.elapsed());
        let (player, on_track, note) = bo.heard()[i as usize];
        assert_eq!((player, on_track, note.ev), (2, track, on(i, 60)));
        assert!(
            (note.tick - tick).abs() < 0.001,
            "{} is not {tick}",
            note.tick
        );
        band.pass(Duration::from_millis(20), &mut [&mut ana, &mut bo]);
    }
    took.sort();
    println!(
        "from Ana to Bo: median {:?}, slowest {:?}",
        took[10], took[19]
    );
    assert!(took[3] < Duration::from_millis(10), "{took:?}");
    assert!(ana.heard().is_empty(), "nobody gets their own notes back");

    // The host plays on the screen; both hear it on the host's track.
    let armed = band.studio().view().armed.unwrap();
    band.studio().touch_on(7, 64, 90, 0);
    band.until("the host's note", &mut [&mut ana, &mut bo], |_, g| {
        g.iter().all(|g| {
            let heard = g.heard();
            heard.iter().any(|(p, t, n)| {
                *p == HOST && *t == armed && matches!(n.ev, PerfEvent::On { key: 64, .. })
            })
        })
    });

    // Playing on somebody else's track is not heard.
    let before = bo.heard().len();
    ana.say(&played(armed, 0.0, on(99, 72)));
    band.pass(Duration::from_millis(100), &mut [&mut ana, &mut bo]);
    assert_eq!(bo.heard().len(), before);
}

#[test]
fn a_guest_is_heard_and_recorded_on_the_hosts_computer() {
    let mut band = Band::new("record");
    let (mut ana, _) = band.join("Ana");
    let track = band.track("Ana").unwrap().id;
    let off = |note| PerfEvent::Off { note };
    let sounds = |s: &Studio| {
        s.status()
            .tracks
            .iter()
            .any(|t| t.id == track && t.peak > 1e-3)
    };
    ana.say(&played(track, 0.0, on(1, 60)));
    band.until("their sound", &mut [&mut ana], |s, _| sounds(s));
    ana.say(&played(track, 0.0, off(1)));

    let mut metronome = band.studio().view().project.metronome;
    metronome.count_in_bars = 0;
    band.studio().dispatch(Action::SetMetronome { metronome });
    band.studio().dispatch(Action::ToggleRecord);
    band.until("the recording", &mut [&mut ana], |s, _| {
        s.status().state == TransportState::Recording && s.status().tick > 700.0
    });
    let tick = band.studio().status().tick.round();
    ana.say(&played(track, tick, on(2, 67)));
    band.pass(Duration::from_millis(150), &mut [&mut ana]);
    let end = band.studio().status().tick.round();
    ana.say(&played(track, end, off(2)));
    band.pass(Duration::from_millis(50), &mut [&mut ana]);
    band.studio().dispatch(Action::ToggleRecord);
    band.until("the notes", &mut [&mut ana], |s, _| {
        let track = s.view().project.tracks.iter().find(|t| t.id == track);
        track.is_some_and(|t| t.regions.iter().any(|r| !r.notes.is_empty()))
    });
    let region = band.track("Ana").unwrap().regions[0].clone();
    assert_eq!(region.notes.len(), 1, "{region:?}");
    let note = &region.notes[0];
    let start = (region.start + note.start) as f64;
    assert_eq!(note.key, 67);
    assert!(
        (start - tick).abs() <= 1.0,
        "recorded at {start}, played at {tick}"
    );
    assert!(
        (note.len as f64 - (end - tick)).abs() <= 2.0,
        "{note:?}, let go of at {end}"
    );
}

#[test]
fn clocks_agree_and_the_delay_is_shown() {
    let mut band = Band::new("clock");
    let (mut ana, welcome) = band.join("Ana");
    let mut clock = Clock::new();
    let mut done = 0;
    for n in 0..12 {
        let t0 = ana.now();
        let link = clock.delay_ms().map(|delay| LinkReport {
            delay_ms: delay as f32,
            jitter_ms: 0.0,
        });
        ana.say(&GuestMsg::Ping { n, t0, link });
        band.until("a pong", &mut [&mut ana], |_, g| {
            g[0].find(|m| matches!(m, HostMsg::Pong { n: m, .. } if *m == n).then_some(()))
                .is_some()
        });
        let t3 = ana.now();
        let (t1, t2) = ana
            .find(|m| match m {
                HostMsg::Pong { n: m, t1, t2, .. } if *m == n => Some((*t1, *t2)),
                _ => None,
            })
            .unwrap();
        assert!(t2 >= t1);
        done += usize::from(clock.sample(t0, t1, t2, t3));
    }
    assert!(done > 6);
    band.until("the quality", &mut [&mut ana], |s, _| {
        s.jam()
            .player(welcome.you)
            .is_some_and(|p| p.quality == LinkQuality::Good)
    });
    assert!(
        band.studio()
            .jam()
            .player(welcome.you)
            .unwrap()
            .delay_ms
            .unwrap()
            < 30
    );
}

#[test]
fn a_lost_guest_comes_back_to_their_track_without_asking() {
    let mut band = Band::new("back");
    let (ana, welcome) = band.join("Ana");
    let tracks = band.studio().view().project.tracks.len();
    let track = band.track("Ana").unwrap().id;
    drop(ana);
    band.until("them to be away", &mut [], |s, _| s.jam().people() == 1);
    assert_eq!(band.studio().jam().players()[0].quality, LinkQuality::Away);

    let mut ana = band.connect();
    let mut hello = band.hello("Ana");
    // The link itself is not needed any more.
    (hello.secret, hello.ticket) = (Hidden(String::new()), Some(welcome.ticket.clone()));
    ana.say(&GuestMsg::Hello(hello));
    let again = band.welcome(&mut ana);
    assert_eq!(again.you, welcome.you);
    band.until("them to be back", &mut [&mut ana], |s, _| {
        s.jam().people() == 2
    });
    assert!(band.studio().jam().waiting().is_empty());
    assert_eq!(band.studio().jam().players()[0].track, Some(track));
    assert_eq!(band.studio().view().project.tracks.len(), tracks);

    // After being removed the ticket is worth nothing.
    band.studio().remove_player(welcome.you);
    band.until("the goodbye", &mut [&mut ana], |_, g| g[0].closed);
    assert_eq!(ana.closed_because(), Some(ClosedWhy::Removed));
    band.until("the empty list", &mut [], |s, _| {
        s.jam().players().is_empty()
    });
    assert!(band.track("Ana").is_some(), "what they played stays");
    let mut ana = band.connect();
    let mut hello = band.hello("Ana");
    (hello.secret, hello.ticket) = (Hidden(String::new()), Some(welcome.ticket));
    ana.say(&GuestMsg::Hello(hello));
    band.until("a refusal", &mut [&mut ana], |_, g| g[0].closed);
    assert_eq!(ana.closed_because(), Some(ClosedWhy::WrongLink));
}

/// On the "Same Wi-Fi" link anybody in the network can read a ticket on its way.
#[test]
#[cfg_attr(target_os = "macos", ignore = "it has only one address for itself")]
fn a_ticket_from_another_device_lets_nobody_in() {
    let mut band = Band::new("overheard");
    let (mut ana, welcome) = band.join("Ana");
    let mut hello = band.hello("Ana");
    (hello.secret, hello.ticket) = (Hidden(String::new()), Some(welcome.ticket));
    let mut other = band.connect_from([127, 0, 0, 2]);
    other.say(&GuestMsg::Hello(hello.clone()));
    band.until("the question", &mut [&mut ana, &mut other], |_, g| {
        !g[1].inbox.is_empty()
    });
    band.pass(Duration::from_millis(100), &mut [&mut ana, &mut other]);
    assert!(matches!(other.inbox[..], [HostMsg::Waiting { .. }]));
    assert_eq!(band.studio().jam().waiting().len(), 1);
    assert!(!ana.closed && ana.closed_because().is_none());

    // Hers still brings her back unasked.
    drop(ana);
    let mut ana = band.connect();
    ana.say(&GuestMsg::Hello(hello));
    assert_eq!(band.welcome(&mut ana).you, welcome.you);
}

/// Another evening, the same people and the same song.
#[test]
fn whoever_comes_again_gets_the_track_they_had() {
    let mut band = Band::new("again");
    let (ana, _) = band.join("Ana");
    let track = band.track("Ana").unwrap().id;
    let tracks = band.studio().view().project.tracks.len();
    drop(ana);
    let hosts = band.studio().view().armed.unwrap();
    let name = "Bass".to_owned();
    band.studio()
        .dispatch(Action::RenameTrack { track: hosts, name });
    band.studio().end_session();
    band.open();

    let (_ana, _) = band.join("Ana");
    assert_eq!(band.studio().jam().players()[0].track, Some(track));
    assert_eq!(band.studio().view().project.tracks.len(), tracks);
    // A name does not open somebody else's track.
    let (_eve, _) = band.join("Bass");
    let given = band.studio().jam().players()[1].track.unwrap();
    assert!(given != hosts && given != track);
}

/// Leaving on purpose and coming again: one person, one track, one place.
#[test]
fn whoever_leaves_and_comes_again_is_there_once() {
    let mut band = Band::new("leaves");
    let (mut ana, first) = band.join("Ana");
    let track = band.track("Ana").unwrap().id;
    let tracks = band.studio().view().project.tracks.len();
    ana.say(&GuestMsg::Leave);
    band.until("the goodbye", &mut [&mut ana], |s, _| {
        s.jam().players().is_empty()
    });
    assert_eq!(band.studio().jam().people(), 1);
    assert!(band.track("Ana").is_some(), "what they played stays");
    let (_ana, again) = band.join("Ana");
    let studio = band.studio();
    assert_eq!(studio.jam().players().len(), 1);
    let player = studio.jam().player(again.you).unwrap();
    assert_eq!((player.name.as_str(), player.track), ("Ana", Some(track)));
    assert_eq!(studio.view().project.tracks.len(), tracks);
    assert_eq!(first.you, again.you, "the same colour as before");
}

/// Eight are in, and the ninth is let in by somebody who has not seen that yet.
#[test]
fn whoever_does_not_fit_in_goes_on_waiting() {
    let mut band = Band::new("full");
    let mut late = band.knock("Late");
    band.until("the knock", &mut [&mut late], |s, _| {
        !s.jam().waiting().is_empty()
    });
    let knock = band.studio().jam().waiting()[0].id;
    let mut guests = vec![];
    for i in 0..7 {
        let mut guest = band.knock(&format!("Guest {i}"));
        band.until("the knock", &mut [&mut guest], |s, _| {
            s.jam().waiting().len() == 2
        });
        let next = band.studio().jam().waiting()[1].id;
        band.studio().let_in(next);
        band.welcome(&mut guest);
        guests.push(guest);
    }
    while band.studio().take_notice().is_some() {}
    band.studio().let_in(knock);
    let notice = band.studio().take_notice();
    assert!(notice.is_some_and(|n| n.contains("full")));
    assert_eq!(band.studio().jam().waiting().len(), 1, "still at the door");
    // Somebody goes, and there is room.
    let someone = band.studio().jam().players()[0].id;
    band.studio().remove_player(someone);
    band.studio().let_in(knock);
    assert!(band.studio().jam().waiting().is_empty());
    band.welcome(&mut late);
}

#[test]
fn the_link_says_who_invites() {
    let mut band = Band::new("from");
    let LinkState::On(plain) = band.studio().jam().link(LinkKind::SameWifi).clone() else {
        unreachable!()
    };
    assert!(!plain.address.contains("from="), "nobody has said a name");
    band.studio().end_session();
    band.studio().set_host_name("Zoë & Søn");
    let named = band.open();
    assert!(named.address.ends_with("&from=Zo%C3%AB%20%26%20S%C3%B8n"));
    assert!(!named.label.contains("Zo"));
    // Anybody can still come in through it.
    let (_ben, welcome) = band.join("Ben");
    assert_eq!(welcome.players[0].name, "Zoë & Søn");
}

/// The longest names make a larger code. It still has to fit a phone's camera from an arm's length away.
#[test]
fn a_code_with_a_long_name_can_still_be_read() {
    let origin = "https://wanted-carefully-orchestra-lantern.trycloudflare.com";
    let side = |name: &str| {
        let link = Invitation::new(origin, &"5".repeat(32));
        link.from(name).code.side
    };
    assert!(side("Sam") <= 45);
    assert!(side("Maximiliana from upstairs") <= 49);
    assert!(
        side(&"\u{97f3}".repeat(40)) <= 77,
        "24 letters of three bytes each"
    );
}

#[test]
fn a_new_song_gives_everybody_a_new_track() {
    let mut band = Band::new("new-song");
    let (mut ana, welcome) = band.join("Ana");
    band.studio().new_song(Template::SlowSoul);
    band.until("a new track", &mut [&mut ana], |s, _| {
        let tracks = &s.view().project.tracks;
        let theirs = s.jam().player(welcome.you).and_then(|p| p.track);
        tracks
            .iter()
            .any(|t| Some(t.id) == theirs && t.name == "Ana")
    });
    let mut copy = serde_json::json!({ "project": welcome.project, "view": welcome.view });
    band.pass(Duration::from_millis(200), &mut [&mut ana]);
    for message in &ana.inbox {
        if let HostMsg::Change(change) = message {
            assert!(
                rh_jam::delta::apply(&mut copy, &change.edits).is_ok(),
                "{change:?}"
            );
        }
    }
    let theirs: Project = serde_json::from_value(copy["project"].clone()).unwrap();
    assert_eq!(
        &theirs,
        &band.studio().view().project,
        "the copy is the song"
    );
}

#[test]
fn hostile_guests_achieve_nothing() {
    let mut band = Band::new("hostile");
    let revision = band.studio().view().revision;

    // Too large for anybody, and for somebody who has not been let in.
    for size in [5_000, 300_000, 3_000_000] {
        let mut loud = band.connect();
        loud.shout("x".repeat(size));
        band.until("them to be cut off", &mut [&mut loud], |_, g| g[0].closed);
        assert!(loud.inbox.is_empty(), "{size}");
    }
    for nonsense in [
        Message::binary(vec![1, 2, 3]),
        Message::text(""),
        Message::text("[]"),
        Message::text("{\"type\":\"hello\"}"),
        Message::text("[".repeat(4000)),
        Message::text(serde_json::to_string(&GuestMsg::Leave).unwrap()),
    ] {
        let mut odd = band.connect();
        odd.send(nonsense);
        band.until("them to be cut off", &mut [&mut odd], |_, g| g[0].closed);
    }
    assert_eq!(band.studio().view().revision, revision);
    assert!(band.studio().jam().waiting().is_empty());
    assert!(band.studio().jam().is_live());

    // One who has been let in, and then says whatever comes to mind.
    let (mut eve, _) = band.join("Eve");
    let own = band.track("Eve").unwrap().id;
    let tracks = band.studio().view().project.tracks.len();
    for text in [
        format!(
            "{{\"type\":\"notes\",\"track\":{own},\"notes\":[{{\"tick\":1e999,\"ev\":{{\"type\":\"off\",\"note\":1}}}}]}}"
        ),
        format!(
            "{{\"type\":\"notes\",\"track\":{own},\"notes\":[{{\"tick\":-1e14,\"ev\":{{\"type\":\"bend\",\"note\":1,\"semis\":1e14}}}}]}}"
        ),
        "{\"type\":\"wish\",\"id\":1,\"action\":{\"type\":\"deleteEverything\"}}".into(),
        "{\"type\":\"wish\",\"id\":-1}".into(),
        "null".into(),
    ] {
        eve.shout(text);
    }
    band.pass(Duration::from_millis(100), &mut [&mut eve]);
    for i in 0..20_000 {
        eve.say(&played(own, 0.0, on(i, 60)));
        if eve.closed {
            break;
        }
    }
    band.until("them to be cut off", &mut [&mut eve], |_, g| g[0].closed);
    assert_eq!(band.studio().view().project.tracks.len(), tracks);

    // And everybody else still gets in.
    let (_ana, welcome) = band.join("Ana");
    assert!(welcome.players.len() >= 2);
}

#[test]
fn guessing_the_secret_is_slow_and_soon_pointless() {
    let mut band = Band::new("guess");
    let start = Instant::now();
    let mut guests: Vec<Guest> = (0..14)
        .map(|i| {
            let mut guest = band.connect();
            let mut hello = band.hello("Mallory");
            hello.secret = Hidden(format!("{i:032x}"));
            guest.say(&GuestMsg::Hello(hello));
            guest
        })
        .collect();
    let mut all: Vec<&mut Guest> = guests.iter_mut().collect();
    band.until("the answers", &mut all, |_, g| g.iter().all(|g| g.closed));
    assert!(
        start.elapsed() > Duration::from_millis(1400),
        "{:?}",
        start.elapsed()
    );
    let answered = guests
        .iter()
        .filter(|g| g.closed_because() == Some(ClosedWhy::WrongLink));
    assert!(
        (1..8).contains(&answered.count()),
        "a few are told, then nobody"
    );
    assert!(band.studio().jam().waiting().is_empty());
    // The right link still works.
    band.join("Ana");
}

#[test]
fn ending_the_session_closes_everything() {
    let mut band = Band::new("end");
    let (mut ana, _) = band.join("Ana");
    let mut bo = band.knock("Bo");
    band.until("the knock", &mut [&mut bo], |s, _| {
        !s.jam().waiting().is_empty()
    });
    let at = band.at;
    band.studio().end_session();
    let jam = band.studio().jam();
    assert!(!jam.is_live());
    assert_eq!((jam.people(), jam.waiting().len()), (1, 0));
    assert_eq!(jam.link(LinkKind::SameWifi), &LinkState::Off);
    let start = Instant::now();
    band.until("the goodbyes", &mut [&mut ana, &mut bo], |s, g| {
        g.iter().all(|g| g.closed) && s.jam.leaving.is_empty()
    });
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(ana.closed_because(), Some(ClosedWhy::SessionEnded));
    assert_eq!(bo.closed_because(), Some(ClosedWhy::SessionEnded));
    assert!(!is_listening(at));
    assert!(band.track("Ana").is_some());

    // The next session has another secret.
    let old = band.secret.clone();
    let invitation = band.open();
    assert!(!invitation.address.contains(&old));
    assert!(
        !format!("{invitation:?}").contains("join="),
        "no secrets in logs"
    );
}

#[test]
fn closing_the_program_says_goodbye() {
    let mut band = Band::new("quit");
    let (mut ana, _) = band.join("Ana");
    let at = band.at;
    let start = Instant::now();
    drop(band);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    while !ana.closed && start.elapsed() < Duration::from_secs(5) {
        ana.listen();
    }
    assert_eq!(ana.closed_because(), Some(ClosedWhy::SessionEnded));
    assert!(!is_listening(at));
}

#[test]
fn anywhere_asks_first_and_remembers_the_yes() {
    let mut b = Bench::new("jam-ask");
    b.studio().jam.setup = Some(setup("ask"));
    b.studio().start_session(LinkKind::Anywhere);
    let asking =
        |s: &mut Studio| matches!(s.jam().link(LinkKind::Anywhere), LinkState::Asking { .. });
    assert!(asking(b.studio()));
    b.run(20);
    assert!(
        asking(b.studio()) && !b.studio().jam().is_live(),
        "nothing happens before the yes"
    );
    b.studio().stop_link(LinkKind::Anywhere);
    assert_eq!(b.studio().jam().link(LinkKind::Anywhere), &LinkState::Off);

    b.studio().start_session(LinkKind::Anywhere);
    b.studio().agree_to_anywhere();
    // There is no program, and the place to fetch it from does not answer.
    b.until("the trouble", |s| {
        matches!(s.jam().link(LinkKind::Anywhere), LinkState::Failed(_))
    });
    b.studio().end_session();
    b.until("the end", |s| s.jam.leaving.is_empty());
    b.run(2);
    b.restart();
    assert!(b.studio().disk.settings.jam.agreed_to_anywhere);
    let _ = std::fs::remove_dir_all(setup("ask").source.tools);
}

#[test]
fn the_code_is_a_code() {
    let invitation = Invitation::new("http://192.168.1.20:7625", &"ab".repeat(16));
    assert_eq!(
        invitation.address,
        format!("http://192.168.1.20:7625/#join={}", "ab".repeat(16))
    );
    assert_eq!(invitation.label, "192.168.1.20:7625");
    let code = &invitation.code;
    assert!((21..=57).contains(&code.side), "{}", code.side);
    assert_eq!(code.modules.len(), code.side * code.side);
    // The three large squares in the corners, and none in the fourth.
    let corner = |x: usize, y: usize| {
        (0..7)
            .all(|i| code.is_dark(x + i, y) && code.is_dark(x, y + i) && code.is_dark(x + i, y + 6))
    };
    let far = code.side - 7;
    assert!(corner(0, 0) && corner(far, 0) && corner(0, far) && !corner(far, far));
    assert!(!code.is_dark(code.side, 0));
}

/// To look at the real page, built with `npm run build`, on this computer: opens a session that lets
/// everybody in and prints its link.
///
/// `cargo test -p roadie a_session_for_a_browser -- --ignored --nocapture`, with the seconds to stay
/// open in `ROADIE_SERVE` and, if it is not in `apps/web/dist`, the page's folder in `ROADIE_PAGES`.
#[test]
#[ignore = "waits for a person with a browser"]
fn a_session_for_a_browser() {
    let seconds = std::env::var("ROADIE_SERVE")
        .ok()
        .and_then(|s| s.parse().ok());
    let mut bench = Bench::new("jam-browser");
    bench.studio().jam.setup = Some(Setup {
        pages: || {
            let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()?
                .parent()?;
            let packs = project.join("assets/instruments");
            let built = std::env::var_os("ROADIE_PAGES").map(PathBuf::from);
            let built = built.unwrap_or_else(|| project.join("apps/web/dist"));
            Pages::from_folders(&built, Some(&packs)).ok()
        },
        limits: Default::default(),
        ..setup("browser")
    });
    bench.studio().new_song(Template::SlowSoul);
    bench.studio().start_session(LinkKind::SameWifi);
    let (mut shown, mut deed) = (false, None);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds.unwrap_or(60)) {
        bench.run(1);
        let studio = bench.studio();
        if let LinkState::On(invitation) = studio.jam().link(LinkKind::SameWifi) {
            if !std::mem::replace(&mut shown, true) {
                println!("{}", invitation.address);
            }
        }
        if let Some(knock) = studio.jam().waiting().first().map(|k| k.id) {
            studio.let_in(knock);
        }
        if studio.jam().last_deed().map(|d| &d.text) != deed.as_ref() {
            deed = studio.jam().last_deed().map(|d| d.text.clone());
            println!("{deed:?}: {:?}", studio.jam().players());
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    println!("{:?}", bench.studio().jam().players());
}

/// An AI app of the host works on the song while a guest is in it.
#[test]
fn an_ai_app_of_the_host_leaves_a_guest_in_peace() {
    let mut band = Band::new("ai");
    let (mut ana, welcome) = band.join("Ana");
    let theirs = band.track("Ana").unwrap().id;
    let host = band.studio().view().armed.unwrap();
    let mut ask = |band: &mut Band, tool: &str, args: serde_json::Value| {
        let answer = band.studio().call_as("Claude", tool, args);
        band.until("the answer", &mut [&mut ana], |_, _| answer.is_finished());
        answer.join().unwrap()
    };
    let notes =
        json!([{"bar": 1, "beat": 1, "ms": 40, "note": "C4"}, {"bar": 1, "beat": 3, "note": "E4"}]);
    let told = ask(
        &mut band,
        "write_part",
        json!({"name": "Lazy Keys", "notes": notes, "mute": host}),
    );
    assert!(!told.error, "{}", told.text);
    let part = band.track("Lazy Keys").unwrap().id;
    assert_eq!(band.studio().view().armed, Some(part));
    let player = band.studio().jam().player(welcome.you).unwrap().track;
    assert_eq!(player, Some(theirs), "she stays where she is");

    // Muting the track that she plays on is said, since she does not hear herself any more.
    let told = ask(
        &mut band,
        "change_track",
        json!({"track": theirs, "mute": true}),
    );
    assert!(told.text.contains("Ana plays on"), "{}", told.text);
    let told = ask(&mut band, "undo", json!({}));
    assert!(!told.error && !band.track("Ana").unwrap().mix.mute);

    // What she changes is not the AI app's to take back.
    band.studio().set_player_rights(welcome.you, Rights::Change);
    band.studio()
        .carry_out(welcome.you, Action::SetTempo { bpm: 99.0 });
    let told = ask(&mut band, "undo", json!({}));
    assert!(told.error, "{}", told.text);
    assert_eq!(band.studio().view().project.tempo, 99.0);
    band.studio().dispatch(Action::Undo);
    band.studio().dispatch(Action::Undo);
    assert!(band.track("Lazy Keys").is_none());
    assert_eq!(band.studio().view().armed, Some(host));
    assert_eq!(band.track("Ana").unwrap().id, theirs);

    // Her copy of the song went along.
    band.pass(Duration::from_millis(200), &mut [&mut ana]);
    let mut copy = json!({ "project": welcome.project, "view": welcome.view });
    for message in &ana.inbox {
        if let HostMsg::Change(change) = message {
            assert!(rh_jam::delta::apply(&mut copy, &change.edits).is_ok());
        }
    }
    let theirs: Project = serde_json::from_value(copy["project"].clone()).unwrap();
    assert_eq!(&theirs, &band.studio().view().project);
}

/// A companion controller joins without claiming a track and drives the host's live rig and tuner.
#[test]
fn a_companion_controller_controls_the_hosts_rig_without_a_track() {
    let mut band = Band::new("controller");
    band.studio().dispatch(Action::NewProject {
        template: Template::SlowSoul,
    });
    let tracks_before = band.studio().view().project.tracks.len();
    let second_track = band.studio().view().project.tracks[1].id;

    let mut pad = band.connect();
    let hello = Hello {
        controller: true,
        makes_sound: false,
        ..band.hello("iPad")
    };
    pad.say(&GuestMsg::Hello(hello));
    band.until("controller knock", &mut [&mut pad], |s, _| {
        s.jam().waiting().iter().any(|k| k.controller)
    });
    let knock = band.studio().jam().waiting()[0].clone();
    assert!(knock.controller);
    band.studio().let_in(knock.id);
    let welcome = band.welcome(&mut pad);

    // No player track created; seat has Rights::Control and track: None.
    assert_eq!(band.studio().view().project.tracks.len(), tracks_before);
    let seat = band.studio().jam().player(welcome.you).unwrap();
    assert_eq!(
        (seat.rights, seat.track, seat.makes_sound),
        (Rights::Control, None, false)
    );

    // Controller arms the second track, stomps Echo, and opens the tuner on the host.
    pad.say(&GuestMsg::Wish {
        id: 1,
        action: Action::ArmTrack {
            track: second_track,
        },
    });
    pad.say(&GuestMsg::Wish {
        id: 2,
        action: Action::RunRemote {
            command: RemoteCommand::Stomp5,
        },
    });
    pad.say(&GuestMsg::Wish {
        id: 3,
        action: Action::SetTuner { open: true },
    });
    // Host-only action is still refused.
    pad.say(&GuestMsg::Wish {
        id: 4,
        action: Action::LoadProject { json: "{}".into() },
    });

    band.until("answers", &mut [&mut pad], |_, guests| {
        guests[0]
            .inbox
            .iter()
            .filter(|m| matches!(m, HostMsg::Answer { .. }))
            .count()
            >= 4
    });

    assert_eq!(band.studio().view().armed, Some(second_track));
    assert!(band.studio().view().tuner);
    let track = band
        .studio()
        .view()
        .project
        .tracks
        .iter()
        .find(|t| t.id == second_track)
        .unwrap();
    assert!(track.patch.bypass.echo);

    // Refused wish got an error answer; allowed wishes succeeded.
    for id in [1, 2, 3] {
        assert!(pad.inbox.iter().any(|m| matches!(
            m,
            HostMsg::Answer {
                id: got,
                refused: None
            } if *got == id
        )));
    }
    assert!(pad.inbox.iter().any(|m| matches!(
        m,
        HostMsg::Answer {
            id: 4,
            refused: Some(rh_jam::Refusal {
                why: rh_jam::Why::HostOnly,
                ..
            })
        }
    )));

    // Changes to armed track and tuner arrived in the delta edits.
    band.pass(Duration::from_millis(120), &mut [&mut pad]);
    let mut copy = json!({ "project": welcome.project, "view": welcome.view });
    for message in &pad.inbox {
        if let HostMsg::Change(change) = message {
            assert!(rh_jam::delta::apply(&mut copy, &change.edits).is_ok());
        }
    }
    assert_eq!(copy["view"]["armed"], json!(second_track));
    assert_eq!(copy["view"]["tuner"], json!(true));
}

/// Guest wishes do not clone the full project on every wish; `hear_from_jam` publishes once per frame.
#[test]
fn guest_wishes_defer_project_snapshot_until_end_of_frame() {
    let mut band = Band::new("defer-project");
    let (mut ana, welcome) = band.join("Ana");
    band.studio().set_player_rights(welcome.you, Rights::Change);
    band.studio().hear_from_jam();
    let initial = band.studio().view().revision;
    assert_eq!(band.studio().jam.told, Some(initial));

    // Multiple guest wishes in one frame advance the session revision without updating `jam.told`.
    assert_eq!(
        band.studio()
            .grant_wish(welcome.you, Action::SetTempo { bpm: 101.0 }),
        Ok(())
    );
    assert_eq!(
        band.studio()
            .grant_wish(welcome.you, Action::SetTempo { bpm: 102.0 }),
        Ok(())
    );
    let after_wishes = band.studio().view().revision;
    assert!(after_wishes > initial);
    assert_eq!(
        band.studio().jam.told,
        Some(initial),
        "guest wishes must not trigger per-wish set_project clones"
    );

    // End-of-frame `hear_from_jam` calls `tell_guests(HOST, &[])` and publishes once.
    band.studio().hear_from_jam();
    assert_eq!(band.studio().jam.told, Some(after_wishes));

    // Subsequent wishes over the socket still check against the updated snapshot cleanly.
    ana.say(&GuestMsg::Wish {
        id: 7,
        action: Action::SetTempo { bpm: 108.0 },
    });
    band.until("tempo answered", &mut [&mut ana], |_, g| {
        g[0].answer(7).is_some()
    });
    assert_eq!(ana.answer(7), Some(None));
    assert_eq!(band.studio().view().project.tempo, 108.0);
}
