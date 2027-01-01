//! The host's side: everything about a session that is live.
//!
//! | file | |
//! |---|---|
//! | `mod.rs` | what the app calls: decisions, the song, the list of players |
//! | `door.rs` | connections, secrets, knocking, coming in and coming back |
//! | `play.rs` | checking what players send, passing notes on, right away or later |

mod door;
mod play;

use crate::{
    limits::Bucket,
    names::{self, COLORS},
    outbox::{to_text, Outbox},
    rights::{self, Standing},
    song::Song,
    transport::{Follower, Sight},
    voices::Voices,
    *,
};
use door::Line;
use rh_model::{
    Action, EngineCmd, EngineEvent, EngineStatus, Project, SessionView, TrackId, MAX_TRACKS,
};
use std::{
    collections::{BTreeMap, VecDeque},
    fmt, mem,
    net::IpAddr,
    sync::Arc,
};

/// Somebody at the door.
#[derive(Clone, Debug, PartialEq)]
pub struct Knock {
    pub conn: ConnId,
    /// Cleaned, not yet made unique.
    pub name: String,
    /// The sound they would like, by `Patch::id`. Not checked against the catalogue.
    pub sound: Option<String>,
    pub makes_sound: bool,
    /// True when the device asked to pair as a companion controller.
    pub controller: bool,
}

/// What the app has to do. Fetch with [`Host::next_event`] until there is none.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Ask the person at the host's computer, then [`Host::let_in`] or [`Host::turn_away`].
    Knock(Knock),
    /// They went away before they got an answer.
    KnockGone { conn: ConnId },
    /// Somebody returned within ten minutes. Call [`Host::let_in`] now, without asking.
    Back { conn: ConnId, player: PlayerId },
    /// Checked and allowed. Dispatch it, then call [`Host::follow_song`] and [`Host::answer`]. If the
    /// song may have changed since [`Host::receive`], ask [`Host::allows`] again first.
    ///
    /// Adding a track makes the session hand the guitar to it. Give it back to the host with
    /// `ArmTrack` when that happens because of a guest.
    Wish {
        player: PlayerId,
        id: u32,
        action: Action,
    },
    /// For the host's engine: somebody's notes, or the end of them.
    Engine(EngineCmd),
    /// This player may play but has no track in the song (any more). Add one, then
    /// [`Host::set_track`].
    NeedsTrack {
        player: PlayerId,
        sound: Option<String>,
    },
    /// The list of players changed: draw it again.
    PlayersChanged,
}

/// For a socket.
#[derive(Clone, PartialEq)]
pub enum Outgoing {
    Text(Arc<str>),
    /// Nothing more will come. Close the connection.
    Close,
}

/// Without the text, which may hold a ticket.
impl fmt::Debug for Outgoing {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Outgoing::Text(text) => write!(f, "Text({} bytes)", text.len()),
            Outgoing::Close => f.write_str("Close"),
        }
    }
}

/// Why somebody could not be let in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// They are gone, or never knocked.
    NotThere,
    /// Eight people are in, all of them connected.
    Full,
}

/// What a person who comes in gets.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    /// 16 fresh random bytes. Somebody who returns keeps the ticket they have.
    pub ticket: [u8; 16],
    /// Their track. `None` for a listener, for somebody who returns to the track they had, or to be
    /// told by [`Event::NeedsTrack`].
    pub track: Option<TrackId>,
    /// The session as it is now.
    pub view: &'a SessionView,
}

/// A place in the band. It outlives the connection by ten minutes.
struct Seat {
    id: PlayerId,
    name: String,
    ticket: Secret,
    /// Where they were given the ticket.
    from: IpAddr,
    /// `None` while they are away.
    conn: Option<ConnId>,
    away_since: Ms,
    rights: Rights,
    muted: bool,
    track: Option<TrackId>,
    sound: Option<String>,
    makes_sound: bool,
    link: Link,
    voices: Voices,
}

/// What a guest's clock has found out about the connection.
#[derive(Clone, Copy, Default)]
struct Link {
    reports: u32,
    delay: Ms,
    jitter: Ms,
    /// What the list of players says at the moment.
    shown: (LinkQuality, Option<u16>),
}

