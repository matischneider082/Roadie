//! The conversation: earlier wishes, the newest answer with its ideas, and what can be asked next. At the foot are the
//! field for the next wish and, above it, the way back to the sound from before.

use super::{
    parts::{
        aloud, arrive, asked, field_id, hint, name_field, paragraph, say, say_as, scrolls, title,
        trouble, wishes, Chips, TALK,
    },
    seen::{Deed, Seen},
    words::{going_on, help_for, progress, waited_for, who_answers, Remedy, EXAMPLES, STARTERS},
    AskPanel,
};
use crate::{
    studio::ai::Designing,
    theme::{self, size},
    ui::{
        widgets::{
            among, field, focus_ring, icon_button, line, line_width,
            paint::{self, divider, lamp, side_margin, touched},
            Button, Entry, Icon,
        },
        AskPage,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, scroll_area::ScrollBarVisibility, vec2, Align2, FontId, Frame, Key,
    KeyboardShortcut, Margin, Modifiers, Rect, ScrollArea, Sense, TextEdit, Ui, UiBuilder,
    WidgetInfo,
};
use rh_ai::{provider::Problem, Turn};
use rh_model::Patch;
use std::time::Duration;

/// Of a wish, in characters.
const LONGEST: usize = 600;

const WELCOME: &str =
    "Describe a sound in your own words. It goes straight onto the track you are playing, and the \
                       one you have now stays one tap away.";
const CLEARED: &str = "Conversation cleared.";
const NO_TRACK: &str = "Add a track first, so there is something to put the sound on.";

/// What the lower part of the page needs, from the bottom up.
struct Foot {
    /// The line between the conversation and all this.
    rule: f32,
    /// The way back, or what is missing. Often there is neither.
    above: Rect,
    field: Rect,
    send: Rect,
    /// Between the field and the words in it.
    air: f32,
}

impl AskPanel {
    /// Lay out the conversation and keep the controls for the next wish within reach. `covered` is how much of the
    /// panel lies behind the touch keyboard, below `area`.
    pub(super) fn ask_page(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        covered: f32,
        seen: &Seen,
        deeds: &mut Vec<Deed>,
    ) {
        let foot = self.foot(ui, area, seen);
        let across = area.x_range().shrink(side_margin(ui));
        divider(ui.painter(), across, foot.rule);
        self.talk(ui, area.with_max_y(foot.rule), seen, deeds);
        if !seen.has_track {
            no_track(ui, foot.above, deeds);
        } else if let (Some(name), false) = (seen.before, seen.is_waiting()) {
            way_back(ui, foot.above, name, deeds);
        }
        self.field(ui, &foot, covered, seen, deeds);
    }

    fn foot(&self, ui: &Ui, area: Rect, seen: &Seen) -> Foot {
        let low = area.height() < 600.0;
        let (least, air, below) = if low {
            (56.0, 14.0, 12.0)
        } else {
            (76.0, 12.0, 16.0)
        };
        let inside = area.shrink2(vec2(side_margin(ui), 0.0));
        let send_width = 76.0;
        let room = inside.width() - send_width - size::GAP - 28.0;
        let typed = ui
            .painter()
            .layout(self.wish.clone(), theme::text(20.0), theme::IVORY, room);
        let high = (typed.size().y + 2.0 * air).clamp(least, 152.0);
        let bottom = area.bottom() - below;
        let field = Rect::from_min_max(
            pos2(inside.left(), bottom - high),
            pos2(inside.right() - send_width - size::GAP, bottom),
        );
        let send = Rect::from_min_max(
            pos2(inside.right() - send_width, field.top()),
            pos2(inside.right(), bottom),
        );
        let (above, line) = if !seen.has_track {
            (missing(ui, inside.width()).size().y + 60.0, 14.0)
        } else if seen.before.is_some() && !seen.is_waiting() {
            (size::TOUCH, 4.0)
        } else {
            (0.0, 4.0)
        };
        let above = Rect::from_min_max(
            pos2(inside.left(), field.top() - size::GAP - above),
            pos2(inside.right(), field.top() - size::GAP),
        );
        Foot {
            rule: above.top() - line,
            above,
            field,
            send,
            air,
        }
    }

    // ------------------------------------------------------------ the conversation

    /// Show examples before the first wish and keep the latest answer in view afterwards.
    fn talk(&mut self, ui: &mut Ui, area: Rect, seen: &Seen, deeds: &mut Vec<Deed>) {
        // What is new starts at the top, with earlier turns above it.
        let stage = match seen.state {
            Designing::Thinking { .. } => 1,
            Designing::Failed { .. } => 2,
            Designing::Idle | Designing::Ready => 0,
        };
        let news = (seen.turns.len(), stage, seen.cleared);
        let has_changed = self.shown != news;
        // The same when the touch keyboard comes or goes, or the window changes.
        let resized = (self.talk_height - area.height()).abs() > 60.0;
        if has_changed || resized {
            (self.shown, self.talk_height, self.reveal) = (news, area.height(), 3);
        }
        let keys = has_changed && self.had_keys && !self.wants_cursor;
        let current = match stage {
            0 => seen.turns.len().checked_sub(1),
            _ => None,
        };
        scrolls(ui, area, "talk", [6, 14], |ui| {
            for (i, turn) in seen.turns.iter().enumerate() {
                if Some(i) != current {
                    earlier(ui, i, turn, seen, deeds);
                }
            }
            let ((), has_keys) = among(ui, |ui| self.newest(ui, current, seen, keys, deeds));
            self.had_keys = has_keys.is_some();
        });
    }

    /// What came last: a welcome, a wish on its way, an answer, or what went wrong.
    fn newest(
        &mut self,
        ui: &mut Ui,
        current: Option<usize>,
        seen: &Seen,
        keys: bool,
        deeds: &mut Vec<Deed>,
    ) {
        let mut arrives = |ui: &mut Ui, wish: &str| {
            let first = asked(ui, wish);
            arrive(ui, first, wish, &mut self.reveal, keys);
        };
        match (seen.state, current) {
            (Designing::Thinking { wish, since, busy }, _) => {
                arrives(ui, wish);
                waiting(ui, seen, since.elapsed(), *busy, deeds);
            }
            (Designing::Failed { wish, problem }, _) => {
                arrives(ui, wish);
                self.failure(ui, seen, wish, problem, deeds);
            }
            (_, Some(i)) => {
                arrives(ui, &seen.turns[i].wish);
                self.answer(ui, i, &seen.turns[i], seen, deeds);
            }
            (_, None) => self.welcome(ui, seen, keys, deeds),
        }
    }

    /// Before the first wish, and after starting over.
    fn welcome(&mut self, ui: &mut Ui, seen: &Seen, keys: bool, deeds: &mut Vec<Deed>) {
        let (large, ink) = (theme::text(TALK), theme::IVORY);
        if seen.cleared {
            let first = say_as(ui, Role::Status, CLEARED, large.clone(), ink);
            arrive(ui, first, CLEARED, &mut self.reveal, keys);
            let button = Button::new("Bring it back").icon(Icon::Undo);
            if button.icon_size(20.0).under(ui).clicked() {
                deeds.push(Deed::BringBack);
            }
            ui.add_space(size::GAP);
        }
        let first = say(ui, WELCOME, large, ink);
        if !seen.cleared {
            arrive(ui, first, WELCOME, &mut self.reveal, keys);
        }
        ui.add_space(size::GAP);
        who(ui, seen, deeds);
        if !seen.has_track {
            return;
        }
        ui.add_space(14.0);
        title(ui, "For example");
        self.quick(ui, &EXAMPLES, theme::text(TALK), seen, deeds);
        ui.add_space(14.0);
        title(ui, "Or change the sound you have");
        self.quick(ui, &STARTERS, theme::label(size::LABEL), seen, deeds);
    }

    /// Wishes that one tap sends.
    fn quick(&self, ui: &mut Ui, words: &[&str], font: FontId, seen: &Seen, deeds: &mut Vec<Deed>) {
        if let Some(i) = wishes(ui, words, font, seen.can_ask()) {
            deeds.push(Deed::Ask(words[i].into()));
        }
    }

    /// The sounds come first, because they are what one came for. What is said about them stands below.
    fn answer(&self, ui: &mut Ui, i: usize, turn: &Turn, seen: &Seen, deeds: &mut Vec<Deed>) {
        ui.add_space(4.0);
        for (n, sound) in turn.reply.sounds.iter().enumerate() {
            if n > 0 {
                ui.add_space(size::GAP);
            }
            idea(ui, (i, n), sound, seen, deeds);
        }
        if seen.trying.is_none() {
            ui.add_space(6.0);
            let several = turn.reply.sounds.len() > 1;
            hint(
                ui,
                if several {
                    "Tap one to put it on your track."
                } else {
                    "Tap it to put it on your track."
                },
            );
        }
        ui.add_space(14.0);
        let (said, large) = (&turn.reply.say, theme::text(TALK));
        say_as(ui, Role::Status, said, large, theme::IVORY);
        if seen.has_track {
            ui.add_space(18.0);
            title(ui, "Go on from here");
            self.quick(ui, &STARTERS, theme::label(size::LABEL), seen, deeds);
        }
        ui.add_space(14.0);
        who(ui, seen, deeds);
        if Button::new("Start over").under(ui).clicked() {
            deeds.push(Deed::StartOver);
        }
    }

    /// Offer a retry that fits the current service and the number of sounds requested.
    fn failure(
        &mut self,
        ui: &mut Ui,
        seen: &Seen,
        wish: &str,
        problem: &Problem,
        deeds: &mut Vec<Deed>,
    ) {
        ui.add_space(8.0);
        trouble(ui, &problem.say);
        ui.add_space(16.0);
        let (label, remedy) = help_for(problem, seen.ideas);
        ui.horizontal(|ui| {
            if Button::new(label).answer().show(ui).clicked() {
                self.remedy(remedy, seen, wish, problem, deeds);
            }
            // The page is somewhere else, and nobody here can know when things are put right there.
            if remedy == Remedy::Link && Button::new("Try again").show(ui).clicked() {
                self.remedy(Remedy::Again, seen, wish, problem, deeds);
            }
        });
        ui.add_space(size::GAP);
        ui.horizontal(|ui| {
            if Button::new("Ask another service").under(ui).clicked() {
                self.keep_wish(wish);
                deeds.push(Deed::Go(AskPage::Services));
            }
            if !problem.detail.is_empty() && Button::new("Details").show(ui).clicked() {
                self.details = !self.details;
            }
        });
        if self.details && !problem.detail.is_empty() {
            ui.add_space(size::GAP);
            hint(ui, &problem.detail);
        }
    }

    /// Keep the failed wish available so the player can retry or edit it.
    fn remedy(
        &mut self,
        remedy: Remedy,
        seen: &Seen,
        wish: &str,
        problem: &Problem,
        deeds: &mut Vec<Deed>,
    ) {
        match remedy {
            Remedy::Again => deeds.push(Deed::Ask(wish.into())),
            Remedy::One => {
                deeds.push(Deed::Ideas(1));
                deeds.push(Deed::Ask(wish.into()));
            }
            Remedy::Reword => {
                self.wish = wish.into();
                self.wants_cursor = true;
            }
            // It is waiting in the field when the player comes back.
            Remedy::Service | Remedy::Models => {
                self.keep_wish(wish);
                // Without a key there are no models to look at.
                let can_list = seen.has_key || !seen.who.needs_key || seen.uses_sign_in;
                deeds.push(Deed::Go(if remedy == Remedy::Models && can_list {
                    AskPage::Models
                } else {
                    AskPage::Service
                }));
            }
            Remedy::Link => {
                self.keep_wish(wish);
                deeds.push(Deed::Page(problem.link.clone()));
            }
        }
    }

    // ------------------------------------------------------------ the next wish

    /// Enter sends. A plain field, so that Windows can write down what is said.
    fn field(
        &mut self,
        ui: &mut Ui,
        foot: &Foot,
        covered: f32,
        seen: &Seen,
        deeds: &mut Vec<Deed>,
    ) {
        let id = field_id("wish");
        let rect = foot.field;
        if std::mem::take(&mut self.wants_cursor) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let typing = ui.memory(|m| m.has_focus(id));
        field(ui, rect, typing);
        let enter = typing && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let inside = rect.shrink2(vec2(14.0, foot.air));
        // The whole surface takes a tap, not only the lines that have text.
        if ui
            .interact(rect, id.with("surface"), Sense::CLICK)
            .clicked()
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let mut part = ui.new_child(UiBuilder::new().max_rect(inside).id_salt("wish"));
        part.set_clip_rect(rect.shrink(2.0).intersect(ui.clip_rect()));
        ScrollArea::vertical()
            .id_salt("wish")
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .auto_shrink(false)
            .show(&mut part, |ui| {
                // No higher than its lines, or it would move up and down in its field.
                ui.spacing_mut().interact_size.y = 0.0;
                let edit = TextEdit::multiline(&mut self.wish)
                    .id(id)
                    .font(theme::text(20.0))
                    .text_color(theme::IVORY)
                    .hint_text(
                        eframe::egui::RichText::new("Say what you want to hear")
                            .font(theme::text(20.0))
                            .color(theme::QUIET),
                    )
                    .char_limit(LONGEST)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .desired_rows(1)
                    .desired_width(inside.width())
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
                ui.add(edit);
            });
        name_field(ui, id, "Your wish");
        let can_send = seen.can_ask() && !self.wish.trim().is_empty();
        let send = Button::new("Ask").enabled(can_send);
        // Under a message the button that helps is the answer.
        let send = if can_send && !matches!(seen.state, Designing::Failed { .. }) {
            send.answer()
        } else {
            send.second()
        };
        let tapped = send.at(ui, foot.send).clicked();
        if can_send && (tapped || enter) {
            let wish = std::mem::take(&mut self.wish);
            deeds.push(Deed::Ask(wish.trim().into()));
            self.typing.sent(ui, id, covered);
        }
    }
}

/// Who gets the wish, and what else, said where it is typed. Leads to the page about them.
fn who(ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
    let (name, gets) = who_answers(seen.who, seen.subscription.map(|s| s.provider));
    let answers = format!("{name} answers");
    let says = format!("{answers}. Change that");
    let entry = Entry::leads(&answers).about(&gets).says(&says);
    if entry.show(ui).clicked() {
        deeds.push(Deed::Go(match seen.subscription {
            Some(_) => AskPage::SignIn,
            None => AskPage::Service,
        }));
    }
}

/// A wish from before and what came of it, small. The sounds can still be tried.
fn earlier(ui: &mut Ui, i: usize, turn: &Turn, seen: &Seen, deeds: &mut Vec<Deed>) {
    asked(ui, &turn.wish);
    let sounds = turn.reply.sounds.iter().enumerate();
    let names: Vec<&str> = sounds.map(|(n, s)| seen.name_of(i, n, &s.name)).collect();
    let font = theme::text(size::LABEL);
    let (corner, width) = (ui.cursor().min, ui.available_width());
    let chips = Chips::lettered(ui, &names, &font, corner, width);
    ui.allocate_space(vec2(width, chips.height));
    for (n, (name, place)) in names.iter().zip(&chips.places).enumerate() {
        let on = seen.trying == Some((i, n));
        let id = ui.unique_id().with(("earlier", i, n));
        let chip = ui.interact(*place, id, Sense::click());
        chip.widget_info(|| {
            WidgetInfo::selected(Role::RadioButton, true, on, format!("{name}, from before"))
        });
        touched(ui, *place, &chip);
        if chip.has_focus() {
            focus_ring(ui, *place);
        }
        let painter = ui.painter();
        let ink = if on { theme::IVORY } else { theme::CHOICE };
        let from = pos2(place.left() + Button::AIR, place.center().y);
        let room = place.width() - 2.0 * Button::AIR + 1.0;
        line(painter, from, Align2::LEFT_CENTER, name, &font, ink, room);
        if on {
            lamp(painter, from - vec2(13.0, 0.0), true, 1.0);
        }
        if chip.clicked() && !on {
            deeds.push(Deed::Try(i, n));
        }
    }
    ui.add_space(14.0);
}

/// One sound of an answer. A tap puts it on the track; the one that is there has the lamp.
fn idea(ui: &mut Ui, at: (usize, usize), sound: &Patch, seen: &Seen, deeds: &mut Vec<Deed>) {
    let on = seen.trying == Some(at);
    let kept = seen.is_kept(at.0, at.1);
    let called = seen.name_of(at.0, at.1, &sound.name);
    let width = ui.available_width();
    let keep_width = if kept { 88.0 } else { 68.0 };
    let beside = width - 8.0 - size::TOUCH - keep_width + 10.0;
    let (font, ink) = if on {
        (theme::medium(22.0), theme::IVORY)
    } else {
        (theme::text(22.0), theme::CHOICE)
    };
    // A long name has the whole width, and the buttons stand below it.
    let is_long = line_width(ui.painter(), called, &font) > beside;
    let room = if is_long { width } else { beside };
    let name = paragraph(ui, called, font, ink, room);
    let small = theme::text(size::SMALL);
    let blurb = paragraph(ui, &sound.blurb, small, theme::QUIET, beside);
    let (first, mut second) = (name.size().y, blurb.size().y);
    if is_long {
        second = second.max(size::TOUCH);
    }
    let text = first + second;
    let (_, rect) = ui.allocate_space(vec2(width, (text + 22.0).max(84.0)));
    let tile = ui.interact(rect, ui.unique_id().with(("idea", at)), Sense::click());
    tile.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, called));
    let painter = ui.painter();
    let around = rect.expand2(vec2(14.0, 0.0)).with_min_x(rect.left() - 26.0);
    touched(ui, around, &tile);
    if tile.has_focus() {
        focus_ring(ui, around);
    }
    let left = rect.left();
    let top = rect.center().y - text / 2.0;
    let below = top + first;
    if on {
        let line = top + name.rows.first().map_or(28.0, |r| r.height()) / 2.0;
        lamp(painter, pos2(left - 14.0, line), true, 1.0);
    }
    painter.galley(pos2(left, top), name, ink);
    painter.galley(pos2(left, below), blurb, theme::QUIET);

    let y = if is_long {
        below + second / 2.0
    } else {
        rect.center().y
    };
    let keep = Rect::from_center_size(
        pos2(rect.right() + 14.0 - keep_width / 2.0, y),
        vec2(keep_width, size::TOUCH),
    );
    let play = Rect::from_center_size(
        pos2(keep.left() - size::TOUCH / 2.0 - 2.0, y),
        vec2(size::TOUCH, size::TOUCH),
    );
    let playing = on && seen.phrase;
    let says = if playing {
        "Stop the phrase".to_string()
    } else {
        format!("Play a phrase with {called}")
    };
    let icon = if playing { Icon::Stop } else { Icon::Play };
    let button = icon_button(icon, &says).tag(at).icon_size(24.0);
    let played = button.at(ui, play).clicked();
    if played {
        deeds.push(if playing {
            Deed::Hush
        } else {
            Deed::Hear(at.0, at.1)
        });
    }
    let says = if kept {
        format!("{called} is in My sounds")
    } else {
        format!("Keep {called} in My sounds")
    };
    if kept {
        let button = Button::new("Kept").icon(Icon::Check).icon_size(18.0);
        button.ink(theme::QUIET).says(&says).tag(at).at(ui, keep);
    } else if Button::new("Keep")
        .says(&says)
        .tag(at)
        .at(ui, keep)
        .clicked()
    {
        deeds.push(Deed::Keep(at.0, at.1));
    }
    if tile.clicked() && !on {
        deeds.push(Deed::Try(at.0, at.1));
    }
}

