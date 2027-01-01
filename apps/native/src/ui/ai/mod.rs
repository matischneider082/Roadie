//! Roadie, with a local guide and studio tools plus an optional sound designer.
//!
//! | page | |
//! |---|---|
//! | `ask.rs` | the conversation, and the field for the next wish |
//! | `service.rs` | who can answer; the key, address and model of one of them |
//! | `apps.rs` | AI apps that change sounds by themselves |
//!
//! [`Studio::ai`] holds the conversation and the settings, so nothing is lost while the panel is closed. The
//! web app has the same panel; keep their words and their order alike.

mod answer;
mod apps;
#[cfg(test)]
mod apps_tests;
mod ask;
#[cfg(test)]
mod design_tests;
mod head;
pub(super) mod parts;
#[cfg(test)]
mod player_tests;
mod reply;
mod roadie;
mod seen;
mod service;
#[cfg(test)]
mod service_tests;
mod signin;
mod staged;
#[cfg(test)]
mod tests;
mod typing;
mod words;

pub use seen::Staged;
pub use staged::STATES;

use super::{
    frame::{add_track, Pretend},
    keys::close_ask,
    state::UiState,
    AskPage,
};
use crate::{
    files::{AgentMode, AgentPlacement},
    host::agent::PAGE,
    studio::{
        ai::{Designing, Lookup},
        Studio,
    },
    theme,
    ui::widgets::paint::side_panel,
};
use eframe::egui::{pos2, style::ScrollAnimation, vec2, OpenUrl, Rect, Ui};
use head::{Head, HEADER};
use parts::{field_id, scrolls};
use rh_ai::provider::Provider;
use rh_model::Action;
use seen::{look, Deed, Seen};
use typing::{by_finger, Typing};

/// How much of a screen this wide the panel takes.
pub fn width(screen: f32) -> f32 {
    (screen * 0.3).clamp(400.0, 440.0)
}