/// A place is kept this long.
const KEEP_SEAT_MS: Ms = 10.0 * 60_000.0;
/// The list of players is sent again for the sake of connection quality at most this often.
const LINK_NEWS_MS: Ms = 2_000.0;
/// A player who holds notes and has not said anything for this long is gone, whatever the network
/// thinks. Pages in front send a ping every two seconds.
const HOLDING_MS: Ms = 7_000.0;
/// Wishes and notes waiting for the app. It fetches them many times a second.
const MOST_EVENTS: usize = 20_000;

const PLACES: usize = MAX_PLAYERS + 1;
/// Why whoever may change only their own track cannot take a step back, even one of their own.
const EVERYBODYS_STEPS: &str =
    "Undo and redo go through everybody's changes. Ask the host to do it.";

/// A live session. Create it when the host starts one, drop it after [`Host::end`].
///
/// `now` is always the same steady clock, in milliseconds; times never go backwards.
pub struct Host {
    secret: Secret,
    name: String,
    settings: JamSettings,
    /// The track the host plays on.
    track: Option<TrackId>,
    /// The latest time anybody told us.
    now: Ms,
    lines: BTreeMap<ConnId, Line>,
    /// By id.
    seats: Vec<Seat>,
    /// While somebody listens.
    song: Option<Song>,
    /// Does the song have all the tracks it can have?
    is_full: bool,
    follower: Follower,
    events: VecDeque<Event>,
    /// What the host is holding.
    voices: Voices,
    /// Right away or one loop later, for every pair of players; the smaller id comes first.
    paces: [[Pace; PLACES]; PLACES],
    links_told: Ms,
    wrong_secrets: Bucket,
    knocks: Bucket,
    /// Non-loopback addresses turned away or removed recently, mapped to when they were blocked.
    blocked: BTreeMap<IpAddr, Ms>,
    ended: bool,
}

impl Host {
    /// No guest ever needs to send a message larger than this, in bytes.
    pub const MAX_MESSAGE: usize = 256 * 1024;

    /// `name` is what guests see the host as.
    pub fn new(secret: Secret, name: &str, settings: JamSettings) -> Self {
        let name = match names::line(name, names::MAX_NAME) {
            name if name.is_empty() => "Host".to_owned(),
            name => name,
        };
        Self {
            secret,
            name,
            settings,
            track: None,
            now: 0.0,
            lines: BTreeMap::new(),
            seats: vec![],
            song: None,
            is_full: false,
            follower: Follower::default(),
            events: VecDeque::new(),
            voices: Voices::default(),
            paces: Default::default(),
            links_told: 0.0,
            wrong_secrets: Bucket::new(5.0, 0.1),
            knocks: Bucket::new(12.0, 0.5),
            blocked: BTreeMap::new(),
            ended: false,
        }
    }

    pub fn next_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    /// Call 20 times a second or more often: people who have gone silent, places kept long enough.
    pub fn tick(&mut self, now: Ms) {
        self.at(now);
        self.watch_the_door();
        self.give_up_slow_lines();
        self.end_notes_of_the_silent();
        self.free_old_seats();
        self.tell_links();
    }

    fn at(&mut self, now: Ms) {
        if now.is_finite() {
            self.now = self.now.max(now);
        }
    }

    // -------------------------------------------------------- the host's decisions

    /// Remove a player for good. Their track stays.
    pub fn remove(&mut self, now: Ms, player: PlayerId) {
        self.at(now);
        let Some(place) = self.seats.iter().position(|s| s.id == player) else {
            return;
        };
        self.silence(player);
        let seat = self.seats.remove(place);
        self.block_address(seat.from);
        let text = "The host has removed you from the session.";
        let coming_back = self.returning(player);
        for conn in [seat.conn, coming_back] {
            self.close(conn, 0.0, ClosedWhy::Removed, text);
        }
        // Whoever gets this number next starts without history.
        self.forget_paces(player);
        self.players_changed();
    }

    /// A player has said goodbye. Unlike after a lost connection their place is free at once, and nobody waits for
    /// them. Their track stays, for when they knock again.
    fn leave(&mut self, conn: ConnId, player: PlayerId) {
        self.silence(player);
        self.seats.retain(|s| s.id != player);
        for conn in [Some(conn), self.returning(player)].into_iter().flatten() {
            self.hang_up(conn);
        }
        // Whoever gets this number next starts without history.
        self.forget_paces(player);
        self.players_changed();
    }

