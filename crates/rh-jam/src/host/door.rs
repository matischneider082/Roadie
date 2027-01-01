//! Connections, from the first word to the last.

use super::*;
use crate::{messages::GuestMsg, voices::Voices};
use serde::Serialize;
use serde_json::Value;

/// One connection.
pub(super) struct Line {
    pub stage: Stage,
    pub outbox: Outbox,
    from: IpAddr,
    since: Ms,
    /// When they last said anything.
    pub heard: Ms,
    pub budget: Budget,
}

pub(super) enum Stage {
    /// Has not said hello.
    Silent,
    /// The host has been asked.
    Knocking(Knock),
    /// Has a ticket; the app is about to let them in.
    Returning(PlayerId),
    In(PlayerId),
    /// Is only being told goodbye.
    Leaving,
}

/// How much a connection may send. Generous for the wildest player with six strings bending, far too
/// little to keep the host's computer busy.
pub(super) struct Budget {
    pub bytes: Bucket,
    pub messages: Bucket,
    pub wishes: Bucket,
    /// Beginnings of notes.
    pub notes: Bucket,
    /// Bends and string envelopes.
    pub shapes: Bucket,
    /// Used up by whatever no page of ours would send.
    pub patience: Bucket,
}

impl Budget {
    fn new() -> Self {
        Self {
            // Dragging hundreds of notes sends all of them twenty times a second.
            bytes: Bucket::new(4_000_000.0, 1_000_000.0),
            messages: Bucket::new(800.0, 400.0),
            wishes: Bucket::new(80.0, 40.0),
            notes: Bucket::new(200.0, 100.0),
            shapes: Bucket::new(2400.0, 1200.0),
            patience: Bucket::new(30.0, 1.0),
        }
    }
}

/// The places, knocks and silent ones are all limited. This is for goodbyes, of which somebody who tries
/// secrets can cause many; they take next to no memory.
const MOST_LINES: usize = 256;
const MOST_SILENT: usize = 16;
const MOST_KNOCKING: usize = 8;
/// Maximum number of turned-away/removed addresses remembered at once.
const MOST_BLOCKED: usize = 256;
const HELLO_MS: Ms = 10_000.0;
const KNOCK_MS: Ms = 5.0 * 60_000.0;
/// How long a turned-away or removed non-loopback address is kept from knocking again.
const BLOCK_MS: Ms = 10.0 * 60_000.0;
/// The app lets returning people in at once. If it does not, something is wrong.
const RETURN_MS: Ms = 10_000.0;
/// A wrong secret is answered after this time, so that trying many is no use.
const SLOW_ANSWER_MS: Ms = 1_500.0;
/// What it costs in patience to send something unreadable, or more than anybody needs to. The second can
/// happen to somebody who drags a very long region about.
pub(super) const NONSENSE: f64 = 1.0;
const TOO_MUCH: f64 = 0.1;
/// The hello with everything in it. The first message is read before anybody is known.
const MAX_HELLO: usize = 4096;

const FULL: &str = "The session is full. Eight people can play together.";
const CROWD: &str = "Too many people are at the door. Try again in a minute.";
/// Two knocks from one address are mostly one person with two pages, or two people at home.
const ONE_IS_ASKING: &str =
    "Another page or device here is already asking. The host has to answer that one first.";
const MISBEHAVED: &str = "This page sent something the session does not understand. Reload it.";

impl Host {
    /// A connection was made from this address. False when there are too many; close it without a word.
    pub fn connect(&mut self, now: Ms, conn: ConnId, from: IpAddr) -> bool {
        self.at(now);
        if self.ended || self.lines.len() >= MOST_LINES || self.lines.contains_key(&conn) {
            return false;
        }
        self.make_room();
        self.lines.insert(
            conn,
            Line {
                stage: Stage::Silent,
                outbox: Outbox::default(),
                from,
                since: self.now,
                heard: self.now,
                budget: Budget::new(),
            },
        );
        true
    }

