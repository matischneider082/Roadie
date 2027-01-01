//! AI apps such as Claude and Antigravity that connect to the running app.
//!
//! [`Studio::agents`] is what the page draws. Behind it, `host/agent.rs` receives tool calls and has them
//! carried out by [`Desk::carry_out`] on a thread of its own: slow work such as measuring a sound happens
//! there, and everything that touches the song is a short [`Visit`] to the studio during its next frame. So
//! an AI app's changes go through the same [`Action`]s, checks and undo as a tap on the screen, and each one
//! is announced.

use super::Studio;
use crate::host::{
    agent::{
        wire::{Answer, Request},
        AgentHost, Handler, News, PAGE,
    },
    midi::GuitarLink,
    wake::Waker,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use rh_ai::{
    cards::{self, CardKind, RIG_CARD_URI},
    encyclopedia,
    listen::{self, Heard},
    reply,
    repro::{self, ImportedProfile},
    tools::{
        self,
        notes::{self, Clock, NoteChange, PartNote, PartSound, TidyTiming},
        PhraseNote, ToolCall, TrackChange,
    },
};
use rh_model::*;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

/// The program AI apps start.
const LINK_PROGRAM: &str = if cfg!(windows) {
    "roadie-mcp.exe"
} else {
    "roadie-mcp"
};
/// How long a tool call waits for the next frame. Longer means that the window is stuck.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long a new sound waits for its recordings before it is measured without them.
const RECORDINGS: Duration = Duration::from_secs(6);
const BUSY_RECORDING: &str =
    "The player is recording right now. Wait until they have finished, then try again.";

/// Something to do in the studio on behalf of an AI app.
type Visit = Box<dyn FnOnce(&mut Studio) + Send>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LinkState {
    #[default]
    Off,
    /// AI apps can connect.
    On,
    /// The sentence says why they cannot.
    Failed(String),
}

/// An AI app that is connected now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visitor {
    pub name: String,
    pub since: Instant,
    number: u64,
}

/// Something an AI app has changed, e.g. "Claude changed the sound: Smoky Cellar".
#[derive(Clone, Debug)]
pub struct Deed {
    pub text: String,
    pub at: Instant,
    change: Change,
}

/// What the way back from a [`Deed`] needs.
#[derive(Clone, Debug)]
enum Change {
    Song(Step),
    /// One of the player's own sounds, before and after; `None` while there was no such sound. They are no part of the
    /// song, so Undo does not reach them.
    Sound {
        id: String,
        before: Option<Box<Patch>>,
        after: Option<Box<Patch>>,
    },
}

/// State of the link to AI apps.
pub struct Agents {
    /// Goes first when the program closes, so that nobody waits for an answer any more.
    visits: mpsc::Receiver<Visit>,
    host: Option<AgentHost>,
    desk: Desk,
    state: LinkState,
    visitors: Vec<Visitor>,
    /// Names of those the player has sent away.
    sent_away: Vec<String>,
    turned_away: Option<(String, Instant)>,
    /// What AI apps have changed, the latest last.
    deeds: Vec<Deed>,
    /// The notes AI apps know, the latest last.
    known: Vec<Known>,
}

/// A step of the song: whose it was, and the song's revision before and after.
#[derive(Clone, Debug)]
struct Step {
    client: String,
    before: u32,
    after: u32,
}

/// The notes of a track as an AI app has read them. An id alone is not enough to change a note: after Undo and a new
/// take, or in another song, it belongs to some other note.
struct Known {
    client: String,
    track: TrackId,
    notes: Identities,
}

/// Key and place in its region of every note.
type Identities = HashMap<NoteId, (u8, Tick)>;

fn identities(track: &Track) -> Identities {
    let notes = track.regions.iter().flat_map(|r| &r.notes);
    notes.map(|n| (n.id, (n.key, n.start))).collect()
}

/// So many tracks are remembered for AI apps that read notes.
const MOST_KNOWN: usize = 2 * MAX_TRACKS;

impl Agents {
    pub(super) fn new(waker: Waker) -> Self {
        let (out, visits) = mpsc::channel();
        Self {
            host: None,
            desk: Desk {
                out,
                waker,
                client: String::new(),
            },
            visits,
            state: LinkState::Off,
            visitors: Vec::new(),
            sent_away: Vec::new(),
            turned_away: None,
            deeds: Vec::new(),
            known: Vec::new(),
        }
    }

    pub fn state(&self) -> &LinkState {
        &self.state
    }

    /// AI apps connected right now. The same one can be there more than once.
    pub fn visitors(&self) -> &[Visitor] {
        &self.visitors
    }

    /// Each AI app that is connected, and for how long, or `None` when the player has sent it away. Those stay in the
    /// list when they hang up, so that there is a way back.
    pub fn here(&self) -> Vec<(&str, Option<Duration>)> {
        let mut all: Vec<(&str, Option<Duration>)> = vec![];
        for visitor in &self.visitors {
            let name = visitor.name.as_str();
            if all.iter().all(|(n, _)| *n != name) {
                let time = visitor.since.elapsed();
                all.push((name, (!self.is_sent_away(name)).then_some(time)));
            }
        }
        for name in &self.sent_away {
            if all.iter().all(|(n, _)| n != name) {
                all.push((name, None));
            }
        }
        all
    }

    fn is_sent_away(&self, name: &str) -> bool {
        self.sent_away.iter().any(|n| n == name)
    }

    /// What AI apps have changed since Roadie was opened, the latest last. What they have undone themselves is no
    /// longer among it.
    pub fn deeds(&self) -> &[Deed] {
        &self.deeds
    }

    /// The song's latest step that an AI app made, and its place among the deeds.
    fn latest_step(&mut self) -> Option<(usize, &mut Step)> {
        let mut all = self.deeds.iter_mut().enumerate().rev();
        all.find_map(|(i, deed)| match &mut deed.change {
            Change::Song(step) => Some((i, step)),
            Change::Sound { .. } => None,
        })
    }

    /// The AI app that has just tried to connect while the link is off, so the switch can say who is waiting.
    pub fn waiting(&self) -> Option<&str> {
        const FRESH: Duration = Duration::from_secs(8);
        let (name, at) = self.turned_away.as_ref()?;
        (at.elapsed() < FRESH && self.state == LinkState::Off).then_some(name.as_str())
    }
}

impl Studio {
    pub fn agents(&self) -> &Agents {
        &self.agents
    }

    /// Whether AI apps on this computer may change sounds and notes. Remembered, and off at first.
    pub fn agents_allowed(&self) -> bool {
        self.disk.settings.ai.link
    }

    pub fn allow_agents(&mut self, on: bool) {
        self.disk.settings.ai.link = on;
        if on {
            self.agents.turned_away = None;
        }
        self.open_agent_link();
        self.ctx.request_repaint();
    }

    /// Listen for AI apps from now on. While they are not allowed, they are told so.
    pub(super) fn open_agent_link(&mut self) {
        let on = self.disk.settings.ai.link;
        if on {
            self.put_link_program();
        }
        match &self.agents.host {
            Some(host) => {
                host.set_open(on);
                if !matches!(self.agents.state, LinkState::Failed(_)) {
                    self.agents.state = if on { LinkState::On } else { LinkState::Off };
                }
            }
            None => {
                let desk = self.agents.desk.clone();
                let handler: Handler =
                    Arc::new(move |client, request| desk.carry_out(client, request));
                let waker = self.agents.desk.waker.clone();
                let group = &self.disk.places.link_name;
                self.agents.host = Some(AgentHost::start(group, on, handler, waker));
            }
        }
    }

    /// The AI app of this name can do nothing here until it is let in again, or until Roadie is opened the next time.
    pub fn send_away(&mut self, name: &str) {
        if !self.agents.is_sent_away(name) {
            self.agents.sent_away.push(name.to_owned());
        }
        self.ctx.request_repaint();
    }

    pub fn let_in_again(&mut self, name: &str) {
        self.agents.sent_away.retain(|n| n != name);
        self.ctx.request_repaint();
    }

    /// Whether [`Studio::take_back`] takes this back and nothing else with it.
    pub fn can_take_back(&self, deed: &Deed) -> bool {
        let view = self.session.view();
        // During a take, Undo would go for that.
        !self.is_recording()
            && match &deed.change {
                Change::Song(step) => step.after == view.revision,
                Change::Sound { id, after, .. } => {
                    view.my_sounds.iter().find(|p| p.id == *id) == after.as_deref()
                }
            }
    }

    /// Take back what an AI app has changed, if that is still possible: its place in [`Agents::deeds`].
    pub fn take_back(&mut self, place: usize) {
        let deed = self.agents.deeds.get(place);
        let Some(deed) = deed.filter(|d| self.can_take_back(d)).cloned() else {
            return;
        };
        let notices = self.notices.len();
        match deed.change {
            Change::Song(_) => self.undo_step(place),
            Change::Sound { id, before, after } => {
                self.restore_sound(&id, before.as_deref(), after.as_deref());
                let mut mine = self.session.view().my_sounds.iter();
                if mine.any(|p| p.id == id) != before.is_some() {
                    // There was no room for it, as a notice says by now.
                    return;
                }
                self.agents.deeds.remove(place);
            }
        }
        self.notices.truncate(notices);
        self.notify(format!("Taken back: {}.", deed.text));
    }

