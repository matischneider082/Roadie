//! The host's computer and the network.

use crate::{
    dice::Dice,
    engine::Engine,
    guest::{Guest, Heard, Nature},
    session::Session,
};
use rh_jam::*;
use rh_model::*;
use serde_json::json;
use std::collections::BTreeMap;

const STEP_MS: Ms = 4.0;
/// Interface frames are every fourth step.
const FRAME: u64 = 4;
/// What a socket takes in before it says wait.
const SOCKET_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy)]
pub struct Trouble {
    pub cuts_per_minute: f64,
    /// Mutes, rights, tracks taken away, other songs.
    pub decisions_per_minute: f64,
    /// The host presses the space bar.
    pub stops_per_minute: f64,
}

impl Trouble {
    pub fn none() -> Self {
        Self {
            cuts_per_minute: 0.0,
            decisions_per_minute: 0.0,
            stops_per_minute: 0.0,
        }
    }
}

#[derive(Debug, Default)]
pub struct Told {
    pub knocks: u32,
    pub returns: u32,
    pub wishes: u32,
    pub refused_welcomes: u32,
}

/// How far the positions guests heard were from the truth, in milliseconds.
#[derive(Debug, Default)]
pub struct Lateness {
    pub count: usize,
    pub mean: f64,
    pub worst: f64,
}

/// What became of notes that people played along with the song.
#[derive(Debug, Default)]
pub struct Kept {
    pub now: usize,
    /// The song had stopped or jumped when they arrived.
    pub before: usize,
    pub apart: usize,
}

/// A stretch of the song that is over: from one start or jump to the next, or to a stop.
struct Stretch {
    began: Ms,
    ended: Ms,
    /// How it was moving at the end.
    truth: JamTransport,
}

/// By now everybody has heard of it when the song moved, even over the worst line.
const KNOWN_MS: Ms = 2_500.0;

/// The host's engine is looked at once a frame, and it takes two looks to be sure of a jump.
const NOTICED_MS: Ms = 3.0 * FRAME as f64 * STEP_MS;

/// Less than this is not taken for a jump, so the host may be that far off about where the song is.
const UNSURE_MS: Ms = 45.0;

/// One connection. Text arrives in the order it was sent, as with TCP.
struct Wire {
    guest: usize,
    /// The guest's end is gone. What was on its way to the host still arrives.
    cut: bool,
    up: Vec<(Ms, String)>,
    up_free: Ms,
    down: Vec<(Ms, Outgoing)>,
    down_free: Ms,
    /// When the host's computer notices the end.
    ends: Option<Ms>,
}

pub struct World {
    now: Ms,
    step: u64,
    dice: Dice,
    trouble: Trouble,
    host: Host,
    session: Session,
    engine: Engine,
    truth: JamTransport,
    /// The last start, stop, jump or change of tempo.
    truth_since: Ms,
    /// The song started, stopped or jumped last.
    moved: Ms,
    /// The last stretch in which the song was moving.
    last: Option<Stretch>,
    wires: BTreeMap<ConnId, Wire>,
    guests: Vec<Guest>,
    conns: ConnId,
    /// Knocks and when they are answered.
    door: Vec<(Ms, ConnId)>,
    /// Where the song really was when a guest heard something, and where they thought it was.
    errors: Vec<Ms>,
    held: Option<NoteId>,
    songs: u32,
    pub told: Told,
    pub kept: Kept,
}

const SECRET: [u8; 16] = [42; 16];

impl World {
    pub fn new(seed: u64, guests: Vec<Guest>, trouble: Trouble) -> Self {
        let settings = JamSettings {
            everyone_transport: seed.is_multiple_of(2),
            ..JamSettings::default()
        };
        let mut session = Session::new();
        session.view.project.cycle.on = !seed.is_multiple_of(3);
        session.playing = true;
        Self {
            now: 5_000.0,
            step: 0,
            dice: Dice::new(seed),
            trouble,
            host: Host::new(Secret::new(SECRET), "Host", settings),
            session,
            engine: Engine::default(),
            truth: JamTransport::default(),
            truth_since: 0.0,
            moved: 0.0,
            last: None,
            wires: BTreeMap::new(),
            guests,
            conns: 0,
            door: vec![],
            errors: vec![],
            held: None,
            songs: 0,
            told: Told::default(),
            kept: Kept::default(),
        }
    }

