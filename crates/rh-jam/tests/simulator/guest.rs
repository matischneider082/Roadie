//! A guest's page: does what an honest one does, or anything at all.

use crate::{dice::Dice, engine::Engine, fixtures};
use rh_jam::*;
use rh_model::*;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nature {
    Honest,
    /// Has the link and was let in, and then does its worst.
    Hostile,
    /// Has no link.
    Stranger,
}

pub struct Guest {
    pub nature: Nature,
    pub name: String,
    // The computer and its connection.
    pub one_way: Ms,
    pub jitter: Ms,
    pub bytes_per_ms: f64,
    clock_ahead: Ms,
    clock_drift: f64,
    pub bends: bool,
    // The page.
    pub conn: Option<ConnId>,
    /// When to connect again.
    pub retry_at: Ms,
    pub ticket: Option<Hidden>,
    pub me: Option<PlayerId>,
    pub doc: Value,
    pub seq: u32,
    pub players: Vec<JamPlayer>,
    clock: Clock,
    transport: JamTransport,
    transport_since: Ms,
    run_since: Ms,
    pub engine: Engine,
    // Playing.
    holding: Vec<(NoteId, Ms)>,
    next_note: Ms,
    next_wish: Ms,
    next_ping: Ms,
    ids: u32,
    pub resting: bool,
    /// Positions of notes as sent, for comparing them with the truth.
    pub heard: Vec<f64>,
    /// The page is from before notes named the run they were heard in.
    pub old_page: bool,
    /// Every note they ever struck.
    pub strokes: HashMap<NoteId, Stroke>,
    /// Until when the host's ten-minute address block keeps this guest from knocking again.
    pub blocked_until: Option<Ms>,
}

/// How things were when a note was struck.
#[derive(Clone, Copy)]
pub struct Stroke {
    pub at: Ms,
    /// Where in the song, as far as the page knew.
    pub tick: f64,
    /// The song was moving, as far as the page knew.
    pub rolling: bool,
    /// The page has known for a while where the song is.
    pub settled: bool,
    /// The run of the song that the page knew of had begun by this time on the host's clock.
    pub run_since: Ms,
}

/// What came of a message.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    Welcome,
    Closed(ClosedWhy),
    Other,
}

impl Guest {
    pub fn new(nature: Nature, one_way: Ms, index: usize) -> Self {
        Self {
            nature,
            name: format!("Guest {index}"),
            one_way,
            jitter: one_way / 4.0,
            bytes_per_ms: 500.0,
            clock_ahead: index as f64 * 98_765.0 - 200_000.0,
            clock_drift: (index as f64 - 2.0) * 3e-5,
            bends: false,
            conn: None,
            retry_at: index as f64 * 300.0,
            ticket: None,
            me: None,
            doc: Value::Null,
            seq: 0,
            players: vec![],
            clock: Clock::new(),
            transport: JamTransport::default(),
            transport_since: 0.0,
            run_since: 0.0,
            engine: Engine::default(),
            holding: vec![],
            next_note: 0.0,
            next_wish: 0.0,
            next_ping: 0.0,
            // Nobody else uses the same ones, so that the world knows whose they are.
            ids: (index as u32 + 1) * 1_000_000,
            resting: false,
            heard: vec![],
            old_page: false,
            strokes: HashMap::new(),
            blocked_until: None,
        }
    }

    pub fn is_in(&self) -> bool {
        self.me.is_some() && self.conn.is_some()
    }

    fn local(&self, now: Ms) -> Ms {
        now * (1.0 + self.clock_drift) + self.clock_ahead
    }

    pub fn hello(&self, secret: &str) -> String {
        let hello = Hello {
            protocol: PROTOCOL,
            secret: Hidden(if self.nature == Nature::Stranger {
                "0".repeat(32)
            } else {
                secret.into()
            }),
            name: self.name.clone(),
            sound: None,
            app: "simulator".into(),
            makes_sound: true,
            ticket: self.ticket.clone(),
            controller: false,
        };
        serde_json::to_string(&GuestMsg::Hello(hello)).unwrap()
    }

