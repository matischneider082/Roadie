//! Live sessions: other people join the open song from their browsers. See `docs/develop/live-session-protocol.md`.
//!
//! [`Studio::jam`] is what the panel and the top bar draw. The buttons are the `Studio` methods here. None
//! of them waits for anything; look at [`Jam`] again on a later frame. Every text is ready to show.
//!
//! ```text
//! start_session(kind) --> LinkState::Asking     only for "Anywhere", the first time: agree_to_anywhere()
//!                     --> LinkState::Starting   a moment, longer while Cloudflare's program is fetched
//!                     --> LinkState::On         copy the address, show the code
//!                     --> LinkState::Failed     what is wrong, and what to do about it
//! ```
//!
//! Behind it, [`JamHost`] talks to the browsers and checks everything they send by the rules of `rh_jam`.
//! What is left for here is the song: guests' wishes go through the same session as the host's own taps,
//! and whatever changes in it is passed on to the guests.

use super::{AudioState, Studio};
use crate::host::{
    audio::ends_after,
    bridge::Sight,
    jam::{firewall_blocks, JamHost, LinkNews, News, Setup},
    system,
    wake::Waker,
};
use rh_jam::{Entry, Event, JamPlayer, JamSettings, PlayerId, Secret, HOST};
use rh_model::*;
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

pub use crate::host::jam::{Help, LinkKind, Trouble};
pub use rh_jam::{LinkQuality, Rights, Timing};

/// To show next to the "Same Wi-Fi" link.
pub const SAME_WIFI_WARNING: &str =
    "This link is not encrypted, so use it only on a network you trust.";

#[cfg(not(windows))]
const ANYWHERE_QUESTION: &str = "People elsewhere reach you through Cloudflare, a company that passes \
    connections on. The connection is encrypted up to Cloudflare and from there to you, and the address ends \
    with the session. Roadie runs Cloudflare's own program for this. It is called cloudflared, and you have to \
    install it yourself.";
#[cfg(windows)]
const ANYWHERE_QUESTION: &str = "People elsewhere reach you through Cloudflare, a company that passes \
    connections on. The connection is encrypted up to Cloudflare and from there to you, and the address ends \
    with the session. Roadie runs Cloudflare's own program for this. If it is not on this computer yet, \
    Roadie fetches it from GitHub first, about 60 MB, and checks that it is signed by Cloudflare. It fetches \
    a newer copy when that one is a month old.";

/// What guests call a host who has not said a name. Pages take it for no name at all.
const UNNAMED: &str = "The host";

/// How long closing the program may wait for guests to be told.
const FAREWELL: Duration = Duration::from_millis(600);

/// One of the two invitations.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LinkState {
    #[default]
    Off,
    /// "Anywhere" wants a yes first. Show the text with a button that calls [`Studio::agree_to_anywhere`]
    /// and one that calls [`Studio::stop_link`].
    Asking {
        text: &'static str,
    },
    /// `doing` says what is happening; `share` is how much is done, 0..=1, when that is known.
    Starting {
        doing: &'static str,
        share: Option<f32>,
    },
    On(Invitation),
    /// Offer the button in [`Trouble::help`]. "Same Wi-Fi" also recovers by itself.
    Failed(Trouble),
}

/// A link that works right now.
#[derive(Clone, PartialEq)]
pub struct Invitation {
    /// The whole address, with the secret. Whoever has it can ask to join. For the Copy button.
    pub address: String,
    /// The same without the secret, short enough to show.
    pub label: String,
    pub code: QrCode,
    /// True when it is not the address it was before, so that people need the new one.
    pub changed: bool,
    /// The link is open, but something keeps people out of it.
    pub trouble: Option<Trouble>,
}

impl Invitation {
    /// `origin` is where the page is, `http://192.168.1.20:7625` for example.
    pub fn new(origin: &str, secret: &str) -> Self {
        let address = format!("{origin}/#join={secret}");
        let label = origin.split_once("://").map_or(origin, |(_, label)| label);
        Self {
            code: QrCode::of(&address),
            address,
            label: label.into(),
            changed: false,
            trouble: None,
        }
    }

