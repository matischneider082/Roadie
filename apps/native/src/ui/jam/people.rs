//! Who is here and who waits at the door: what they play, how well they are connected, and what they may do.

use super::{
    invite::{unreached, KINDS},
    seen::{Deed, Seen},
    words::{doing, lateness, quality, slowness, PERSON_RIGHTS},
    Door, SessionPanel, Tab,
};
use crate::{
    studio::jam::{Knock, LinkQuality, LinkState, Player},
    theme::{self, size},
    ui::{
        ai::parts::{hint, paragraph, say, title, TALK},
        songs::ago,
        widgets::{
            focus_ring, line, line_width, menu,
            paint::{divider, initial, touched},
            square, Button, Choice, Icon, Item,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Sense, Stroke, Ui,
    WidgetInfo,
};

/// The host's own colour on everybody's screen, the first of those in `rh_jam`.
const HOST: Color32 = Color32::from_rgb(0xf3, 0xe3, 0xc3);

/// The colour of a guest, the same on every screen. Softer than those of the strings.
pub fn ink(player: &Player) -> Color32 {
    let [r, g, b] = player.colour;
    Color32::from_rgb(r, g, b)
}

/// The mark of a guest beside their name: filled while they are here, a ring while they are away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    ink: Color32,
    here: bool,
}

impl Dot {
    pub fn of(player: &Player) -> Self {
        Self {
            ink: ink(player),
            here: player.quality != LinkQuality::Away,
        }
    }

    /// The first letter of their name in a ring of their colour. Whoever is away has a fainter one.
    pub fn ring(self, painter: &Painter, at: Pos2, radius: f32, name: &str) {
        let ink = if self.here {
            self.ink
        } else {
            theme::mix(self.ink, theme::GROUND, 0.55)
        };
        initial(painter, at, radius, name, ink);
    }

    pub fn paint(self, painter: &Painter, at: Pos2, radius: f32) {
        if self.here {
            painter.circle_filled(at, radius, self.ink);
        } else {
            painter.circle_stroke(at, radius - 1.0, Stroke::new(2.0, self.ink));
        }
    }
}

const ROW: f32 = 68.0;
/// From the left edge to the names.
const INDENT: f32 = 44.0;

impl SessionPanel {
    pub(super) fn people(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        for (i, knock) in seen.waiting.iter().enumerate() {
            waits(ui, knock, i == 0, seen.is_full(), deeds);
        }
        self.whole_band(ui, seen, deeds);
        if seen.is_full() {
            ui.add_space(10.0);
            let words = if seen.waiting.is_empty() {
                "All eight places are taken."
            } else {
                "All eight places are taken. Remove somebody to let others in."
            };
            hint(ui, words);
            ui.add_space(10.0);
        }
        let host = Line {
            dot: Dot {
                ink: HOST,
                here: true,
            },
            name: "You",
            doing: seen.sound,
            word: ("", theme::QUIET),
            below: "",
            quiet: false,
        };
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), ROW));
        host.paint(ui, row, row.right());
        for player in seen.players {
            self.person(ui, player, deeds);
        }
        if seen.players.is_empty() {
            self.nobody(ui, seen);
        }
        let deeds = || self.past.deeds.iter().chain(&self.pretended);
        if deeds().next().is_some() {
            // The minutes go on.
            ui.ctx().request_repaint_after_secs(20.0);
            ui.add_space(18.0);
            title(ui, "What they did");
            ui.add_space(4.0);
            for deed in deeds() {
                let when = ago(deed.at.elapsed());
                hint(ui, &format!("{}. {when}.", deed.text));
            }
            ui.add_space(8.0);
            hint(ui, "Undo takes back their steps as well.");
        }
    }

    /// More than two who want to play are let in together, with all their names above the button. Whoever wants to be a
    /// controller is answered alone.
    fn whole_band(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        let time = ui.input(|i| i.time);
        let ids = || seen.waiting.iter().map(|k| k.id);
        if !ids().eq(self.listed.0.iter().copied()) {
            self.listed = (ids().collect(), time);
        }
        let band = seen.waiting.iter().filter(|k| !k.controller);
        let band: Vec<u64> = band.map(|k| k.id).collect();
        if band.len() < 3 || seen.players.len() + band.len() >= rh_jam::MAX_PLAYERS {
            return;
        }
        // Somebody has only just appeared among them, and is let in by nobody who has not seen it.
        let wait = self.listed.1 + Door::LATCH - time;
        if wait > 0.0 {
            ui.ctx().request_repaint_after_secs(wait as f32 + 0.01);
        }
        ui.add_space(14.0);
        let label = format!("Let all {} in", band.len());
        let all = Button::new(&label).tag("all").second().enabled(wait <= 0.0);
        if all.show(ui).clicked() {
            deeds.extend(band.into_iter().map(Deed::LetIn));
        }
        ui.add_space(8.0);
    }

    fn nobody(&mut self, ui: &mut Ui, seen: &Seen) {
        ui.add_space(18.0);
        let words = if seen.waiting.is_empty() {
            "Nobody else is here yet. Whoever opens the link appears here, and you let them in."
        } else if seen.waiting.iter().all(|k| k.controller) {
            "Let them in to control your pedalboard, sounds and transport."
        } else {
            "Let them in, and they get a track of their own."
        };
        say(ui, words, theme::text(TALK), theme::IVORY);
        let open = |k: &_| matches!(seen.link(*k), LinkState::On(_));
        if let (Some(kind), true) = (KINDS.into_iter().find(open), seen.waiting.is_empty()) {
            if self.nobody_comes(ui, kind) {
                ui.add_space(12.0);
                say(ui, unreached(kind), theme::text(size::DENSE), theme::IVORY);
            }
            ui.add_space(18.0);
            if Button::new("Show the link").answer().show(ui).clicked() {
                self.tab = Tab::Link(kind);
            }
        }
    }

    /// Somebody who is in. The whole row opens the menu.
    fn person(&mut self, ui: &mut Ui, player: &Player, deeds: &mut Vec<Deed>) {
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), ROW));
        let id = ui.unique_id().with(("person", player.id));
        let response = ui.interact(row, id, Sense::click());
        response.widget_info(|| {
            let words = format!("{}, {}", player.name, quality(player.quality));
            WidgetInfo::labeled(Role::Button, true, words)
        });
        let wide = row.expand2(vec2(14.0, 0.0));
        touched(ui, wide, &response);
        if response.has_focus() {
            focus_ring(ui, wide);
        }
        let more = Rect::from_center_size(
            pos2(row.right() - 8.0, row.center().y),
            vec2(size::TOUCH, size::TOUCH),
        );
        // A sign that the row has a menu. It is no stop of its own for the keys, which are on the row already.
        let sign = ui.interact(more, id.with("more"), Sense::CLICK);
        sign.widget_info(|| {
            let words = format!("What {} may do", player.name);
            WidgetInfo::labeled(Role::Button, true, words)
        });
        touched(ui, more, &sign);
        Icon::More.paint(ui.painter(), square(more.center(), 24.0), theme::IVORY);
        if response.clicked() || sign.clicked() {
            self.menu = Some((player.id, more));
        }
        let away = player.quality == LinkQuality::Away;
        let ink = match quality(player.quality) {
            "Slow" => theme::IVORY,
            _ => theme::QUIET,
        };
        Line {
            dot: Dot::of(player),
            name: &player.name,
            doing: &doing(player),
            word: (quality(player.quality), ink),
            below: lateness(player),
            quiet: away || player.muted,
        }
        .paint(ui, row, more.left() - 2.0);
        if let Some(words) = slowness(player) {
            let width = ui.available_width() - INDENT;
            let font = theme::text(size::SMALL);
            let words = paragraph(ui, &words, font, theme::CHOICE, width);
            let (_, place) = ui.allocate_space(vec2(row.width(), words.size().y + 10.0));
            let corner = place.min + vec2(INDENT, 0.0);
            ui.painter().galley(corner, words, theme::CHOICE);
        }
        if self.menu.is_some_and(|(id, _)| id == player.id) {
            self.rights(ui, player, more, deeds);
        }
    }

    fn rights(&mut self, ui: &Ui, player: &Player, anchor: Rect, deeds: &mut Vec<Deed>) {
        let mut items: Vec<Item> = PERSON_RIGHTS
            .iter()
            .map(|(rights, name, about)| {
                Item::new(name)
                    .detail(about)
                    .checked(player.rights == *rights)
            })
            .collect();
        let mute = items.len();
        items.push(if player.muted {
            Item::new("Unmute").detail("Everybody hears them again")
        } else {
            Item::new("Mute").detail("Nobody hears them, and they can change nothing")
        });
        let remove = items.len();
        // It ends the song for them, so it does not stand among the rest.
        let remove_them = Item::new("Remove").group("Out of the session");
        items.push(
            remove_them.detail("They go. On Same Wi-Fi they can ask again after ten minutes"),
        );
        let anchor = beside(ui, anchor, &items);
        let deed = match menu(ui.ctx(), ("person", player.id), anchor, &items) {
            Choice::Open => return,
            Choice::Closed => None,
            Choice::Picked(i) if i == mute => Some(Deed::Mute(player.id, !player.muted)),
            Choice::Picked(i) if i == remove => Some(Deed::Remove(player.id)),
            Choice::Picked(i) => PERSON_RIGHTS.get(i).map(|r| Deed::May(player.id, r.0)),
        };
        deeds.extend(deed);
        self.menu = None;
    }
}