    /// The connection is gone, and everything it knew is out of date.
    pub fn lost(&mut self, retry_at: Ms) {
        self.conn = None;
        self.retry_at = retry_at;
        self.me = None;
        self.engine = Engine::default();
        self.holding.clear();
        self.clock = Clock::new();
        self.next_ping = 0.0;
    }

    // -------------------------------------------------------- listening

    pub fn hear(&mut self, now: Ms, text: &str) -> Heard {
        let message: HostMsg = serde_json::from_str(text).expect("the host makes sense");
        let is_in = self.me.is_some();
        match message {
            HostMsg::Welcome(welcome) => {
                self.welcome(now, *welcome);
                return Heard::Welcome;
            }
            HostMsg::Closed(closed) => return Heard::Closed(closed.why),
            HostMsg::Waiting { .. } => assert!(!is_in),
            HostMsg::Pong { t0, t1, t2, .. } => {
                let sampled = self.clock.sample(t0, t1, t2, self.local(now));
                assert!(sampled || self.nature == Nature::Hostile);
            }
            _ => {
                assert!(is_in, "nothing about the song before the welcome: {text}");
                self.follow(now, message);
            }
        }
        Heard::Other
    }

    fn welcome(&mut self, now: Ms, welcome: Welcome) {
        self.me = Some(welcome.you);
        self.ticket = Some(welcome.ticket);
        self.doc = json!({ "project": welcome.project, "view": welcome.view });
        self.seq = welcome.seq;
        self.players = welcome.players;
        (self.transport, self.transport_since) = (welcome.transport, now);
        self.run_since = welcome.transport.at;
        self.engine = Engine::default();
    }

    fn follow(&mut self, now: Ms, message: HostMsg) {
        match message {
            HostMsg::Change(change) => {
                assert_eq!(change.seq, self.seq + 1, "{} missed something", self.name);
                self.seq = change.seq;
                delta::apply(&mut self.doc, &change.edits).expect("the same song");
                for cmd in change.cmds {
                    let cmd: EngineCmd = serde_json::from_value(cmd).unwrap();
                    assert!(
                        matches!(cmd, EngineCmd::PutTrack { .. }),
                        "private: {cmd:?}"
                    );
                }
            }
            HostMsg::Transport { transport } => {
                if transport.run != self.transport.run || transport.tempo != self.transport.tempo {
                    self.transport_since = now;
                }
                if transport.run != self.transport.run {
                    self.run_since = transport.at;
                }
                self.transport = transport;
            }
            HostMsg::Notes {
                player,
                track,
                later,
                notes,
            } => {
                assert_ne!(Some(player), self.me, "nobody hears themselves twice");
                for note in notes {
                    self.engine.play(now, player, track, later, note.ev);
                }
            }
            HostMsg::Silence { player } => self.engine.left(player),
            HostMsg::Players { players, .. } => {
                let mine = |ps: &[JamPlayer], id| ps.iter().find(|p| p.id == id).cloned();
                let (before, after) = (
                    mine(&self.players, self.me.unwrap()),
                    mine(&players, self.me.unwrap()),
                );
                // The host has ended what they held. A page lets go of it too, and says so: what it
                // sent just now may have come through after all.
                let state = |p: JamPlayer| (p.track, p.rights, p.muted);
                if before.map(state) != after.map(state) {
                    self.holding.iter_mut().for_each(|(_, until)| *until = 0.0);
                }
                self.players = players;
            }
            HostMsg::Answer { .. } => {}
            other => panic!("{other:?}"),
        }
    }

    // -------------------------------------------------------- playing

    /// What the page sends at this moment.
    pub fn act(&mut self, now: Ms, dice: &mut Dice) -> Vec<String> {
        match self.nature {
            _ if !self.is_in() => vec![],
            Nature::Honest | Nature::Stranger => {
                let messages = self.behave(now, dice);
                messages
                    .iter()
                    .map(|m| serde_json::to_string(m).unwrap())
                    .collect()
            }
            Nature::Hostile if self.resting => vec![],
            Nature::Hostile => self.misbehave(dice),
        }
    }