    /// With the name of who invites, so that the first page can say it before anybody has knocked. The page shows
    /// 24 letters of it at most.
    pub fn from(self, host: &str) -> Self {
        let mut address = self.address;
        address.push_str("&from=");
        for byte in host.trim().chars().take(24).collect::<String>().bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    address.push(char::from(byte));
                }
                _ => address.push_str(&format!("%{byte:02X}")),
            }
        }
        Self {
            code: QrCode::of(&address),
            address,
            ..self
        }
    }

    /// Open the page directly into companion controller pairing.
    pub fn for_controller(self) -> Self {
        let address = format!("{}&mode=controller", self.address);
        Self {
            code: QrCode::of(&address),
            address,
            ..self
        }
    }
}

/// Without the secret, for logs.
impl std::fmt::Debug for Invitation {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Invitation")
            .field("label", &self.label)
            .field("changed", &self.changed)
            .field("trouble", &self.trouble)
            .finish_non_exhaustive()
    }
}

/// A square of dark and light modules. Draw it dark on white with four light modules around it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QrCode {
    pub side: usize,
    /// Row by row; true is dark.
    pub modules: Vec<bool>,
}

impl QrCode {
    fn of(text: &str) -> Self {
        let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M);
        // Only texts of thousands of letters do not fit.
        code.map_or_else(
            |_| Self::default(),
            |code| Self {
                side: code.width(),
                modules: code
                    .to_colors()
                    .iter()
                    .map(|c| *c == qrcode::Color::Dark)
                    .collect(),
            },
        )
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.side && self.modules.get(y * self.side + x) == Some(&true)
    }
}

/// Somebody who has opened the link and waits to be let in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Knock {
    pub id: u64,
    pub name: String,
    pub since: Instant,
    /// True when the device asked to connect as a companion controller.
    pub controller: bool,
}

/// A guest who has been let in.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// Stays the same when they come back.
    pub id: PlayerId,
    /// Nobody else in the session has the same one.
    pub name: String,
    pub colour: [u8; 3],
    /// `None` for somebody who only listens.
    pub track: Option<TrackId>,
    /// The name of the sound on their track, or empty.
    pub sound: String,
    pub rights: Rights,
    pub muted: bool,
    /// [`LinkQuality::Away`] while their connection is gone. Their place is kept for ten minutes.
    pub quality: LinkQuality,
    /// One way, in milliseconds; `None` until it is known.
    pub delay_ms: Option<u16>,
    /// Whether they are heard one loop later at the moment, rather than right away.
    pub later: bool,
    /// They hear the song from their own computer, not from these speakers.
    pub makes_sound: bool,
}

/// The latest thing a guest did to the song, e.g. "Ana changed the sound".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deed {
    pub player: PlayerId,
    pub text: String,
    pub at: Instant,
}

/// State of the live session.
#[derive(Default)]
pub struct Jam {
    host: Option<JamHost>,
    /// Sessions that have ended and are still saying goodbye.
    leaving: Vec<JamHost>,
    /// As it is in the links.
    secret: String,
    links: [LinkState; 2],
    /// The last address each link had.
    origins: [Option<String>; 2],
    knocks: Vec<Knock>,
    players: Vec<Player>,
    settings: JamSettings,
    /// The song's revision that rights are checked against, and the one `players` was made from.
    told: Option<u32>,
    listed: Option<u32>,
    last: Option<Deed>,
    /// Tracks made for guests of this name, for when they come again. Only these: a guest who calls
    /// themselves "Bass" does not get the host's bass.
    made: Vec<(String, TrackId)>,
    /// Where the song will be when this computer's speakers have caught up, oldest first.
    on_its_way: VecDeque<Heard>,
    /// Shown for a picture or a test of the interface; there is no session.
    pretending: bool,
    /// What a session needs from this computer, in tests.
    setup: Option<Setup>,
}

