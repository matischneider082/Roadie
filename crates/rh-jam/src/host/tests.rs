use super::*;
use crate::fixtures;
use rh_model::{Cycle, Hearing, NoteId, PerfEvent, RemoteCommand, TransportState, MAX_TRACKS};
use std::net::Ipv4Addr;

const SECRET: [u8; 16] = [7; 16];
/// Where guests connect from, unless it says otherwise.
const THEIRS: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30));
const ANOTHER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 31));

/// A live session, its song, and a clock that only moves when told.
struct Stage {
    host: Host,
    view: SessionView,
    now: Ms,
    conns: ConnId,
}

/// A guest who is in.
#[derive(Clone, Copy)]
struct Player {
    conn: ConnId,
    id: PlayerId,
    track: TrackId,
}

fn hello(secret: &str, name: &str, ticket: Option<&str>) -> String {
    hello_as(secret, name, ticket, false)
}

/// Build a JSON hello message with an optional companion-controller flag.
fn hello_as(secret: &str, name: &str, ticket: Option<&str>, controller: bool) -> String {
    let hello = GuestMsg::Hello(Hello {
        protocol: PROTOCOL,
        secret: Hidden(secret.into()),
        name: name.into(),
        sound: Some("velvet-room".into()),
        app: "test".into(),
        makes_sound: !controller,
        ticket: ticket.map(|t| Hidden(t.into())),
        controller,
    });
    serde_json::to_string(&hello).unwrap()
}

fn on(note: NoteId) -> PerfEvent {
    PerfEvent::On {
        note,
        key: 60,
        vel: 90,
        string: 1,
    }
}

fn off(note: NoteId) -> PerfEvent {
    PerfEvent::Off { note }
}

impl Stage {
    fn new() -> Self {
        let mut stage = Self {
            host: Host::new(Secret::new(SECRET), "Mira", JamSettings::default()),
            view: fixtures::view(),
            now: 1000.0,
            conns: 0,
        };
        stage.follow();
        stage.events();
        stage
    }

    fn follow(&mut self) {
        self.view.revision += 1;
        self.host.follow_song(self.now, HOST, &[], &self.view);
    }

    fn connect(&mut self) -> ConnId {
        self.connect_from(THEIRS)
    }

    fn connect_from(&mut self, address: IpAddr) -> ConnId {
        self.conns += 1;
        assert!(self.host.connect(self.now, self.conns, address));
        self.conns
    }

    fn say(&mut self, conn: ConnId, text: &str) {
        self.host.receive(self.now, conn, text, &self.view.project);
    }

    fn send(&mut self, from: Player, message: &GuestMsg) {
        self.say(from.conn, &serde_json::to_string(message).unwrap());
    }

    fn play(&mut self, from: Player, events: &[PerfEvent]) {
        let note = |ev: &PerfEvent| PlayedNote { tick: 0.0, ev: *ev };
        let notes = events.iter().map(note).collect();
        let track = from.track;
        self.send(
            from,
            &GuestMsg::Notes {
                track,
                notes,
                run: None,
            },
        );
    }

    fn wait(&mut self, ms: Ms) {
        self.now += ms;
        self.host.tick(self.now);
    }

    fn events(&mut self) -> Vec<Event> {
        std::iter::from_fn(|| self.host.next_event()).collect()
    }

    /// Commands for the host's engine; everything else that happened is dropped.
    fn engine(&mut self) -> Vec<EngineCmd> {
        let engine = |event| match event {
            Event::Engine(cmd) => Some(cmd),
            _ => None,
        };
        self.events().into_iter().filter_map(engine).collect()
    }

    /// Everything on its way to a connection, and whether it is closed after that.
    fn sent(&mut self, conn: ConnId) -> (Vec<HostMsg>, bool) {
        let mut messages = vec![];
        while let Some(out) = self.host.next_message(self.now, conn) {
            match out {
                Outgoing::Text(text) => messages.push(serde_json::from_str(&text).unwrap()),
                Outgoing::Close => return (messages, true),
            }
        }
        (messages, false)
    }

    fn knock(&mut self, name: &str) -> ConnId {
        self.knock_from(THEIRS, name)
    }

    /// Connect from a specific IP address and send a valid guest hello.
    fn knock_from(&mut self, address: IpAddr, name: &str) -> ConnId {
        let conn = self.connect_from(address);
        self.say(conn, &hello(&Secret::new(SECRET).to_text(), name, None));
        conn
    }

    fn let_in(&mut self, conn: ConnId, track: Option<TrackId>) -> Result<PlayerId, Problem> {
        let entry = Entry {
            ticket: [conn as u8; 16],
            track,
            view: &self.view,
        };
        self.host.let_in(self.now, conn, entry)
    }

    /// Everything from the link to playing.
    fn join(&mut self, name: &str, track: TrackId) -> Player {
        let conn = self.knock(name);
        let id = self.let_in(conn, Some(track)).unwrap();
        self.sent(conn);
        self.events();
        Player { conn, id, track }
    }

    fn ticket(&self, player: Player) -> String {
        Secret::new([player.conn as u8; 16]).to_text()
    }

    fn come_back(&mut self, player: Player) -> Player {
        let ticket = self.ticket(player);
        let conn = self.connect();
        self.say(conn, &hello("", player_name(player), Some(&ticket)));
        let back = Event::Back {
            conn,
            player: player.id,
        };
        assert!(self.events().contains(&back));
        assert_eq!(self.let_in(conn, None), Ok(player.id));
        Player { conn, ..player }
    }

    /// Several pings that all say the same about the connection.
    fn measure(&mut self, player: Player, delay_ms: f32) {
        for n in 0..8 {
            let link = Some(LinkReport {
                delay_ms,
                jitter_ms: 0.0,
            });
            self.now += 100.0;
            self.send(player, &GuestMsg::Ping { n, t0: 0.0, link });
        }
    }

    /// What the host's engine shows now. Returns the run of the transport that guests hear about.
    fn song(&mut self, state: TransportState, tick: f64) -> u32 {
        let status = EngineStatus {
            state,
            tick,
            ..EngineStatus::default()
        };
        self.host
            .follow_transport(self.now, &status, &self.view.project);
        self.host.follower.now().run
    }

    /// Strike and end a note that was heard here, and see what the engine is told about it.
    fn late_note(&mut self, from: Player, run: Option<u32>, tick: f64) -> (Hearing, f64) {
        let notes = [on(1), off(1)].map(|ev| PlayedNote { tick, ev }).to_vec();
        let track = from.track;
        self.send(from, &GuestMsg::Notes { track, notes, run });
        let told = self.engine();
        let EngineCmd::Guest {
            hearing,
            tick,
            later,
            ..
        } = told[0]
        else {
            panic!("{told:?}")
        };
        assert_eq!(told.len(), 2);
        assert!(!later || hearing == Hearing::Now);
        (hearing, tick)
    }