    pub fn run_for(&mut self, ms: Ms) {
        let until = self.now + ms;
        while self.now < until {
            self.now += STEP_MS;
            self.step += 1;
            self.guests_act();
            self.deliver();
            if self.step.is_multiple_of(FRAME) {
                self.frame();
            }
            self.host.tick(self.now);
            self.fill_sockets();
        }
    }

    /// Nobody begins anything new, and connections hold.
    pub fn calm_down(&mut self) {
        self.trouble = Trouble::none();
        self.guests.iter_mut().for_each(|g| g.resting = true);
        if let Some(note) = self.held.take() {
            self.host_plays(PerfEvent::Off { note });
        }
    }

    fn rarely(&mut self, per_minute: f64) -> bool {
        self.dice.unit() < per_minute * STEP_MS / 60_000.0
    }

    // -------------------------------------------------------- guests and the network

    fn guests_act(&mut self) {
        for i in 0..self.guests.len() {
            if self.guests[i].conn.is_none() && self.now >= self.guests[i].retry_at {
                self.connect(i);
            }
            if self.guests[i].is_in() && self.rarely(self.trouble.cuts_per_minute) {
                self.cut(i);
                continue;
            }
            let texts = self.guests[i].act(self.now, &mut self.dice);
            for text in texts {
                self.send_up(i, text);
            }
            let heard = std::mem::take(&mut self.guests[i].heard);
            // News of a jump takes a moment to get around.
            let settled = self.now - self.truth_since > 1_000.0;
            for tick in heard.into_iter().filter(|_| settled) {
                let truth = self.truth.tick_at(self.now);
                self.errors.push(self.truth.ms_between(truth, tick).abs());
            }
        }
    }

    fn connect(&mut self, guest: usize) {
        self.conns += 1;
        let conn = self.conns;
        self.guests[guest].conn = Some(conn);
        let address = [10, 0, 0, guest as u8].into();
        if !self.host.connect(self.now, conn, address) {
            return self.guests[guest].lost(self.now + 1_000.0);
        }
        let wire = Wire {
            guest,
            cut: false,
            up: vec![],
            up_free: 0.0,
            down: vec![],
            down_free: 0.0,
            ends: None,
        };
        self.wires.insert(conn, wire);
        let hello = self.guests[guest].hello(&Secret::new(SECRET).to_text());
        self.send_up(guest, hello);
    }

    /// The guest notices at once and comes back soon; the host's computer notices when it does,
    /// which may be long after.
    fn cut(&mut self, guest: usize) {
        let noticed = self.now + self.dice.unit().powi(3) * 20_000.0;
        let back = self.now + 200.0 + self.dice.unit() * 4_000.0;
        let conn = self.guests[guest].conn;
        if let Some(wire) = conn.and_then(|conn| self.wires.get_mut(&conn)) {
            (wire.cut, wire.ends) = (true, Some(noticed));
            wire.down.clear();
        }
        self.guests[guest].lost(back);
    }

    fn send_up(&mut self, guest: usize, text: String) {
        let lateness = self.lateness_of(guest, text.len());
        let conn = self.guests[guest].conn;
        if let Some(wire) = conn.and_then(|conn| self.wires.get_mut(&conn)) {
            wire.up_free = wire.up_free.max(self.now + lateness);
            wire.up.push((wire.up_free, text));
        }
    }

    fn lateness_of(&mut self, guest: usize, bytes: usize) -> Ms {
        let g = &self.guests[guest];
        g.one_way + self.dice.unit().powi(4) * g.jitter + bytes as f64 / g.bytes_per_ms
    }