/// The song as it will be heard at some moment.
struct Heard {
    status: EngineStatus,
    from: Instant,
}

impl Jam {
    /// True from the first link until [`Studio::end_session`].
    pub fn is_live(&self) -> bool {
        self.host.is_some() || self.pretending
    }

    pub fn link(&self, kind: LinkKind) -> &LinkState {
        &self.links[kind as usize]
    }

    /// How many people are in the session now, the host included. For the top bar.
    pub fn people(&self) -> usize {
        let here = |p: &&Player| p.quality != LinkQuality::Away;
        1 + self.players.iter().filter(here).count()
    }

    /// Those who want to be let in, longest wait first.
    pub fn waiting(&self) -> &[Knock] {
        &self.knocks
    }

    /// Everybody who was let in. The host is not among them.
    pub fn players(&self) -> &[Player] {
        &self.players
    }

    pub fn player(&self, id: PlayerId) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }

    /// The guest who plays on this track.
    pub fn player_on(&self, track: TrackId) -> Option<&Player> {
        self.players.iter().find(|p| p.track == Some(track))
    }

    /// Whether guests who may play can also start and stop the song.
    pub fn everyone_may_start(&self) -> bool {
        self.settings.everyone_transport
    }

    /// When people hear each other's notes.
    pub fn timing(&self) -> Timing {
        self.settings.timing
    }

    /// What people may do when they come in.
    pub fn newcomers_may(&self) -> Rights {
        self.settings.rights
    }

    pub fn last_deed(&self) -> Option<&Deed> {
        self.last.as_ref()
    }
}

// ---------------------------------------------------------------- buttons

impl Studio {
    /// The live session: links, who is waiting, who is playing.
    pub fn jam(&self) -> &Jam {
        &self.jam
    }

    /// Start a session, or add the other kind of link to the running one.
    pub fn start_session(&mut self, kind: LinkKind) {
        self.ctx.request_repaint();
        if kind == LinkKind::Anywhere && !self.disk.settings.jam.agreed_to_anywhere {
            let text = ANYWHERE_QUESTION;
            self.jam.links[kind as usize] = LinkState::Asking { text };
            return;
        }
        if let Err(trouble) = self.open_house() {
            self.jam.links[kind as usize] = LinkState::Failed(trouble);
            return;
        }
        if let Some(host) = &self.jam.host {
            host.open(kind);
            let doing = "Opening the link.";
            self.jam.links[kind as usize] = LinkState::Starting { doing, share: None };
        }
    }

    /// The yes to [`LinkState::Asking`]. It is remembered, and covers fetching Cloudflare's program.
    pub fn agree_to_anywhere(&mut self) {
        self.disk.settings.jam.agreed_to_anywhere = true;
        self.start_session(LinkKind::Anywhere);
    }

    /// Take one link back. Guests who came in through it are cut off and need the other one. Taking the last
    /// link back ends the session.
    pub fn stop_link(&mut self, kind: LinkKind) {
        self.jam.links[kind as usize] = LinkState::Off;
        self.jam.origins[kind as usize] = None;
        if let Some(host) = &self.jam.host {
            host.close(kind);
        }
        if self.jam.links == [LinkState::Off, LinkState::Off] {
            self.end_session();
        }
        self.ctx.request_repaint();
    }

    /// Close every link, say goodbye to everybody and stop listening on the network. The guests' tracks and
    /// what they played stay in the song.
    pub fn end_session(&mut self) {
        let ended = std::mem::take(&mut self.jam);
        self.jam.settings = ended.settings;
        self.jam.made = ended.made;
        self.jam.setup = ended.setup;
        self.jam.leaving = ended.leaving;
        if let Some(host) = ended.host {
            host.end();
            self.jam.leaving.push(host);
        }
        self.ctx.request_repaint();
    }