    /// The song goes round.
    fn cycle(&mut self) {
        self.view.project.cycle = Cycle {
            on: true,
            start: 0,
            end: 7680,
        };
        let status = EngineStatus {
            state: TransportState::Playing,
            tick: 960.0,
            ..EngineStatus::default()
        };
        self.host
            .follow_transport(self.now, &status, &self.view.project);
    }
}

fn player_name(_: Player) -> &'static str {
    "Somebody"
}

/// Played while the song stands still.
fn guest(player: Player, tick: f64, later: bool, ev: PerfEvent) -> EngineCmd {
    EngineCmd::Guest {
        player: player.id,
        track: player.track,
        tick,
        later,
        hearing: Hearing::Apart,
        ev,
    }
}

fn closed(messages: &[HostMsg]) -> Option<ClosedWhy> {
    match messages.last() {
        Some(HostMsg::Closed(closed)) => Some(closed.why),
        _ => None,
    }
}

// -------------------------------------------------------- the door

#[test]
fn nobody_gets_in_without_the_hosts_yes() {
    let mut stage = Stage::new();
    let conn = stage.knock("  Ana\u{0} ");
    let knock = Knock {
        conn,
        name: "Ana".into(),
        sound: Some("velvet-room".into()),
        makes_sound: true,
        controller: false,
    };
    assert_eq!(stage.events(), [Event::Knock(knock.clone())]);
    assert_eq!(stage.host.knocks(), [knock]);
    let (messages, _) = stage.sent(conn);
    assert_eq!(
        messages,
        [HostMsg::Waiting {
            host: "Mira".into()
        }]
    );

    // Whatever they try before that does nothing.
    let early = Player {
        conn,
        id: 2,
        track: 2,
    };
    stage.play(early, &[on(1)]);
    stage.send(
        early,
        &GuestMsg::Wish {
            id: 1,
            action: Action::PlayStop,
        },
    );
    assert_eq!(stage.events(), []);
    assert_eq!(stage.host.players().len(), 1);

    assert_eq!(stage.let_in(conn, Some(2)), Ok(2));
    let (messages, _) = stage.sent(conn);
    let HostMsg::Welcome(welcome) = &messages[0] else {
        panic!("{messages:?}")
    };
    assert_eq!((welcome.you, welcome.players.len()), (2, 2));
    assert_eq!(welcome.players[1].track, Some(2));
    let song: Project = serde_json::from_value(welcome.project.clone()).unwrap();
    assert_eq!(song, stage.view.project);
    assert_eq!(
        stage.let_in(conn, None),
        Err(Problem::NotThere),
        "only once"
    );
}

#[test]
fn turning_somebody_away_is_polite() {
    let mut stage = Stage::new();
    let conn = stage.knock("Ana");
    stage.host.turn_away(stage.now, conn);
    let (messages, is_closed) = stage.sent(conn);
    assert_eq!(
        (closed(&messages), is_closed),
        (Some(ClosedWhy::NotNow), true)
    );
    assert_eq!(stage.let_in(conn, None), Err(Problem::NotThere));
}

#[test]
fn a_wrong_secret_is_answered_slowly_and_then_not_at_all() {
    let mut stage = Stage::new();
    let mut answers = vec![];
    for _ in 0..7 {
        let conn = stage.connect();
        stage.say(conn, &hello(&"0".repeat(32), "Eve", None));
        assert_eq!(stage.sent(conn), (vec![], false), "not at once");
        stage.wait(1500.0);
        let (messages, is_closed) = stage.sent(conn);
        assert!(is_closed);
        answers.push(closed(&messages));
        stage.host.disconnect(stage.now, conn);
    }
    let wrong = Some(ClosedWhy::WrongLink);
    assert_eq!(answers[..5], [wrong; 5]);
    assert_eq!(answers[5..], [None; 2]);
    assert_eq!(stage.events(), [], "the host is not bothered");
    // The right one still works at once.
    let conn = stage.knock("Ana");
    assert!(!stage.sent(conn).0.is_empty());
}