/// What a menu hangs on: the button, or in a low window a place left of the panel, so that the menu does not
/// cover the person it is about.
fn beside(ui: &Ui, button: Rect, items: &[Item]) -> Rect {
    /// As a menu is drawn in `widgets`: its lines, and what is around their words.
    const LINE: f32 = 60.0;
    const GROUP: f32 = 40.0;
    const AROUND: f32 = 30.0 + 18.0 + 12.0;
    const AIR: f32 = 8.0;
    let screen = ui.ctx().content_rect().shrink(AIR);
    let groups = items.iter().filter(|i| !i.group.is_empty()).count();
    let tall = items.len() as f32 * LINE + groups as f32 * GROUP + 16.0;
    if button.bottom() + AIR + tall <= screen.bottom() {
        return button;
    }
    let (font, small) = (theme::label(size::LABEL), theme::text(size::SMALL));
    let width = |i: &Item| {
        let label = line_width(ui.painter(), i.label, &font);
        label.max(line_width(ui.painter(), i.detail, &small))
    };
    let wide = items.iter().map(width).fold(0.0, f32::max) + AROUND;
    let top = (button.center().y - tall / 2.0).clamp(screen.top(), screen.bottom() - tall);
    let corner = pos2(ui.clip_rect().left() - AIR - wide, top - AIR);
    Rect::from_min_size(corner - vec2(0.0, 1.0), vec2(1.0, 1.0))
}