    /// Do what the button of a [`Trouble`] offers.
    pub fn help_with_link(&mut self, kind: LinkKind) {
        let help = match self.jam.link(kind) {
            LinkState::Failed(trouble) => trouble.help,
            LinkState::On(invitation) => invitation.trouble.as_ref().and_then(|t| t.help),
            _ => None,
        };
        match help {
            Some(Help::TryAgain) => self.start_session(kind),
            Some(Help::OpenFirewall) => self.open_firewall_settings(),
            None => {}
        }
    }

    /// Only offered on Windows, where the firewall can be asked.
    fn open_firewall_settings(&mut self) {
        if system::open("windowsdefender://network").is_err() {
            self.notify("Open Windows Security, then Firewall & network protection.");
        }
    }

    /// Let somebody in who is waiting, granting [`Rights::Control`] when they knocked as a controller.
    pub fn let_in(&mut self, knock: u64) {
        let Some(ticket) = random() else { return };
        let is_controller = self
            .jam
            .knocks
            .iter()
            .any(|k| k.id == knock && k.controller);
        // The track follows with [`Event::NeedsTrack`], unless they are a controller or come back to the one they had.
        let (track, view) = (None, self.session.view());
        let entry = Entry {
            ticket,
            track,
            view,
        };
        let result = self.with_host(|host, now| {
            if is_controller {
                host.let_in_as(now, knock, entry, Rights::Control)
            } else {
                host.let_in(now, knock, entry)
            }
        });
        if let Some(Err(rh_jam::Problem::Full)) = result {
            // They go on waiting, so they stay in the list.
            self.notify("The session is full. Remove somebody first.");
        } else {
            self.jam.knocks.retain(|k| k.id != knock);
        }
        self.ctx.request_repaint();
    }

    /// Send somebody away who is waiting.
    pub fn turn_away(&mut self, knock: u64) {
        self.jam.knocks.retain(|k| k.id != knock);
        self.with_host(|host, now| host.turn_away(now, knock));
    }

    pub fn set_player_rights(&mut self, player: PlayerId, rights: Rights) {
        self.with_host(|host, _| host.set_rights(player, rights));
    }

    /// Silence a guest for everybody without sending them away. Nothing of theirs is recorded meanwhile.
    pub fn mute_player(&mut self, player: PlayerId, muted: bool) {
        self.with_host(|host, _| host.mute(player, muted));
    }

    /// Send a guest home. They cannot come back into this session without knocking; their track stays.
    pub fn remove_player(&mut self, player: PlayerId) {
        self.with_host(|host, now| host.remove(now, player));
    }

    /// Let guests who may play start and stop the song.
    pub fn let_everyone_start(&mut self, on: bool) {
        self.jam.settings.everyone_transport = on;
        self.settings_changed();
    }

    pub fn set_jam_timing(&mut self, timing: Timing) {
        self.jam.settings.timing = timing;
        self.settings_changed();
    }

    /// What people may do from now on when they come in. Does not change it for those who are in.
    pub fn set_newcomers_may(&mut self, rights: Rights) {
        self.jam.settings.rights = rights;
        self.settings_changed();
    }

    /// Show these people without any network, for pictures and tests of the interface.
    /// [`Studio::end_session`] ends it.
    pub fn pretend_session(&mut self, link: Invitation, waiting: Vec<Knock>, players: Vec<Player>) {
        self.end_session();
        self.jam.pretending = true;
        self.jam.links[LinkKind::SameWifi as usize] = LinkState::On(link);
        (self.jam.knocks, self.jam.players) = (waiting, players);
    }

    /// What guests see the host as. Remembered; used from the next session on.
    pub fn host_name(&self) -> &str {
        match self.disk.settings.jam.name.trim() {
            "" => UNNAMED,
            name => name,
        }
    }

    pub fn set_host_name(&mut self, name: &str) {
        self.disk.settings.jam.name = name.chars().take(24).collect();
    }

    fn settings_changed(&mut self) {
        let settings = self.jam.settings;
        self.with_host(|host, _| host.set_settings(settings));
        self.ctx.request_repaint();
    }

    fn with_host<T>(&self, what: impl FnOnce(&mut rh_jam::Host, rh_jam::Ms) -> T) -> Option<T> {
        self.jam.host.as_ref().map(|host| host.with(what))
    }