#[test]
fn another_version_is_told_so_but_only_with_the_secret() {
    let mut stage = Stage::new();
    let secret = Secret::new(SECRET).to_text();
    for (secret, why) in [
        (secret.as_str(), ClosedWhy::OtherVersion),
        ("", ClosedWhy::WrongLink),
    ] {
        let conn = stage.connect();
        stage.say(
            conn,
            &format!(r#"{{"type":"hello","protocol":99,"secret":"{secret}","new":[1]}}"#),
        );
        stage.wait(2000.0);
        assert_eq!(closed(&stage.sent(conn).0), Some(why));
    }
}

#[test]
fn a_door_that_is_only_held_open_does_not_keep_others_out() {
    let mut stage = Stage::new();
    let conns: Vec<ConnId> = (0..40).map(|_| stage.connect()).collect();
    assert_eq!(
        stage.sent(conns[0]),
        (vec![], true),
        "the oldest makes room"
    );
    let conn = stage.knock("Ana");
    assert_eq!(stage.events().len(), 1);
    stage.wait(11_000.0);
    assert!(stage.sent(conns[39]).1, "no hello for ten seconds");
    assert!(!stage.sent(conn).1);
    for _ in 0..1000 {
        stage.conns += 1;
        stage.host.connect(stage.now, stage.conns, THEIRS);
    }
    assert!(stage.host.lines.len() <= 256);
}

#[test]
fn guessing_secrets_does_not_block_the_door() {
    let mut stage = Stage::new();
    for _ in 0..200 {
        let conn = stage.connect();
        stage.say(conn, &hello(&"0".repeat(32), "Eve", None));
        stage.wait(10.0);
    }
    let conn = stage.knock("Ana");
    assert_eq!(stage.sent(conn).0.len(), 1);
    assert_eq!(stage.host.knocks().len(), 1);
}

#[test]
fn eight_can_play_and_the_ninth_hears_why_not() {
    let mut stage = Stage::new();
    let players: Vec<Player> = (0..7).map(|_| stage.join("Ana", 2)).collect();
    let names: Vec<String> = stage.host.players().into_iter().map(|p| p.name).collect();
    assert_eq!(
        names,
        ["Mira", "Ana", "Ana 2", "Ana 3", "Ana 4", "Ana 5", "Ana 6", "Ana 7"]
    );
    let colors: std::collections::HashSet<String> =
        stage.host.players().into_iter().map(|p| p.color).collect();
    assert_eq!(colors.len(), 8);
    let conn = stage.knock("Ben");
    assert_eq!(closed(&stage.sent(conn).0), Some(ClosedWhy::Full));

    // A place kept for somebody who is away is given up when it is needed.
    stage.host.disconnect(stage.now, players[3].conn);
    stage.now += 5.0;
    stage.host.disconnect(stage.now, players[1].conn);
    let ben = stage.join("Ben", 2);
    assert_eq!(ben.id, players[3].id);
    let ticket = stage.ticket(players[3]);
    let conn = stage.connect();
    stage.say(conn, &hello("", "Ana", Some(&ticket)));
    stage.wait(2000.0);
    assert_eq!(closed(&stage.sent(conn).0), Some(ClosedWhy::WrongLink));
}

/// Leaving is not a lost connection: whoever comes again is one person and not two.
#[test]
fn whoever_leaves_frees_their_place_and_their_name() {
    let mut stage = Stage::new();
    let (ana, ben) = (stage.join("Ana", 2), stage.join("Ben", 3));
    stage.host.mute(ana.id, true);
    stage.events();
    stage.sent(ben.conn);
    stage.send(ana, &GuestMsg::Leave);
    assert!(stage.sent(ana.conn).1, "the connection is closed");
    assert!(stage.events().contains(&Event::PlayersChanged));
    let names = |stage: &Stage| -> Vec<String> {
        stage.host.players().into_iter().map(|p| p.name).collect()
    };
    assert_eq!(names(&stage), ["Mira", "Ben"]);
    let news = stage.sent(ben.conn).0;
    let told = news.iter().rev().find_map(|m| match m {
        HostMsg::Players { players, .. } => Some(players.len()),
        _ => None,
    });
    assert_eq!(told, Some(2), "the others hear of it");
    assert_eq!(stage.view.project.tracks.len(), 3, "what they played stays");

    // They have to be let in like anybody else, and are the same again.
    let ticket = stage.ticket(ana);
    let conn = stage.connect();
    stage.say(conn, &hello("", "Ana", Some(&ticket)));
    stage.wait(2000.0);
    assert_eq!(closed(&stage.sent(conn).0), Some(ClosedWhy::WrongLink));
    let again = stage.join("Ana", 2);
    assert_eq!(names(&stage), ["Mira", "Ana", "Ben"]);
    let players = stage.host.players();
    let player = players.iter().find(|p| p.id == again.id).unwrap();
    assert!(!player.muted && player.track == Some(2));

    // Whoever is lost still has a place.
    stage.host.disconnect(stage.now, again.conn);
    assert_eq!(names(&stage), ["Mira", "Ana", "Ben"]);
}

/// A page that was closed has lost its ticket. Once the host has let them in, they are who they were.
#[test]
fn whoever_opens_the_link_again_gets_their_old_place() {
    let mut stage = Stage::new();
    let (ana, _ben) = (stage.join("Ana", 2), stage.join("Ben", 3));
    stage.host.mute(ana.id, true);
    stage.host.set_rights(ana.id, Rights::Change);
    stage.host.disconnect(stage.now, ana.conn);
    let conn = stage.knock("ana");
    assert_eq!(stage.host.players().len(), 3, "nobody is in without a yes");
    assert_eq!(stage.let_in(conn, None), Ok(ana.id));
    let players = stage.host.players();
    assert_eq!(players.len(), 3);
    let back = players.iter().find(|p| p.id == ana.id).unwrap();
    assert!(back.muted && back.track == Some(2));
    // What they may do is what the host gives to anybody new, not what the one before them had.
    assert_ne!(back.rights, Rights::Change);

    // Somebody who is there keeps their place, whoever else comes under their name.
    let other = stage.join("Ana", 2);
    assert_ne!(other.id, ana.id);
    assert_eq!(stage.host.players().len(), 4);
}

#[test]
fn a_crowd_at_the_door_is_kept_small() {
    let mut stage = Stage::new();
    let conns: Vec<ConnId> = (0..12u8)
        .map(|i| stage.knock_from(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30 + i)), "Ana"))
        .collect();
    assert_eq!(stage.host.knocks().len(), 8);
    assert_eq!(closed(&stage.sent(conns[11]).0), Some(ClosedWhy::Full));
}

// -------------------------------------------------------- coming back

#[test]
fn a_ticket_opens_the_door_for_ten_minutes() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.host.set_rights(ana.id, Rights::Change);
    stage.host.disconnect(stage.now, ana.conn);
    assert_eq!(stage.host.players()[1].link, LinkQuality::Away);
    stage.wait(9.0 * 60_000.0);
    let ana = stage.come_back(ana);
    let me = &stage.host.players()[1];
    assert_eq!((me.rights, me.track), (Rights::Change, Some(2)));
    assert_eq!((me.name.as_str(), me.link), ("Ana", LinkQuality::New));

    stage.host.disconnect(stage.now, ana.conn);
    stage.wait(10.0 * 60_000.0 + 1.0);
    assert_eq!(stage.host.players().len(), 1);
    let ticket = stage.ticket(ana);
    let conn = stage.connect();
    stage.say(conn, &hello("", "Ana", Some(&ticket)));
    stage.wait(2000.0);
    assert_eq!(closed(&stage.sent(conn).0), Some(ClosedWhy::WrongLink));
}

#[test]
fn a_new_connection_takes_over_from_one_that_does_not_know_it_is_dead() {
    let mut stage = Stage::new();
    let old = stage.join("Ana", 2);
    stage.play(old, &[on(1)]);
    let new = stage.come_back(old);
    assert_eq!(
        closed(&stage.sent(old.conn).0),
        Some(ClosedWhy::MovedElsewhere)
    );
    // What still arrives on the old one, and its end, change nothing.
    stage.events();
    stage.play(old, &[on(2)]);
    stage.host.disconnect(stage.now, old.conn);
    assert_eq!(stage.events(), []);
    stage.play(new, &[on(3)]);
    assert_eq!(stage.engine().len(), 1);
}

/// On the link that is not encrypted, others in the same network can read tickets and the secret.
#[test]
fn a_ticket_from_another_address_is_only_a_knock() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let ticket = stage.ticket(ana);
    let secret = Secret::new(SECRET).to_text();
    let eavesdroppers = [
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, 31)),
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, 32)),
    ];
    // While she plays, and while she is away.
    for (secret, stranger) in ["", &secret].into_iter().zip(eavesdroppers) {
        let conn = stage.connect_from(stranger);
        stage.say(conn, &hello(secret, "Ana", Some(&ticket)));
        assert!(matches!(stage.events()[..], [Event::Knock(_)]));
        let (messages, is_closed) = stage.sent(conn);
        assert!(matches!(messages[..], [HostMsg::Waiting { .. }]) && !is_closed);
        assert_eq!(stage.sent(ana.conn), (vec![], false), "she stays");
        stage.host.turn_away(stage.now, conn);
        stage.host.disconnect(stage.now, ana.conn);
        stage.events();
    }
    // It is still good for her.
    let ana = stage.come_back(ana);

    // When it is her own address that has changed, a yes gives her place back.
    stage.host.disconnect(stage.now, ana.conn);
    let moved = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 33));
    let conn = stage.connect_from(moved);
    stage.say(conn, &hello("", "Ana", Some(&ticket)));
    assert_eq!(stage.let_in(conn, None), Ok(ana.id));
    assert_eq!(stage.host.players()[1].track, Some(ana.track));
}

