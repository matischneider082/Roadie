//! "Session", at the right of any view: people join the open song from their browsers.
//!
//! | | |
//! |---|---|
//! | `invite.rs` | before a session: two ways to invite; during one: a link as a code to scan |
//! | `missing.rs` | the way to Cloudflare's program, where Roadie does not fetch it |
//! | `people.rs` | who is here, who waits, and what they may do |
//! | `settings.rs` | the rules for everybody |
//! | `door.rs` | "Ana wants to join", above every view |
//! | `news.rs` | who came and went, and what guests did to the song |
//! | `words.rs` | names for rights, connections and ways of hearing each other |
//!
//! [`Studio::jam`] knows everything that is shown here, so the panel can be closed at any time. The pages look
//! at [`Seen`] and hand back [`Deed`]s, which are carried out once everything is drawn.

mod door;
#[cfg(test)]
mod in_sight;
mod invite;
mod missing;
mod news;
mod people;
mod seen;
mod settings;
mod staged;
#[cfg(test)]
mod tests;
pub mod words;

pub use door::{Answer, Door};
pub use news::News;
pub use people::Dot;
pub use staged::{guests as pretend_guests, pretend, pretend_knock, STATES};

use super::{
    state::UiState,
    widgets::{
        confirm, icon_button, line,
        paint::{fade_scrolled, side_cross, side_margin, side_panel},
        places, Button, Icon,
    },
};
use crate::{
    studio::{
        jam::{Invitation, LinkKind, LinkState, Rights},
        Studio,
    },
    theme::{self, size},
};
use eframe::egui::{pos2, vec2, Align2, Frame, Margin, Rect, ScrollArea, Ui, UiBuilder};
use news::{Happened, Past};
use rh_jam::PlayerId;
use seen::{look, Deed, Seen};

const HEADER: f32 = 72.0;
/// Below a page.
const BOTTOM: f32 = 16.0;

/// What the panel shows during a session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    People,
    Link(LinkKind),
    Settings,
}

const TABS: [(Tab, &str); 4] = [
    (Tab::People, "People"),
    (Tab::Link(LinkKind::SameWifi), "Same Wi-Fi"),
    (Tab::Link(LinkKind::Anywhere), "Anywhere"),
    (Tab::Settings, "Settings"),
];

/// What the panel remembers between frames, also while it is closed.
#[derive(Default)]
pub struct SessionPanel {
    pub tab: Tab,
    /// When a link was copied, to say so for a moment.
    copied: Option<f64>,
    /// When each link opened, on the clock of the interface.
    opened: [Option<f64>; 2],
    /// Show and copy links with `&mode=controller` for companion pedalboard pairing. The next link is for somebody who
    /// plays along again, so this goes off with the page, the panel, and a controller that has come in.
    controller_link: bool,
    controllers: usize,
    /// Cached controller QR code derived from the base invitation address.
    controller_qr: Option<(String, Invitation)>,
    /// The host's name while it is typed.
    name: Option<String>,
    /// How much the touch keyboard covered in the last frame, and for how many more frames the field that is
    /// typed into is brought back into sight.
    covered: f32,
    reveal: u8,
    /// The menu of a person, and what it hangs on.
    menu: Option<(PlayerId, Rect)>,
    /// "End session" or "Close this link" was tapped while people are here.
    ending: bool,
    closing: bool,
    /// The whole of what there is to know about Cloudflare is open.
    more: bool,
    /// Cloudflare's program has been asked for, so the next step is another try.
    downloaded: bool,
    /// Who waits, and since when nobody else has.
    listed: (Vec<u64>, f64),
    past: Past,
    /// In pictures there is nobody to do anything.
    pretended: Vec<Happened>,
    /// In the last frame.
    was: Was,
    /// Everything that was done, for tests: a pretended session does not answer.
    #[cfg(test)]
    deeds: Vec<Deed>,
}

/// To notice that something has begun.
#[derive(Clone, Copy, Default, PartialEq)]
struct Was {
    open: bool,
    live: bool,
}