    /// Whoever only holds the door open makes room for the next.
    fn make_room(&mut self) {
        let silent = |line: &Line| matches!(line.stage, Stage::Silent);
        let waiting = self.lines.iter().filter(|(_, line)| silent(line));
        let waiting: Vec<(Ms, ConnId)> = waiting.map(|(conn, l)| (l.since, *conn)).collect();
        if waiting.len() >= MOST_SILENT {
            let oldest = waiting.into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
            oldest.into_iter().for_each(|(_, conn)| self.hang_up(conn));
        }
    }

    /// The largest message this connection may send at the moment, in bytes. Configure the socket
    /// with [`Host::MAX_MESSAGE`] and check this before reading a large message into memory.
    pub fn max_message(&self, conn: ConnId) -> usize {
        match self.lines.get(&conn).map(|line| &line.stage) {
            Some(Stage::In(_)) => Self::MAX_MESSAGE,
            Some(_) => MAX_HELLO,
            None => 0,
        }
    }

    /// Text arrived. `project` is the host's current song; rights are checked against it.
    pub fn receive(&mut self, now: Ms, conn: ConnId, text: &str, project: &Project) {
        self.at(now);
        let (now, limit) = (self.now, self.max_message(conn));
        let Some(line) = self.lines.get_mut(&conn) else {
            return;
        };
        line.heard = now;
        let affordable =
            line.budget.messages.take(now, 1.0) && line.budget.bytes.take(now, text.len() as f64);
        let too_much = text.len() > limit || !affordable;
        match line.stage {
            Stage::Leaving => {}
            Stage::Silent if too_much => self.hang_up(conn),
            Stage::Silent => self.hello(conn, text),
            Stage::In(player) if too_much => self.misunderstood(conn, player, TOO_MUCH),
            Stage::In(player) => match read(text) {
                Some(message) => self.hear(conn, player, message, project),
                None => self.misunderstood(conn, player, NONSENSE),
            },
            Stage::Knocking(_) | Stage::Returning(_) => match read(text).filter(|_| !too_much) {
                Some(GuestMsg::Ping { n, t0, .. }) => line.outbox.pong(now, n, t0),
                Some(GuestMsg::Leave) => self.hang_up(conn),
                _ if line.budget.patience.take(now, 1.0) => {}
                _ => self.hang_up(conn),
            },
        }
    }

    /// Something from a player could not be read, or was too much. An end of a note may have been in
    /// it, so all of theirs end.
    pub(super) fn misunderstood(&mut self, conn: ConnId, player: PlayerId, offence: f64) {
        if self.seat(player).is_some_and(|s| !s.voices.is_empty()) {
            self.silence(player);
        }
        let now = self.now;
        let Some(line) = self.lines.get_mut(&conn) else {
            return;
        };
        if !line.budget.patience.take(now, offence) {
            self.close(Some(conn), 0.0, ClosedWhy::Misbehaved, MISBEHAVED);
        }
    }

    // -------------------------------------------------------- hello

    fn hello(&mut self, conn: ConnId, text: &str) {
        // Looked at piece by piece first: a page of another version may say other things as well,
        // and nobody without the secret learns which.
        let said: Value = serde_json::from_str(text).unwrap_or_default();
        let word = |key: &str| said.get(key).and_then(Value::as_str).unwrap_or("");
        let known = self.whose_ticket(word("ticket"));
        if word("type") != "hello" || (known.is_none() && !self.secret.is(word("secret"))) {
            return self.wrong_link(conn);
        }
        if said.get("protocol").and_then(Value::as_u64) != Some(PROTOCOL as u64) {
            let text = "This page belongs to another version of Roadie. Reload it, or ask for \
                        a new link.";
            return self.close(Some(conn), 0.0, ClosedWhy::OtherVersion, text);
        }
        let Some(GuestMsg::Hello(hello)) = read(text) else {
            return self.close(Some(conn), 0.0, ClosedWhy::Misbehaved, MISBEHAVED);
        };
        // The link for people in the room is not encrypted, so others there can read a ticket on its way. By itself
        // it opens the door only where it was given out. From anywhere else it is a knock like any other.
        let from = self.lines.get(&conn).map(|line| line.from);
        let returning = known.filter(|id| self.seat(*id).map(|s| s.from) == from);
        match returning {
            Some(player) => self.back(conn, player, hello),
            None => self.knock(conn, hello),
        }
    }