    /// Nobody hears a muted player, and their wishes are refused.
    pub fn mute(&mut self, player: PlayerId, on: bool) {
        self.change_seat(player, |seat| {
            seat.muted = on;
            on
        });
    }

    /// Somebody who may play now and has no track is reported with [`Event::NeedsTrack`].
    pub fn set_rights(&mut self, player: PlayerId, rights: Rights) {
        self.change_seat(player, |seat| {
            seat.rights = rights;
            if rights == Rights::Control {
                seat.track = None;
                seat.makes_sound = false;
            }
            !rights.plays_notes()
        });
        self.ask_for_track(player);
    }

    pub fn set_track(&mut self, player: PlayerId, track: Option<TrackId>) {
        self.change_seat(player, |seat| {
            let other = seat.track != track;
            seat.track = track;
            other
        });
    }

    /// `change` says whether what they are holding has to end.
    fn change_seat(&mut self, player: PlayerId, change: impl FnOnce(&mut Seat) -> bool) {
        let Some(seat) = self.seats.iter_mut().find(|s| s.id == player) else {
            return;
        };
        if change(seat) {
            self.silence(player);
        }
        self.players_changed();
    }

    /// [`JamSettings::rights`] is for people who come in from now on.
    pub fn set_settings(&mut self, settings: JamSettings) {
        if self.settings != settings {
            self.settings = settings;
            self.players_changed();
        }
    }

    /// Says goodbye to everybody. Keep fetching messages for a second before closing the sockets.
    pub fn end(&mut self, now: Ms) {
        self.at(now);
        for seat in std::mem::take(&mut self.seats) {
            let player = seat.id;
            self.events
                .push_back(Event::Engine(EngineCmd::GuestLeft { player }));
        }
        let text = "The host has ended the session. Thanks for playing.";
        for conn in self.lines.keys().copied().collect::<Vec<_>>() {
            self.close(Some(conn), 0.0, ClosedWhy::SessionEnded, text);
        }
        self.song = None;
        self.ended = true;
        self.events.push_back(Event::PlayersChanged);
    }

    // -------------------------------------------------------- the song

    /// Tell guests what changed in the song. Call after every dispatch and engine event with the
    /// commands that came back, and once per frame with none; it is cheap when nothing changed.
    /// `by` is [`HOST`] or the player whose wish it was.
    pub fn follow_song(&mut self, now: Ms, by: PlayerId, cmds: &[EngineCmd], view: &SessionView) {
        self.at(now);
        if self.track != view.armed {
            self.track = view.armed;
            self.players_changed();
        }
        if self.seats.iter().all(|s| s.conn.is_none()) {
            self.song = None;
        } else if let Some(song) = &mut self.song {
            if let Some(change) = song.follow(self.now, by, cmds, view) {
                let text = to_text(&HostMsg::Change(change));
                self.broadcast(|outbox, now| outbox.text(now, text.clone()));
            }
        }
        self.look_after_tracks(&view.project);
    }

    /// Players whose track was deleted, or who are in another song now, need a new one. So do those
    /// for whom the song had no room, once it has.
    fn look_after_tracks(&mut self, project: &Project) {
        let is_full = project.tracks.len() >= MAX_TRACKS;
        let has_room_again = mem::replace(&mut self.is_full, is_full) && !is_full;
        let is_gone = |id: TrackId| project.tracks.iter().all(|t| t.id != id);
        let seats = self.seats.iter().map(|s| (s.id, s.track));
        for (player, track) in seats.collect::<Vec<_>>() {
            let has_lost_it = track.is_some_and(is_gone);
            if has_lost_it {
                self.set_track(player, None);
            }
            if has_lost_it || has_room_again {
                self.ask_for_track(player);
            }
        }
    }

    fn ask_for_track(&mut self, player: PlayerId) {
        let needs = |s: &&Seat| {
            s.id == player && s.conn.is_some() && s.track.is_none() && s.rights.plays_notes()
        };
        if let Some(seat) = self.seats.iter().find(needs) {
            self.events.push_back(Event::NeedsTrack {
                player,
                sound: seat.sound.clone(),
            });
        }
    }