    fn restore_sound(&mut self, id: &str, before: Option<&Patch>, after: Option<&Patch>) {
        if let (Some(before), Some(after)) = (before, after) {
            let name = after.name.clone();
            if (Patch {
                name,
                ..before.clone()
            }) == *after
            {
                let (id, name) = (id.to_owned(), before.name.clone());
                return self.dispatch(Action::RenameSound { id, name });
            }
        }
        if after.is_some() {
            self.dispatch(Action::DeleteSound { id: id.to_owned() });
        }
        if let Some(before) = before {
            // Not saved but imported, which leaves its knobs as they were, whatever a track makes of it by now.
            let json = json!({ "sounds": [before] }).to_string();
            self.dispatch(Action::ImportSounds { json });
        }
    }

    /// How to connect each AI app, the easiest first. Looks at the disk, so call it once when showing the page.
    pub fn agent_set_ups(&self) -> Vec<SetUp> {
        #[cfg_attr(not(test), allow(unused_mut))]
        let mut all = set_ups(&self.link_program());
        #[cfg(test)]
        for set_up in &mut all {
            // No test may ever write into the settings of a real AI app.
            let own = self.disk.places.link.join(set_up.app).join("settings.json");
            set_up.file = set_up.file.take().map(|_| own);
        }
        easiest_first(all, Path::is_dir)
    }

    /// The program AI apps have to start.
    fn link_program(&self) -> PathBuf {
        let copy = self.disk.places.link.join(LINK_PROGRAM);
        match beside_us(LINK_PROGRAM) {
            Some(original) if !copy.is_file() => original,
            _ => copy,
        }
    }

    /// AI apps get a copy of the program, at a place that stays the same. They keep it open for as long as
    /// they run, and an open program could not be replaced by an update.
    fn put_link_program(&self) {
        let (Some(original), Ok(app)) = (beside_us(LINK_PROGRAM), std::env::current_exe()) else {
            return;
        };
        let folder = self.disk.places.link.clone();
        let _ = std::thread::Builder::new()
            .name("link program".into())
            .spawn(move || {
                if let Err(e) = put_copy(&original, &app, &folder) {
                    eprintln!("the program for AI apps could not be updated: {e}");
                }
            });
    }

    // ------------------------------------------------------------ every frame

    pub(super) fn hear_from_agents(&mut self) {
        while let Some(news) = self.agents.host.as_ref().and_then(AgentHost::next_news) {
            let agents = &mut self.agents;
            match news {
                News::Listening if self.disk.settings.ai.link => agents.state = LinkState::On,
                News::Listening => agents.state = LinkState::Off,
                News::Failed(why) => agents.state = LinkState::Failed(why),
                News::Came { visitor, name } => agents.visitors.push(Visitor {
                    name,
                    since: Instant::now(),
                    number: visitor,
                }),
                News::Left { visitor } => agents.visitors.retain(|v| v.number != visitor),
                News::TurnedAway { name } => agents.turned_away = Some((name, Instant::now())),
            }
            self.ctx.request_repaint();
        }
        while let Ok(visit) = self.agents.visits.try_recv() {
            visit(self);
        }
    }

    // ------------------------------------------------------------ what an AI app may do

    /// Tell the player what an AI app has done.
    fn announce(&mut self, deed: &str) {
        self.notify(format!("{deed}."));
    }

    /// Do something on behalf of an AI app, as one step to undo. `deed` announces it. Nothing having changed
    /// is an error, with the session's own words when it had any.
    fn act(
        &mut self,
        client: &str,
        action: Action,
        deed: impl FnOnce(&Self) -> String,
    ) -> Result<(), String> {
        let notices = self.notices.len();
        // These touch the song only to rename the sound on a track, which is no step of its own for Undo.
        let is_step = !matches!(
            action,
            Action::SaveSound { .. } | Action::RenameSound { .. } | Action::DeleteSound { .. }
        );
        let view = self.session.view();
        let (revision, mine) = (view.revision, view.my_sounds.clone());
        self.one_step(action);
        let said = self.notices.split_off(notices.min(self.notices.len()));
        let view = self.session.view();
        let after = view.revision;
        if after == revision && view.my_sounds == mine {
            let why = said.into_iter().next();
            return Err(why.unwrap_or_else(|| "That changed nothing.".into()));
        }
        let change = if is_step && after != revision {
            Some(Change::Song(Step {
                client: client.to_owned(),
                before: revision,
                after,
            }))
        } else {
            let change = changed_sound(&mine, &view.my_sounds);
            if let Some((_, step)) = self.agents.latest_step() {
                if step.after == revision {
                    step.after = after;
                }
            }
            change
        };
        let text = deed(self);
        self.announce(&text);
        if let Some(change) = change {
            let at = Instant::now();
            self.agents.deeds.push(Deed { text, at, change });
        }
        Ok(())
    }

    /// Undo an AI app's own latest change, never the player's work.
    fn undo_agent(&mut self, client: &str) -> Result<(), String> {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        let now = self.session.view().revision;
        let latest = self.agents.latest_step();
        let Some((place, step)) = latest.filter(|(_, step)| step.after == now) else {
            return Err("The player has changed something since, so undo would take that away. To go back to \
                an earlier sound, set it again."
                .into());
        };
        if step.client != client {
            return Err(format!(
                "The latest change is not yours. {} made it, and undo would take that away.",
                step.client
            ));
        }
        self.undo_step(place);
        self.announce(&format!("{client} undid its last change"));
        Ok(())
    }

    /// Undo the song's latest step, which an AI app made.
    fn undo_step(&mut self, place: usize) {
        let deed = self.agents.deeds.remove(place);
        self.dispatch(Action::Undo);
        // The song is as it was before, but its revision counts on.
        let now = self.session.view().revision;
        if let (Change::Song(undone), Some((_, step))) = (deed.change, self.agents.latest_step()) {
            if step.after == undone.before {
                step.after = now;
            }
        }
    }

    /// An AI app reads the notes of a track and may change them by their ids from now on.
    fn read_by(&mut self, client: &str, track: &Track) {
        let known = &mut self.agents.known;
        known.retain(|k| k.client != client || k.track != track.id);
        if known.len() >= MOST_KNOWN {
            known.remove(0);
        }
        known.push(Known {
            client: client.to_owned(),
            track: track.id,
            notes: identities(track),
        });
    }

    fn known_by(&mut self, client: &str, track: TrackId) -> Option<&mut Identities> {
        let mut known = self.agents.known.iter_mut();
        let found = known.find(|k| k.client == client && k.track == track)?;
        Some(&mut found.notes)
    }

    /// An AI app knows what its own change did to the notes it had read, but not what others did to them.
    fn changed_by(&mut self, client: &str, before: &Track) {
        let Ok(now) = self.track_for(Some(before.id)).map(identities) else {
            return;
        };
        let was = identities(before);
        if let Some(known) = self.known_by(client, before.id) {
            known.retain(|id, note| was.get(id) == Some(note));
            known.retain(|id, note| now.get(id).map(|new| *note = *new).is_some());
        }
    }

    fn is_recording(&self) -> bool {
        let state = self.status.state;
        self.session.is_recording()
            || !matches!(state, TransportState::Stopped | TransportState::Playing)
    }

    /// A track, or the armed one.
    fn track_for(&self, wanted: Option<TrackId>) -> Result<&Track, String> {
        let view = self.session.view();
        let Some(id) = wanted.or(view.armed) else {
            return Err("There is no track yet. Ask the player to add one.".into());
        };
        let track = view.project.tracks.iter().find(|t| t.id == id);
        track.ok_or_else(|| format!("There is no track {id}. Call get_studio to see the tracks."))
    }

    fn sound_name(&self, id: &str) -> Option<String> {
        self.sound_with(id).ok().map(|p| p.name.clone())
    }

    /// One of the player's own sounds, or one that comes with the app.
    fn sound_with(&self, id: &str) -> Result<&Patch, String> {
        let own = self.session.view().my_sounds.iter();
        let mut all = own.chain(&self.catalog.patches);
        all.find(|p| p.id == id)
            .or_else(|| rh_session::songs::tone(id))
            .ok_or_else(|| {
                format!("There is no sound with the id {id}. Call list_sounds to see them.")
            })
    }
}

/// The one own sound that is not as it was.
fn changed_sound(was: &[Patch], now: &[Patch]) -> Option<Change> {
    let find = |all: &'_ [Patch], id: &str| all.iter().position(|p| p.id == id);
    let mut ids = was.iter().chain(now).map(|p| &p.id);
    ids.find_map(|id| {
        let before = find(was, id).map(|i| &was[i]);
        let after = find(now, id).map(|i| &now[i]);
        (before != after).then(|| Change::Sound {
            id: id.clone(),
            before: before.cloned().map(Box::new),
            after: after.cloned().map(Box::new),
        })
    })
}

/// "renamed Keys to First take and muted it".
fn what_changed(name: &str, was: Mix, now: &Track) -> String {
    let mut all = vec![];
    if now.name != name {
        all.push(format!("renamed {name} to {}", now.name));
    }
    let of_it = |deed: &str, all: &[String]| match all.is_empty() {
        true => format!("{deed} {name}"),
        false => format!("{deed} it"),
    };
    if now.mix.mute != was.mute {
        let deed = if now.mix.mute { "muted" } else { "unmuted" };
        all.push(of_it(deed, &all));
    }
    if now.mix.solo != was.solo {
        all.push(match now.mix.solo {
            true => of_it("soloed", &all),
            false => format!("{} play with the others again", of_it("let", &all)),
        });
    }
    if now.mix.volume != was.volume {
        let volume = (now.mix.volume * 100.0).round();
        all.push(match all.is_empty() {
            true => format!("set the volume of {name} to {volume}"),
            false => format!("set its volume to {volume}"),
        });
    }
    all.join(" and ")
}