    fn whose_ticket(&self, ticket: &str) -> Option<PlayerId> {
        // All of them are compared, whichever fits.
        let mut whose = None;
        for seat in &self.seats {
            if seat.ticket.is(ticket) {
                whose = Some(seat.id);
            }
        }
        whose
    }

    /// Answered slowly, and after a few in a row not at all.
    fn wrong_link(&mut self, conn: ConnId) {
        let when = self.now + SLOW_ANSWER_MS;
        if self.wrong_secrets.take(self.now, 1.0) {
            let text = "This link does not work any more. Ask the host for a new one.";
            return self.close(Some(conn), when, ClosedWhy::WrongLink, text);
        }
        if let Some(line) = self.lines.get_mut(&conn) {
            line.stage = Stage::Leaving;
            line.outbox.close(when, None);
        }
    }

    fn knock(&mut self, conn: ConnId, hello: Hello) {
        let Some(from) = self.lines.get(&conn).map(|line| line.from) else {
            return;
        };
        if !from.is_loopback() {
            if self
                .blocked
                .get(&from)
                .is_some_and(|at| self.now - *at < BLOCK_MS)
            {
                let text = "The host says not now.";
                return self.close(Some(conn), 0.0, ClosedWhy::NotNow, text);
            }
            let already_knocking = self
                .lines
                .values()
                .any(|line| line.from == from && matches!(line.stage, Stage::Knocking(_)));
            if already_knocking {
                return self.close(Some(conn), 0.0, ClosedWhy::Full, ONE_IS_ASKING);
            }
        }
        if self.free_place().is_none() {
            return self.close(Some(conn), 0.0, ClosedWhy::Full, FULL);
        }
        let knocking = self.knocks().len();
        if knocking >= MOST_KNOCKING || !self.knocks.take(self.now, 1.0) {
            return self.close(Some(conn), 0.0, ClosedWhy::Full, CROWD);
        }
        let knock = Knock {
            conn,
            name: names::person(&hello.name),
            sound: (!hello.controller)
                .then_some(hello.sound)
                .flatten()
                .filter(|s| (1..=64).contains(&s.len())),
            makes_sound: !hello.controller && hello.makes_sound,
            controller: hello.controller,
        };
        let waiting = HostMsg::Waiting {
            host: self.name.clone(),
        };
        if let Some(line) = self.lines.get_mut(&conn) {
            line.stage = Stage::Knocking(knock.clone());
            line.outbox.text(self.now, to_text(&waiting));
            self.events.push_back(Event::Knock(knock));
        }
    }

    fn back(&mut self, conn: ConnId, player: PlayerId, hello: Hello) {
        // The old connection may not know yet that it is dead.
        let old = self.seat(player).and_then(|s| s.conn);
        let text = "You are in this session in another window now.";
        self.close(old, 0.0, ClosedWhy::MovedElsewhere, text);
        if let Some(other) = self.returning(player) {
            self.hang_up(other);
        }
        let now = self.now;
        if let Some(seat) = self.seat_mut(player) {
            // Returning never elevates a seat to controller, and controllers stay silent.
            seat.makes_sound = seat.rights != Rights::Control && hello.makes_sound;
            // Ten minutes from now, should they be lost again before they are in.
            seat.away_since = now;
        }
        if let Some(line) = self.lines.get_mut(&conn) {
            line.stage = Stage::Returning(player);
            self.events.push_back(Event::Back { conn, player });
        }
    }

    /// The connection on which this player is about to come back.
    pub(super) fn returning(&self, player: PlayerId) -> Option<ConnId> {
        let is_back = |line: &Line| matches!(line.stage, Stage::Returning(p) if p == player);
        let back = self.lines.iter().find(|(_, line)| is_back(line));
        back.map(|(conn, _)| *conn)
    }