#[test]
fn a_removed_player_cannot_come_back_unasked() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.host.remove(stage.now, ana.id);
    assert_eq!(closed(&stage.sent(ana.conn).0), Some(ClosedWhy::Removed));
    assert_eq!(stage.host.players().len(), 1);
    let ticket = stage.ticket(ana);
    let secret = Secret::new(SECRET).to_text();
    stage.events();

    // Immediately from the same address, the ten-minute block refuses the knock outright.
    let immediate = stage.connect();
    stage.say(immediate, &hello(&secret, "Ana", Some(&ticket)));
    assert_eq!(closed(&stage.sent(immediate).0), Some(ClosedWhy::NotNow));
    assert_eq!(stage.events(), []);

    // Even from another address (or after ten minutes), the old ticket only produces a knock.
    let other = stage.connect_from(ANOTHER);
    stage.say(other, &hello(&secret, "Ana", Some(&ticket)));
    assert!(matches!(stage.events()[..], [Event::Knock(_)]), "ask again");
}

#[test]
fn the_end_is_the_end_for_everybody() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let waiting = stage.knock("Ben");
    stage.play(ana, &[on(1)]);
    stage.events();
    stage.host.end(stage.now);
    assert_eq!(stage.engine(), [EngineCmd::GuestLeft { player: ana.id }]);
    for conn in [ana.conn, waiting] {
        let (messages, is_closed) = stage.sent(conn);
        assert_eq!(
            (closed(&messages), is_closed),
            (Some(ClosedWhy::SessionEnded), true)
        );
    }
    assert!(!stage.host.connect(stage.now, 999, THEIRS));
    assert_eq!(stage.let_in(waiting, None), Err(Problem::NotThere));
}

#[test]
fn somebody_removed_on_their_way_back_stays_out() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.host.disconnect(stage.now, ana.conn);
    let ticket = stage.ticket(ana);
    let conn = stage.connect();
    stage.say(conn, &hello("", "Ana", Some(&ticket)));
    stage.host.remove(stage.now, ana.id);
    assert_eq!(stage.let_in(conn, None), Err(Problem::NotThere));
    assert_eq!(closed(&stage.sent(conn).0), Some(ClosedWhy::Removed));
}

#[test]
fn a_ticket_is_never_printed() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let ticket = stage.ticket(ana);
    let new = stage.knock("Ben");
    let events = format!("{:?}", stage.events());
    stage.let_in(new, None).unwrap();
    let out = format!("{:?}", stage.host.next_message(stage.now, new));
    assert!(out.starts_with("Some(Text("), "{out}");
    for secret in [
        ticket,
        stage.ticket(Player { conn: new, ..ana }),
        Secret::new(SECRET).to_text(),
    ] {
        assert!(!out.contains(&secret) && !events.contains(&secret));
    }
}

// -------------------------------------------------------- notes

#[test]
fn notes_go_to_everybody_but_the_one_who_played_them() {
    let mut stage = Stage::new();
    let (ana, ben) = (stage.join("Ana", 2), stage.join("Ben", 3));
    stage.sent(ana.conn);
    stage.play(ana, &[on(1), off(1)]);
    let expected = [
        guest(ana, 0.0, false, on(1)),
        guest(ana, 0.0, false, off(1)),
    ];
    assert_eq!(stage.engine(), expected);
    assert_eq!(stage.sent(ana.conn).0, []);
    let (messages, _) = stage.sent(ben.conn);
    assert!(
        matches!(&messages[..], [HostMsg::Notes { player: 2, track: 2, later: false, notes }] if notes.len() == 2)
    );
    let performed = EngineEvent::Performed {
        time: 0.0,
        tick: 5.0,
        recording: false,
        ev: on(9),
    };
    stage.host.on_engine_event(&performed, Some(1));
    assert_eq!(stage.engine(), []);
    for player in [ana, ben] {
        let (messages, _) = stage.sent(player.conn);
        assert!(matches!(
            &messages[..],
            [HostMsg::Notes {
                player: HOST,
                track: 1,
                ..
            }]
        ));
    }
}

#[test]
fn only_players_play_and_only_on_their_own_track() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.play(Player { track: 1, ..ana }, &[on(1)]);
    stage.play(Player { track: 99, ..ana }, &[on(1)]);
    assert_eq!(stage.engine(), []);
    stage.host.set_rights(ana.id, Rights::Listen);
    stage.events();
    stage.play(ana, &[on(1)]);
    assert_eq!(stage.engine(), []);
}

#[test]
fn whatever_takes_a_player_out_ends_their_notes() {
    type Way = fn(&mut Stage, Player);
    let ways: [(&str, Way); 9] = [
        ("connection lost", |s, p| s.host.disconnect(s.now, p.conn)),
        ("left", |s, p| s.send(p, &GuestMsg::Leave)),
        ("removed", |s, p| s.host.remove(s.now, p.id)),
        ("muted", |s, p| s.host.mute(p.id, true)),
        ("may only listen", |s, p| {
            s.host.set_rights(p.id, Rights::Listen)
        }),
        ("another track", |s, p| s.host.set_track(p.id, Some(1))),
        ("silent for long", |s, _| s.wait(8_000.0)),
        ("nonsense", |s, p| s.say(p.conn, "{]")),
        ("track deleted", |s, _| {
            s.view.project.tracks.remove(1);
            s.follow();
        }),
    ];
    for (name, way) in ways {
        let mut stage = Stage::new();
        let (ana, ben) = (stage.join("Ana", 2), stage.join("Ben", 3));
        stage.play(ana, &[on(1)]);
        stage.events();
        stage.sent(ben.conn);
        way(&mut stage, ana);
        let left = EngineCmd::GuestLeft { player: ana.id };
        assert!(stage.engine().contains(&left), "{name}");
        let silence = HostMsg::Silence { player: ana.id };
        assert!(stage.sent(ben.conn).0.contains(&silence), "{name}");
    }
}

#[test]
fn a_note_struck_twice_ends_once_in_between() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let bend = PerfEvent::Bend {
        note: 7,
        semis: 1.0,
    };
    stage.play(ana, &[off(7), bend, on(7), on(7), off(7), off(7)]);
    let heard: Vec<EngineCmd> = [on(7), off(7), on(7), off(7)]
        .map(|ev| guest(ana, 0.0, false, ev))
        .to_vec();
    assert_eq!(stage.engine(), heard);
}

