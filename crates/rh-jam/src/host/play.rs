//! What players send once they are in: notes on their way to everybody, wishes, and clocks.

use super::{
    door::{Stage, NONSENSE},
    *,
};
use crate::{
    outbox::Sounding,
    transport::{Place, MAX_TICK},
    voices::{tidy, Voice, Voices},
};
use rh_model::{Hearing, PerfEvent};

/// A player's own clock is not perfect, and a message takes time. Further off than this, the
/// position they say they heard cannot be true.
const OLDEST_MS: Ms = 4_000.0;
const EARLIEST_MS: Ms = 500.0;
/// The first measurements are made while the welcome is still coming in.
const WARM_UP: u32 = 4;
const GOOD_JITTER_MS: Ms = 30.0;
const FAIR_MS: Ms = 90.0;

impl Host {
    pub(super) fn hear(
        &mut self,
        conn: ConnId,
        player: PlayerId,
        message: GuestMsg,
        project: &Project,
    ) {
        let now = self.now;
        match message {
            GuestMsg::Notes { track, notes, run } => {
                self.play(conn, player, track, notes, run, project)
            }
            GuestMsg::Wish { id, action } => self.wish(conn, player, id, action, project),
            GuestMsg::Ping { n, t0, link } => {
                if let Some(line) = self.lines.get_mut(&conn) {
                    line.outbox.pong(now, n, t0);
                }
                if let Some(link) = link {
                    self.measured(player, link);
                }
            }
            GuestMsg::MakesSound { on } => {
                // Controllers always stay silent regardless of what the client sends.
                let on = on
                    && self
                        .seat(player)
                        .is_some_and(|s| s.rights != Rights::Control);
                let changed = self.seat(player).is_some_and(|s| s.makes_sound != on);
                // Charge the wish bucket so a client cannot spam player-list broadcasts for free.
                let allowed = changed
                    && self
                        .lines
                        .get_mut(&conn)
                        .is_some_and(|line| line.budget.wishes.take(now, 1.0));
                if allowed {
                    if let Some(seat) = self.seat_mut(player) {
                        seat.makes_sound = on;
                        self.players_changed();
                    }
                }
            }
            GuestMsg::Leave => self.leave(conn, player),
            // Once is enough.
            GuestMsg::Hello(_) => self.misunderstood(conn, player, NONSENSE),
        }
    }

    fn wish(&mut self, conn: ConnId, player: PlayerId, id: u32, action: Action, project: &Project) {
        let now = self.now;
        let line = self.lines.get_mut(&conn);
        let in_time = line.is_some_and(|line| line.budget.wishes.take(now, 1.0));
        let checked = if in_time && self.events.len() < MOST_EVENTS {
            self.allows(player, action, project)
        } else {
            Err(Why::TooFast.into())
        };
        match checked {
            Ok(action) => self.events.push_back(Event::Wish { player, id, action }),
            Err(refusal) => self.tell_answer(player, id, Some(refusal)),
        }
    }

    // -------------------------------------------------------- notes

    fn play(
        &mut self,
        conn: ConnId,
        player: PlayerId,
        track: TrackId,
        notes: Vec<PlayedNote>,
        run: Option<u32>,
        project: &Project,
    ) {
        let allowed = self
            .seat(player)
            .is_some_and(|s| !s.muted && s.rights.plays_notes() && s.track == Some(track));
        // Not an offence: they may not have heard yet that something has changed. Whatever they were
        // holding ended when it did.
        if !allowed || !project.tracks.iter().any(|t| t.id == track) {
            return;
        }
        let place = self.follower.place_of(run, self.now);
        for PlayedNote { tick, ev } in notes {
            let Some(ev) = tidy(ev).filter(|ev| self.affordable(conn, ev)) else {
                continue;
            };
            let (tick, hearing) = self.plausible(tick, place);
            self.pass_on(player, track, PlayedNote { tick, ev }, hearing);
        }
    }

    /// Ends of notes are always welcome; there are no more of them than beginnings.
    fn affordable(&mut self, conn: ConnId, ev: &PerfEvent) -> bool {
        let (now, full) = (self.now, self.events.len() >= MOST_EVENTS);
        let Some(line) = self.lines.get_mut(&conn) else {
            return false;
        };
        match ev {
            PerfEvent::Off { .. } => true,
            _ if full => false,
            PerfEvent::On { .. } => line.budget.notes.take(now, 1.0),
            _ => line.budget.shapes.take(now, 1.0),
        }
    }