    /// Have a session, without any link yet.
    fn open_house(&mut self) -> Result<(), Trouble> {
        if self.jam.host.is_some() {
            return Ok(());
        }
        let failed = |why: String| Trouble {
            text: format!("The session could not be started: {why}."),
            advice: "Try again in a moment.".into(),
            help: Some(Help::TryAgain),
        };
        let secret = Secret::new(random().ok_or_else(|| failed("no random numbers".into()))?);
        self.jam.secret = secret.to_text();
        let setup = self.jam.setup.clone();
        let setup = setup.unwrap_or_else(|| Setup::standard(self.disk.places.tools.clone()));
        let view = self.session.view();
        let host = rh_jam::Host::new(secret, self.host_name(), self.jam.settings);
        let project = Arc::new(view.project.clone());
        let engine = self.guest_line.clone();
        let host = JamHost::start(setup, host, project, engine, self.jam_waker())
            .map_err(|e| failed(e.to_string()))?;
        self.jam.told = Some(view.revision);
        self.jam.host = Some(host);
        self.tell_guests(HOST, &[]);
        // Something to begin with; the next one is exact.
        let (status, from) = (self.status, Instant::now());
        self.jam.on_its_way = [Heard { status, from }].into();
        self.tell_guests_where();
        Ok(())
    }

    fn jam_waker(&self) -> Waker {
        self._wake.waker()
    }
}

/// From the operating system's own generator.
fn random() -> Option<[u8; 16]> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).ok().map(|()| bytes)
}

// ---------------------------------------------------------------- every frame

impl Studio {
    pub(super) fn hear_from_jam(&mut self) {
        let mut everybody = false;
        while let Some(news) = self.jam.host.as_ref().and_then(JamHost::next_news) {
            match news {
                News::Jam(event) => everybody |= self.jam_event(event),
                News::Link(kind, news) => self.link_news(kind, news),
                // Its thread could not go on. The links say why.
                News::Over => self.jam.host = None,
            }
            self.ctx.request_repaint();
        }
        self.jam.leaving.retain(|host| loop {
            match host.next_news() {
                Some(News::Over) => return false,
                Some(_) => {}
                None => return true,
            }
        });
        self.tell_guests(HOST, &[]);
        self.tell_guests_where();
        // Somebody may have another sound now.
        let revision = Some(self.session.view().revision);
        if everybody || self.jam.listed != revision {
            self.jam.listed = revision;
            self.look_who_is_here();
        }
    }

    fn link_news(&mut self, kind: LinkKind, news: LinkNews) {
        let link = kind as usize;
        // Taken back in the meantime.
        if self.jam.links[link] == LinkState::Off {
            return;
        }
        self.jam.links[link] = match news {
            LinkNews::Starting { doing, share } => LinkState::Starting { doing, share },
            LinkNews::Failed(trouble) => LinkState::Failed(trouble),
            LinkNews::On { origin } => {
                let before = self.jam.origins[link].replace(origin.clone());
                let changed = before.is_some_and(|before| before != origin);
                let invitation = Invitation::new(&origin, &self.jam.secret);
                let invitation = match self.host_name() {
                    UNNAMED => invitation,
                    name => invitation.from(name),
                };
                LinkState::On(Invitation {
                    changed,
                    ..invitation
                })
            }
            LinkNews::Blocked(blocked) => {
                if let LinkState::On(invitation) = &mut self.jam.links[link] {
                    invitation.trouble = blocked.then(firewall_blocks);
                }
                return;
            }
        };
    }

    /// True when the list of players has to be made again.
    fn jam_event(&mut self, event: Event) -> bool {
        match event {
            Event::Knock(knock) => self.jam.knocks.push(Knock {
                id: knock.conn,
                name: knock.name,
                since: Instant::now(),
                controller: knock.controller,
            }),
            Event::KnockGone { conn } => self.jam.knocks.retain(|k| k.id != conn),
            Event::Back { conn, .. } => self.let_in(conn),
            Event::Wish { player, id, action } => {
                let result = self.grant_wish(player, action);
                self.with_host(|host, _| host.answer(player, id, result));
            }
            // Has gone to the engine already, see `JamHost`.
            Event::Engine(_) => {}
            Event::NeedsTrack { player, sound } => self.give_track(player, sound),
            Event::PlayersChanged => return true,
        }
        false
    }