/// Where tool calls are carried out. Cheap to clone.
#[derive(Clone)]
struct Desk {
    out: mpsc::Sender<Visit>,
    waker: Waker,
    /// For which AI app.
    client: String,
}

/// The text of an answer, or of an error the model can act on.
type Told = Result<String, String>;

impl Desk {
    /// Do something in the studio during its next frame and wait for the result. An AI app that was sent away gets no
    /// further than this.
    fn visit<T: Send + 'static>(
        &self,
        what: impl FnOnce(&mut Studio) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (tell, told) = mpsc::sync_channel(1);
        let given_up = Arc::new(AtomicBool::new(false));
        let too_late = given_up.clone();
        let client = self.client.clone();
        let visit: Visit = Box::new(move |studio| {
            if !too_late.load(Ordering::Acquire) {
                let _ = tell.send(match studio.agents.is_sent_away(&client) {
                    true => Err(format!(
                        "The player has sent you away. You can do nothing here until they let you in again, in Roadie \
                         under {PAGE}."
                    )),
                    false => Ok(what(studio)),
                });
            }
        });
        let closing = || "Roadie is closing.".to_string();
        self.out.send(visit).map_err(|_| closing())?;
        self.waker.wake();
        told.recv_timeout(PATIENCE).unwrap_or_else(|e| {
            Err(match e {
                mpsc::RecvTimeoutError::Disconnected => closing(),
                mpsc::RecvTimeoutError::Timeout => {
                    given_up.store(true, Ordering::Release);
                    "Roadie is busy and did not answer. Nothing was changed. Try again in a moment."
                        .into()
                }
            })
        })
    }

    fn carry_out(&self, client: &str, request: Request) -> Answer {
        let desk = Self {
            client: client.to_owned(),
            ..self.clone()
        };
        match tools::parse(&request.tool, &request.args) {
            Ok(call) => desk.answer(client, call),
            Err(problem) => Answer::problem(problem),
        }
    }

    fn answer(&self, client: &str, call: ToolCall) -> Answer {
        match call {
            ToolCall::ListenToSound {
                track,
                patch,
                picture,
            } => return self.listen(track, patch, picture),
            ToolCall::ShowGearCard { kind, track, pedal } => {
                return self.show_gear_card(kind, track, pedal);
            }
            ToolCall::GetStudio => return self.get_studio_answer(),
            ToolCall::SetSound { track, patch } => {
                return self.sound_answer(
                    self.set_sound(client.to_owned(), track, move |_| Ok(patch)),
                    track,
                );
            }
            ToolCall::ChangeSound { track, change } => {
                return self.sound_answer(
                    self.set_sound(client.to_owned(), track, move |now| {
                        reply::change_sound(now, &change)
                    }),
                    track,
                );
            }
            ToolCall::ChooseSound { track, id } => {
                return self.sound_answer(self.choose_sound(client.to_owned(), track, id), track);
            }
            call => self.run(client.to_owned(), call),
        }
        .map_or_else(Answer::problem, Answer::text)
    }

    /// Return `get_studio` output paired with a live `RIG_CARD_URI` generative UI payload.
    fn get_studio_answer(&self) -> Answer {
        let fetched = self.visit(|studio| {
            let guitar = match &studio.midi.link {
                GuitarLink::Connected { name, .. } => Some(name.as_str()),
                _ => None,
            };
            let text =
                tools::describe_studio(studio.view(), Some(&studio.status), guitar).to_string();
            let card = studio.armed_sound().map(|(track_id, patch)| {
                cards::build_card(CardKind::Rig, &patch, Some(track_id), None)
            });
            (text, card)
        });
        match fetched {
            Ok((text, card)) => Answer {
                text,
                structured: card.and_then(|c| serde_json::to_value(c).ok()),
                card_uri: Some(RIG_CARD_URI.into()),
                ..Answer::default()
            },
            Err(problem) => Answer::problem(problem),
        }
    }

    /// Attach a fresh `RIG_CARD_URI` card payload after sound edits so MCP Apps stay live.
    fn sound_answer(&self, result: Told, track: Option<TrackId>) -> Answer {
        match result {
            Ok(text) => {
                let card = self.sound_on(track).ok().map(|(track_id, patch)| {
                    cards::build_card(CardKind::Rig, &patch, Some(track_id), None)
                });
                Answer {
                    text,
                    structured: card.and_then(|c| serde_json::to_value(c).ok()),
                    card_uri: Some(RIG_CARD_URI.into()),
                    ..Answer::default()
                }
            }
            Err(problem) => Answer::problem(problem),
        }
    }

    /// Build an interactive Amp, Pedal, or Rig card answer for `show_gear_card`.
    fn show_gear_card(
        &self,
        kind: CardKind,
        track: Option<TrackId>,
        pedal: Option<rh_ai::cards::PedalSlot>,
    ) -> Answer {
        match self.sound_on(track) {
            Ok((track_id, patch)) => {
                let card = cards::build_card(kind, &patch, Some(track_id), pedal);
                let text = format!(
                    "{} — {}. Use the interactive card to adjust amp mod, cab, mic, knobs, or bypass switches.",
                    card.title, card.subtitle
                );
                Answer {
                    text,
                    structured: serde_json::to_value(&card).ok(),
                    card_uri: Some(card.ui_uri),
                    ..Answer::default()
                }
            }
            Err(problem) => Answer::problem(problem),
        }
    }

    fn run(&self, client: String, call: ToolCall) -> Told {
        match call {
            ToolCall::GetStudio => self.visit(|studio| {
                let guitar = match &studio.midi.link {
                    GuitarLink::Connected { name, .. } => Some(name.as_str()),
                    _ => None,
                };
                tools::describe_studio(studio.view(), Some(&studio.status), guitar).to_string()
            }),
            ToolCall::ListSounds { category, search } => {
                let mine = self.visit(|studio| studio.view().my_sounds.clone())?;
                Ok(tools::describe_sounds(&mine, category, &search).to_string())
            }
            ToolCall::ListInstruments => Ok(tools::describe_instruments().to_string()),
            ToolCall::SearchGear(query) => {
                let mine = self.visit(|studio| studio.view().my_sounds.clone())?;
                Ok(encyclopedia::search_gear(&query, &mine).to_string())
            }
            ToolCall::GetSoundProfile { track, sound_id } => self.sound_profile(track, sound_id),
            ToolCall::ImportSoundProfile {
                profile,
                equip,
                track,
            } => self.import_sound_profile(client, *profile, equip, track),
            ToolCall::MatchTone(query) => Ok(encyclopedia::match_tone(&query).to_string()),
            ToolCall::ShowGearCard { .. } => Err("handled directly".into()),
            ToolCall::SetSound { track, patch } => {
                self.set_sound(client, track, move |_| Ok(patch))
            }
            ToolCall::ChangeSound { track, change } => {
                self.set_sound(client, track, move |now| reply::change_sound(now, &change))
            }
            ToolCall::ChooseSound { track, id } => self.choose_sound(client, track, id),
            ToolCall::SetMacro {
                track,
                index,
                value,
            } => self.visit(move |studio| studio.turn_macro(&client, track, index, value))?,
            ToolCall::SaveSound { track, name, blurb } => {
                self.visit(move |studio| studio.save_for(&client, track, name, blurb))?
            }
            ToolCall::RenameSound { id, name } => {
                self.visit(move |studio| studio.rename_for(&client, id, name))?
            }
            ToolCall::DeleteSound { id } => {
                self.visit(move |studio| studio.delete_for(&client, id))?
            }
            ToolCall::PlayPhrase { track, notes } => {
                self.visit(move |studio| studio.phrase_for(&client, track, &notes))?
            }
            ToolCall::SetTempo { bpm } => {
                self.visit(move |studio| studio.tempo_for(&client, bpm))?
            }
            ToolCall::AddDrummer { groove, bars } => {
                self.visit(move |studio| studio.drummer_for(&client, groove, bars))?
            }
            ToolCall::ReadNotes { track, bars, grid } => {
                let (track, clock) = self.visit(move |studio| {
                    let clock = Clock::of(&studio.view().project);
                    let track = studio.track_for(track)?.clone();
                    studio.read_by(&client, &track);
                    Ok::<_, String>((track, clock))
                })??;
                Ok(notes::describe_notes(&track, clock, bars, grid).to_string())
            }
            ToolCall::TidyTiming { track, how } => {
                self.visit(move |studio| studio.tidy_for(&client, track, how))?
            }
            ToolCall::ChangeNotes { track, changes } => {
                self.visit(move |studio| studio.notes_for(&client, track, &changes))?
            }
            ToolCall::WritePart {
                name,
                notes,
                sound,
                mute,
                behind,
            } => self
                .visit(move |studio| studio.part_for(&client, name, &notes, sound, mute, behind))?,
            ToolCall::ChangeTrack { track, change } => {
                self.visit(move |studio| studio.track_change_for(&client, track, change))?
            }
            ToolCall::StartPlayback => {
                self.visit(move |studio| studio.playback_for(&client, true))?
            }
            ToolCall::StopPlayback => {
                self.visit(move |studio| studio.playback_for(&client, false))?
            }
            ToolCall::Undo => {
                self.visit(move |studio| studio.undo_agent(&client))??;
                Ok("Done. Everything is as it was before that change. Ids of notes may have changed: call \
                    read_notes again before you use them."
                    .into())
            }
            ToolCall::ListenToSound { .. } => Err("not a change".into()),
        }
    }

    /// The sound on a track, or on the armed one.
    fn sound_on(&self, track: Option<TrackId>) -> Result<(TrackId, Patch), String> {
        self.visit(move |studio| studio.track_for(track).map(|t| (t.id, t.patch.clone())))?
    }

    /// Level a sound, with its recordings if they can be had soon.
    fn level(&self, patch: &mut Patch) -> Result<(), String> {
        let start = Instant::now();
        loop {
            let sounds = [patch.clone()];
            let settled = self.visit(move |studio| studio.fetch_instruments(&sounds))?;
            if settled || start.elapsed() > RECORDINGS {
                return listen::level(patch);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// Give a track a sound made from the one it has, and say what the difference sounds like.
    fn set_sound(
        &self,
        client: String,
        track: Option<TrackId>,
        make: impl FnOnce(&Patch) -> Result<Patch, String>,
    ) -> Told {
        let (track, old) = self.sound_on(track)?;
        let mut new = make(&old)?;
        self.level(&mut new)?;
        let patch = new.clone();
        self.visit(move |studio| {
            let name = patch.name.clone();
            let action = Action::SetSound { track, patch };
            studio.act(&client, action, |_| {
                format!("{client} changed the sound: {name}")
            })
        })??;
        Ok(difference(&old, &new))
    }

    fn choose_sound(&self, client: String, track: Option<TrackId>, id: String) -> Told {
        let (track, old) = self.sound_on(track)?;
        let new = self.visit(move |studio| -> Result<Patch, String> {
            let name = studio.sound_with(&id)?.name.clone();
            let action = Action::SetPreset { track, preset: id };
            studio.act(&client, action, |_| {
                format!("{client} chose the sound {name}")
            })?;
            Ok(studio.track_for(Some(track))?.patch.clone())
        })??;
        Ok(difference(&old, &new))
    }

    /// Return a `roadie-derivation/v1` profile, serving unchanged factory presets instantly from `lock.json`.
    fn sound_profile(&self, track: Option<TrackId>, sound_id: Option<String>) -> Told {
        let patch = match sound_id {
            Some(id) => self.visit(move |studio| studio.sound_with(&id).cloned())??,
            None => self.sound_on(track)?.1,
        };
        if let Some(locked) = encyclopedia::locked_derivation(&patch.id) {
            if locked.config == patch {
                return serde_json::to_string(locked).map_err(|e| e.to_string());
            }
        }
        let derived = repro::derive(&patch);
        serde_json::to_string(&derived).map_err(|e| e.to_string())
    }

    /// Verify drift, level, save into My sounds, and optionally equip an imported profile.
    fn import_sound_profile(
        &self,
        client: String,
        imported: ImportedProfile,
        equip: bool,
        track: Option<TrackId>,
    ) -> Told {
        // Validate the destination track up front when equipping so My sounds is not mutated on a bad track id.
        let equip_track = if equip {
            Some(self.sound_on(track)?.0)
        } else {
            None
        };

        // Measure pre-level drift against any claimed derivation metrics before adjusting gain.
        let mut patch = imported.patch;
        let pre_gain = patch.gain_db;
        let pre_heard = imported
            .claimed_metrics
            .as_ref()
            .map(|_| listen::hear(&patch));
        let drift = imported
            .claimed_metrics
            .as_ref()
            .zip(pre_heard.as_ref())
            .map(|(claimed, actual)| repro::check_drift(claimed, actual));

        self.level(&mut patch)?;
        let measured = match pre_heard {
            Some(heard) if (patch.gain_db - pre_gain).abs() < 1e-4 => heard,
            _ => listen::hear(&patch),
        };
        let stats = repro::stats_from_heard(&measured);

        // Use a temporary non-own id so `Session::save_sound` preserves imported macros and allocates a fresh `my-` id.
        let temp_hash = repro::hash_patch(&patch);
        patch.id = format!("import-{}", &temp_hash[7..15]);

        let saved = self.visit(move |studio| -> Result<Patch, String> {
            let known: Vec<String> = studio
                .view()
                .my_sounds
                .iter()
                .map(|p| p.id.clone())
                .collect();
            let mut created: Option<Patch> = None;
            studio.act(&client, Action::SaveSound { patch }, |studio| {
                let mine = &studio.view().my_sounds;
                created = mine.iter().find(|p| !known.contains(&p.id)).cloned();
                let label = created.as_ref().map_or("a sound", |p| p.name.as_str());
                format!("{client} imported {label} into My sounds")
            })?;
            let saved = created.ok_or_else(|| "Imported sound could not be saved.".to_string())?;
            if let Some(track) = equip_track {
                let name = saved.name.clone();
                let action = Action::SetSound {
                    track,
                    patch: saved.clone(),
                };
                studio.act(&client, action, |_| {
                    format!("{client} loaded imported sound: {name}")
                })?;
            }
            Ok(saved)
        })??;

        let mut response = json!({
            "saved": {
                "id": saved.id,
                "name": saved.name,
                "category": saved.category,
            },
            "equipped": equip_track.is_some(),
            "configHash": repro::hash_patch(&saved),
            "metrics": measured,
            "stats": stats,
        });
        if let Some(track) = equip_track {
            response["track"] = json!(track);
        }
        if let Some(source) = imported.source {
            response["source"] = json!(source);
        }
        if let Some(report) = drift {
            response["drift"] = json!(report);
        }
        Ok(response.to_string())
    }

    fn listen(&self, track: Option<TrackId>, patch: Option<Patch>, picture: bool) -> Answer {
        let patch = match patch {
            Some(mut patch) => self.level(&mut patch).map(|()| patch),
            None => self.sound_on(track).map(|(_, patch)| patch),
        };
        let patch = match patch {
            Ok(patch) => patch,
            Err(problem) => return Answer::problem(problem),
        };
        let phrase = listen::phrase(&patch);
        let picture = picture.then(|| listen::spectrogram(&phrase));
        Answer {
            picture: picture.filter(|p| !p.is_empty()).map(|p| BASE64.encode(p)),
            ..Answer::text(described(&patch.name, &listen::measure(&phrase)))
        }
    }
}

/// What a sound is like, in words and in numbers.
fn described(name: &str, heard: &Heard) -> String {
    let numbers = serde_json::to_string(heard).unwrap_or_default();
    format!("{name}: {} Measured: {numbers}", heard.describe())
}

fn difference(old: &Patch, new: &Patch) -> String {
    let (before, after) = (listen::hear(old), listen::hear(new));
    let change = listen::compare(&before, &after);
    format!(
        "The player hears it now. Compared with {}, it is: {change}.\n{}",
        old.name,
        described(&new.name, &after)
    )
}

impl Studio {
    fn turn_macro(&mut self, client: &str, track: Option<TrackId>, index: u8, value: f32) -> Told {
        let track = self.track_for(track)?.id;
        let knob = MACRO_NAMES
            .get(index as usize)
            .ok_or("There is no such knob.")?;
        let percent = (value * 100.0).round();
        self.act(
            client,
            Action::SetMacro {
                track,
                index,
                value,
            },
            |_| format!("{client} set {knob} to {percent}"),
        )?;
        Ok(format!("{knob} is at {percent} now."))
    }

    fn save_for(
        &mut self,
        client: &str,
        track: Option<TrackId>,
        name: Option<String>,
        blurb: Option<String>,
    ) -> Told {
        let mut patch = self.track_for(track)?.patch.clone();
        if let Some(name) = name.filter(|n| *n != patch.name) {
            // Under a new name it is a sound of its own, and the one it came from stays.
            patch.name = name;
            patch.id = String::new();
        }
        patch.blurb = blurb.unwrap_or(patch.blurb);
        let known: Vec<String> = self.view().my_sounds.iter().map(|p| p.id.clone()).collect();
        let wanted = patch.id.clone();
        let mut saved = (String::new(), String::new());
        self.act(client, Action::SaveSound { patch }, |studio| {
            let mine = &studio.view().my_sounds;
            let new = mine.iter().find(|p| !known.contains(&p.id));
            let sound = new.or_else(|| mine.iter().find(|p| p.id == wanted));
            if let Some(sound) = sound {
                saved = (sound.name.clone(), sound.id.clone());
            }
            format!("{client} kept {} in My sounds", saved.0)
        })?;
        Ok(format!(
            "Kept in My sounds as {}, with the id {}.",
            saved.0, saved.1
        ))
    }

    /// The name of one of the player's own sounds.
    fn own_sound(&self, id: &str) -> Result<String, String> {
        let mine = self.view().my_sounds.iter().find(|p| p.id == id);
        mine.map(|p| p.name.clone()).ok_or_else(|| {
            format!("None of the player's own sounds has the id {id}. Sounds that come with the app cannot be changed.")
        })
    }

    fn rename_for(&mut self, client: &str, id: String, name: String) -> Told {
        let old = self.own_sound(&id)?;
        let action = Action::RenameSound {
            id: id.clone(),
            name,
        };
        self.act(client, action, |studio| {
            let new = studio.sound_name(&id).unwrap_or_default();
            format!("{client} renamed {old} to {new}")
        })?;
        Ok("Renamed.".into())
    }

    fn delete_for(&mut self, client: &str, id: String) -> Told {
        let name = self.own_sound(&id)?;
        self.act(client, Action::DeleteSound { id }, |_| {
            format!("{client} deleted {name} from My sounds")
        })?;
        Ok("Deleted. Tracks that use it keep it.".into())
    }

    fn phrase_for(&mut self, client: &str, track: Option<TrackId>, notes: &[PhraseNote]) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        let track = self.track_for(track)?;
        let (id, name) = (track.id, track.name.clone());
        if self.view().armed != Some(id) {
            self.dispatch(Action::ArmTrack { track: id });
        }
        self.play_phrase(notes);
        self.announce(&format!("{client} is playing a phrase on {name}"));
        let end = notes.iter().map(|n| n.at + n.secs).fold(0.0, f32::max);
        Ok(format!(
            "The player hears it now, for about {end:.0} seconds."
        ))
    }

    fn tempo_for(&mut self, client: &str, bpm: f32) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        self.act(client, Action::SetTempo { bpm }, |studio| {
            let tempo = studio.view().project.tempo;
            format!("{client} set the tempo to {tempo:.0}")
        })?;
        Ok(format!("The tempo is {} now.", self.view().project.tempo))
    }

    fn drummer_for(&mut self, client: &str, groove: String, bars: u16) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        let found = self.catalog.grooves.iter().find(|g| g.id == groove);
        let Some(name) = found.map(|g| g.name.clone()) else {
            return Err(format!("There is no drummer called {groove}."));
        };
        let bar = self.view().project.time_sig.bar_ticks().max(1);
        let start = (self.status.tick as Tick).max(0) / bar * bar;
        let action = Action::AddGroove {
            groove,
            start,
            bars,
        };
        self.act(client, action, |_| {
            format!("{client} added a drummer: {name}")
        })?;
        Ok(format!(
            "{name} plays for {bars} bars from bar {}.",
            start / bar + 1
        ))
    }

    /// The track that came with the latest change, if one did.
    fn new_track(&self, before: &[TrackId]) -> Option<&Track> {
        let mut tracks = self.view().project.tracks.iter();
        tracks.find(|t| !before.contains(&t.id))
    }

    fn track_ids(&self) -> Vec<TrackId> {
        self.view().project.tracks.iter().map(|t| t.id).collect()
    }

    fn tidy_for(&mut self, client: &str, track: Option<TrackId>, how: TidyTiming) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        let old = self.track_for(track)?.clone();
        let clock = Clock::of(&self.view().project);
        let (before, armed) = (self.track_ids(), self.view().armed);
        self.act(client, how.action(old.id, clock), |studio| {
            let copy = studio.new_track(&before);
            let on = copy.map(|t| format!(", on the new track {}", t.name));
            format!(
                "{client} tidied the timing of {}{}",
                old.name,
                on.unwrap_or_default()
            )
        })?;
        self.changed_by(client, &old);
        let new = match self.new_track(&before) {
            Some(copy) => copy,
            None => self.track_for(Some(old.id))?,
        };
        let told = how.outcome(&old, new, clock);
        Ok(match new.id == old.id {
            true => told,
            false => {
                told + self.guitar_moved(armed)
                    + self.not_heard(new.id)
                    + &self.guest_silenced(Some(old.id))
            }
        })
    }

    /// For the model: the player's guitar has gone along to a new track.
    fn guitar_moved(&self, before: Option<TrackId>) -> &'static str {
        match self.view().armed == before {
            true => "",
            false => " The guitar plays on the new track now.",
        }
    }

    fn notes_for(&mut self, client: &str, track: Option<TrackId>, changes: &[NoteChange]) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        let on = self.track_for(track)?.clone();
        let (track, name) = (on.id, on.name.clone());
        let edits = notes::edits(changes, &on, Clock::of(&self.view().project))?;
        let (known, now) = (self.known_by(client, track), identities(&on));
        let is_known = |e: &NoteEdit| {
            known
                .as_ref()
                .is_some_and(|k| k.get(&e.id) == now.get(&e.id))
        };
        if !edits.iter().all(is_known) {
            return Err(format!(
                "You have not read these notes of {name}, or somebody has changed them since. Call read_notes, then \
                 use the ids it gives. Nothing was changed."
            ));
        }
        let count = match edits.len() {
            1 => "a note".to_owned(),
            n => format!("{n} notes"),
        };
        self.act(client, Action::EditNotes { track, edits }, |_| {
            format!("{client} changed {count} on {name}")
        })?;
        self.changed_by(client, &on);
        Ok(format!(
            "Changed {count} on {name}. The player hears it the next time the song comes there."
        ))
    }

    fn part_for(
        &mut self,
        client: &str,
        name: String,
        notes: &[PartNote],
        sound: PartSound,
        mute: Option<TrackId>,
        behind: f32,
    ) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        let old = match mute {
            Some(id) => Some(self.track_for(Some(id))?.name.clone()),
            None => None,
        };
        let patch = match sound {
            PartSound::Same => self.track_for(mute)?.patch.clone(),
            PartSound::Track(id) => self.track_for(Some(id))?.patch.clone(),
            PartSound::Id(id) => self.sound_with(&id)?.clone(),
        };
        let clock = Clock::of(&self.view().project);
        let notes = notes::part_notes(notes, behind, clock)?;
        let (before, armed) = (self.track_ids(), self.view().armed);
        let action = Action::AddPart {
            name,
            patch: Box::new(patch),
            notes,
            mute,
        };
        let muted = old.as_ref().map(|old| format!(", and muted {old}"));
        self.act(client, action, |studio| {
            let name = studio.new_track(&before).map_or("", |t| t.name.as_str());
            format!("{client} wrote a part, {name}{}", muted.unwrap_or_default())
        })?;
        let new = self.new_track(&before).ok_or("The part is gone again.")?;
        let count: usize = new.regions.iter().map(|r| r.notes.len()).sum();
        let count = match count {
            1 => "1 note is".to_owned(),
            n => format!("{n} notes are"),
        };
        let muted = old.map(|old| format!(" {old} is muted; its notes are untouched."));
        Ok(format!(
            "{count} on the new track {}, {}.{}{}{}{}",
            new.id,
            new.name,
            muted.unwrap_or_default(),
            self.guitar_moved(armed),
            self.not_heard(new.id),
            self.guest_silenced(mute)
        ))
    }

    fn track_change_for(
        &mut self,
        client: &str,
        track: Option<TrackId>,
        change: TrackChange,
    ) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        let old = self.track_for(track)?;
        let (track, mix) = (old.id, old.mix);
        let (before, was) = (old.name.clone(), mix);
        let action = Action::SetTrack {
            track,
            name: change.name.unwrap_or_else(|| before.clone()),
            mix: Mix {
                mute: change.mute.unwrap_or(mix.mute),
                solo: change.solo.unwrap_or(mix.solo),
                volume: change.volume.unwrap_or(mix.volume),
                ..mix
            },
        };
        let silent_before = self.guitar_is_silent();
        let mut did = String::new();
        self.act(client, action, |studio| {
            let now = studio.track_for(Some(track));
            did = now.map_or_else(|_| String::new(), |t| what_changed(&before, was, t));
            format!("{client} {did}")
        })?;
        let warning = match self.guitar_is_silent() && !silent_before {
            true => " The player does not hear their guitar now, because the track they are on is silent.",
            false => "",
        };
        let guest = self.guest_silenced(change.mute.and(Some(track)));
        Ok(format!("Done: {did}.{warning}{guest}"))
    }

    /// Mute and solo go for the guitar as well.
    fn guitar_is_silent(&self) -> bool {
        self.view().armed.is_some_and(|id| self.is_silent(id))
    }

    fn is_silent(&self, track: TrackId) -> bool {
        let tracks = &self.view().project.tracks;
        let any_solo = tracks.iter().any(|t| t.mix.solo);
        let mut wanted = tracks.iter().filter(|t| t.id == track);
        wanted.any(|t| t.mix.mute || (any_solo && !t.mix.solo))
    }

    /// For the model: a new track that nobody hears.
    fn not_heard(&self, new: TrackId) -> &'static str {
        match self.is_silent(new) {
            true => " Nobody hears it yet, because another track plays solo.",
            false => "",
        }
    }

    /// For the model: in a live session somebody plays on the track that has just been muted. Unlike the player's guitar
    /// they do not go along to a new one.
    fn guest_silenced(&self, muted: Option<TrackId>) -> String {
        let track = muted.filter(|id| self.is_silent(*id));
        let guest = track.and_then(|id| self.jam().player_on(id));
        guest.map_or_else(String::new, |guest| {
            format!(
                " {} plays on the muted track and is not heard now.",
                guest.name
            )
        })
    }

    fn playback_for(&mut self, client: &str, start: bool) -> Told {
        if self.is_recording() {
            return Err(BUSY_RECORDING.into());
        }
        if start == (self.status.state == TransportState::Playing) {
            let already = if start {
                "It is playing already."
            } else {
                "It is not playing."
            };
            return Ok(already.into());
        }
        self.dispatch(Action::PlayStop);
        let did = if start { "started" } else { "stopped" };
        self.announce(&format!("{client} {did} the song"));
        Ok("Done.".into())
    }
}