    fn behave(&mut self, now: Ms, dice: &mut Dice) -> Vec<GuestMsg> {
        let mut messages = vec![];
        if now >= self.next_ping {
            self.next_ping = now + self.clock.next_ping_ms();
            let measured = self.clock.delay_ms().zip(self.clock.jitter_ms());
            messages.push(GuestMsg::Ping {
                n: 0,
                t0: self.local(now),
                link: measured.map(|(delay, jitter)| LinkReport {
                    delay_ms: delay as f32,
                    jitter_ms: jitter as f32,
                }),
            });
        }
        let me = self.players.iter().find(|p| Some(p.id) == self.me);
        let Some(track) = me.and_then(|p| p.track) else {
            return messages;
        };
        let notes = self.play(now, dice);
        if !notes.is_empty() {
            let run = (!self.old_page).then_some(self.transport.run);
            messages.push(GuestMsg::Notes { track, notes, run });
        }
        if now >= self.next_wish && !self.resting {
            self.next_wish = now + 200.0 + dice.unit() * 1500.0;
            self.ids += 1;
            messages.push(GuestMsg::Wish {
                id: self.ids,
                action: wish(dice, track),
            });
        }
        messages
    }

    fn play(&mut self, now: Ms, dice: &mut Dice) -> Vec<PlayedNote> {
        let mut events = vec![];
        self.holding.retain(|(note, until)| {
            let ends = now >= *until;
            events.extend(ends.then_some(PerfEvent::Off { note: *note }));
            !ends
        });
        let settled = self.transport.rolling()
            && now - self.transport_since > 5_000.0
            && self.clock.next_ping_ms() > 1_000.0;
        if now >= self.next_note && !self.resting {
            self.next_note = now + 60.0 + dice.unit() * 500.0;
            self.ids += 1;
            self.holding
                .push((self.ids, now + 30.0 + dice.unit() * 900.0));
            let stroke = Stroke {
                at: now,
                tick: self.position(now),
                rolling: self.transport.rolling(),
                settled,
                run_since: self.run_since,
            };
            self.strokes.insert(self.ids, stroke);
            events.push(PerfEvent::On {
                note: self.ids,
                key: 40 + dice.below(40) as u8,
                vel: 1 + dice.below(127) as u8,
                string: dice.below(7) as u8,
            });
        }
        if self.bends {
            for (note, _) in &self.holding {
                let semis = dice.unit() as f32;
                events.push(PerfEvent::Bend { note: *note, semis });
            }
        }
        let tick = self.position(now);
        if settled && !events.is_empty() {
            self.heard.push(tick);
        }
        events
            .into_iter()
            .map(|ev| PlayedNote { tick, ev })
            .collect()
    }

    /// Where the song is, as far as this page knows.
    fn position(&self, now: Ms) -> f64 {
        let host_time = self.clock.to_host(self.local(now));
        self.transport
            .tick_at(host_time.unwrap_or(self.transport.at))
    }

    // -------------------------------------------------------- and the opposite

    fn misbehave(&mut self, dice: &mut Dice) -> Vec<String> {
        match dice.below(400) {
            0 => vec![garbage(dice)],
            1 => vec![format!("[{}", "[".repeat(200_000))],
            2 => vec!["x".repeat(Host::MAX_MESSAGE + 1)],
            3 => (0..dice.below(600)).map(|_| self.nasty(dice)).collect(),
            4..=30 => vec![self.nasty(dice)],
            _ => vec![],
        }
    }