    fn deliver(&mut self) {
        for conn in self.wires.keys().copied().collect::<Vec<_>>() {
            let now = self.now;
            let Some(wire) = self.wires.get_mut(&conn) else {
                continue;
            };
            let due = wire.up.partition_point(|(at, _)| *at <= now);
            for (_, text) in wire.up.drain(..due).collect::<Vec<_>>() {
                self.host
                    .receive(now, conn, &text, &self.session.view.project);
            }
            let due = wire.down.partition_point(|(at, _)| *at <= now);
            let arrived: Vec<_> = wire.down.drain(..due).collect();
            let (guest, ends) = (wire.guest, wire.ends);
            for (_, out) in arrived {
                self.arrive(conn, guest, out);
            }
            if ends.is_some_and(|at| at <= now) {
                self.wires.remove(&conn);
                self.host.disconnect(now, conn);
            }
        }
    }

    fn arrive(&mut self, conn: ConnId, guest: usize, out: Outgoing) {
        let now = self.now;
        let guest = &mut self.guests[guest];
        if guest.conn != Some(conn) {
            return;
        }
        match out {
            Outgoing::Text(text) => match guest.hear(now, &text) {
                Heard::Welcome => {
                    assert_ne!(guest.nature, Nature::Stranger, "came in without the link");
                }
                Heard::Closed(why) => {
                    // Only pages that misbehave are shown out for that.
                    let fault = matches!(why, ClosedWhy::Misbehaved | ClosedWhy::OtherVersion);
                    assert!(!fault || guest.nature == Nature::Hostile, "{why:?}");
                    if !matches!(why, ClosedWhy::TooSlow) {
                        guest.ticket = None;
                    }
                    self.told.refused_welcomes += (guest.nature == Nature::Honest) as u32;
                }
                Heard::Other => {}
            },
            Outgoing::Close => {
                guest.lost(now + 2_000.0);
                if let Some(wire) = self.wires.get_mut(&conn) {
                    wire.ends = Some(now);
                }
            }
        }
    }

    fn fill_sockets(&mut self) {
        for conn in self.wires.keys().copied().collect::<Vec<_>>() {
            while let Some(wire) = self.wires.get(&conn).filter(|w| !w.cut) {
                let size = |out: &Outgoing| match out {
                    Outgoing::Text(text) => text.len(),
                    Outgoing::Close => 0,
                };
                let guest = wire.guest;
                // On its way is not in the socket any more: count what is left to go out.
                let travelling = self.guests[guest].one_way + self.guests[guest].jitter;
                let waiting = wire
                    .down
                    .iter()
                    .filter(|(at, _)| *at > self.now + travelling);
                if waiting.map(|(_, out)| size(out)).sum::<usize>() > SOCKET_BYTES {
                    break;
                }
                let Some(out) = self.host.next_message(self.now, conn) else {
                    break;
                };
                let going = size(&out) as f64 / self.guests[guest].bytes_per_ms;
                let lateness = self.lateness_of(guest, 0);
                if let Some(wire) = self.wires.get_mut(&conn) {
                    let start = wire.down_free.max(self.now + lateness);
                    wire.down_free = start + going;
                    wire.down.push((wire.down_free, out));
                }
            }
        }
    }

    // -------------------------------------------------------- the host's app

    fn frame(&mut self) {
        while let Some(event) = self.host.next_event() {
            self.handle(event);
        }
        self.answer_the_door();
        self.host_goes_about();
        if self.rarely(self.trouble.decisions_per_minute * FRAME as f64) {
            self.decide();
        }
        if self.rarely(self.trouble.stops_per_minute * FRAME as f64) {
            self.session.playing ^= true;
            // As in the real one, the playhead goes back to where it came from.
            self.session.seek = (!self.session.playing).then_some(0);
        }
        self.follow(HOST, &[]);
        self.move_playhead();
        let status = EngineStatus {
            state: self.truth.state,
            // A snapshot is up to one audio block old.
            tick: self.truth.tick_at(self.now - self.dice.unit() * 10.0),
            ..EngineStatus::default()
        };
        let project = &self.session.view.project;
        self.host.follow_transport(self.now, &status, project);
    }