#[cfg(test)]
impl Studio {
    /// An AI app of this name has just connected.
    pub(crate) fn somebody_came(&mut self, name: &str) {
        self.agents.visitors.push(Visitor {
            name: name.into(),
            since: Instant::now(),
            number: self.agents.visitors.len() as u64,
        });
    }

    /// Call a tool as an AI app would. The answer comes while the studio goes on.
    pub(crate) fn call_as(
        &self,
        client: &str,
        tool: &str,
        args: Value,
    ) -> std::thread::JoinHandle<Answer> {
        let (desk, client, tool) = (self.agents.desk.clone(), client.to_owned(), tool.into());
        std::thread::spawn(move || desk.carry_out(&client, Request { id: 1, tool, args }))
    }
}

// ---------------------------------------------------------------- the program AI apps start

/// A program in the folder of this one.
fn beside_us(name: &str) -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(name);
    path.is_file().then_some(path)
}

/// Bring the copy up to date, and leave a note beside it that says where the app is.
fn put_copy(original: &Path, app: &Path, folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let note = folder.join(crate::host::agent::APP_NOTE);
    let place = app.to_string_lossy();
    if fs::read_to_string(&note).ok().as_deref() != Some(&*place) {
        crate::files::write_atomic(&note, place.as_bytes())?;
    }
    let copy = folder.join(LINK_PROGRAM);
    let contents = fs::read(original)?;
    if fs::read(&copy).is_ok_and(|c| c == contents) {
        return make_runnable(&copy);
    }
    // On Windows a running program cannot be replaced, but it can be renamed. Those from earlier updates go when nobody
    // runs them any more.
    if copy.exists() {
        let names = (1..100).map(|n| copy.with_extension(format!("old{n}")));
        let mut free = names.filter(|p| !p.exists() || fs::remove_file(p).is_ok());
        let away = free.next().ok_or(io::ErrorKind::AlreadyExists)?;
        fs::rename(&copy, away)?;
    }
    crate::files::write_atomic(&copy, &contents)?;
    make_runnable(&copy)
}