    /// Well formed, and something they have no business with.
    fn nasty(&mut self, dice: &mut Dice) -> String {
        let track = dice.below(12) as u32;
        let message = match dice.below(6) {
            0 => GuestMsg::Ping {
                n: 0,
                t0: -1e14,
                link: Some(LinkReport {
                    delay_ms: -5.0,
                    jitter_ms: 1e14,
                }),
            },
            1 | 2 => GuestMsg::Wish {
                id: 1,
                action: forbidden(dice, track),
            },
            3 => GuestMsg::Wish {
                id: 1,
                action: wish(dice, track),
            },
            4 => GuestMsg::MakesSound { on: dice.one_in(2) },
            _ => {
                let note = |_| PlayedNote {
                    tick: dice.unit() * 1e12 - 1e11,
                    ev: any_event(dice),
                };
                let notes = (0..100).map(note).collect();
                let mine = self.players.iter().find(|p| Some(p.id) == self.me);
                let mine = mine.and_then(|p| p.track).filter(|_| !dice.one_in(3));
                GuestMsg::Notes {
                    notes,
                    track: mine.unwrap_or(track),
                    run: match dice.below(3) {
                        0 => None,
                        1 => Some(dice.below(1 << 32) as u32),
                        _ => Some(self.transport.run.wrapping_sub(dice.below(3) as u32)),
                    },
                }
            }
        };
        serde_json::to_string(&message).unwrap()
    }
}

fn any_event(dice: &mut Dice) -> PerfEvent {
    let note = dice.below(90) as u32;
    match dice.below(4) {
        0 | 1 => PerfEvent::On {
            note,
            key: dice.below(256) as u8,
            vel: dice.below(256) as u8,
            string: dice.below(256) as u8,
        },
        2 => PerfEvent::Off { note },
        _ => PerfEvent::Bend {
            note,
            semis: (dice.unit() * 1e6) as f32,
        },
    }
}

/// What a page offers, on this track mostly.
fn wish(dice: &mut Dice, track: TrackId) -> Action {
    let region = [11, 12, 21, 1001][dice.below(4) as usize];
    match dice.below(16) {
        0..=3 => Action::SetMacro {
            track,
            index: dice.below(6) as u8,
            value: dice.unit() as f32,
        },
        4 | 5 => Action::SetMix {
            track,
            mix: Mix {
                volume: dice.unit() as f32,
                solo: dice.one_in(3),
                ..Mix::default()
            },
        },
        6 => Action::RenameTrack {
            track,
            name: format!("Name {}", dice.below(100)),
        },
        7 => Action::AddRegion {
            track,
            start: dice.below(100) as i64 * PPQ,
            len: PPQ,
        },
        8 => Action::AddNote {
            region,
            note: NewNote {
                start: dice.below(3000) as i64,
                len: 100,
                key: 60,
                vel: 90,
                string: 0,
            },
        },
        9 => Action::DeleteNotes {
            region,
            notes: vec![100 + dice.below(30) as u32],
        },
        10 => Action::MoveRegion {
            region,
            to_track: track,
            start: 0,
        },
        11 => Action::SetTempo {
            bpm: 60.0 + dice.below(120) as f32,
        },
        12 => Action::DuplicateRegion { region },
        13 => Action::PlayStop,
        14 => Action::Seek {
            tick: dice.below(30_000) as i64,
        },
        _ => Action::DeleteRegion { region },
    }
}

/// Never, whatever the host allows.
fn forbidden(dice: &mut Dice, track: TrackId) -> Action {
    match dice.below(9) {
        0 => Action::NewProject {
            template: Template::Empty,
        },
        1 => Action::LoadProject { json: "{}".into() },
        2 => Action::SetInput {
            config: InputConfig::default(),
        },
        3 => Action::SetTuner { open: true },
        4 => Action::ArmTrack { track },
        5 => Action::Learn {
            command: Some(RemoteCommand::Record),
        },
        6 => Action::SaveSound {
            patch: fixtures::patch("evil"),
        },
        7 => Action::Capture,
        _ => Action::RunRemote {
            command: RemoteCommand::PlayStop,
        },
    }
}

fn garbage(dice: &mut Dice) -> String {
    let letters: Vec<char> = "{}[]\":,0123456789.eE-truefalsnul typehelo\u{0}\u{1f3b8}"
        .chars()
        .collect();
    (0..dice.below(300))
        .map(|_| letters[dice.below(letters.len() as u64) as usize])
        .collect()
}