fn waiting(ui: &mut Ui, seen: &Seen, time: Duration, busy: bool, deeds: &mut Vec<Deed>) {
    ui.add_space(4.0);
    let width = ui.available_width();
    let waited = waited_for(time);
    let font = theme::label(20.0);
    let taken = if waited.is_empty() { 0.0 } else { 90.0 };
    let words = match seen.subscription {
        Some(account) => going_on(account.provider.name(), busy),
        None => progress(seen.who, busy),
    };
    let galley = paragraph(ui, &words, theme::medium(22.0), theme::IVORY, width - taken);
    let (_, rect) = ui.allocate_space(vec2(width, galley.size().y));
    ui.painter().galley(rect.min, galley, theme::IVORY);
    aloud(ui, rect, "progress", Role::Status, &words);
    theme::tabular(
        ui.painter(),
        pos2(rect.right(), rect.top() + 15.0),
        Align2::RIGHT_CENTER,
        &waited,
        font,
        theme::QUIET,
    );
    ui.add_space(14.0);
    progress_line(ui);
    ui.add_space(14.0);
    let long = if time > Duration::from_secs(20) {
        "This can take a minute or two. "
    } else {
        ""
    };
    hint(ui, &format!("{long}Your sound stays as it is until then."));
    ui.add_space(16.0);
    if Button::new("Cancel").under(ui).clicked() {
        deeds.push(Deed::Cancel);
    }
}