/// Windows goes by the name of a file. Elsewhere it has to be marked as a program.
#[cfg(windows)]
fn make_runnable(_: &Path) -> io::Result<()> {
    Ok(())
}
#[cfg(unix)]
fn make_runnable(program: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(program, fs::Permissions::from_mode(0o700))
}

/// How to connect one AI app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetUp {
    pub app: &'static str,
    /// One short sentence each, in order.
    pub steps: Vec<String>,
    /// Exactly what the Copy button puts on the clipboard.
    pub copy: String,
    /// The settings file the text belongs in, to show in the file manager. It may not exist yet.
    pub file: Option<PathBuf>,
}

/// A path the way it is typed into a terminal.
fn in_quotes(path: &str) -> String {
    if cfg!(windows) {
        format!("\"{path}\"")
    } else {
        // Nothing has a meaning between these but the mark itself.
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

fn set_ups(program: &Path) -> Vec<SetUp> {
    let program = program.to_string_lossy().into_owned();
    // Each app wants a little more or less in its settings file.
    let entry = |extra: Value| {
        let mut server = json!({"command": program, "args": []});
        if let (Some(server), Value::Object(extra)) = (server.as_object_mut(), extra) {
            server.extend(extra);
        }
        let whole = json!({"mcpServers": {"roadie": server}});
        serde_json::to_string_pretty(&whole).unwrap_or_default()
    };
    let in_file = |app, file: PathBuf, copy: String, last: &str| SetUp {
        app,
        steps: vec![
            format!(
                "Open {} in a text editor. If it is not there, make it.",
                file.display()
            ),
            "Paste this into it. If the file already has an \"mcpServers\" part, add only the \
             \"roadie\" lines to that part."
                .into(),
            last.into(),
        ],
        copy,
        file: Some(file),
    };
    let home = dirs::home_dir().unwrap_or_default();
    vec![
        SetUp {
            app: "Claude Code",
            steps: vec![
                "Paste this into a terminal and press Enter.".into(),
                "Start Claude Code again, then ask it for a sound or an interactive amp card.".into(),
            ],
            copy: format!(
                "claude mcp add --scope user roadie -- {}",
                in_quotes(&program)
            ),
            file: None,
        },
        SetUp {
            app: "Codex (ChatGPT)",
            steps: vec![
                "Paste this into a terminal and press Enter.".into(),
                "Open Codex again, then ask it for a sound or an interactive amp or pedal card.".into(),
            ],
            copy: format!("codex mcp add roadie -- {}", in_quotes(&program)),
            file: None,
        },
        in_file(
            "Claude Desktop",
            claude_desktop_settings(),
            entry(json!({})),
            if cfg!(target_os = "macos") {
                "Quit Claude with Cmd + Q and open it again."
            } else {
                "Quit Claude completely, also from the icons beside the clock, and open it again."
            },
        ),
        in_file(
            "Antigravity",
            home.join(".gemini").join("config").join("mcp_config.json"),
            entry(json!({})),
            "Close Antigravity and open it again. You find roadie under Plugins, Installed, MCP Servers. If \
             that part is missing, set Interface Layout to Software Engineering under Settings, General.",
        ),
        in_file(
            "Cursor",
            home.join(".cursor").join("mcp.json"),
            entry(json!({"type": "stdio"})),
            "Close Cursor and open it again.",
        ),
        in_file(
            "VS Code",
            home.join(".copilot").join("mcp-config.json"),
            entry(json!({"type": "stdio", "tools": ["*"]})),
            "Close VS Code and open it again.",
        ),
    ]
}

/// First what a button can set up, above all the AI apps that are on this computer: their settings have a folder. A command
/// for a terminal comes last.
fn easiest_first(mut all: Vec<SetUp>, is_folder: impl Fn(&Path) -> bool) -> Vec<SetUp> {
    all.sort_by_key(|set_up| match &set_up.file {
        Some(file) if file.parent().is_some_and(&is_folder) => 0,
        Some(_) => 1,
        None => 2,
    });
    all
}

/// On Windows, the version from the Microsoft Store keeps its settings somewhere else than the one from the website.
fn claude_desktop_settings() -> PathBuf {
    const FILE: &str = "claude_desktop_config.json";
    let store = dirs::data_local_dir()
        .unwrap_or_default()
        .join("Claude-Data");
    let from_store = fs::read_dir(store)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.to_lowercase().starts_with("anthropicpbc.claude_") && path.is_dir()
        });
    let usual = || dirs::config_dir().unwrap_or_default().join("Claude");
    from_store.unwrap_or_else(usual).join(FILE)
}