    /// The position a player says they heard, if it can be true, or else where the song is, or was
    /// when the run ended that they were hearing. And what the engine has to know about that.
    fn plausible(&self, tick: f64, place: Place) -> (f64, Hearing) {
        let now = self.follower.now();
        let (song, here, hearing) = match place {
            Place::Now => (now, now.tick_at(self.now), Hearing::Now),
            Place::Before(song) => (song, song.tick, Hearing::Before),
            Place::Apart => return (now.tick_at(self.now), Hearing::Apart),
        };
        if !song.rolling() {
            return (song.tick, hearing);
        }
        let distance = song.ms_between(here, tick);
        let same_round = song.lap_ms().is_none_or(|lap| {
            let straight = (tick - here) / song.ticks_per_ms();
            straight.abs() <= lap
        });
        // What they still played along after the host's computer had stopped comes from its last moment. The
        // engine lets it be heard but does not record it.
        let latest = match hearing {
            Hearing::Before => 0.0,
            _ => EARLIEST_MS,
        };
        let tick = if same_round && (-OLDEST_MS..EARLIEST_MS).contains(&distance) {
            song.moved(here, distance.min(latest) * song.ticks_per_ms())
        } else {
            here
        };
        (tick.clamp(0.0, MAX_TICK as f64), hearing)
    }

    /// Pass every event of the host's engine; what the host plays goes to the guests.
    pub fn on_engine_event(&mut self, event: &EngineEvent, armed: Option<TrackId>) {
        if let (EngineEvent::Performed { tick, ev, .. }, Some(track)) = (event, armed) {
            if let (Some(ev), true) = (tidy(*ev), tick.is_finite()) {
                self.pass_on(HOST, track, PlayedNote { tick: *tick, ev }, Hearing::Now);
            }
        }
    }

    /// One event of a player, the host included, to everybody else.
    fn pass_on(&mut self, player: PlayerId, track: TrackId, note: PlayedNote, hearing: Hearing) {
        if let PerfEvent::On { note: id, .. } = note.ev {
            let voice = self.audience(player, id, track, hearing);
            let ended = self.voices_of(player).and_then(|v| v.begin(voice));
            if let Some(old) = ended {
                let off = PerfEvent::Off { note: old.note };
                self.sound(player, &old, PlayedNote { ev: off, ..note }, hearing);
            }
            self.sound(player, &voice, note, hearing);
        } else if let Some(voice) = self.voices_of(player).and_then(|v| v.follow(&note.ev)) {
            self.sound(player, &voice, note, hearing);
        }
    }

    fn voices_of(&mut self, player: PlayerId) -> Option<&mut Voices> {
        match player {
            HOST => Some(&mut self.voices),
            _ => self.seat_mut(player).map(|s| &mut s.voices),
        }
    }

    /// Who hears a note that begins now, and how. It stays that way until the note ends.
    fn audience(&self, player: PlayerId, note: u32, track: TrackId, hearing: Hearing) -> Voice {
        let guests = self.seats.iter().filter(|s| s.conn.is_some()).map(|s| s.id);
        let others = guests.chain([HOST]).filter(|id| *id != player);
        // What was heard before the song stopped or jumped has no place in the next round.
        let round = hearing == Hearing::Now && self.follower.now().lap_ms().is_some();
        let mut voice = Voice {
            note,
            track,
            heard_by: 0,
            later_for: 0,
        };
        for listener in others {
            voice.heard_by |= 1 << listener;
            if round && self.apart(player, listener) {
                voice.later_for |= 1 << listener;
            }
        }
        voice
    }

    fn sound(&mut self, player: PlayerId, voice: &Voice, note: PlayedNote, hearing: Hearing) {
        let is_in = |set: u16, id: PlayerId| set & (1 << id) != 0;
        if is_in(voice.heard_by, HOST) {
            self.events.push_back(Event::Engine(EngineCmd::Guest {
                player,
                track: voice.track,
                tick: note.tick,
                later: is_in(voice.later_for, HOST),
                hearing,
                ev: note.ev,
            }));
        }
        for seat in self.seats.iter().filter(|s| is_in(voice.heard_by, s.id)) {
            let line = seat.conn.and_then(|conn| self.lines.get_mut(&conn));
            if let Some(line) = line {
                let sounding = Sounding {
                    player,
                    track: voice.track,
                    later: is_in(voice.later_for, seat.id),
                    note,
                };
                line.outbox.note(self.now, sounding);
            }
        }
    }

    /// End everything a guest is holding, and what is still to sound later, on every computer.
    pub(super) fn silence(&mut self, player: PlayerId) {
        if let Some(voices) = self.voices_of(player) {
            voices.clear();
        }
        self.events
            .push_back(Event::Engine(EngineCmd::GuestLeft { player }));
        let text = to_text(&HostMsg::Silence { player });
        self.broadcast(|outbox, now| outbox.text(now, text.clone()));
    }