    /// Tell guests where the song is. Call with each status snapshot.
    pub fn follow_transport(&mut self, now: Ms, status: &EngineStatus, project: &Project) {
        self.at(now);
        let sight = Sight {
            state: status.state,
            tick: status.tick,
            tempo: project.tempo,
            time_sig: project.time_sig,
            cycle: project.cycle,
        };
        if self.follower.observe(self.now, sight) {
            let text = to_text(&HostMsg::Transport {
                transport: self.follower.now(),
            });
            self.broadcast(|outbox, _| outbox.transport(text.clone()));
        }
    }

    /// The result of [`Event::Wish`]. `Err` has the session's own words, usually its notice.
    pub fn answer(&mut self, player: PlayerId, wish: u32, result: Result<(), String>) {
        let refused = result.err().map(|text| {
            let text = names::line(&text, 300);
            match text.is_empty() {
                true => Why::Session.into(),
                false => Refusal {
                    why: Why::Session,
                    text,
                },
            }
        });
        self.tell_answer(player, wish, refused);
    }

    fn tell_answer(&mut self, player: PlayerId, id: u32, refused: Option<Refusal>) {
        let conn = self.seat(player).and_then(|s| s.conn);
        let now = self.now;
        if let Some(line) = conn.and_then(|conn| self.lines.get_mut(&conn)) {
            let answer = HostMsg::Answer { id, refused };
            line.outbox.text(now, to_text(&answer));
        }
    }

    /// Would this wish be granted now? What comes back is what to dispatch.
    pub fn allows(
        &self,
        player: PlayerId,
        action: Action,
        project: &Project,
    ) -> Result<Action, Refusal> {
        let seat = self.seat(player).ok_or(Why::Listening)?;
        let others = self.seats.iter().filter(|s| s.id != player);
        let mut taken: Vec<TrackId> = others.filter_map(|s| s.track).collect();
        taken.extend(self.track);
        let standing = Standing {
            rights: seat.rights,
            muted: seat.muted,
            track: seat.track,
            transport: self.settings.everyone_transport,
            taken: &taken,
        };
        let is_step = matches!(action, Action::Undo | Action::Redo);
        rights::grant(action, standing, project).map_err(|why| match why {
            Why::ChangesTheSong if is_step => Refusal {
                why,
                text: EVERYBODYS_STEPS.to_owned(),
            },
            _ => why.into(),
        })
    }

    // -------------------------------------------------------- for drawing

    /// Everybody, the host first.
    pub fn players(&self) -> Vec<JamPlayer> {
        let host = JamPlayer {
            id: HOST,
            name: self.name.clone(),
            color: COLORS[0].to_owned(),
            track: self.track,
            rights: Rights::Change,
            muted: false,
            makes_sound: true,
            link: LinkQuality::Good,
            delay_ms: Some(0),
            later: false,
        };
        let guests = self.seats.iter().map(|seat| {
            let (link, delay_ms) = seat.link.shown;
            let here = seat.conn.is_some();
            JamPlayer {
                id: seat.id,
                name: seat.name.clone(),
                color: COLORS[seat.id as usize - 1].to_owned(),
                track: seat.track,
                rights: seat.rights,
                muted: seat.muted,
                makes_sound: seat.makes_sound,
                link: if here { link } else { LinkQuality::Away },
                delay_ms: delay_ms.filter(|_| here),
                later: here && self.apart(seat.id, HOST),
            }
        });
        std::iter::once(host).chain(guests).collect()
    }

    pub fn settings(&self) -> JamSettings {
        self.settings
    }

    // -------------------------------------------------------- inside

    fn seat(&self, player: PlayerId) -> Option<&Seat> {
        self.seats.iter().find(|s| s.id == player)
    }

    fn seat_mut(&mut self, player: PlayerId) -> Option<&mut Seat> {
        self.seats.iter_mut().find(|s| s.id == player)
    }

    /// For every guest who is in.
    fn broadcast(&mut self, mut what: impl FnMut(&mut Outbox, Ms)) {
        for conn in self.seats.iter().filter_map(|s| s.conn) {
            if let Some(line) = self.lines.get_mut(&conn) {
                what(&mut line.outbox, self.now);
            }
        }
    }

    fn players_changed(&mut self) {
        let text = to_text(&HostMsg::Players {
            players: self.players(),
            settings: self.settings,
        });
        self.broadcast(|outbox, now| outbox.players(now, text.clone()));
        if self.events.back() != Some(&Event::PlayersChanged) {
            self.events.push_back(Event::PlayersChanged);
        }
    }
}

#[cfg(test)]
mod tests;