#[test]
fn a_flood_of_notes_is_cut_but_each_one_that_begins_ends() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    for i in 0..2_000 {
        stage.play(ana, &[on(i), off(i)]);
    }
    let cmds = stage.engine();
    let count = |want: fn(&PerfEvent) -> bool| {
        let is = |c: &&EngineCmd| matches!(c, EngineCmd::Guest { ev, .. } if want(ev));
        cmds.iter().filter(is).count()
    };
    let begun = count(|ev| matches!(ev, PerfEvent::On { .. }));
    assert!((150..=250).contains(&begun), "{begun}");
    assert_eq!(begun, count(|ev| matches!(ev, PerfEvent::Off { .. })));
}

#[test]
fn a_position_nobody_can_have_heard_is_replaced() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.cycle();
    stage.now += 1000.0;
    // Two beats at 120 bpm have passed since tick 960.
    let here = 960.0 + 1920.0;
    // Said to have been heard, and what is believed. Going round, 7690 is 10 and 40 ms ago is 40 ms.
    for (said, believed) in [
        (here - 76.8, here - 76.8),
        (1e12, here),
        (-6000.0, here),
        (here + 3000.0, here),
    ] {
        let note = PlayedNote {
            tick: said,
            ev: on(1),
        };
        let notes = vec![note, PlayedNote { ev: off(1), ..note }];
        stage.send(
            ana,
            &GuestMsg::Notes {
                track: 2,
                notes,
                run: None,
            },
        );
        let cmds = stage.engine();
        let EngineCmd::Guest { tick, .. } = cmds[0] else {
            panic!()
        };
        assert!((tick - believed).abs() < 1e-6, "{said} became {tick}");
    }
}

/// Half a second at 120 bpm.
const BEAT: f64 = 960.0;

#[test]
fn notes_on_their_way_when_the_song_stops_belong_right_before_that() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let run = stage.song(TransportState::Recording, 0.0);
    stage.now += 2000.0;
    // The host presses Stop, and the playhead goes back to where it came from.
    let still = stage.song(TransportState::Stopped, 0.0);
    assert_ne!(run, still);
    stage.now += 80.0;
    let stop = 4.0 * BEAT;
    for (heard, believed) in [
        (stop - 300.0, stop - 300.0),
        // They went on for a moment, until the news reached them.
        (stop + 100.0, stop),
        // Nobody can have heard that.
        (stop + 5000.0, stop),
        (1e12, stop),
    ] {
        let told = stage.late_note(ana, Some(run), heard);
        assert_eq!(told, (Hearing::Before, believed), "{heard}");
    }
    // Now they know that the song stands still, and play all the same.
    for heard in [0.0, 300.0, stop] {
        let told = stage.late_note(ana, Some(still), heard);
        assert_eq!(told, (Hearing::Apart, 0.0));
    }
    // A run nobody has heard of, and a page that does not say.
    for run in [Some(run + 77), Some(u32::MAX), None] {
        assert_eq!(stage.late_note(ana, run, 300.0).0, Hearing::Apart);
    }
    stage.now += 4800.0;
    assert_eq!(
        stage.late_note(ana, Some(run), 300.0).0,
        Hearing::Before,
        "just in time"
    );
    stage.now += 200.0;
    assert_eq!(stage.late_note(ana, Some(run), 300.0).0, Hearing::Apart);
}

#[test]
fn a_new_start_does_not_take_in_notes_from_before_it() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.host.set_settings(JamSettings {
        timing: Timing::OneLoopLater,
        ..JamSettings::default()
    });
    stage.view.project.cycle = Cycle {
        on: true,
        start: 0,
        end: 7680,
    };
    let first = stage.song(TransportState::Playing, 7000.0);
    stage.now += 1000.0;
    let still = stage.song(TransportState::Stopped, 7000.0);
    stage.now += 100.0;
    stage.host.tick(stage.now);
    let second = stage.song(TransportState::Playing, 0.0);
    stage.now += 100.0;
    stage.events();
    // The first run went round and ended at 7000 + 1920 - 7680.
    let heard = stage.late_note(ana, Some(first), 7600.0);
    assert_eq!(heard, (Hearing::Before, 7600.0));
    let heard = stage.late_note(ana, Some(first), 1300.0);
    assert_eq!(heard, (Hearing::Before, 1240.0));
    assert_eq!(
        stage.late_note(ana, Some(still), 0.0).0,
        Hearing::Apart,
        "nobody was counting in"
    );
    let heard = stage.late_note(ana, Some(second), 150.0);
    assert_eq!(heard, (Hearing::Now, 150.0));
    let heard = stage.late_note(ana, None, 150.0);
    assert_eq!(heard, (Hearing::Now, 150.0), "an older page");
}

#[test]
fn the_first_beat_after_a_count_in_counts() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.song(TransportState::Stopped, BEAT);
    let count_in = stage.song(TransportState::CountIn, BEAT);
    let told = stage.late_note(ana, Some(count_in), BEAT);
    assert_eq!(told, (Hearing::Now, BEAT), "eager");
    stage.now += 500.0;
    let run = stage.song(TransportState::Recording, BEAT);
    assert_ne!(run, count_in);
    stage.now += 60.0;
    let told = stage.late_note(ana, Some(count_in), BEAT);
    assert_eq!(
        told,
        (Hearing::Now, BEAT),
        "in time, by the host's speakers"
    );
    stage.now += 400.0;
    let told = stage.late_note(ana, Some(count_in), BEAT);
    assert_eq!(told.0, Hearing::Apart, "too late for the first beat");
}

// -------------------------------------------------------- right away or one loop later

#[test]
fn far_players_are_heard_one_loop_later_while_the_song_goes_round() {
    let mut stage = Stage::new();
    let (far, near) = (stage.join("Ana", 2), stage.join("Ben", 3));
    stage.measure(far, 90.0);
    stage.measure(near, 4.0);
    stage.events();
    let later = |stage: &mut Stage, player, listener: Player| {
        stage.sent(listener.conn);
        stage.play(player, &[on(1), off(1)]);
        let at_host = matches!(stage.engine()[0], EngineCmd::Guest { later: true, .. });
        let (messages, _) = stage.sent(listener.conn);
        let there = messages
            .iter()
            .any(|m| matches!(m, HostMsg::Notes { later: true, .. }));
        (at_host, there)
    };
    assert_eq!(
        later(&mut stage, far, near),
        (false, false),
        "nothing goes round yet"
    );
    stage.cycle();
    stage.events();
    assert_eq!(later(&mut stage, far, near), (true, true));
    // The near one is late only for the far one.
    assert_eq!(later(&mut stage, near, far), (false, true));

    let by_hand = |timing| JamSettings {
        timing,
        ..JamSettings::default()
    };
    stage.host.set_settings(by_hand(Timing::RightAway));
    stage.events();
    assert_eq!(later(&mut stage, far, near), (false, false));
    stage.host.set_settings(by_hand(Timing::OneLoopLater));
    stage.events();
    assert_eq!(later(&mut stage, near, far), (true, true));
}

