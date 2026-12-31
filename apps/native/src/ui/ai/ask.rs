//! The conversation: earlier wishes, the newest answer with its ideas, the way back, and the field for the
//! next wish.

use super::{
    parts::{field_id, hint, name_field, paragraph, say, title, trouble, Chips, TALK},
    seen::{Deed, Seen},
    words::{help_for, progress, waited_for, Remedy, EXAMPLES, STARTERS},
    AskPanel,
};
use crate::{
    studio::ai::Designing,
    theme::{self, size},
    ui::{
        widgets::{
            field, focus_ring, icon_button, line,
            paint::{self, divider, fade_sides, lamp, side_margin, touched},
            Button, Icon,
        },
        AskPage,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, scroll_area::ScrollBarVisibility, vec2, Align, Align2, Frame, Key,
    KeyboardShortcut, Margin, Modifiers, Rect, ScrollArea, Sense, TextEdit, Ui, UiBuilder, Vec2,
    WidgetInfo,
};
use rh_ai::{provider::Problem, Turn};
use rh_model::Patch;
use std::time::Duration;

/// Of a wish, in characters.
const LONGEST: usize = 600;

/// What the lower part of the page needs, from the bottom up.
struct Layout {
    talk: Rect,
    ways: Rect,
    rule: f32,
    starters: Rect,
    field: Rect,
    send: Rect,
    chips: Option<Chips>,
}

impl AskPanel {
    /// Lay out the conversation and keep the controls for the next wish within reach.
    pub(super) fn ask_page(&mut self, ui: &mut Ui, area: Rect, seen: &Seen, deeds: &mut Vec<Deed>) {
        let layout = self.layout(ui, area, seen);
        let across = area.x_range().shrink(side_margin(ui));
        divider(ui.painter(), across, layout.rule);
        self.talk(ui, layout.talk, seen, deeds);
        if layout.ways.height() > 0.0 {
            ways(ui, layout.ways, seen, deeds);
        }
        Self::starters(ui, &layout, seen, deeds);
        self.field(ui, &layout, seen, deeds);
    }

    fn layout(&self, ui: &Ui, area: Rect, seen: &Seen) -> Layout {
        let low = area.height() < 600.0;
        // Once there are sounds, they need the room more than the starters.
        let one_row = low || !seen.is_new();
        let inside = area.shrink2(vec2(side_margin(ui), 0.0));
        let (above, below) = if low { (10.0, 12.0) } else { (12.0, 16.0) };
        let send_width = 76.0;
        let room = inside.width() - send_width - size::GAP - 28.0;
        let typed = ui
            .painter()
            .layout(self.wish.clone(), theme::text(20.0), theme::IVORY, room);
        let least = if low { 56.0 } else { 76.0 };
        let high = (typed.size().y + 24.0).clamp(least, 152.0);
        let bottom = area.bottom() - below;
        let field = Rect::from_min_max(
            pos2(inside.left(), bottom - high),
            pos2(inside.right() - send_width - size::GAP, bottom),
        );
        let send = Rect::from_min_max(
            pos2(inside.right() - send_width, field.top()),
            pos2(inside.right(), bottom),
        );
        let chips = Chips::new(ui, &STARTERS, inside.min, inside.width());
        let rows = if one_row { size::TOUCH } else { chips.height };
        let starters = Rect::from_min_max(
            pos2(area.left(), field.top() - 10.0 - rows),
            pos2(area.right(), field.top() - 10.0),
        );
        let rule = starters.top() - above;
        let shown = !seen.is_new() && !seen.is_waiting() && !seen.turns.is_empty();
        let ways = if shown { size::TOUCH + 10.0 } else { 0.0 };
        Layout {
            talk: Rect::from_min_max(area.min, pos2(area.right(), rule - ways)),
            ways: Rect::from_min_max(
                pos2(inside.left(), rule - ways),
                pos2(inside.right(), rule - ways + ways.min(size::TOUCH)),
            ),
            rule,
            starters,
            field,
            send,
            chips: (!one_row).then_some(chips),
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
        let news = (seen.turns.len(), stage);
        // The same when the touch keyboard comes or goes, or the window changes.
        let resized = (self.talk_height - area.height()).abs() > 60.0;
        if self.shown != news || resized {
            (self.shown, self.talk_height, self.reveal) = (news, area.height(), 3);
        }
        let current = match stage {
            0 => seen.turns.len().checked_sub(1),
            _ => None,
        };
        let mut part = ui.new_child(UiBuilder::new().max_rect(area).id_salt("talk"));
        ScrollArea::vertical()
            .id_salt("talk")
            .auto_shrink(false)
            .show(&mut part, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: side_margin(ui) as i8,
                        right: side_margin(ui) as i8,
                        top: 6,
                        bottom: 14,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.set_width(area.width() - 2.0 * side_margin(ui));
                        if !seen.has_track {
                            hint(
                                ui,
                                "Add a track first, so there is something to put the sound on.",
                            );
                            ui.add_space(18.0);
                        }
                        if seen.is_new() {
                            return welcome(ui, seen, deeds);
                        }
                        for (i, turn) in seen.turns.iter().enumerate() {
                            if Some(i) != current {
                                earlier(ui, i, turn, seen, deeds);
                            }
                        }
                        let top = ui.cursor().min;
                        match seen.state {
                            Designing::Thinking { wish, since, busy } => {
                                waiting(ui, seen, wish, since.elapsed(), *busy, deeds)
                            }
                            Designing::Failed { wish, problem } => {
                                self.failure(ui, seen, wish, problem, deeds)
                            }
                            Designing::Idle | Designing::Ready => {
                                if let Some(i) = current {
                                    answer(ui, i, &seen.turns[i], seen, deeds);
                                }
                            }
                        }
                        if self.reveal > 0 {
                            // More than once, as egui may throw a frame away and draw it again.
                            self.reveal -= 1;
                            ui.scroll_to_rect(
                                Rect::from_min_size(top, Vec2::ZERO),
                                Some(Align::Min),
                            );
                            ui.ctx().request_repaint();
                        }
                    });
            });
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
        asked(ui, wish);
        ui.add_space(8.0);
        trouble(ui, &problem.say);
        ui.add_space(16.0);
        let (label, remedy) = help_for(problem, seen.ideas);
        ui.horizontal(|ui| {
            if Button::new(label).answer().show(ui).clicked() {
                self.remedy(remedy, seen, wish, problem, deeds);
            }
            if !problem.detail.is_empty() {
                let button = Button::new("Details").ink(theme::QUIET);
                if button.show(ui).clicked() {
                    self.details = !self.details;
                }
            }
        });
        if self.details && !problem.detail.is_empty() {
            ui.add_space(8.0);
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
            Remedy::Service | Remedy::Models => {
                // It is waiting in the field when the player comes back.
                if self.wish.is_empty() {
                    self.wish = wish.into();
                }
                // Without a key there are no models to look at.
                let can_list = seen.has_key || !seen.who.needs_key || seen.uses_sign_in;
                deeds.push(Deed::Go(if remedy == Remedy::Models && can_list {
                    AskPage::Models
                } else {
                    AskPage::Service
                }));
            }
            Remedy::Link => deeds.push(Deed::Page(problem.link.clone())),
        }
    }

    // ------------------------------------------------------------ the next wish

    /// Let the player send a short wish without typing it.
    fn starters(ui: &mut Ui, layout: &Layout, seen: &Seen, deeds: &mut Vec<Deed>) {
        let mut tapped = None;
        let enabled = seen.can_ask();
        match &layout.chips {
            Some(chips) => {
                let down = layout.starters.top() - chips.places[0].top();
                for (words, place) in STARTERS.iter().zip(&chips.places) {
                    let button = Button::new(words).enabled(enabled);
                    if button.at(ui, place.translate(vec2(0.0, down))).clicked() {
                        tapped = Some(words);
                    }
                }
            }
            None => {
                // One row to push along.
                let mut part = ui.new_child(
                    UiBuilder::new()
                        .max_rect(layout.starters)
                        .id_salt("starters"),
                );
                part.set_clip_rect(layout.starters);
                let out = ScrollArea::horizontal()
                    .id_salt("starters")
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink(false)
                    .show(&mut part, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(side_margin(ui) - Button::AIR);
                            for words in &STARTERS {
                                if Button::new(words).enabled(enabled).show(ui).clicked() {
                                    tapped = Some(words);
                                }
                            }
                            ui.add_space(side_margin(ui));
                        });
                    });
                let before = out.state.clamped_offset().x;
                let after = out.content_size.x - before - out.inner_rect.width();
                // Up to the hairline at the edge of the panel, which stays.
                let row = layout.starters.with_min_x(layout.starters.left() + 1.0);
                fade_sides(ui.painter(), row, [before, after]);
            }
        }
        if let Some(words) = tapped {
            deeds.push(Deed::Ask((*words).into()));
        }
    }

    /// Enter sends. A plain field, so that Windows can write down what is said.
    fn field(&mut self, ui: &mut Ui, layout: &Layout, seen: &Seen, deeds: &mut Vec<Deed>) {
        let id = field_id("wish");
        let rect = layout.field;
        if std::mem::take(&mut self.wants_cursor) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let typing = ui.memory(|m| m.has_focus(id));
        field(ui, rect, typing);
        let enter = typing && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let inside = rect.shrink2(vec2(14.0, 10.0));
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
                    .desired_rows(if rect.height() < 70.0 { 1 } else { 2 })
                    .desired_width(inside.width())
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
                ui.add(edit);
            });
        name_field(ui, id, "Your wish");
        let can_send = seen.can_ask() && !self.wish.trim().is_empty();
        let send = Button::new("Ask").enabled(can_send);
        let send = if can_send {
            send.answer()
        } else {
            send.second()
        };
        let tapped = send.at(ui, layout.send).clicked();
        if can_send && (tapped || enter) {
            let wish = std::mem::take(&mut self.wish);
            deeds.push(Deed::Ask(wish.trim().into()));
            // The touch keyboard goes away, and Space plays again.
            ui.memory_mut(|m| m.surrender_focus(id));
        }
    }
}