    fn look_who_is_here(&mut self) {
        let Some(all) = self.with_host(|host, _| host.players()) else {
            return;
        };
        let tracks = &self.session.view().project.tracks;
        let guests = all.into_iter().filter(|p| p.id != HOST);
        self.jam.players = guests.map(|p| player(p, tracks)).collect();
        self.ctx.request_repaint();
    }

    /// A player needs a track of their own. It carries their name.
    fn give_track(&mut self, player: PlayerId, sound: Option<String>) {
        let Some(name) = self.name_of(player) else {
            return;
        };
        if let Some(track) = self.track_from_before(&name) {
            self.with_host(|host, _| host.set_track(player, Some(track)));
            return;
        }
        // The session gives them the first sound if this one is not known, and leaves the guitar with the host.
        let sound = sound.unwrap_or_default();
        match self.session.add_player_track(&name, &sound) {
            Ok((track, cmds)) => {
                self.jam.made.retain(|(known, _)| *known != name);
                self.jam.made.push((name, track));
                self.tell_guests(player, &cmds);
                self.bridge.send(cmds);
                self.with_host(|host, _| host.set_track(player, Some(track)));
            }
            Err(why) => self.notify(format!("There is no track for {name} yet. {why}")),
        }
    }

    /// The track that was made for a guest of this name before, if nobody has it.
    fn track_from_before(&self, name: &str) -> Option<TrackId> {
        let (_, track) = self.jam.made.iter().find(|(known, _)| known == name)?;
        let view = self.session.view();
        let is_theirs = |t: &Track| t.id == *track && t.name == name;
        let is_free = view.armed != Some(*track) && self.jam.player_on(*track).is_none();
        (is_free && view.project.tracks.iter().any(is_theirs)).then_some(*track)
    }

    /// Asked from the session itself, because it may be somebody who has just come in.
    fn name_of(&self, player: PlayerId) -> Option<String> {
        let players = self.with_host(|host, _| host.players())?;
        players.into_iter().find(|p| p.id == player).map(|p| p.name)
    }

    /// Say goodbye before the program closes.
    pub(super) fn send_guests_home(&mut self) {
        if !self.jam.is_live() {
            return;
        }
        self.end_session();
        let start = Instant::now();
        while !self.jam.leaving.is_empty() && start.elapsed() < FAREWELL {
            std::thread::sleep(Duration::from_millis(5));
            self.hear_from_jam();
        }
    }
}

fn player(p: JamPlayer, tracks: &[Track]) -> Player {
    let track = tracks.iter().find(|t| Some(t.id) == p.track);
    Player {
        id: p.id,
        name: p.name,
        colour: colour(&p.color),
        track: p.track,
        sound: track.map(|t| t.patch.name.clone()).unwrap_or_default(),
        rights: p.rights,
        muted: p.muted,
        quality: p.link,
        delay_ms: p.delay_ms,
        later: p.later,
        makes_sound: p.makes_sound,
    }
}

/// From `#rrggbb`.
fn colour(text: &str) -> [u8; 3] {
    let part = |at: usize| {
        let digits = text.get(at..at + 2)?;
        u8::from_str_radix(digits, 16).ok()
    };
    [1, 3, 5].map(|at| part(at).unwrap_or(0xc0))
}

/// Whose playing made this happen.
pub(super) fn cause_of(event: &EngineEvent) -> PlayerId {
    match event {
        EngineEvent::Guest { player, .. } => *player,
        _ => HOST,
    }
}

// ---------------------------------------------------------------- the song