/// Copy `roadie-mcp` beside the user's app-link directory (if provided) and return client setup entries.
pub fn install_and_list_setups(
    places: &crate::files::Places,
    original_mcp: Option<&Path>,
    app_exe: &Path,
) -> io::Result<Vec<SetUp>> {
    if let Some(original) = original_mcp.filter(|p| p.is_file()) {
        put_copy(original, app_exe, &places.link)?;
    }
    Ok(set_ups(&places.link.join(LINK_PROGRAM)))
}

/// Connect the app that is called so, or with `all` every one whose settings folder is there. Says what became of each.
pub fn connect_by_name(set_ups: Vec<SetUp>, name: &str) -> Result<Vec<Value>, String> {
    let name = name.trim();
    // Nobody has to know where a space or a hyphen belongs.
    let plain = |words: &str| -> String {
        let letters = words.chars().filter(char::is_ascii_alphanumeric);
        letters.map(|c| c.to_ascii_lowercase()).collect()
    };
    let wanted = plain(name);
    let (mut results, mut known) = (Vec::new(), vec!["all".to_owned()]);
    for set_up in set_ups {
        let app = set_up.app;
        let is_wanted = plain(app) == wanted;
        let Some(file) = set_up.file else {
            if is_wanted {
                return Err(format!("{app} is connected with a command of its own, which Roadie shows under Connect an AI app."));
            }
            continue;
        };
        known.push(app.to_ascii_lowercase().replace(' ', "-"));
        if wanted != "all" && !is_wanted {
            continue;
        }
        if wanted == "all" && !file.parent().is_some_and(Path::is_dir) {
            results
                .push(json!({ "app": app, "skipped": true, "reason": "config folder not found" }));
            continue;
        }
        results.push(match connect_mcp_json(&file, &set_up.copy) {
            Ok(message) => json!({ "app": app, "connected": true, "message": message }),
            Err(error) => json!({ "app": app, "connected": false, "error": error }),
        });
    }
    if results.is_empty() {
        let last = known.pop().unwrap_or_default();
        let all = known.join(", ");
        return Err(format!(
            "Roadie knows no app called {name}. Choose {all} or {last}."
        ));
    }
    Ok(results)
}