#[test]
fn a_note_ends_the_way_it_began() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.cycle();
    stage.play(ana, &[on(1)]);
    let settings = JamSettings {
        timing: Timing::OneLoopLater,
        ..JamSettings::default()
    };
    stage.host.set_settings(settings);
    stage.play(ana, &[off(1), on(2)]);
    stage.host.set_settings(JamSettings::default());
    stage.play(ana, &[off(2)]);
    let ways: Vec<bool> = stage
        .engine()
        .iter()
        .filter_map(|cmd| match cmd {
            EngineCmd::Guest { later, .. } => Some(*later),
            _ => None,
        })
        .collect();
    assert_eq!(ways, [false, false, true, true]);
}

#[test]
fn a_phone_in_the_room_hears_itself_through_the_host_so_never_later() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.send(ana, &GuestMsg::MakesSound { on: false });
    stage.measure(ana, 200.0);
    stage.cycle();
    let settings = JamSettings {
        timing: Timing::OneLoopLater,
        ..JamSettings::default()
    };
    for settings in [JamSettings::default(), settings] {
        stage.host.set_settings(settings);
        stage.events();
        stage.play(ana, &[on(1), off(1)]);
        let cmds = stage.engine();
        assert!(cmds
            .iter()
            .all(|c| matches!(c, EngineCmd::Guest { later: false, .. })));
        assert!(!stage.host.players()[1].later);
    }
}

#[test]
fn the_list_says_how_good_connections_are_without_chattering() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.measure(ana, 12.0);
    stage.wait(3000.0);
    let me = stage.host.players()[1].clone();
    assert_eq!((me.link, me.delay_ms), (LinkQuality::Good, Some(12)));
    stage.events();
    stage.sent(ana.conn);
    stage.measure(ana, 13.0);
    stage.wait(3000.0);
    let (messages, _) = stage.sent(ana.conn);
    assert!(messages.iter().all(|m| matches!(m, HostMsg::Pong { .. })));
    stage.measure(ana, 200.0);
    stage.wait(3000.0);
    assert_eq!(stage.host.players()[1].link, LinkQuality::Poor);
}

// -------------------------------------------------------- wishes and the song

#[test]
fn wishes_are_checked_and_every_one_is_answered() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let macro_of = |track| Action::SetMacro {
        track,
        index: 0,
        value: 7.0,
    };
    stage.send(
        ana,
        &GuestMsg::Wish {
            id: 1,
            action: macro_of(2),
        },
    );
    stage.send(
        ana,
        &GuestMsg::Wish {
            id: 2,
            action: macro_of(1),
        },
    );
    let action = Action::SetMacro {
        track: 2,
        index: 0,
        value: 1.0,
    };
    let wish = Event::Wish {
        player: ana.id,
        id: 1,
        action,
    };
    assert_eq!(stage.events(), [wish]);
    stage
        .host
        .answer(ana.id, 1, Err("That sound\n is not here any more.".into()));
    stage.host.answer(ana.id, 1, Ok(()));
    let refused = |why, text: &str| {
        Some(Refusal {
            why,
            text: text.into(),
        })
    };
    let answers = [
        (2, refused(Why::NotYours, Why::NotYours.text())),
        (1, refused(Why::Session, "That sound is not here any more.")),
        (1, None),
    ];
    let answers = answers.map(|(id, refused)| HostMsg::Answer { id, refused });
    assert_eq!(stage.sent(ana.conn).0, answers);
}

/// Whoever takes back what they did on their own track has not changed "the song for everybody" a moment before.
#[test]
fn an_undo_that_is_refused_says_why_and_who_can_do_it() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let wishes = [Action::Undo, Action::Redo, Action::SetTempo { bpm: 90.0 }];
    for (id, action) in (1..).zip(wishes) {
        stage.send(ana, &GuestMsg::Wish { id, action });
    }
    let steps = "Undo and redo go through everybody's changes. Ask the host to do it.";
    let answers = [(1, steps), (2, steps), (3, Why::ChangesTheSong.text())];
    let answers = answers.map(|(id, text)| HostMsg::Answer {
        id,
        refused: Some(Refusal {
            why: Why::ChangesTheSong,
            text: text.into(),
        }),
    });
    assert_eq!(stage.sent(ana.conn).0, answers);
    assert_eq!(stage.events(), []);

    // Somebody who may change the song may take steps back as well.
    stage.host.set_rights(ana.id, Rights::Change);
    assert_eq!(
        stage.host.allows(ana.id, Action::Undo, &stage.view.project),
        Ok(Action::Undo)
    );
}

#[test]
fn too_many_wishes_are_refused_not_forgotten() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    for id in 0..200 {
        stage.send(
            ana,
            &GuestMsg::Wish {
                id,
                action: Action::EndGesture,
            },
        );
    }
    let done = stage.events().len();
    let refused = stage.sent(ana.conn).0.len();
    assert_eq!((done, refused), (80, 120));
}

#[test]
fn dragging_very_many_notes_is_slowed_down_and_not_punished() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let notes: Vec<_> = (0..1500).map(|id| fixtures::note(id, 0)).collect();
    let action = Action::UpdateNotes { region: 21, notes };
    let mut done = 0;
    // Five seconds of it.
    for id in 0..100 {
        stage.wait(50.0);
        let action = action.clone();
        stage.send(ana, &GuestMsg::Wish { id, action });
        done += stage.events().len();
    }
    assert!(done > 50, "{done}");
    assert!(!stage.sent(ana.conn).1);
}

#[test]
fn whoever_keeps_sending_nonsense_is_shown_out() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    for _ in 0..40 {
        stage.say(
            ana.conn,
            r#"{"type":"wish","id":1,"action":{"type":"formatDisk"}}"#,
        );
    }
    let (messages, is_closed) = stage.sent(ana.conn);
    assert_eq!(
        (closed(&messages), is_closed),
        (Some(ClosedWhy::Misbehaved), true)
    );
    let huge = format!(
        r#"{{"type":"leave","x":"{}"}}"#,
        "x".repeat(Host::MAX_MESSAGE)
    );
    let ben = stage.join("Ben", 3);
    stage.say(ben.conn, &huge);
    assert_eq!(
        stage.host.players()[2].link,
        LinkQuality::New,
        "not even read"
    );
}