    // -------------------------------------------------------- in

    /// Answer a knock with yes using the session's default rights, or complete [`Event::Back`].
    pub fn let_in(&mut self, now: Ms, conn: ConnId, entry: Entry) -> Result<PlayerId, Problem> {
        self.admit(now, conn, entry, None)
    }

    /// Answer a knock with explicit rights chosen by the host (for example [`Rights::Control`]).
    pub fn let_in_as(
        &mut self,
        now: Ms,
        conn: ConnId,
        entry: Entry,
        rights: Rights,
    ) -> Result<PlayerId, Problem> {
        self.admit(now, conn, entry, Some(rights))
    }

    /// Admit a knocking or returning connection with optional explicit rights from the host.
    fn admit(
        &mut self,
        now: Ms,
        conn: ConnId,
        entry: Entry,
        explicit: Option<Rights>,
    ) -> Result<PlayerId, Problem> {
        self.at(now);
        let line = self.lines.get(&conn).ok_or(Problem::NotThere)?;
        let player = match &line.stage {
            Stage::Returning(player) => *player,
            Stage::Knocking(knock) => {
                let (knock, from) = (knock.clone(), line.from);
                self.new_seat(knock, from, entry.ticket, explicit)?
            }
            _ => return Err(Problem::NotThere),
        };
        // Everybody else has to know the song that the new one gets.
        self.follow_song(self.now, HOST, &[], entry.view);
        let is_there = |id: &TrackId| entry.view.project.tracks.iter().any(|t| t.id == *id);
        let link = Link::default();
        let seat = self.seat_mut(player).ok_or(Problem::NotThere)?;
        seat.conn = Some(conn);
        if seat.rights == Rights::Control {
            seat.track = None;
            seat.makes_sound = false;
        } else {
            seat.track = entry.track.or(seat.track).filter(is_there);
        }
        // The way here may be another one than before.
        seat.link = link;
        self.forget_paces(player);
        self.begin_listening(player);
        self.welcome(conn, player, entry.view);
        self.players_changed();
        self.ask_for_track(player);
        Ok(player)
    }

    fn welcome(&mut self, conn: ConnId, player: PlayerId, view: &SessionView) {
        let Some(ticket) = self.seat(player).map(|s| s.ticket.to_text()) else {
            return;
        };
        let (players, transport) = (self.players(), self.follower.now());
        let song = self.song.get_or_insert_with(|| Song::new(view));
        let welcome = WelcomeText {
            kind: "welcome",
            protocol: PROTOCOL,
            you: player,
            ticket: &ticket,
            players,
            settings: self.settings,
            seq: song.seq,
            project: &song.project,
            view: &song.view,
            transport,
        };
        let text = serde_json::to_string(&welcome).unwrap_or_default().into();
        let now = self.now;
        if let Some(line) = self.lines.get_mut(&conn) {
            line.stage = Stage::In(player);
            line.heard = now;
            line.outbox.welcome(now, text);
        }
    }

    fn new_seat(
        &mut self,
        knock: Knock,
        from: IpAddr,
        ticket: [u8; 16],
        explicit: Option<Rights>,
    ) -> Result<PlayerId, Problem> {
        // Whoever closes the page and opens the link again has no ticket any more, but they are still one person:
        // they get their own place and track, muted if they were.
        let name = knock.name.to_lowercase();
        let is_them = |s: &Seat| s.conn.is_none() && s.name.to_lowercase() == name;
        let them = self
            .seats
            .iter()
            .find(|s| is_them(s) && self.returning(s.id).is_none());
        let (track, muted) = them.map_or((None, false), |s| (s.track, s.muted));
        let id = them
            .map(|s| s.id)
            .or_else(|| self.free_place())
            .ok_or(Problem::Full)?;
        // Never auto-grant Rights::Control without explicit host approval.
        let rights = explicit.unwrap_or(match self.settings.rights {
            Rights::Control => Rights::Play,
            default => default,
        });
        let is_controller = rights == Rights::Control;
        // If it was kept for somebody who is away, they have to knock again.
        self.seats.retain(|s| s.id != id);
        self.forget_paces(id);
        let mut taken: Vec<&str> = self.seats.iter().map(|s| s.name.as_str()).collect();
        taken.push(&self.name);
        let name = names::unique(knock.name, &taken);
        self.seats.push(Seat {
            id,
            name,
            ticket: Secret::new(ticket),
            from,
            conn: None,
            away_since: self.now,
            rights,
            muted,
            track: if is_controller { None } else { track },
            sound: if is_controller { None } else { knock.sound },
            makes_sound: !is_controller && knock.makes_sound,
            link: Link::default(),
            voices: Voices::default(),
        });
        self.seats.sort_by_key(|s| s.id);
        Ok(id)
    }