    pub(super) fn end_notes_of_the_silent(&mut self) {
        let now = self.now;
        let holding = |player: PlayerId| self.seat(player).is_some_and(|s| !s.voices.is_empty());
        let silent: Vec<PlayerId> = self
            .lines
            .values()
            .filter(|line| now - line.heard > HOLDING_MS)
            .filter_map(|line| match line.stage {
                Stage::In(player) if holding(player) => Some(player),
                _ => None,
            })
            .collect();
        silent.into_iter().for_each(|player| self.silence(player));
    }

    // -------------------------------------------------------- right away or one loop later

    fn measured(&mut self, player: PlayerId, report: LinkReport) {
        let now = self.now;
        let ms = |value: f32| (value as Ms).clamp(0.0, 60_000.0);
        let Some(seat) = self.seat_mut(player) else {
            return;
        };
        seat.link.reports = seat.link.reports.saturating_add(1);
        (seat.link.delay, seat.link.jitter) = (ms(report.delay_ms), ms(report.jitter_ms));
        if seat.link.reports < WARM_UP {
            return;
        }
        let was_later = self.apart(player, HOST);
        let mine = self.lateness(player);
        let others: Vec<PlayerId> = self
            .seats
            .iter()
            .filter(|s| s.id != player && s.conn.is_some() && s.link.reports >= WARM_UP)
            .map(|s| s.id)
            .chain([HOST])
            .collect();
        for other in others {
            let delay = mine + self.lateness(other);
            let (a, b) = pair(player, other);
            self.paces[a][b].update(now, delay);
        }
        if self.apart(player, HOST) != was_later {
            self.players_changed();
        }
    }

    /// How late somebody's notes usually are at the host's computer, being uneven included.
    fn lateness(&self, player: PlayerId) -> Ms {
        self.seat(player)
            .map_or(0.0, |s| s.link.delay + s.link.jitter / 2.0)
    }

    /// While the cycle runs, does one of them hear the other one loop later?
    pub(super) fn apart(&self, player: PlayerId, listener: PlayerId) -> bool {
        let makes_sound = |id| id == HOST || self.seat(id).is_some_and(|s| s.makes_sound);
        // Without sound of their own they hear themselves through the host's speakers.
        let guest = if player == HOST { listener } else { player };
        if player.min(listener) == HOST && !makes_sound(guest) {
            return false;
        }
        let (a, b) = pair(player, listener);
        match self.settings.timing {
            Timing::Auto => self.paces[a][b].later(),
            Timing::RightAway => false,
            Timing::OneLoopLater => true,
        }
    }

    /// Somebody new, or somebody who comes another way.
    pub(super) fn forget_paces(&mut self, player: PlayerId) {
        for other in 0..PLACES {
            let (a, b) = pair(player, other as PlayerId);
            self.paces[a][b] = Pace::default();
        }
    }

    /// Whoever comes in hears notes from the next one on.
    pub(super) fn begin_listening(&mut self, player: PlayerId) {
        let guests = self.seats.iter_mut().map(|s| &mut s.voices);
        guests
            .chain([&mut self.voices])
            .for_each(|voices| voices.forget_listener(player));
    }

    /// Update what the list of players says about connections, not too often.
    pub(super) fn tell_links(&mut self) {
        if self.now - self.links_told < LINK_NEWS_MS {
            return;
        }
        self.links_told = self.now;
        let mut news = false;
        for seat in self.seats.iter_mut().filter(|s| s.conn.is_some()) {
            let measured = seat.link.now();
            if seat.link.worth_telling(measured) {
                seat.link.shown = measured;
                news = true;
            }
        }
        if news {
            self.players_changed();
        }
    }
}

fn pair(a: PlayerId, b: PlayerId) -> (usize, usize) {
    (a.min(b) as usize, a.max(b) as usize)
}

impl Link {
    fn now(&self) -> (LinkQuality, Option<u16>) {
        if self.reports < WARM_UP {
            return (LinkQuality::New, None);
        }
        let quality = if self.delay <= Pace::NEAR_MS && self.jitter <= GOOD_JITTER_MS {
            LinkQuality::Good
        } else if self.delay + self.jitter / 2.0 <= FAIR_MS {
            LinkQuality::Fair
        } else {
            LinkQuality::Poor
        };
        (quality, Some(self.delay.round() as u16))
    }

    fn worth_telling(&self, new: (LinkQuality, Option<u16>)) -> bool {
        let (quality, delay) = self.shown;
        let far = |a: u16, b: u16| a.abs_diff(b) > 3.max(b / 5);
        quality != new.0 || delay.zip(new.1).map_or(delay != new.1, |(a, b)| far(a, b))
    }
}