#[test]
fn a_late_joiner_and_the_others_end_up_with_the_same_song() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    stage.view.project.tempo = 99.0;
    stage.view.revision += 1;
    // The app forgot to tell about the tempo before letting somebody in.
    let conn = stage.knock("Ben");
    stage.let_in(conn, Some(3)).unwrap();
    stage.view.project.name = "New name".into();
    stage.follow();
    let seqs = |stage: &mut Stage, conn| -> Vec<u32> {
        let (messages, _) = stage.sent(conn);
        messages
            .iter()
            .filter_map(|m| match m {
                HostMsg::Welcome(w) => Some(w.seq),
                HostMsg::Change(c) => Some(c.seq),
                _ => None,
            })
            .collect()
    };
    assert_eq!(seqs(&mut stage, ana.conn), [1, 2]);
    assert_eq!(seqs(&mut stage, conn), [1, 2]);
}

#[test]
fn a_player_without_a_track_gets_one_when_they_may_play() {
    let mut stage = Stage::new();
    let conn = stage.knock("Ana");
    stage.host.set_settings(JamSettings {
        rights: Rights::Listen,
        ..JamSettings::default()
    });
    let id = stage.let_in(conn, None).unwrap();
    let needs = Event::NeedsTrack {
        player: id,
        sound: Some("velvet-room".into()),
    };
    assert!(!stage.events().contains(&needs));
    stage.host.set_rights(id, Rights::Play);
    assert!(stage.events().contains(&needs));
    stage.host.set_track(id, Some(2));
    stage.view.project.tracks.remove(1);
    stage.follow();
    assert!(stage.events().contains(&needs), "somebody deleted it");
    assert_eq!(stage.host.players()[1].track, None);
}

#[test]
fn a_player_for_whom_the_song_had_no_room_gets_a_track_as_soon_as_it_has() {
    let mut stage = Stage::new();
    let conn = stage.knock("Ana");
    while stage.view.project.tracks.len() < MAX_TRACKS {
        let id = 100 + stage.view.project.tracks.len() as TrackId;
        stage.view.project.tracks.push(fixtures::track(id, vec![]));
    }
    let id = stage.let_in(conn, None).unwrap();
    let needs = Event::NeedsTrack {
        player: id,
        sound: Some("velvet-room".into()),
    };
    assert!(stage.events().contains(&needs));
    // There was none to give. Nobody is asked again and again about it.
    stage.follow();
    stage.follow();
    assert!(!stage.events().contains(&needs));
    stage.view.project.tracks.pop();
    stage.follow();
    let asked = stage.events().iter().filter(|e| **e == needs).count();
    assert_eq!(asked, 1);
    stage.follow();
    assert!(!stage.events().contains(&needs));
    // Whoever has one is left alone.
    let last = stage.view.project.tracks[3].id;
    stage.host.set_track(id, Some(last));
    stage.view.project.tracks.push(fixtures::track(200, vec![]));
    stage.follow();
    stage.view.project.tracks.pop();
    stage.follow();
    assert!(!stage.events().contains(&needs));
}

#[test]
fn a_connection_that_is_stuck_is_given_up_and_the_others_never_notice() {
    let mut stage = Stage::new();
    let (ana, ben) = (stage.join("Ana", 2), stage.join("Ben", 3));
    let mut heard = 0;
    for i in 0..400 {
        stage.now += 50.0;
        stage.play(ben, &[on(i), off(i)]);
        stage.play(ana, &[on(i), off(i)]);
        stage.wait(0.0);
        // Nobody fetches anything for Ana.
        heard += stage.sent(ben.conn).0.len();
    }
    assert!(heard > 300, "{heard}");
    let (messages, is_closed) = stage.sent(ana.conn);
    assert_eq!(
        (closed(&messages), is_closed),
        (Some(ClosedWhy::TooSlow), true)
    );
    assert_eq!(stage.host.players()[1].link, LinkQuality::Away);
    stage.come_back(ana);
}

#[test]
fn a_controller_requires_host_approval_takes_no_track_and_stays_silent() {
    let mut stage = Stage::new();
    let conn = stage.connect();
    // Even if a hostile controller claims makesSound: true, the host forces silent.
    let raw = serde_json::json!({
        "type": "hello",
        "protocol": PROTOCOL,
        "secret": Secret::new(SECRET).to_text(),
        "name": "iPad",
        "sound": "velvet-room",
        "app": "test",
        "makesSound": true,
        "ticket": null,
        "controller": true
    })
    .to_string();
    stage.say(conn, &raw);
    let knock = Knock {
        conn,
        name: "iPad".into(),
        sound: None,
        makes_sound: false,
        controller: true,
    };
    assert_eq!(stage.events(), [Event::Knock(knock)]);

    // Approving via let_in_as grants Rights::Control with no player track and no NeedsTrack event.
    let entry = Entry {
        ticket: [9; 16],
        track: Some(2),
        view: &stage.view,
    };
    let id = stage
        .host
        .let_in_as(stage.now, conn, entry, Rights::Control)
        .unwrap();
    let events = stage.events();
    assert!(!events.iter().any(|e| matches!(e, Event::NeedsTrack { .. })));
    let pad = stage
        .host
        .players()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert_eq!(
        (pad.rights, pad.track, pad.makes_sound),
        (Rights::Control, None, false)
    );

    // Hostile MakesSound and Notes from a controller are ignored.
    let fake_player = Player { conn, id, track: 1 };
    stage.send(fake_player, &GuestMsg::MakesSound { on: true });
    stage.play(fake_player, &[on(1), off(1)]);
    assert_eq!(stage.engine(), []);
    assert!(!stage.host.players()[1].makes_sound);

    // Controller wishes for rig/transport succeed; destructive ones are refused.
    stage.send(
        fake_player,
        &GuestMsg::Wish {
            id: 1,
            action: Action::RunRemote {
                command: RemoteCommand::Stomp2,
            },
        },
    );
    stage.send(
        fake_player,
        &GuestMsg::Wish {
            id: 2,
            action: Action::ArmTrack { track: 2 },
        },
    );
    stage.send(
        fake_player,
        &GuestMsg::Wish {
            id: 3,
            action: Action::LoadProject { json: "{}".into() },
        },
    );
    let wishes: Vec<(u32, Action)> = stage
        .events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Wish { id, action, .. } => Some((id, action)),
            _ => None,
        })
        .collect();
    assert_eq!(
        wishes,
        [
            (
                1,
                Action::RunRemote {
                    command: RemoteCommand::Stomp2
                }
            ),
            (2, Action::ArmTrack { track: 2 }),
        ]
    );
    let (sent, _) = stage.sent(conn);
    assert!(sent.iter().any(|m| matches!(
        m,
        HostMsg::Answer {
            id: 3,
            refused: Some(Refusal {
                why: Why::HostOnly,
                ..
            })
        }
    )));
}