impl Studio {
    /// Do something to the song for the host or a guest, and tell the engine and everybody. The session keeps
    /// apart whose step is whose, and a guest's track is there in every version Undo can go back to.
    pub(super) fn carry_out(&mut self, by: PlayerId, action: Action) {
        let guest = if by == HOST { None } else { self.name_of(by) };
        let other_song = matches!(
            action,
            Action::NewProject { .. } | Action::LoadProject { .. }
        );
        let before = self.session.view().revision;
        let cmds = match &guest {
            Some(name) => self.session.dispatch_as(name, action),
            None => self.session.dispatch(action),
        };
        if other_song && self.session.view().revision != before {
            self.leave_old_tracks();
        }
        self.tell_guests(by, &cmds);
        self.bridge.send(cmds);
    }

    /// Another song has been opened. Its tracks have the same numbers as those of the last one, but they are
    /// not the guests'.
    fn leave_old_tracks(&mut self) {
        self.jam.made.clear();
        self.with_host(|host, _| {
            for guest in host.players().iter().filter(|p| p.id != HOST) {
                host.set_track(guest.id, None);
                // Asks for a new one if they may play.
                host.set_rights(guest.id, guest.rights);
            }
        });
    }

    /// Dispatch what a guest may do. `Err` is for them, in the session's own words.
    fn grant_wish(&mut self, player: PlayerId, action: Action) -> Result<(), String> {
        let view = self.session.view();
        // It was allowed when it arrived; the song may have changed since.
        let allowed = self.with_host(|host, _| host.allows(player, action, &view.project));
        let action = match allowed {
            Some(Ok(action)) => action,
            Some(Err(refusal)) => return Err(refusal.text),
            None => return Ok(()),
        };
        let (before, deed) = (view.revision, deed(&action));
        self.carry_out(player, action);
        let view = self.session.view();
        // Theirs to read, not the host's.
        let notice = view.notice.clone();
        self.session_notice.clone_from(&notice);
        let after = view.revision;
        if after == before {
            return notice.map_or(Ok(()), Err);
        }
        if let (Some(deed), Some(player)) = (deed, self.jam.player(player)) {
            let (player, text) = (player.id, format!("{} {deed}", player.name));
            let at = Instant::now();
            self.jam.last = Some(Deed { player, text, at });
        }
        Ok(())
    }

    /// Pass on what changed in the song. Cheap when nothing did, or when there is no session.
    /// Guest wishes skip deep-cloning the project; `hear_from_jam` publishes it once per frame.
    pub(super) fn tell_guests(&mut self, by: PlayerId, cmds: &[EngineCmd]) {
        let Some(host) = &self.jam.host else { return };
        let view = self.session.view();
        if by == HOST && self.jam.told.replace(view.revision) != Some(view.revision) {
            host.set_project(Arc::new(view.project.clone()));
        }
        host.with(|host, now| host.follow_song(now, by, cmds, view));
    }

    /// The host's engine has something to say: what the host plays goes out to the guests.
    pub(super) fn tell_guests_event(&mut self, event: &EngineEvent) {
        let armed = self.session.view().armed;
        self.with_host(|host, _| host.on_engine_event(event, armed));
    }

    /// The engine is this far now, which people in this room will hear in a moment. Guests hear the song on
    /// their own computers, and everybody should be at the same place at the same time.
    pub(super) fn song_is_made_up_to(&mut self, sight: Sight) {
        if self.jam.host.is_some() {
            let (status, from) = (sight.status, sight.at + self.on_the_way());
            self.jam.on_its_way.push_back(Heard { status, from });
        }
    }

    /// How long the sound that is made now takes to be heard.
    fn on_the_way(&self) -> Duration {
        let ms = match (&self.audio, &self.stream) {
            (AudioState::Running { latency_ms, .. }, Some(stream)) => {
                ends_after(*latency_ms, stream)
            }
            (AudioState::Running { latency_ms, .. }, None) => *latency_ms,
            // Nobody hears anything.
            _ => 0.0,
        };
        Duration::from_secs_f32(ms.clamp(0.0, 1000.0) / 1000.0)
    }