    /// An empty place, or that of whoever has been away longest.
    fn free_place(&self) -> Option<PlayerId> {
        let mut places = HOST + 1..=MAX_PLAYERS as PlayerId;
        places.find(|id| self.seat(*id).is_none()).or_else(|| {
            let away = self.seats.iter().filter(|s| s.conn.is_none());
            let away = away.filter(|s| self.returning(s.id).is_none());
            away.min_by(|a, b| a.away_since.total_cmp(&b.away_since))
                .map(|s| s.id)
        })
    }

    // -------------------------------------------------------- out

    /// Answer a knock with not now.
    pub fn turn_away(&mut self, now: Ms, conn: ConnId) {
        self.at(now);
        let from = self
            .lines
            .get(&conn)
            .filter(|line| matches!(line.stage, Stage::Knocking(_)))
            .map(|line| line.from);
        if let Some(from) = from {
            self.block_address(from);
            let text = "The host says not now.";
            self.close(Some(conn), 0.0, ClosedWhy::NotNow, text);
        }
    }

    /// Remember a turned-away or removed non-loopback address for ten minutes so it cannot jam the door.
    pub(super) fn block_address(&mut self, from: IpAddr) {
        if from.is_loopback() {
            return;
        }
        self.prune_blocked();
        if !self.blocked.contains_key(&from) && self.blocked.len() >= MOST_BLOCKED {
            if let Some(oldest) = self
                .blocked
                .iter()
                .min_by(|a, b| a.1.total_cmp(b.1))
                .map(|(ip, _)| *ip)
            {
                self.blocked.remove(&oldest);
            }
        }
        self.blocked.insert(from, self.now);
    }

    /// Drop expired address blocks once their ten-minute cool-down has elapsed.
    pub(super) fn prune_blocked(&mut self) {
        let now = self.now;
        self.blocked.retain(|_, at| now - *at < BLOCK_MS);
    }

    /// The connection is gone.
    pub fn disconnect(&mut self, now: Ms, conn: ConnId) {
        self.at(now);
        match self.lines.remove(&conn).map(|line| line.stage) {
            Some(Stage::Knocking(_)) => self.events.push_back(Event::KnockGone { conn }),
            Some(Stage::In(player)) => self.gone(player),
            _ => {}
        }
    }

    /// This player is away from now on. Their place is kept.
    pub(super) fn gone(&mut self, player: PlayerId) {
        let now = self.now;
        if let Some(seat) = self.seat_mut(player) {
            (seat.conn, seat.away_since) = (None, now);
            self.silence(player);
            self.players_changed();
        }
    }

    /// Say why, then nothing more.
    pub(super) fn close(&mut self, conn: Option<ConnId>, when: Ms, why: ClosedWhy, text: &str) {
        let Some(line) = conn.and_then(|conn| self.lines.get_mut(&conn)) else {
            return;
        };
        let stage = std::mem::replace(&mut line.stage, Stage::Leaving);
        let closed = Closed {
            why,
            text: text.to_owned(),
            come_back: why == ClosedWhy::TooSlow,
        };
        line.outbox.close(when, Some(closed));
        if let Stage::In(player) = stage {
            self.gone(player);
        }
    }