/// Something is happening, and nobody knows for how long.
fn progress_line(ui: &mut Ui) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 4.0));
    paint::progress(ui, rect.x_range(), rect.center().y);
    if !theme::motion() {
        // For the seconds.
        ui.ctx().request_repaint_after_secs(1.0);
    }
}

/// The sound from before, always one tap away.
fn way_back(ui: &Ui, rect: Rect, name: &str, deeds: &mut Vec<Deed>) {
    let label = format!("Back to {name}");
    let back = Button::new(&label).icon(Icon::Undo).icon_size(20.0);
    // Without a surface, its words begin and end where everything else does.
    let around = rect.expand2(vec2(Button::AIR, 0.0));
    let wide = back.size(ui).x.min(around.width());
    let place = Rect::from_min_size(around.min, vec2(wide, rect.height()));
    if back.at(ui, place).clicked() {
        deeds.push(Deed::Back);
    }
}

fn missing(ui: &Ui, width: f32) -> std::sync::Arc<eframe::egui::Galley> {
    paragraph(ui, NO_TRACK, theme::text(TALK), theme::IVORY, width)
}

/// Why nothing can be asked, and the way out.
fn no_track(ui: &Ui, rect: Rect, deeds: &mut Vec<Deed>) {
    let text = missing(ui, rect.width());
    let said = Rect::from_min_size(rect.min, text.size());
    ui.painter().galley(rect.min, text, theme::IVORY);
    aloud(ui, said, "no track", Role::Label, NO_TRACK);
    let button = Button::new("Add a track").icon(Icon::Plus).second();
    let corner = pos2(rect.left(), said.bottom() + size::GAP);
    let place = Rect::from_min_size(corner, button.size(ui));
    if button.at(ui, place).clicked() {
        deeds.push(Deed::AddTrack);
    }
}