#[test]
fn a_hostile_client_cannot_self_escalate_to_controller() {
    let mut stage = Stage::new();
    // 1. Plain let_in never grants Control even if Hello set controller: true.
    let conn = stage.connect();
    stage.say(
        conn,
        &hello_as(&Secret::new(SECRET).to_text(), "Sneaky", None, true),
    );
    let id = stage.let_in(conn, Some(2)).unwrap();
    let seat = stage
        .host
        .players()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert_eq!(seat.rights, Rights::Play);

    // 2. A returning Play seat cannot upgrade itself to Control by setting controller: true.
    stage.host.disconnect(stage.now, conn);
    let ticket = Secret::new([conn as u8; 16]).to_text();
    let conn2 = stage.connect();
    stage.say(conn2, &hello_as("", "Sneaky", Some(&ticket), true));
    stage.let_in(conn2, None).unwrap();
    let seat = stage
        .host
        .players()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert_eq!(seat.rights, Rights::Play);

    // 3. Even if settings.rights is Control, plain let_in falls back to Play (never auto-grants Control).
    stage.host.set_settings(JamSettings {
        rights: Rights::Control,
        ..JamSettings::default()
    });
    let conn3 = stage.knock("Newcomer");
    let id3 = stage.let_in(conn3, Some(3)).unwrap();
    let newcomer = stage
        .host
        .players()
        .into_iter()
        .find(|p| p.id == id3)
        .unwrap();
    assert_eq!(newcomer.rights, Rights::Play);
}

/// One non-loopback address cannot hold two knocks at once, while loopback (tunnel) still can.
#[test]
fn one_non_loopback_address_cannot_fill_the_door() {
    let mut stage = Stage::new();
    let first = stage.knock_from(THEIRS, "Eve");
    assert_eq!(stage.host.knocks().len(), 1);
    stage.events();

    // A second simultaneous knock from the same LAN IP is refused without draining the global bucket.
    for _ in 0..20 {
        let dup = stage.knock_from(THEIRS, "Eve");
        let (messages, _) = stage.sent(dup);
        assert_eq!(closed(&messages), Some(ClosedWhy::Full));
        // Whoever opened the link twice waits for nobody but the host.
        let Some(HostMsg::Closed(Closed { text, .. })) = messages.last() else {
            panic!("{messages:?}")
        };
        assert_eq!(
            text,
            "Another page or device here is already asking. The host has to answer that one first."
        );
        stage.host.disconnect(stage.now, dup);
    }
    assert_eq!(stage.host.knocks().len(), 1);
    assert_eq!(stage.events(), []);

    // A newcomer from another LAN IP still gets straight to the door.
    let legit = stage.knock_from(ANOTHER, "Ben");
    assert_eq!(stage.host.knocks().len(), 2);
    assert!(matches!(stage.events()[..], [Event::Knock(_)]));
    stage.host.disconnect(stage.now, first);
    stage.host.disconnect(stage.now, legit);

    // Loopback connections (such as Cloudflare tunnel guests) are exempt from per-IP dedup.
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let a = stage.knock_from(loopback, "Tunnel 1");
    let b = stage.knock_from(loopback, "Tunnel 2");
    assert_eq!(stage.host.knocks().len(), 2);
    assert_eq!(closed(&stage.sent(a).0), None);
    assert_eq!(closed(&stage.sent(b).0), None);
}

/// Turned-away and removed non-loopback addresses are blocked for ten minutes and allowed after.
#[test]
fn turned_away_and_removed_addresses_cool_down_for_ten_minutes() {
    let mut stage = Stage::new();
    let first = stage.knock_from(THEIRS, "Eve");
    stage.events();
    stage.host.turn_away(stage.now, first);

    // Re-knocking during the ten-minute block is refused immediately with NotNow.
    stage.wait(9.0 * 60_000.0);
    let retry = stage.knock_from(THEIRS, "Eve");
    assert_eq!(closed(&stage.sent(retry).0), Some(ClosedWhy::NotNow));
    assert_eq!(stage.events(), []);

    // Once ten minutes pass, the address may knock again.
    stage.wait(60_000.0 + 1.0);
    let back = stage.knock_from(THEIRS, "Eve");
    assert!(matches!(stage.events()[..], [Event::Knock(_)]));
    let id = stage.let_in(back, Some(2)).unwrap();
    stage.events();

    // Removing the player also blocks their address for ten minutes.
    stage.host.remove(stage.now, id);
    stage.events();
    let again = stage.knock_from(THEIRS, "Eve");
    assert_eq!(closed(&stage.sent(again).0), Some(ClosedWhy::NotNow));
    assert_eq!(stage.events(), []);

    // After ten minutes, they may knock once more.
    stage.wait(10.0 * 60_000.0 + 1.0);
    let later = stage.knock_from(THEIRS, "Eve");
    assert!(matches!(stage.events()[..], [Event::Knock(_)]));
    assert_eq!(closed(&stage.sent(later).0), None);

    // Turning away a loopback (tunnel) knock does not block other tunnel guests.
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let t1 = stage.knock_from(loopback, "T1");
    stage.events();
    stage.host.turn_away(stage.now, t1);
    let t2 = stage.knock_from(loopback, "T2");
    assert!(matches!(stage.events()[..], [Event::Knock(_)]));
    assert_eq!(closed(&stage.sent(t2).0), None);
}

/// Rapid MakesSound toggling spends the wish budget so it cannot spam PlayersChanged broadcasts.
#[test]
fn toggling_makes_sound_is_rate_limited() {
    let mut stage = Stage::new();
    let ana = stage.join("Ana", 2);
    let ben = stage.join("Ben", 3);
    stage.events();
    stage.sent(ben.conn);

    // Flip 120 times in the same millisecond; only the 80-token wish burst succeeds.
    let mut changes = 0usize;
    let mut prev = true;
    for i in 0..120 {
        let on = i % 2 == 0;
        stage.send(ana, &GuestMsg::MakesSound { on });
        let cur = stage.host.players()[1].makes_sound;
        if cur != prev {
            changes += 1;
            prev = cur;
        }
    }
    assert_eq!(changes, 80);

    // Further toggles stay dropped until the bucket refills, emitting no extra PlayersChanged.
    stage.events();
    stage.send(ana, &GuestMsg::MakesSound { on: !prev });
    assert_eq!(stage.host.players()[1].makes_sound, prev);
    assert_eq!(stage.events(), []);

    // After time passes, the bucket refills and toggling works again.
    stage.wait(1000.0);
    stage.send(ana, &GuestMsg::MakesSound { on: !prev });
    assert_eq!(stage.host.players()[1].makes_sound, !prev);
}