    /// End a connection without a word.
    pub(super) fn hang_up(&mut self, conn: ConnId) {
        let Some(line) = self.lines.get_mut(&conn) else {
            return;
        };
        line.outbox.close(0.0, None);
        match std::mem::replace(&mut line.stage, Stage::Leaving) {
            Stage::Knocking(_) => self.events.push_back(Event::KnockGone { conn }),
            Stage::In(player) => self.gone(player),
            _ => {}
        }
    }

    /// What to send next. Ask only when the socket can take it: what waits here can still be
    /// thinned out for a slow connection, and never holds up anybody else.
    pub fn next_message(&mut self, now: Ms, conn: ConnId) -> Option<Outgoing> {
        self.at(now);
        self.lines.get_mut(&conn)?.outbox.next(self.now)
    }

    /// People at the door, first come first.
    pub fn knocks(&self) -> Vec<Knock> {
        let lines = self.lines.values().filter_map(|line| match &line.stage {
            Stage::Knocking(knock) => Some((line.since, knock)),
            _ => None,
        });
        let mut knocks: Vec<_> = lines.collect();
        knocks.sort_by(|a, b| a.0.total_cmp(&b.0));
        knocks.into_iter().map(|(_, knock)| knock.clone()).collect()
    }

    // -------------------------------------------------------- now and then

    pub(super) fn watch_the_door(&mut self) {
        self.prune_blocked();
        let now = self.now;
        let late = |line: &Line, limit: Ms| now - line.heard > limit;
        let mut tired = vec![];
        for (conn, line) in &self.lines {
            match line.stage {
                Stage::Silent if late(line, HELLO_MS) => tired.push((*conn, false)),
                Stage::Returning(_) if late(line, RETURN_MS) => tired.push((*conn, false)),
                Stage::Knocking(_) if now - line.since > KNOCK_MS => tired.push((*conn, true)),
                _ => {}
            }
        }
        for (conn, knocked) in tired {
            if knocked {
                let text = "Nobody has answered. Ask the host, then try again.";
                self.events.push_back(Event::KnockGone { conn });
                self.close(Some(conn), 0.0, ClosedWhy::NotNow, text);
            } else {
                self.hang_up(conn);
            }
        }
    }

    pub(super) fn give_up_slow_lines(&mut self) {
        let now = self.now;
        let slow = self.lines.iter().filter(|(_, l)| l.outbox.hopeless(now));
        for conn in slow.map(|(conn, _)| *conn).collect::<Vec<_>>() {
            let text = "Your connection could not keep up. Coming back.";
            self.close(Some(conn), 0.0, ClosedWhy::TooSlow, text);
        }
    }

    pub(super) fn free_old_seats(&mut self) {
        let now = self.now;
        let before = self.seats.len();
        self.seats
            .retain(|s| s.conn.is_some() || now - s.away_since < KEEP_SEAT_MS);
        if self.seats.len() != before {
            self.players_changed();
        }
    }
}

/// [`HostMsg::Welcome`], written straight from the song. A long one is many megabytes of JSON, which
/// should not be built twice while the host is playing.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WelcomeText<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    protocol: u32,
    you: PlayerId,
    ticket: &'a str,
    players: Vec<JamPlayer>,
    settings: JamSettings,
    seq: u32,
    project: &'a Project,
    view: &'a GuestView,
    transport: JamTransport,
}

/// Turn text into a message, or nothing. Numbers are looked at before they are squeezed into smaller
/// types, where 1e300 would become infinity.
pub(super) fn read(text: &str) -> Option<GuestMsg> {
    let value: Value = serde_json::from_str(text).ok()?;
    is_sane(&value).then(|| serde_json::from_value(value).ok())?
}

fn is_sane(value: &Value) -> bool {
    match value {
        Value::Number(n) => n.as_f64().is_some_and(|n| n.abs() < 1e15),
        Value::Array(list) => list.iter().all(is_sane),
        Value::Object(map) => map.values().all(is_sane),
        _ => true,
    }
}