impl SessionPanel {
    /// Fill `ui` with the panel. `covered` is how much of its lower end lies behind the touch keyboard.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        links: Option<&[LinkState; 2]>,
        covered: f32,
    ) {
        let mut deeds = Vec::new();
        if self.covered != covered {
            // More than once, as egui may throw a frame away and draw it again.
            (self.covered, self.reveal) = (covered, 3);
        }
        self.reveal = self.reveal.saturating_sub(1);
        if let Some(past) = news::past(ui.ctx()) {
            self.past = past;
        }
        look(studio, links, |seen| {
            self.keep_up(seen);
            self.watch(ui.input(|i| i.time), seen);
            self.draw(ui, seen, covered, &mut deeds);
        });
        for deed in deeds {
            self.carry_out(studio, state, deed);
        }
    }

    /// The panel is not shown any more.
    pub fn leave(&mut self) {
        self.was.open = false;
        (self.menu, self.copied) = (None, None);
        (self.ending, self.closing, self.more) = (false, false, false);
        self.controller_link = false;
    }

    /// Whether those who wait are listed on the page that is open, so that the notice can rest.
    pub fn lists_waiting(&self) -> bool {
        self.was.open && self.was.live && self.tab == Tab::People
    }

    /// Turn to the page that matters when the panel opens and when a session begins.
    fn keep_up(&mut self, seen: &Seen) {
        let now = Was {
            open: true,
            live: seen.live,
        };
        if now == self.was {
            return;
        }
        let begins = seen.live && !self.was.live;
        let opens = !self.was.open;
        self.was = now;
        let somebody = !seen.players.is_empty() || !seen.waiting.is_empty();
        if begins || opens {
            self.tab = match open_link(seen) {
                Some(kind) if !somebody => Tab::Link(kind),
                _ => Tab::People,
            };
        }
    }

    /// What changes by itself while the panel is open.
    fn watch(&mut self, time: f64, seen: &Seen) {
        for kind in invite::KINDS {
            let opened = &mut self.opened[kind as usize];
            *opened = match seen.link(kind) {
                LinkState::On(_) => opened.or(Some(time)),
                _ => None,
            };
        }
        let controllers = seen.players.iter().filter(|p| p.rights == Rights::Control);
        let now = controllers.count();
        if now > std::mem::replace(&mut self.controllers, now) {
            self.controller_link = false;
        }
    }

    /// Stay on this page although the panel opens or a session begins, for pictures.
    fn stay(&mut self, tab: Tab) {
        self.tab = tab;
        (self.was.open, self.was.live) = (true, true);
    }

    fn draw(&mut self, ui: &mut Ui, seen: &Seen, covered: f32, deeds: &mut Vec<Deed>) {
        let panel = ui.max_rect();
        let painter = ui.painter();
        side_panel(painter, panel);
        let head = Rect::from_min_size(panel.min, vec2(panel.width(), HEADER));
        header(ui, head, deeds);
        let mut area = Rect::from_min_max(
            pos2(panel.left(), head.bottom()),
            pos2(panel.right(), panel.bottom() - covered),
        );
        if !seen.live {
            return page(ui, area, "ways", |ui, room| match open_link(seen) {
                Some(kind) => self.link(ui, room, seen, kind, deeds),
                None => self.ways(ui, seen, deeds),
            });
        }
        let row = Rect::from_min_size(
            pos2(area.left() + side_margin(ui), area.top()),
            vec2(area.width() - 2.0 * side_margin(ui), 50.0),
        );
        let labels = TABS.map(|(_, label)| label);
        let on = TABS.iter().position(|(tab, _)| *tab == self.tab);
        if let Some(i) = places(ui, row, "session", &labels, on) {
            (self.tab, self.copied) = (TABS[i].0, None);
            self.controller_link = false;
        }
        area.min.y = row.bottom() + 6.0;
        let footer = if area.height() < 480.0 { 68.0 } else { 84.0 };
        let (area, foot) = area.split_top_bottom_at_y(area.bottom() - footer);
        self.footer(ui, foot, seen, deeds);
        page(ui, area, format!("{:?}", self.tab), |ui, room| {
            match self.tab {
                Tab::People => self.people(ui, seen, deeds),
                Tab::Link(kind) => self.link(ui, room, seen, kind, deeds),
                Tab::Settings => settings::page(ui, seen, deeds),
            }
        });
    }

    /// The end of the session. What it means is said by the question that follows.
    fn footer(&mut self, ui: &mut Ui, area: Rect, seen: &Seen, deeds: &mut Vec<Deed>) {
        let inside = area.shrink2(vec2(side_margin(ui), 0.0));
        let button = Button::new("End session");
        let size = vec2(button.size(ui).x, 52.0);
        let at = Rect::from_center_size(
            pos2(
                inside.right() + Button::AIR - size.x / 2.0,
                inside.center().y,
            ),
            size,
        );
        if button.at(ui, at).clicked() {
            if seen.players.is_empty() {
                deeds.push(Deed::End);
            } else {
                self.ending = true;
            }
        }
        if self.ending {
            let body = "Everybody is sent home and the links stop working. What they played stays in your song.";
            let answer = confirm(
                ui.ctx(),
                "End the session?",
                body,
                "End session",
                "Keep playing",
            );
            if let Some(yes) = answer {
                self.ending = false;
                if yes {
                    deeds.push(Deed::End);
                }
            }
        }
    }

    fn carry_out(&mut self, studio: &mut Studio, state: &mut UiState, deed: Deed) {
        #[cfg(test)]
        self.deeds.push(deed.clone());
        match deed {
            Deed::Close => state.session = false,
            Deed::Open(kind) => {
                // It may still have the cursor, and guests are told it from the start.
                if let Some(name) = self.name.take() {
                    studio.set_host_name(&name);
                }
                studio.start_session(kind);
            }
            Deed::Agree => studio.agree_to_anywhere(),
            Deed::Stop(kind) => studio.stop_link(kind),
            Deed::Help(kind) => studio.help_with_link(kind),
            Deed::Name(name) => studio.set_host_name(&name),
            Deed::LetIn(knock) => studio.let_in(knock),
            Deed::TurnAway(knock) => studio.turn_away(knock),
            Deed::May(player, rights) => studio.set_player_rights(player, rights),
            Deed::Mute(player, muted) => studio.mute_player(player, muted),
            Deed::Remove(player) => studio.remove_player(player),
            Deed::EveryoneStarts(on) => studio.let_everyone_start(on),
            Deed::Timing(timing) => studio.set_jam_timing(timing),
            Deed::NewcomersMay(rights) => studio.set_newcomers_may(rights),
            Deed::End => studio.end_session(),
        }
    }
}