/// Keep a floating agent panel fully inside `window` with safe minimum/maximum dimensions.
pub fn clamp_agent_rect(rect: Rect, window: Rect) -> Rect {
    let margin = 8.0;
    let max_w = (window.width() - 2.0 * margin).clamp(360.0, 640.0);
    let max_h = (window.height() - 2.0 * margin).clamp(440.0, 900.0);
    let w = rect.width().clamp(360.0, max_w);
    let h = rect.height().clamp(440.0, max_h);
    let x = rect.left().clamp(
        window.left() + margin,
        (window.right() - margin - w).max(window.left() + margin),
    );
    let y = rect.top().clamp(
        window.top() + margin,
        (window.bottom() - margin - h).max(window.top() + margin),
    );
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Return `Some(panel_left)` when a floating agent panel is dropped near the left or right edge.
pub fn detect_dock_snap(rect: Rect, window: Rect) -> Option<bool> {
    const SNAP_PX: f32 = 24.0;
    if rect.left() - window.left() <= SNAP_PX {
        Some(true)
    } else if window.right() - rect.right() <= SNAP_PX {
        Some(false)
    } else {
        None
    }
}

fn place(studio: &mut Studio, agent: AgentPlacement) {
    let mut workspace = studio.workspace();
    workspace.agent = agent;
    studio.place_workspace(workspace);
}

/// A song that was looked for and not found.
struct AskedSong {
    name: String,
    /// The turn that began with it. `None` until the wish is sent.
    since: Option<usize>,
}

/// What the panel remembers between frames, also while it is closed.
pub struct AskPanel {
    local: roadie::Panel,
    /// The wish being typed.
    wish: String,
    /// The song that a wish is about, when the list of songs did not have it.
    song: Option<AskedSong>,
    /// The names of ideas that were kept under the name of a song: turn and number, and the name.
    renamed: Vec<((usize, usize), String)>,
    /// What there is to say about it.
    news: Vec<String>,
    /// Put the cursor into the field of the page.
    wants_cursor: bool,
    typing: Typing,
    /// The details of a problem are shown.
    details: bool,
    /// The player has started over. The studio forgets the conversation with the next wish, not before.
    cleared: bool,
    /// Turns and stage of the conversation in the last frame, and whether it was cleared.
    shown: (usize, u8, bool),
    /// Room for the conversation in the last frame.
    talk_height: f32,
    /// For so many frames the newest turn is brought to the top.
    reveal: u8,
    /// Something in the newest turn had the keys in the last frame.
    had_keys: bool,
    forms: service::Forms,
    /// Give the typed key to Windows after this frame.
    save_key: bool,
    guide: apps::Guide,
    /// Next UI clock timestamp when the running browser bridge should be polled.
    bridge_poll_at: f64,
    /// Where the panel should stand from the next frame on. In this one it has been drawn already, and a second time
    /// would be once too often.
    moves_to: Option<AgentPlacement>,
    /// In the last frame.
    page: Option<AskPage>,
    /// The page from which the player went to the AI apps.
    before_apps: AskPage,
    /// The service that was last ready to be asked. One that is only looked at does not replace it, and a
    /// forgotten key does not look like the very first time.
    in_use: Option<Provider>,
}

impl Default for AskPanel {
    /// Start with an empty conversation panel so no previous wish or key is shown.
    fn default() -> Self {
        Self {
            local: Default::default(),
            wish: String::new(),
            song: None,
            renamed: vec![],
            news: vec![],
            wants_cursor: false,
            typing: Default::default(),
            details: false,
            cleared: false,
            shown: (0, 0, false),
            talk_height: 0.0,
            reveal: 0,
            had_keys: false,
            forms: Default::default(),
            save_key: false,
            guide: Default::default(),
            bridge_poll_at: 0.0,
            moves_to: None,
            page: None,
            before_apps: AskPage::Services,
            in_use: None,
        }
    }
}

impl AskPanel {
    /// Fill `ui` with the panel. `covered` is how much of its lower end lies behind the touch keyboard.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        pretend: &Pretend,
        covered: f32,
    ) {
        let Some(wanted) = state.ask else {
            return;
        };
        if let Some(agent) = self.moves_to.take() {
            ui.ctx().request_repaint();
            return place(studio, agent);
        }
        let staged = pretend.ai.as_deref();
        if staged.is_some() || !theme::motion() {
            // A picture shows where things come to rest, and so does a system without animations.
            ui.style_mut().scroll_animation = ScrollAnimation::none();
        }
        if wanted == AskPage::Roadie {
            self.leave(ui.ctx());
            if let Some(staged) = staged {
                self.local.pretend(studio, &staged.asked);
            }
            for deed in self.local.show(ui, studio, state, covered) {
                self.carry_out(ui, studio, state, deed);
            }
            return;
        }
        if let (Some(name), true) = (
            pretend.knocking().or(studio.agents().waiting()),
            staged.is_none_or(|s| !s.allowed),
        ) {
            self.guide.knocked = Some(name.into());
        }
        if let (Some(staged), None) = (staged, self.page) {
            self.wish = staged.typed.clone();
        }
        self.wants_cursor |= std::mem::take(&mut state.type_wish);
        if self.wants_cursor {
            self.typing.begin();
        }
        if let Some(about) = state.wish.take() {
            self.wish = about.wish;
            let (name, since) = (about.name, None);
            self.song = Some(AskedSong { name, since });
        }
        let escaped = std::mem::take(&mut state.leave_page);
        let leave = escaped
            && !self.typing.takes_escape(ui, field_id("wish"))
            && !self.forms.takes_escape();
        let mut deeds = Vec::new();
        let renamed = std::mem::take(&mut self.renamed);
        let page = look(studio, staged, &renamed, self.cleared, |seen, studio| {
            let page = self.page_for(wanted, seen);
            if seen.ready {
                self.in_use = Some(seen.who.id);
            }
            if leave {
                deeds.push(self.page_behind(page, seen).map_or(Deed::Close, Deed::Go));
            }
            if self.page != Some(page) {
                self.turn_to(ui, page, seen, &mut deeds);
                if let Some(staged) = staged {
                    self.forms.pretend(staged);
                    self.guide.connected = staged.connected;
                }
            }
            self.draw(ui, page, covered, seen, studio, &mut deeds);
            page
        });
        self.renamed = renamed;
        // Where the player really is, so that the arrow leads on from there.
        if state.ask == Some(wanted) {
            state.ask = Some(page);
        }
        if staged.is_none() {
            self.keep_key(ui, studio);
            for deed in deeds {
                self.carry_out(ui, studio, state, deed);
            }
            self.follow_up(studio);
        }
    }

    /// The panel is not shown any more, so nothing may stay of a half-typed key.
    pub fn leave(&mut self, ctx: &eframe::egui::Context) {
        if self.page.take().is_some() {
            self.forms.wipe(ctx);
            self.guide.set_ups.clear();
        }
    }

    /// Nobody can ask before there is somebody to ask.
    fn page_for(&self, page: AskPage, seen: &Seen) -> AskPage {
        match page {
            AskPage::Ask if !seen.ready && self.in_use.is_some() => AskPage::Service,
            AskPage::Ask if !seen.ready => AskPage::Services,
            page => page,
        }
    }

    fn turn_to(&mut self, ui: &Ui, page: AskPage, seen: &Seen, deeds: &mut Vec<Deed>) {
        (self.page, self.had_keys) = (Some(page), false);
        self.forms.wipe(ui.ctx());
        self.guide.set_ups.clear();
        match page {
            AskPage::Service if seen.who.id == Provider::Claude && seen.signed_in.is_none() => {
                deeds.push(Deed::LookForSignIn)
            }
            AskPage::SignIn => {
                deeds.push(Deed::RefreshAccounts);
                deeds.push(Deed::BridgeRefresh);
            }
            AskPage::Models if *seen.models == Lookup::NotYet => deeds.push(Deed::LookForModels),
            _ => {}
        }
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        page: AskPage,
        covered: f32,
        seen: &Seen,
        studio: &Studio,
        deeds: &mut Vec<Deed>,
    ) {
        let panel = ui.max_rect();
        side_panel(ui.painter(), panel);
        let head = Rect::from_min_size(panel.min, vec2(panel.width(), HEADER));
        let title = match page {
            AskPage::Roadie => "Roadie",
            AskPage::Ask => "Sound design",
            AskPage::Services => "Who should answer?",
            AskPage::SignIn => "Sign in",
            AskPage::Service => seen.who.name,
            AskPage::Models => "Choose a model",
            AskPage::Apps => PAGE,
        };
        let behind = self.page_behind(page, seen);
        let shown = Head {
            title,
            back: behind.is_some(),
            on: None,
            mode: studio.workspace().agent.mode,
        };
        let (tapped, _) = shown.show(ui, head);
        deeds.extend(tapped.and_then(|tap| tap.deed(behind)));
        let area = Rect::from_min_max(
            pos2(panel.left(), head.bottom()),
            pos2(panel.right(), panel.bottom() - covered),
        );
        if page == AskPage::Ask {
            return self.ask_page(ui, area, covered, seen, deeds);
        }
        let go_on =
            page == AskPage::Service && seen.ready && !matches!(seen.test, Lookup::Failed(_));
        let (area, foot) =
            area.split_top_bottom_at_y(area.bottom() - if go_on { 80.0 } else { 0.0 });
        if go_on {
            self.service_footer(ui, foot, deeds);
        }
        let tag = (page as u8, seen.who.name);
        scrolls(ui, area, tag, [4, 24], |ui| match page {
            AskPage::Ask | AskPage::Roadie => {}
            AskPage::Services => self.services_page(ui, seen, deeds),
            AskPage::SignIn => self.signin_page(ui, seen, deeds),
            AskPage::Service => self.service_page(ui, seen, deeds),
            AskPage::Models => self.models_page(ui, seen, deeds),
            AskPage::Apps => self.apps_page(ui, seen, studio, deeds),
        });
    }

    // ------------------------------------------------------------ what the player did

    /// Apply the player's choices in order so a retry uses the newly chosen sound count.
    fn carry_out(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState, deed: Deed) {
        match deed {
            Deed::Go(page) => {
                if page == AskPage::Roadie {
                    studio.ai_cancel();
                }
                if page == AskPage::Apps {
                    self.before_apps = self.page.unwrap_or(AskPage::Services);
                }
                if page == AskPage::Services {
                    self.only_looked(studio);
                }
                state.ask = Some(page);
            }
            Deed::Close => {
                self.only_looked(studio);
                close_ask(studio, state);
            }
            Deed::Place(agent) => {
                // A panel that floats is drawn after the one beside the view, which is this one.
                if studio.workspace().agent.mode == AgentMode::Docked {
                    self.moves_to = Some(agent);
                    ui.ctx().request_repaint();
                } else {
                    place(studio, agent);
                }
            }
            Deed::Design(words) => {
                if let Some(words) = words {
                    self.wish = words;
                }
                (state.ask, state.type_wish) = (Some(AskPage::Ask), true);
            }
            Deed::Ideas(count) => studio.set_ai_ideas(count),
            Deed::Ask(wish) => {
                self.details = false;
                if studio.view().armed.is_some() && std::mem::take(&mut self.cleared) {
                    studio.ai_start_over();
                    self.renamed.clear();
                    self.song.take_if(|s| s.since.is_some());
                }
                if self.wish.trim() == wish {
                    self.wish.clear();
                }
                studio.stop_demo();
                studio.ai_ask(&wish, studio.ai_ideas());
                let state = studio.ai().state();
                if matches!(state, Designing::Thinking { .. } | Designing::Failed { .. }) {
                    self.note_song(&wish, studio.ai().turns().len());
                } else {
                    // It was not sent, for example because there is no track. The notice says why.
                    self.wish = wish;
                }
            }
            Deed::Cancel => {
                if let Designing::Thinking { wish, .. } = studio.ai().state() {
                    self.keep_wish(wish);
                }
                studio.ai_cancel();
                self.wants_cursor = !by_finger(ui);
            }
            Deed::Try(turn, idea) => {
                studio.stop_demo();
                studio.ai_preview(turn, idea);
            }
            Deed::Hear(turn, idea) => {
                if studio.ai().trying() != Some((turn, idea)) {
                    studio.ai_preview(turn, idea);
                }
                studio.play_demo();
            }
            Deed::Hush => studio.stop_demo(),
            Deed::Keep(turn, idea) => self.keep(studio, turn, idea),
            Deed::Back => {
                studio.stop_demo();
                studio.ai_back();
            }
            Deed::AddTrack => {
                let track = add_track(studio);
                studio.dispatch(track);
            }
            Deed::StartOver => {
                studio.stop_demo();
                self.cleared = true;
            }
            Deed::BringBack => self.cleared = false,
            Deed::Choose(provider) => studio.ai_choose(provider),
            Deed::LookForSignIn => studio.ai_look_for_sign_in(),
            Deed::Model(model) => studio.ai_set_model(&model),
            Deed::Address(address) => studio.ai_set_address(&address),
            Deed::SignIn(on) => studio.ai_use_sign_in(on),
            Deed::ForgetKey => {
                let provider = studio.ai_service().provider;
                studio.ai_forget_key(provider);
            }
            Deed::Test => studio.ai_test(),
            Deed::LookForModels => studio.ai_load_models(),
            Deed::Allow(on) => studio.allow_agents(on),
            Deed::SendAway(name) => studio.send_away(&name),
            Deed::LetInAgain(name) => studio.let_in_again(&name),
            Deed::TakeBack(place) => studio.take_back(place),
            Deed::RefreshAccounts => studio.ai_refresh_accounts(),
            Deed::StartSubSignIn(provider) => studio.ai_start_subscription_signin(provider),
            Deed::CancelSubSignIn(provider) => studio.ai_cancel_subscription_signin(provider),
            Deed::SubSignOut(provider) => studio.ai_signout_subscription(provider),
            Deed::UseSubscription(choice) => {
                studio.ai_use_subscription(choice.map(|(provider, model)| {
                    crate::host::signin::SubscriptionChoice { provider, model }
                }));
            }
            Deed::SubModel(model) => studio.ai_set_subscription_model(&model),
            Deed::BridgeToggle(on) => studio.ai_set_signin_bridge(on),
            Deed::BridgeRefresh => studio.ai_bridge_refresh(),
            Deed::BridgeDecide {
                pair_id,
                approve,
                remember,
            } => studio.ai_bridge_decide(pair_id, approve, remember),
            Deed::BridgeRevoke(origin) => studio.ai_bridge_revoke(origin),
            Deed::ConnectMcp(file, entry) => {
                let done = crate::studio::agents::connect_mcp_json(&file, &entry);
                if let Err(why) = &done {
                    eprintln!("the settings of an AI app could not be changed: {why}");
                }
                self.guide.connected = Some(done.is_ok());
            }
            Deed::Page(address) => ui.ctx().open_url(OpenUrl::new_tab(address)),
            Deed::ShowFile(file) => studio.show_in_folder(&file),
        }
    }

    /// What was asked waits in the field again, unless something else has been typed there meanwhile.
    fn keep_wish(&mut self, wish: &str) {
        if self.wish.trim().is_empty() {
            self.wish = wish.into();
        }
    }

    /// A wish goes out as this turn. One without the song's name in it is about something else.
    fn note_song(&mut self, wish: &str, turn: usize) {
        if let Some(song) = self.song.as_mut().filter(|s| s.since.is_none()) {
            let about = wish.to_lowercase().contains(&song.name.to_lowercase());
            song.since = about.then_some(turn);
        }
    }

    /// Keep an idea. One that came of a song that is not in the list takes the name of the song.
    fn keep(&mut self, studio: &mut Studio, turn: usize, idea: usize) {
        let ids = |studio: &Studio| -> Vec<String> {
            let mine = &studio.view().my_sounds;
            mine.iter().map(|s| s.id.clone()).collect()
        };
        let before = ids(studio);
        studio.ai_keep(turn, idea);
        let song = self.song.as_ref();
        let song = song.filter(|s| s.since.is_some_and(|since| turn >= since));
        let Some(name) = song.map(|s| s.name.clone()) else {
            return;
        };
        // Nothing is new when My sounds is full.
        let Some(id) = ids(studio).into_iter().find(|id| !before.contains(id)) else {
            return;
        };
        let called = |studio: &Studio| {
            let mut mine = studio.view().my_sounds.iter();
            mine.find(|s| s.id == id).map(|s| s.name.clone())
        };
        let old = called(studio).unwrap_or_default();
        studio.dispatch(Action::RenameSound {
            id: id.clone(),
            name,
        });
        let new = called(studio).unwrap_or_default();
        while let Some(notice) = studio.take_notice() {
            self.news.push(notice.replace(&old, &new));
        }
        self.renamed.push(((turn, idea), new));
    }

    /// What to say to the player since last time.
    pub fn take_news(&mut self) -> Vec<String> {
        std::mem::take(&mut self.news)
    }

    /// Where the arrow at the top left leads.
    fn page_behind(&self, page: AskPage, seen: &Seen) -> Option<AskPage> {
        match page {
            AskPage::Roadie => None,
            AskPage::Ask => Some(AskPage::Roadie),
            AskPage::Services => Some(if seen.ready {
                AskPage::Ask
            } else {
                AskPage::Roadie
            }),
            AskPage::Service | AskPage::SignIn => Some(AskPage::Services),
            AskPage::Models => Some(AskPage::Service),
            AskPage::Apps => Some(self.before_apps),
        }
    }

    /// A service that was looked at but not set up leaves the one in use that works.
    fn only_looked(&self, studio: &mut Studio) {
        if let Some(works) = self.in_use {
            if !studio.ai_is_set_up() {
                studio.ai_choose(works);
            }
        }
    }

    /// Hand the key to Windows and forget it. When that worked, see at once whether it is accepted.
    fn keep_key(&mut self, ui: &Ui, studio: &mut Studio) {
        if !std::mem::take(&mut self.save_key) {
            return;
        }
        let provider = studio.ai_service().provider;
        let result = self.forms.hand_over(|key| studio.ai_set_key(provider, key));
        if result {
            self.forms.wipe(ui.ctx());
            studio.ai_test();
        }
    }

    /// On this computer there is no usual model, so take the first one there is.
    fn follow_up(&self, studio: &mut Studio) {
        if self.page != Some(AskPage::Service) || !studio.ai_service().model.is_empty() {
            return;
        }
        let first = match (studio.ai().test(), studio.ai().models()) {
            (Lookup::Done(_), Lookup::NotYet) => return studio.ai_load_models(),
            (_, Lookup::Done(found)) => found.first().map(|m| m.id.clone()),
            _ => None,
        };
        if let Some(model) = first {
            studio.ai_set_model(&model);
        }
    }
}

#[cfg(test)]
impl AskPanel {
    fn holds_a_key(&self) -> bool {
        self.forms.holds_a_key()
    }
    fn forms_say(&self, words: &str) -> bool {
        self.forms.say(words)
    }
}