/// Atomically merge only the `mcpServers.roadie` entry into a client's JSON config, backing up the original.
pub fn connect_mcp_json(file: &Path, entry_json: &str) -> Result<String, String> {
    let incoming: Value =
        serde_json::from_str(entry_json).map_err(|e| format!("Invalid MCP entry JSON: {e}"))?;
    let roadie_server = incoming
        .get("mcpServers")
        .and_then(|s| s.get("roadie"))
        .cloned()
        .ok_or_else(|| "MCP config snippet is missing mcpServers.roadie.".to_string())?;
    let mut root = if file.exists() {
        let existing = fs::read_to_string(file)
            .map_err(|e| format!("Could not read {}: {e}", file.display()))?;
        if existing.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<Value>(&existing).map_err(|e| {
                format!("Existing config is not valid JSON ({e}). Edit it manually instead.")
            })?
        }
    } else {
        json!({})
    };
    let Some(obj) = root.as_object_mut() else {
        return Err("Existing config must be a JSON object.".into());
    };
    let servers = obj
        .entry("mcpServers".to_string())
        .or_insert_with(|| json!({}));
    let Some(servers_obj) = servers.as_object_mut() else {
        return Err("Existing mcpServers field is not a JSON object.".into());
    };
    servers_obj.insert("roadie".to_string(), roadie_server);

    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    }
    // Save one backup beside the config file before replacing it atomically.
    if file.exists() {
        let backup = file.with_file_name(format!(
            "{}.roadie.bak",
            file.file_name().unwrap_or_default().to_string_lossy()
        ));
        fs::copy(file, &backup)
            .map_err(|e| format!("Could not back up {}: {e}", file.display()))?;
    }
    let formatted = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Could not format JSON: {e}"))?
        + "\n";
    let parent = file.parent().unwrap_or_else(|| Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Could not create temporary file: {e}"))?;
    use std::io::Write;
    tmp.write_all(formatted.as_bytes())
        .and_then(|()| tmp.flush())
        .map_err(|e| format!("Could not write temporary file: {e}"))?;
    tmp.persist(file)
        .map_err(|e| format!("Could not update {}: {}", file.display(), e.error))?;
    Ok(format!("Connected Roadie in {}.", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::tests::Bench;

    #[test]
    fn set_up_texts_can_be_pasted_as_they_are() {
        let program = Path::new(r"C:\Users\Ana Maria\App Data\roadie-mcp.exe");
        let all = set_ups(program);
        let apps: Vec<&str> = all.iter().map(|s| s.app).collect();
        assert_eq!(
            apps,
            [
                "Claude Code",
                "Codex (ChatGPT)",
                "Claude Desktop",
                "Antigravity",
                "Cursor",
                "VS Code"
            ]
        );
        let quoted = in_quotes(&program.to_string_lossy());
        assert!(all[0].copy.ends_with(&format!("-- {quoted}")));
        assert!(all[1].copy.starts_with("codex mcp add roadie -- "));
        for set_up in &all[2..] {
            let settings: Value = serde_json::from_str(&set_up.copy).unwrap();
            let server = &settings["mcpServers"]["roadie"];
            assert_eq!(
                server["command"],
                *program.to_string_lossy(),
                "{}",
                set_up.app
            );
            assert!(set_up.file.as_ref().unwrap().is_absolute());
        }
    }

    #[test]
    fn connect_mcp_json_preserves_other_servers_and_creates_backup() {
        let dir = tempfile::TempDir::new().unwrap();
        let target = dir.path().join("sub").join("mcp.json");
        let entry = serde_json::to_string(&json!({
            "mcpServers": { "roadie": { "command": "/bin/roadie-mcp", "args": [] } }
        }))
        .unwrap();
        // First write creates parent directory cleanly.
        connect_mcp_json(&target, &entry).unwrap();
        let first: Value = serde_json::from_str(&fs::read_to_string(&target).unwrap()).unwrap();
        assert_eq!(first["mcpServers"]["roadie"]["command"], "/bin/roadie-mcp");

        // Second write preserves unrelated servers and writes `.roadie.bak`.
        let original = json!({
            "mcpServers": { "other": { "command": "/bin/other" } },
            "theme": "dark"
        });
        fs::write(&target, serde_json::to_string_pretty(&original).unwrap()).unwrap();
        connect_mcp_json(&target, &entry).unwrap();
        let merged: Value = serde_json::from_str(&fs::read_to_string(&target).unwrap()).unwrap();
        assert_eq!(merged["mcpServers"]["other"]["command"], "/bin/other");
        assert_eq!(merged["mcpServers"]["roadie"]["command"], "/bin/roadie-mcp");
        assert_eq!(merged["theme"], "dark");
        let backup = target.with_file_name("mcp.json.roadie.bak");
        assert!(backup.is_file());
        let saved_backup: Value =
            serde_json::from_str(&fs::read_to_string(backup).unwrap()).unwrap();
        assert!(saved_backup["mcpServers"].get("roadie").is_none());
    }

    #[test]
    fn an_app_is_connected_by_the_name_that_somebody_types() {
        let dir = tempfile::TempDir::new().unwrap();
        let here = |app: &str| dir.path().join(app);
        let all = || {
            let mut all = set_ups(Path::new("/opt/roadie-mcp"));
            for one in &mut all {
                one.file = one.file.take().map(|_| here(one.app).join("mcp.json"));
            }
            all
        };
        for name in ["vscode", "vs-code", " VS Code "] {
            let done = connect_by_name(all(), name).unwrap();
            assert_eq!(done.len(), 1, "{name}: {done:?}");
            assert_eq!(
                (&done[0]["app"], &done[0]["connected"]),
                (&json!("VS Code"), &json!(true))
            );
        }
        assert!(here("VS Code").join("mcp.json").is_file());
        // Of all only those that are on this computer.
        let done = connect_by_name(all(), "all").unwrap();
        let connected = done.iter().filter(|one| one["connected"] == true);
        assert_eq!((done.len(), connected.count()), (4, 1), "{done:?}");

        let refused = connect_by_name(all(), "emacs").unwrap_err();
        assert_eq!(
            refused,
            "Roadie knows no app called emacs. Choose all, claude-desktop, antigravity, cursor or vs-code."
        );
        let refused = connect_by_name(all(), "claude-code").unwrap_err();
        assert_eq!(
            refused,
            "Claude Code is connected with a command of its own, which Roadie shows under Connect an AI app."
        );
    }

    #[test]
    fn the_program_for_ai_apps_can_be_updated_while_one_of_them_runs_it() {
        let b = Bench::new("link-program");
        let folder = b.folder.join("AI apps");
        let original = b.folder.join("new.exe");
        fs::create_dir_all(&folder).unwrap();
        // Stands in for the program: Windows holds on to a program while it runs.
        let stand_in = folder.join(LINK_PROGRAM);
        let mut args = vec![];
        let signal = format!("RoadieTest{}", std::process::id());
        if cfg!(windows) {
            fs::copy(r"C:\Windows\System32\waitfor.exe", &stand_in).unwrap();
            args = vec!["/t", "20", &signal];
        } else {
            fs::write(&stand_in, "#!/bin/sh\nexec sleep 20\n").unwrap();
        }
        make_runnable(&stand_in).unwrap();
        let mut running = std::process::Command::new(&stand_in)
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        for contents in ["second", "third"] {
            fs::write(&original, contents).unwrap();
            put_copy(&original, Path::new(r"C:\Roadie\roadie.exe"), &folder).unwrap();
            let copy = fs::read_to_string(folder.join(LINK_PROGRAM)).unwrap();
            assert_eq!(copy, contents);
        }
        let note = fs::read_to_string(folder.join(crate::host::agent::APP_NOTE)).unwrap();
        assert_eq!(note, r"C:\Roadie\roadie.exe");
        running.kill().unwrap();
        running.wait().unwrap();
    }

    #[test]
    fn nothing_is_put_anywhere_until_the_link_is_switched_on() {
        let mut b = Bench::new("link-off");
        assert!(!b.studio().agents_allowed());
        b.run(3);
        assert_eq!(*b.studio().agents().state(), LinkState::Off);
        assert!(!b.folder.join("AI apps").exists());
        b.studio().allow_agents(true);
        b.until("the link", |s| *s.agents().state() == LinkState::On);
        b.restart();
        assert!(b.studio().agents_allowed(), "remembered");
    }

    /// Call a tool as an AI app and wait for what it is told.
    fn ask(b: &mut Bench, client: &str, tool: &str, args: Value) -> Answer {
        let answer = b.studio().call_as(client, tool, args);
        b.until("the answer", |_| answer.is_finished());
        answer.join().unwrap()
    }

    #[track_caller]
    fn done(b: &mut Bench, tool: &str, args: Value) {
        let told = ask(b, "Claude", tool, args);
        assert!(!told.error, "{tool}: {}", told.text);
    }

    fn tempo(b: &mut Bench) -> f32 {
        b.studio().view().project.tempo
    }

    fn mine(b: &mut Bench) -> Vec<Patch> {
        b.studio().view().my_sounds.clone()
    }

    /// The player keeps the sound on the first track under this name.
    fn keep(b: &mut Bench, name: &str) -> Patch {
        let mut patch = b.studio().view().project.tracks[0].patch.clone();
        (patch.id, patch.name) = (String::new(), name.into());
        b.studio().dispatch(Action::SaveSound { patch });
        mine(b).pop().unwrap()
    }

    /// What AI apps have done, and whether the player can go back.
    fn told(b: &mut Bench) -> Vec<(String, bool)> {
        let studio = b.studio();
        let deeds = studio.agents().deeds().iter();
        deeds
            .map(|d| (d.text.clone(), studio.can_take_back(d)))
            .collect()
    }

    #[test]
    fn an_app_that_was_sent_away_can_neither_read_nor_change_anything() {
        let mut b = Bench::new("sent-away");
        let before = tempo(&mut b);
        b.studio().send_away("Claude");
        for (tool, args) in [
            ("get_studio", json!({})),
            ("read_notes", json!({})),
            ("listen_to_sound", json!({})),
            ("set_tempo", json!({"bpm": 99})),
            ("start_playback", json!({})),
            ("undo", json!({})),
        ] {
            let told = ask(&mut b, "Claude", tool, args);
            assert!(told.error, "{tool}: {}", told.text);
            assert!(told.text.contains("sent you away"), "{}", told.text);
        }
        assert_eq!(tempo(&mut b), before);
        assert_eq!(b.studio().status().state, TransportState::Stopped);
        assert!(told(&mut b).is_empty());
        // Nobody else is meant.
        let other = ask(&mut b, "Codex", "set_tempo", json!({"bpm": 98}));
        assert!(!other.error, "{}", other.text);
        b.studio().let_in_again("Claude");
        done(&mut b, "set_tempo", json!({"bpm": 99}));
        assert_eq!(tempo(&mut b), 99.0);
    }

    #[test]
    fn a_change_on_its_way_comes_too_late_once_its_app_is_sent_away() {
        let mut b = Bench::new("sent-away-late");
        let before = tempo(&mut b);
        let answer = b
            .studio()
            .call_as("Claude", "set_tempo", json!({"bpm": 99}));
        // Until it waits for the next frame.
        std::thread::sleep(Duration::from_millis(60));
        b.studio().send_away("Claude");
        b.until("the answer", |_| answer.is_finished());
        assert!(answer.join().unwrap().error);
        assert_eq!(tempo(&mut b), before);
    }

    #[test]
    fn an_app_stands_there_once_and_stays_there_when_it_is_sent_away() {
        let mut b = Bench::new("sent-away-list");
        for name in ["Claude", "Codex", "Claude"] {
            b.studio().somebody_came(name);
        }
        let here = |b: &mut Bench| -> Vec<(String, bool)> {
            let all = b.studio().agents().here().into_iter();
            all.map(|(name, time)| (name.to_owned(), time.is_some()))
                .collect()
        };
        let row = |name: &str, here| (name.to_owned(), here);
        assert_eq!(here(&mut b), [row("Claude", true), row("Codex", true)]);
        b.studio().send_away("Claude");
        b.studio().send_away("Claude");
        assert_eq!(here(&mut b), [row("Claude", false), row("Codex", true)]);
        // There is a way back also when it has hung up.
        b.studio().agents.visitors.clear();
        assert_eq!(here(&mut b), [row("Claude", false)]);
        b.studio().let_in_again("Claude");
        assert!(here(&mut b).is_empty());
    }

    #[test]
    fn the_player_takes_back_what_an_app_did_to_the_song() {
        let mut b = Bench::new("take-back");
        let before = b.studio().view().project.clone();
        done(&mut b, "set_tempo", json!({"bpm": 97}));
        done(&mut b, "set_tempo", json!({"bpm": 99}));
        let deed = |bpm, can| (format!("Claude set the tempo to {bpm}"), can);
        // One step after the other.
        assert_eq!(told(&mut b), [deed(97, false), deed(99, true)]);
        b.studio().take_back(0);
        assert_eq!(tempo(&mut b), 99.0);
        b.studio().take_back(1);
        assert_eq!(tempo(&mut b), 97.0);
        assert_eq!(told(&mut b), [deed(97, true)]);
        b.studio().take_back(0);
        assert_eq!(b.studio().view().project, before);
        assert!(told(&mut b).is_empty());
        // It is an ordinary Undo.
        b.studio().dispatch(Action::Redo);
        assert_eq!(tempo(&mut b), 97.0);
    }

    #[test]
    fn what_an_app_takes_back_itself_is_no_change_any_more() {
        let mut b = Bench::new("take-back-itself");
        done(&mut b, "set_tempo", json!({"bpm": 97}));
        done(&mut b, "set_tempo", json!({"bpm": 99}));
        done(&mut b, "undo", json!({}));
        assert_eq!(tempo(&mut b), 97.0);
        let left = ("Claude set the tempo to 97".to_owned(), true);
        assert_eq!(told(&mut b), [left]);
        // Neither is playing: it leaves nothing behind.
        done(&mut b, "play_phrase", json!({}));
        done(&mut b, "start_playback", json!({}));
        assert_eq!(told(&mut b).len(), 1);
    }

    #[test]
    fn what_the_player_has_done_since_is_never_taken_back() {
        let mut b = Bench::new("take-back-since");
        done(&mut b, "set_tempo", json!({"bpm": 99}));
        b.studio().dispatch(Action::SetTempo { bpm: 120.0 });
        assert!(!told(&mut b)[0].1);
        b.studio().take_back(0);
        assert_eq!(tempo(&mut b), 120.0);
        // Undo would take away the take instead.
        done(&mut b, "set_tempo", json!({"bpm": 99}));
        assert!(told(&mut b)[1].1);
        b.studio().dispatch(Action::ToggleRecord);
        b.until("the count-in", Studio::is_recording);
        assert!(!told(&mut b)[1].1);
        b.studio().take_back(1);
        assert_eq!(tempo(&mut b), 99.0);
        assert!(b.studio().is_recording());
    }

    #[test]
    fn a_sound_that_an_app_has_deleted_comes_back_as_it_was() {
        let mut b = Bench::new("take-back-deleted");
        let (cellar, attic) = (keep(&mut b, "My cellar"), keep(&mut b, "My attic"));
        for sound in [&cellar, &attic] {
            done(&mut b, "delete_sound", json!({"id": sound.id}));
        }
        assert!(mine(&mut b).is_empty());
        // Undo does not reach them, and what comes after is no obstacle.
        done(&mut b, "set_tempo", json!({"bpm": 99}));
        b.studio().dispatch(Action::SetTempo { bpm: 120.0 });
        let can: Vec<bool> = told(&mut b).iter().map(|d| d.1).collect();
        assert_eq!(can, [true, true, false]);
        while b.studio().take_notice().is_some() {}
        b.studio().take_back(0);
        assert_eq!(mine(&mut b), std::slice::from_ref(&cellar));
        let said = b.studio().take_notice().unwrap();
        assert_eq!(said, "Taken back: Claude deleted My cellar from My sounds.");
        assert_eq!(b.studio().take_notice(), None, "said once");
        b.studio().take_back(0);
        assert_eq!(mine(&mut b), [cellar, attic]);
        assert_eq!(tempo(&mut b), 120.0);
        b.run(2);
        b.restart();
        assert_eq!(mine(&mut b).len(), 2, "and stay");
    }

    #[test]
    fn a_sound_that_an_app_has_renamed_or_replaced_comes_back_as_it_was() {
        let mut b = Bench::new("take-back-replaced");
        let cellar = keep(&mut b, "My cellar");
        let back = |b: &mut Bench| {
            let last = told(b).len() - 1;
            b.studio().take_back(last);
        };
        done(
            &mut b,
            "rename_sound",
            json!({"id": cellar.id, "name": "Low Tide"}),
        );
        assert_eq!(mine(&mut b)[0].name, "Low Tide");
        back(&mut b);
        assert_eq!(mine(&mut b), std::slice::from_ref(&cellar));
        // Only the knobs are different.
        done(&mut b, "set_macro", json!({"macro": "tone", "value": 7}));
        done(&mut b, "save_sound", json!({}));
        assert_eq!(mine(&mut b)[0].id, cellar.id);
        assert_ne!(mine(&mut b)[0].macros, cellar.macros);
        back(&mut b);
        assert_eq!(mine(&mut b), std::slice::from_ref(&cellar));
        // A new one goes again.
        done(&mut b, "save_sound", json!({"name": "Another"}));
        assert_eq!(mine(&mut b).len(), 2);
        back(&mut b);
        assert_eq!(mine(&mut b), [cellar]);
    }

    #[test]
    fn a_deleted_sound_waits_until_there_is_room_for_it() {
        let mut b = Bench::new("take-back-full");
        let cellar = keep(&mut b, "My cellar");
        done(&mut b, "delete_sound", json!({"id": cellar.id}));
        for page in 0..5 {
            let many: Vec<Patch> = (0..100)
                .map(|n| Patch {
                    id: String::new(),
                    name: format!("Sound {page} {n}"),
                    ..cellar.clone()
                })
                .collect();
            let json = json!({ "sounds": many }).to_string();
            b.studio().dispatch(Action::ImportSounds { json });
        }
        while b.studio().take_notice().is_some() {}
        b.studio().take_back(0);
        let said = b.studio().take_notice().unwrap();
        assert!(said.starts_with("My sounds is full"), "{said}");
        assert!(told(&mut b)[0].1, "it can be tried again");
        let id = mine(&mut b)[0].id.clone();
        b.studio().dispatch(Action::DeleteSound { id });
        b.studio().take_back(0);
        assert_eq!(mine(&mut b).last(), Some(&cellar));
    }

    #[test]
    fn what_a_button_can_set_up_comes_first_and_a_terminal_last() {
        let order = |here: &str| -> Vec<&str> {
            let all = set_ups(Path::new("/programs/roadie-mcp"));
            let is_here = |folder: &Path| folder.ends_with(here);
            easiest_first(all, is_here).iter().map(|s| s.app).collect()
        };
        assert_eq!(
            order(".cursor"),
            [
                "Cursor",
                "Claude Desktop",
                "Antigravity",
                "VS Code",
                "Claude Code",
                "Codex (ChatGPT)"
            ]
        );
        let nobody = order("no such folder");
        assert_eq!(nobody[0], "Claude Desktop");
        assert_eq!(nobody[4..], ["Claude Code", "Codex (ChatGPT)"]);
    }
}