/// The link that is open, or was to be.
fn open_link(seen: &Seen) -> Option<LinkKind> {
    let on = |kind: &LinkKind| *seen.link(*kind) != LinkState::Off;
    invite::KINDS.into_iter().find(on)
}

fn header(ui: &Ui, rect: Rect, deeds: &mut Vec<Deed>) {
    let y = rect.center().y;
    let close = side_cross(ui, rect);
    let button = icon_button(Icon::Close, "Close");
    if button.at(ui, close).clicked() {
        deeds.push(Deed::Close);
    }
    let left = rect.left() + side_margin(ui);
    line(
        ui.painter(),
        pos2(left, y),
        Align2::LEFT_CENTER,
        "Session",
        &theme::medium(size::HEADING),
        theme::IVORY,
        close.left() - left - size::GAP,
    );
}

/// A page that scrolls when it has to. `add` also gets the height that can be seen at once.
fn page(
    ui: &mut Ui,
    area: Rect,
    tag: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui, f32),
) {
    const TOP: f32 = 8.0;
    let mut part = ui.new_child(UiBuilder::new().max_rect(area).id_salt("page"));
    part.set_clip_rect(area.intersect(ui.clip_rect()));
    let out = ScrollArea::vertical()
        .id_salt(tag)
        .auto_shrink(false)
        .show(&mut part, |ui| {
            let side = side_margin(ui);
            let margin = Margin {
                left: side as i8,
                right: side as i8,
                top: TOP as i8,
                bottom: BOTTOM as i8,
            };
            Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_width(area.width() - 2.0 * side_margin(ui));
                add(ui, area.height() - TOP - BOTTOM);
            });
        });
    fade_scrolled(ui.painter(), &out);
}