/// Offer examples so the player can try a first wish with one tap.
fn welcome(ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
    say(
        ui,
        "Describe a sound in your own words. It goes straight onto the track you are playing, and the one you \
         have now stays one tap away.",
        theme::text(TALK),
        theme::IVORY,
    );
    ui.add_space(22.0);
    title(ui, "For example");
    for wish in EXAMPLES {
        ui.add_space(size::GAP);
        let width = ui.available_width();
        let ink = if seen.can_ask() {
            theme::CHOICE
        } else {
            theme::ENGRAVED
        };
        let text = paragraph(ui, wish, theme::text(19.0), ink, width);
        let (_, rect) = ui.allocate_space(vec2(width, (text.size().y + 18.0).max(size::TOUCH)));
        let response = ui.interact(rect, ui.unique_id().with(wish), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, seen.can_ask(), wish));
        let around = rect.expand2(vec2(14.0, 0.0));
        touched(ui, around, &response);
        if response.has_focus() {
            focus_ring(ui, around);
        }
        let at = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, ink);
        if response.clicked() && seen.can_ask() {
            deeds.push(Deed::Ask(wish.into()));
        }
    }
}

/// What the player had asked for.
fn asked(ui: &mut Ui, wish: &str) {
    hint(ui, wish);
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

fn answer(ui: &mut Ui, i: usize, turn: &Turn, seen: &Seen, deeds: &mut Vec<Deed>) {
    asked(ui, &turn.wish);
    ui.add_space(4.0);
    say(ui, &turn.reply.say, theme::text(TALK), theme::IVORY);
    ui.add_space(14.0);
    for (n, sound) in turn.reply.sounds.iter().enumerate() {
        if n > 0 {
            ui.add_space(size::GAP);
        }
        idea(ui, (i, n), sound, seen, deeds);
        rig_strip(ui, sound);
    }
    if seen.trying.is_none() {
        ui.add_space(10.0);
        hint(
            ui,
            if turn.reply.sounds.len() > 1 {
                "Tap one to put it on your track."
            } else {
                "Tap it to put it on your track."
            },
        );
    }
}

/// One sound of an answer. A tap puts it on the track; the one that is there has the lamp.
fn idea(ui: &mut Ui, at: (usize, usize), sound: &Patch, seen: &Seen, deeds: &mut Vec<Deed>) {
    let on = seen.trying == Some(at);
    let kept = seen.is_kept(at.0, at.1);
    let called = seen.name_of(at.0, at.1, &sound.name);
    let width = ui.available_width();
    let keep_width = if kept { 88.0 } else { 68.0 };
    let room = width - 8.0 - size::TOUCH - keep_width + 10.0;
    let (font, ink) = if on {
        (theme::medium(22.0), theme::IVORY)
    } else {
        (theme::text(22.0), theme::CHOICE)
    };
    let name = paragraph(ui, called, font, ink, room);
    let blurb = paragraph(
        ui,
        &sound.blurb,
        theme::text(size::SMALL),
        theme::QUIET,
        room,
    );
    let text = name.size().y + blurb.size().y;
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
    let below = top + name.size().y;
    if on {
        let first = top + name.rows.first().map_or(28.0, |r| r.height()) / 2.0;
        lamp(painter, pos2(left - 14.0, first), true, 1.0);
    }
    painter.galley(pos2(left, top), name, ink);
    painter.galley(pos2(left, below), blurb, theme::QUIET);

    let y = rect.center().y;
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

fn waiting(
    ui: &mut Ui,
    seen: &Seen,
    wish: &str,
    time: Duration,
    busy: bool,
    deeds: &mut Vec<Deed>,
) {
    asked(ui, wish);
    ui.add_space(4.0);
    let width = ui.available_width();
    let waited = waited_for(time);
    let font = theme::label(20.0);
    let taken = if waited.is_empty() { 0.0 } else { 90.0 };
    let words = progress(seen.who, busy);
    let galley = paragraph(ui, &words, theme::medium(22.0), theme::IVORY, width - taken);
    let (_, rect) = ui.allocate_space(vec2(width, galley.size().y));
    ui.painter().galley(rect.min, galley, theme::IVORY);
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

/// The sound from before, always one tap away, and a fresh start.
fn ways(ui: &Ui, rect: Rect, seen: &Seen, deeds: &mut Vec<Deed>) {
    let over = Button::new("Start over").ink(theme::QUIET);
    // Without a surface, its words end where everything else ends.
    let end = rect.right() + Button::AIR;
    let corner = pos2(end - over.size(ui).x, rect.top());
    let place = Rect::from_min_max(corner, pos2(end, rect.bottom()));
    if over.at(ui, place).clicked() {
        deeds.push(Deed::StartOver);
    }
    if let Some(name) = seen.before {
        let label = format!("Back to {name}");
        let back = Button::new(&label).icon(Icon::Undo).icon_size(20.0);
        let start = rect.left() - Button::AIR;
        let wide = back.size(ui).x.min(place.left() - start - size::GAP);
        let place = Rect::from_min_size(pos2(start, rect.top()), vec2(wide, rect.height()));
        if back.at(ui, place).clicked() {
            deeds.push(Deed::Back);
        }
    }
}

/// Compact hardware summary line showing the amp head, cabinet, and active pedals under a designed sound.
fn rig_strip(ui: &mut Ui, sound: &Patch) {
    let mut parts = Vec::new();
    if sound.shape.amp != rh_model::AmpKind::None && !sound.bypass.amp {
        parts.push(format!("{:?} amp", sound.shape.amp));
    }
    if sound.shape.cab != rh_model::CabKind::Matched && !sound.bypass.amp {
        parts.push(format!("{:?}", sound.shape.cab));
    }
    if sound.dirt.kind != rh_model::DirtKind::None && !sound.bypass.dirt {
        parts.push(format!("{:?}", sound.dirt.kind));
    }
    if sound.motion != rh_model::MotionKind::None && sound.macros[2] > 0.01 && !sound.bypass.motion
    {
        parts.push(format!("{:?}", sound.motion));
    }
    if sound.macros[4] > 0.01 && !sound.bypass.echo {
        parts.push(format!("{:?} echo", sound.shape.echo_kind));
    }
    if (sound.macros[3] > 0.01 || sound.shape.room > 0.01) && !sound.bypass.space {
        parts.push(format!("{:?} space", sound.shape.space_kind));
    }
    if !parts.is_empty() {
        let summary = parts.join(" · ");
        line(
            ui.painter(),
            ui.cursor().min,
            Align2::LEFT_TOP,
            &summary,
            &theme::text(size::SMALL),
            theme::QUIET,
            ui.available_width(),
        );
        ui.add_space(18.0);
    }
}