    fn follow(&mut self, by: PlayerId, cmds: &[EngineCmd]) {
        self.host
            .follow_song(self.now, by, cmds, &self.session.view);
    }

    fn move_playhead(&mut self) {
        let project = &self.session.view.project;
        let mut truth = self.truth;
        let state = match self.session.playing {
            true => TransportState::Playing,
            false => TransportState::Stopped,
        };
        // Nobody can tell a tiny jump from a clock that is a little off.
        let far = |tick: &Tick| {
            let away = truth.ms_between(truth.tick_at(self.now), *tick as f64);
            !truth.rolling() || state != truth.state || away.abs() > 100.0
        };
        let seek = self.session.seek.take().filter(far);
        let same =
            truth.state == state && truth.tempo == project.tempo && truth.cycle == project.cycle;
        if same && seek.is_none() {
            return;
        }
        if seek.is_some() || truth.state != state {
            if truth.rolling() {
                self.last = Some(Stretch {
                    began: self.moved,
                    ended: self.now,
                    truth,
                });
            }
            self.moved = self.now;
        }
        truth.tick = seek.map_or(truth.tick_at(self.now), |tick| tick as f64);
        truth.at = self.now;
        (truth.state, truth.tempo, truth.cycle) = (state, project.tempo, project.cycle);
        (self.truth, self.truth_since) = (truth, self.now);
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Knock(knock) => {
                self.told.knocks += 1;
                let answer = self.now + 300.0 + self.dice.unit() * 2_000.0;
                self.door.push((answer, knock.conn));
            }
            Event::KnockGone { conn } => self.door.retain(|(_, c)| *c != conn),
            Event::Back { conn, .. } => {
                self.told.returns += 1;
                let result = self.let_in(conn, None);
                assert!(result.is_ok(), "{result:?}");
            }
            Event::Wish { player, id, action } => self.grant(player, id, action),
            Event::Engine(EngineCmd::Guest {
                player,
                track,
                tick,
                later,
                hearing,
                ev,
            }) => {
                assert!(tick.is_finite() && tick >= 0.0);
                if let PerfEvent::On { note, .. } = ev {
                    assert!(!later || hearing == Hearing::Now);
                    self.judge(note, tick, hearing);
                }
                self.engine.play(self.now, player, track, later, ev);
            }
            Event::Engine(EngineCmd::GuestLeft { player }) => self.engine.left(player),
            Event::Engine(other) => panic!("{other:?}"),
            Event::NeedsTrack { player, .. } => self.give_track(player),
            Event::PlayersChanged => {}
        }
        assert!(self.engine.held() <= 7 * 64);
    }

    /// Is this note going where its player heard it? A recorder would put it there.
    fn judge(&mut self, note: NoteId, tick: f64, hearing: Hearing) {
        let honest = self.guests.iter().filter(|g| g.nature == Nature::Honest);
        let found = honest
            .filter_map(|g| Some((g.strokes.get(&note)?, g.old_page)))
            .next();
        let Some((stroke, old_page)) = found else {
            return;
        };
        let (now, truth) = (self.now, self.truth);
        // Just after the song has moved the host does not know yet.
        let noticed = now - self.moved > NOTICED_MS;
        match hearing {
            Hearing::Now => {
                self.kept.now += 1;
                assert!(truth.rolling() || !noticed);
                // Struck in this stretch, unless the page is too old to know the difference.
                assert!(stroke.at > self.moved - NOTICED_MS || !noticed || old_page);
            }
            Hearing::Before => {
                self.kept.before += 1;
                assert!(!old_page && stroke.rolling);
                let last = self.last.as_ref().expect("something to be heard before");
                assert!(now - last.ended <= 5_000.0 + NOTICED_MS);
                if !noticed || last.ended - last.began <= NOTICED_MS {
                    // The host still means the one before that.
                    return;
                }
                // Where its player heard it, but not after the end as far as the host knows. The engine knows
                // the end exactly and records nothing that lies behind it.
                let end = last.truth.tick_at(last.ended);
                let after_end = |tick| last.truth.ms_between(end, tick);
                assert!(
                    after_end(tick) <= NOTICED_MS + UNSURE_MS,
                    "at {tick}, not {end}"
                );
                // The host knows the end to within an audio block.
                let before_end = (-3_900.0..-15.0).contains(&after_end(stroke.tick));
                if stroke.settled && before_end && stroke.at - last.truth.at > KNOWN_MS {
                    assert!(
                        (tick - stroke.tick).abs() < 1e-6,
                        "moved from {}",
                        stroke.tick
                    );
                }
            }
            Hearing::Apart => {
                self.kept.apart += 1;
                // Nothing is lost that was played along with the song and arrived in time.
                let in_time = self.last.as_ref().is_some_and(|last| {
                    let heard = stroke.run_since >= last.began && stroke.run_since < last.ended;
                    heard && now - last.ended < 5_000.0
                });
                assert!(!in_time || old_page, "{} ms late", now - stroke.at);
            }
        }
    }

    fn give_track(&mut self, player: PlayerId) {
        let preset = "velvet-room".to_owned();
        let cmds = self.session.dispatch(Action::AddTrack { preset });
        let new = self.session.view.project.tracks.last().map(|t| t.id);
        self.follow(HOST, &cmds);
        self.host.set_track(player, new);
    }

    fn let_in(&mut self, conn: ConnId, track: Option<TrackId>) -> Result<PlayerId, Problem> {
        let mut ticket = [0; 16];
        ticket.fill_with(|| self.dice.below(256) as u8);
        let entry = Entry {
            ticket,
            track,
            view: &self.session.view,
        };
        self.host.let_in(self.now, conn, entry)
    }

    fn answer_the_door(&mut self) {
        let now = self.now;
        let due = |(at, _): &(Ms, ConnId)| *at <= now;
        let (yes, wait): (Vec<_>, Vec<_>) = self.door.drain(..).partition(due);
        self.door = wait;
        for (_, conn) in yes {
            // Gone in the meantime, or no place free: both can happen.
            if self.let_in(conn, None) == Err(Problem::Full) {
                if let Some(wire) = self.wires.get(&conn) {
                    self.guests[wire.guest].blocked_until = Some(now + 10.0 * 60_000.0);
                }
                self.host.turn_away(now, conn);
            }
        }
    }

    fn host_goes_about(&mut self) {
        let resting = self.guests.iter().all(|g| g.resting);
        if resting || !self.dice.one_in(20) {
            return;
        }
        if let Some(note) = self.held.take() {
            return self.host_plays(PerfEvent::Off { note });
        }
        self.held = Some(self.step as NoteId);
        self.host_plays(PerfEvent::On {
            note: self.step as NoteId,
            key: 60,
            vel: 80,
            string: 0,
        });
    }

    fn host_plays(&mut self, ev: PerfEvent) {
        let event = EngineEvent::Performed {
            time: self.now / 1000.0,
            tick: self.truth.tick_at(self.now),
            recording: false,
            ev,
        };
        self.host.on_engine_event(&event, self.session.view.armed);
    }

    fn decide(&mut self) {
        let player = 2 + self.dice.below(7) as PlayerId;
        match self.dice.below(12) {
            0 | 1 => self.host.mute(player, self.dice.one_in(2)),
            2..=5 => {
                let rights = [Rights::Listen, Rights::Play, Rights::Change, Rights::Change];
                let rights = rights[self.dice.below(4) as usize];
                self.host.set_rights(player, rights);
            }
            6 => {
                let timing = [Timing::Auto, Timing::RightAway, Timing::OneLoopLater];
                self.host.set_settings(JamSettings {
                    timing: timing[self.dice.below(3) as usize],
                    everyone_transport: self.dice.one_in(2),
                    ..self.host.settings()
                });
            }
            7 | 8 => {
                let tracks = &self.session.view.project.tracks;
                let track = tracks[self.dice.below(tracks.len() as u64) as usize].id;
                if tracks.len() > 1 {
                    let cmds = self.session.dispatch(Action::DeleteTrack { track });
                    self.follow(HOST, &cmds);
                }
            }
            9 => {
                self.songs += 1;
                let cmds = self.session.load(self.songs * 5_000);
                self.follow(HOST, &cmds);
            }
            10 if self.dice.one_in(4) => {
                // Record the ten-minute address cool-down when the host removes a seated guest.
                let removed = self
                    .host
                    .players()
                    .into_iter()
                    .find(|p| p.id == player)
                    .map(|p| p.name);
                if let Some(name) = removed {
                    if let Some(guest) = self.guests.iter_mut().find(|g| g.name == name) {
                        guest.blocked_until = Some(self.now + 10.0 * 60_000.0);
                    }
                }
                self.host.remove(self.now, player);
            }
            _ => self.session.playing = true,
        }
    }

    // -------------------------------------------------------- what a wish may do

    /// Dispatch a wish, and see for ourselves that it changed no more than its player may.
    fn grant(&mut self, player: PlayerId, id: u32, action: Action) {
        let project = &self.session.view.project;
        let action = match self.host.allows(player, action, project) {
            Ok(action) => action,
            // The host changed their mind since it came in.
            Err(refusal) => return self.host.answer(player, id, Err(refusal.text)),
        };
        let players = self.host.players();
        let who = players.iter().find(|p| p.id == player).expect("somebody");
        assert!(!who.muted && who.rights != Rights::Listen);
        let (before, was_playing) = (project.clone(), self.session.playing);
        let cmds = self.session.dispatch(action.clone());
        let after = &self.session.view.project;
        let moved = self.session.seek.is_some() || self.session.playing != was_playing;
        assert!(
            !moved || who.rights == Rights::Control || self.host.settings().everyone_transport,
            "{action:?}"
        );
        if who.rights == Rights::Play {
            let mut allowed = before;
            allowed.next_id = after.next_id;
            let mine = |p: &Project| p.tracks.iter().position(|t| Some(t.id) == who.track);
            if let (Some(i), Some(j)) = (mine(&allowed), mine(after)) {
                assert_eq!(allowed.tracks[i].mix.solo, after.tracks[j].mix.solo);
                allowed.tracks[i] = after.tracks[j].clone();
            }
            assert_eq!(
                &allowed, after,
                "{action:?} reached further than track {:?}",
                who.track
            );
        }
        self.told.wishes += 1;
        self.follow(player, &cmds);
        self.host.answer(player, id, Ok(()));
    }

    // -------------------------------------------------------- afterwards

    pub fn check_everybody_agrees(&self) {
        assert!(
            self.engine.silent(),
            "{} notes hang at the host's",
            self.engine.held()
        );
        let view = &self.session.view;
        let song = serde_json::to_string(&view.project).unwrap();
        let song: serde_json::Value = serde_json::from_str(&song).unwrap();
        for guest in &self.guests {
            assert!(guest.engine.silent(), "{} hears a hanging note", guest.name);
            if guest.nature != Nature::Honest {
                continue;
            }
            if guest.blocked_until.is_some_and(|until| self.now < until) {
                assert!(
                    !guest.is_in(),
                    "removed {} came back before cool-down",
                    guest.name
                );
                continue;
            }
            assert!(guest.is_in(), "{} is not back", guest.name);
            assert_eq!(
                guest.doc["project"], song,
                "{} has another song",
                guest.name
            );
            assert_eq!(guest.doc["view"]["canUndo"], json!(view.can_undo));
            let mut players = self.host.players();
            // Connection quality is only told now and then.
            let forget = |p: &mut JamPlayer| (p.link, p.delay_ms) = (LinkQuality::New, None);
            players.iter_mut().for_each(forget);
            let mut theirs = guest.players.clone();
            theirs.iter_mut().for_each(forget);
            assert_eq!(theirs, players);
        }
    }

    pub fn lateness(&self) -> Lateness {
        let count = self.errors.len();
        Lateness {
            count,
            mean: self.errors.iter().sum::<f64>() / count.max(1) as f64,
            worst: self.errors.iter().copied().fold(0.0, f64::max),
        }
    }
}