    /// Tell guests where the song is that people here are hearing now.
    fn tell_guests_where(&mut self) {
        let now = Instant::now();
        let coming = &mut self.jam.on_its_way;
        let due = coming.iter().take_while(|h| h.from <= now).count();
        let heard = coming.drain(..due).next_back();
        if let Some(next) = coming.front() {
            self.ctx.request_repaint_after(next.from - now);
        }
        if let Some(Heard { mut status, from }) = heard {
            let project = &self.session.view().project;
            status.tick = further_on(project, &status, now - from);
            self.with_host(|host, now| host.follow_transport(now, &status, project));
        }
    }
}

/// Where the song is some time after this snapshot of it.
fn further_on(project: &Project, status: &EngineStatus, since: Duration) -> f64 {
    let rolling = matches!(
        status.state,
        TransportState::Playing | TransportState::Recording
    );
    if !rolling {
        return status.tick;
    }
    let tick = status.tick + secs_to_ticks(since.as_secs_f64(), project.tempo);
    // As in the engine, a cycle lasts at least a beat, and one that lies behind is not gone round.
    let Cycle { on, start, end } = project.cycle;
    let len = (end - start).max(project.time_sig.beat_ticks());
    let end = (start + len) as f64;
    if on && status.tick < end && tick >= end {
        start as f64 + (tick - end) % len as f64
    } else {
        tick
    }
}

/// What somebody did, to be read after their name. `None` for what does not change the song.
fn deed(action: &Action) -> Option<&'static str> {
    Some(match action {
        Action::RenameProject { .. } => "renamed the song",
        Action::SetTempo { .. } => "changed the tempo",
        Action::SetTimeSig { .. } => "changed the time signature",
        Action::SetCycle { .. } => "changed the cycle",
        Action::SetMetronome { .. } => "changed the click",
        Action::SetMaster { .. } => "changed the volume",
        Action::Capture | Action::ToggleRecord | Action::RecordOnFirstNote => "recorded something",
        Action::AddTrack { .. } => "added a track",
        Action::DuplicateTrack { .. } => "duplicated a track",
        Action::DeleteTrack { .. } => "deleted a track",
        Action::RenameTrack { .. } => "renamed a track",
        Action::MoveTrack { .. } => "moved a track",
        Action::SetPreset { .. } | Action::StepPreset { .. } => "chose another sound",
        Action::SetMacro { .. } | Action::SetSound { .. } => "changed the sound",
        Action::SetMix { .. } => "changed the mix",
        Action::AddRegion { .. } => "added a region",
        Action::MoveRegion { .. } => "moved a region",
        Action::ResizeRegion { .. } | Action::TrimRegionStart { .. } => "resized a region",
        Action::SplitRegion { .. } => "split a region",
        Action::DuplicateRegion { .. } => "duplicated a region",
        Action::DeleteRegion { .. } => "deleted a region",
        Action::MuteRegion { .. } => "muted a region",
        Action::QuantizeRegion { .. } => "tidied the timing",
        Action::TransposeRegion { .. } => "transposed a region",
        Action::AddGroove { .. } => "added a drummer",
        Action::AddNote { .. } | Action::UpdateNotes { .. } | Action::DeleteNotes { .. } => {
            "edited notes"
        }
        Action::Undo => "undid the last step",
        Action::Redo => "redid a step",
        Action::RunRemote { command } => match command {
            RemoteCommand::Stomp1
            | RemoteCommand::Stomp2
            | RemoteCommand::Stomp3
            | RemoteCommand::Stomp4
            | RemoteCommand::Stomp5
            | RemoteCommand::Stomp6 => "switched a pedal",
            RemoteCommand::NextSound | RemoteCommand::PrevSound => "chose another sound",
            RemoteCommand::Capture | RemoteCommand::Record => "recorded something",
            RemoteCommand::ToggleCycle => "changed the cycle",
            RemoteCommand::ToggleClick => "changed the click",
            RemoteCommand::Undo => "undid the last step",
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