/// Somebody at the door. The one who has waited longest is the `first`. A long name takes the whole width, with the
/// answers under it.
fn waits(ui: &mut Ui, knock: &Knock, first: bool, full: bool, deeds: &mut Vec<Deed>) {
    let says = format!("Let {} in", knock.name);
    let yes = Button::new("Let in").tag(knock.id).says(&says);
    let yes = yes.enabled(!full);
    let yes = if first && !full {
        yes.answer()
    } else {
        yes.second()
    };
    let not = format!("Not now, {}", knock.name);
    let no = Button::new("Not now").tag(knock.id).says(&not);
    let no = no.ink(theme::QUIET);
    let width = ui.available_width();
    let answers = yes.size(ui).x + no.size(ui).x;
    let name = line_width(ui.painter(), &knock.name, &theme::medium(size::VIEW));
    let below = INDENT + name + 8.0 > width - answers;
    let (_, whole) = ui.allocate_space(vec2(width, if below { ROW + 50.0 } else { ROW }));
    let row = whole.with_max_y(whole.top() + ROW);
    let y = if below {
        whole.bottom() - size::TOUCH / 2.0 - 10.0
    } else {
        row.center().y
    };
    let ring = pos2(row.left() + 14.0, row.center().y);
    initial(ui.painter(), ring, 14.0, &knock.name, theme::QUIET);
    let at = |right: f32, wide: f32| {
        Rect::from_center_size(pos2(right - wide / 2.0, y), vec2(wide, size::TOUCH))
    };
    let place = at(row.right(), yes.size(ui).x);
    if yes.at(ui, place).clicked() {
        deeds.push(Deed::LetIn(knock.id));
    }
    let place = at(place.left(), no.size(ui).x);
    if no.at(ui, place).clicked() {
        deeds.push(Deed::TurnAway(knock.id));
    }
    let left = row.left() + INDENT;
    let right = if below { row.right() } else { place.left() };
    let ask = if knock.controller {
        "wants to connect as a controller"
    } else {
        "wants to join"
    };
    let words = [knock.name.as_str(), ask];
    two_lines(ui, left, row, right, words, false);
    divider(ui.painter(), whole.x_range(), whole.bottom());
}

/// A row about somebody.
struct Line<'a> {
    dot: Dot,
    name: &'a str,
    doing: &'a str,
    /// At the end, in this colour, and what is written under it.
    word: (&'a str, Color32),
    below: &'a str,
    /// They are not heard at the moment.
    quiet: bool,
}

impl Line<'_> {
    fn paint(&self, ui: &Ui, row: Rect, right: f32) {
        let painter = ui.painter();
        let y = row.center().y;
        self.dot
            .ring(painter, pos2(row.left() + 14.0, y), 14.0, self.name);
        let (word, ink) = self.word;
        let (font, small) = (theme::text(size::LABEL), theme::text(size::SMALL));
        let wide = line_width(painter, word, &font).max(line_width(painter, self.below, &small));
        let up = if self.below.is_empty() { 0.0 } else { 11.0 };
        let end = Align2::RIGHT_CENTER;
        line(
            painter,
            pos2(right, y - up),
            end,
            word,
            &font,
            ink,
            wide + 1.0,
        );
        let at = pos2(right, y + 13.0);
        line(
            painter,
            at,
            end,
            self.below,
            &small,
            theme::QUIET,
            wide + 1.0,
        );
        let (left, end) = (row.left() + INDENT, right - wide);
        two_lines(
            ui,
            left,
            row,
            end - 12.0,
            [self.name, self.doing],
            self.quiet,
        );
    }
}

/// A name with what there is to say about it below, or alone in the middle.
fn two_lines(ui: &Ui, left: f32, row: Rect, right: f32, [name, about]: [&str; 2], quiet: bool) {
    let painter = ui.painter();
    let y = row.center().y;
    let ink = if quiet { theme::QUIET } else { theme::IVORY };
    let up = if about.is_empty() { 0.0 } else { 11.0 };
    let room = right - left;
    let font = theme::medium(size::VIEW);
    line(
        painter,
        pos2(left, y - up),
        Align2::LEFT_CENTER,
        name,
        &font,
        ink,
        room,
    );
    let font = theme::text(size::SMALL);
    let at = pos2(left, y + 13.0);
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        about,
        &font,
        theme::QUIET,
        room,
    );
}
