//! The local page does not open a provider, look up keys, or share its history with Sound design.
use super::{
    answer::{parts_of, Part},
    head::{Head, HEADER},
    parts::{aloud, arrive, field_id, hint, name_field, say, scrolls, TALK},
    reply::{reply, Tap},
    seen::Deed,
    typing::Typing,
};
use crate::{
    studio::{AudioState, Studio},
    theme::{self, size},
    ui::{
        widgets::{
            field, line, line_width,
            paint::{divider, side_margin, side_panel},
            Button, Entry,
        },
        UiState,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Frame, Key, Margin, Rect, RichText, TextEdit, Ui,
};
use rh_model::TransportState;
use std::collections::VecDeque;

/// So many questions and answers can be scrolled back to.
const KEPT: usize = 12;

struct Turn {
    run: u32,
    request: String,
    answer: Vec<Part>,
}

#[derive(Default)]
pub(super) struct Panel {
    draft: String,
    typing: Typing,
    run: u32,
    turns: VecDeque<Turn>,
    /// For so many frames the newest turn is brought to the top.
    reveal: u8,
    /// It came of a button in the talk that was pressed with the keys. They go along to the new turn.
    brings_keys: bool,
}

pub(super) const STARTERS: [(&str, &str); 5] = [
    ("How do I loop?", "Find the steps in the guide"),
    ("Play backing", "Cue your drums or add eight bars"),
    (
        "Fix my timing",
        "Finds the rhythm you played in, and keeps your playing",
    ),
    (
        "Warm tape echo with a little spring reverb",
        "Describe an effect and it is built on the pedalboard",
    ),
    ("Check my mix", "Find muted tracks and solos"),
];

impl Panel {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        covered: f32,
    ) -> Vec<Deed> {
        if state.type_wish {
            self.typing.begin();
        }
        let mut deeds = Vec::new();
        let escaped = std::mem::take(&mut state.leave_page);
        if escaped && !self.typing.takes_escape(ui, field_id("roadie")) {
            deeds.push(Deed::Close);
        }
        let panel = ui.max_rect();
        side_panel(ui.painter(), panel);
        let inside = panel.shrink2(vec2(side_margin(ui), 0.0));
        let (head, body) = panel.split_top_bottom_at_y(panel.top() + HEADER);
        let shown = Head {
            title: "Roadie",
            back: false,
            on: Some("Sound design"),
            mode: studio.workspace().agent.mode,
        };
        let (tapped, way_on) = shown.show(ui, head);
        deeds.extend(tapped.and_then(|tap| tap.deed(None)));
        let top = about_the_song(ui, studio, body.with_max_x(inside.right()), way_on);

        let bottom = (panel.bottom() - covered - 16.0).max(body.top() + 116.0);
        let row = inside.with_min_y(bottom - size::TOUCH).with_max_y(bottom);
        let bar = row.top() - size::TOUCH - 2.0 * size::GAP;
        divider(ui.painter(), inside.x_range(), bar);
        let mut request = None;
        match self.talk(ui, body.with_min_y(top).with_max_y(bar)) {
            Some(Tap::Send(words)) => request = Some(words),
            Some(Tap::Design(words)) => deeds.push(Deed::Design(Some(words))),
            None => {}
        }
        let always = row.translate(vec2(0.0, bar + size::GAP - row.top()));
        if let Some(words) = foot(ui, always, studio) {
            request = Some(words.to_owned());
        }
        request = self.field(ui, row, state, covered).or(request);
        if let Some(request) = request {
            self.ask(studio, request);
            ui.ctx().request_repaint();
        }
        deeds
    }

    /// As if this had been asked, for a picture.
    pub(super) fn pretend(&mut self, studio: &mut Studio, asked: &str) {
        if self.turns.back().map_or("", |t| t.request.as_str()) != asked {
            self.turns.clear();
            if !asked.is_empty() {
                self.ask(studio, asked.to_owned());
            }
        }
    }

    fn ask(&mut self, studio: &mut Studio, request: String) {
        self.run = self.run.wrapping_add(1);
        let ready = !matches!(studio.audio(), AudioState::Failed { .. });
        let events = rh_ai::roadie::run(studio, self.run, &request, ready);
        let lines: Vec<&str> = events.iter().filter_map(|e| e.line()).collect();
        let answer = match lines.as_slice() {
            [] => "I couldn’t complete that. Check the song before trying again.".to_owned(),
            lines => lines.join("\n"),
        };
        if self.turns.len() == KEPT {
            self.turns.pop_front();
        }
        self.turns.push_back(Turn {
            run: self.run,
            request,
            answer: parts_of(&answer),
        });
        self.reveal = 3;
    }

    /// What was asked and answered. The newest answer is read from its beginning.
    fn talk(&mut self, ui: &mut Ui, area: Rect) -> Option<Tap> {
        let Self {
            turns,
            reveal,
            brings_keys,
            ..
        } = self;
        let mut tap = None;
        let has_keys = scrolls(ui, area, "local history", [8, 8], |ui| {
            if turns.is_empty() {
                tap = offer(ui, area.bottom());
            }
            let newest = turns.back().map(|t| t.run);
            for (i, turn) in turns.iter().enumerate() {
                if i > 0 {
                    let y = ui.cursor().top() + 4.0;
                    divider(ui.painter(), ui.max_rect().x_range(), y);
                    ui.add_space(16.0);
                }
                ui.push_id(turn.run, |ui| {
                    let is_new = newest == Some(turn.run);
                    let asked = hint(ui, &turn.request);
                    if is_new {
                        let keys = std::mem::take(brings_keys);
                        arrive(ui, asked, &turn.request, reveal, keys);
                    }
                    ui.add_space(4.0);
                    tap = reply(ui, &turn.answer, is_new).or(tap.take());
                });
            }
        });
        *brings_keys = has_keys && matches!(tap, Some(Tap::Send(_)));
        tap
    }

    /// Returns what is to be sent.
    fn field(
        &mut self,
        ui: &mut Ui,
        row: Rect,
        state: &mut UiState,
        covered: f32,
    ) -> Option<String> {
        let id = field_id("roadie");
        let (input, send) = row.split_left_right_at_x(row.right() - 76.0);
        let input = input.with_max_x(input.right() - size::GAP);
        field(ui, input, ui.memory(|m| m.has_focus(id)));
        let edit = TextEdit::singleline(&mut self.draft)
            .id(id)
            .char_limit(300)
            .hint_text(RichText::new("Ask or give a command").color(theme::QUIET))
            .font(theme::text(18.0))
            .text_color(theme::IVORY)
            .align(Align2::LEFT_CENTER)
            .margin(Margin::ZERO)
            .frame(Frame::NONE);
        let response = ui.place(input.shrink2(vec2(12.0, 0.0)), edit);
        name_field(ui, id, "Ask Roadie");
        if state.type_wish && !ui.input(|i| i.pointer.any_released()) {
            response.request_focus();
            state.type_wish = false;
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let enabled = !self.draft.trim().is_empty();
        let button = Button::new("Send").answer().enabled(enabled);
        let send = button.at(ui, send).clicked();
        if enabled && (send || enter) {
            let request = self.draft.trim().to_owned();
            self.draft.clear();
            self.typing.sent(ui, id, covered);
            return Some(request);
        }
        if enter {
            // Nothing was sent, so the next letters still belong to the field.
            response.request_focus();
        }
        None
    }
}

/// Which track will change, while asking from any view. Returns where the talk begins.
fn about_the_song(ui: &Ui, studio: &Studio, body: Rect, way_on: Option<Rect>) -> f32 {
    let view = studio.view();
    let tracks = &view.project.tracks;
    let armed = tracks.iter().find(|t| Some(t.id) == view.armed);
    let track = armed.map_or("No track selected", |t| t.name.as_str());
    let tempo = format!("{track} · {:.0} bpm", view.project.tempo);
    let whole = format!("{tempo} · On this device");
    let left = body.left() + side_margin(ui);
    let (right, middle, talk) = match way_on {
        Some(at) => (at.left(), at.center().y, at.bottom()),
        None => (body.right(), body.top() + 10.0, body.top() + 30.0),
    };
    let (font, room) = (theme::text(size::BODY), right - left);
    let fits = line_width(ui.painter(), &whole, &font) <= room;
    let words = if fits { &whole } else { &tempo };
    let (at, from) = (pos2(left, middle), Align2::LEFT_CENTER);
    let at = line(ui.painter(), at, from, words, &font, theme::QUIET, room);
    aloud(ui, at, "song", Role::Label, &whole);
    talk
}

/// Before the first question: what can be asked, as much of it as there is room for.
fn offer(ui: &mut Ui, end: f32) -> Option<Tap> {
    let greeting = "Ask me, or tell me what to change.";
    say(ui, greeting, theme::text(TALK), theme::IVORY);
    ui.add_space(size::GAP);
    let width = ui.available_width();
    let high = |ui: &Ui, words: &str, font| {
        let text = ui.painter().layout(words.into(), font, theme::IVORY, width);
        text.size().y
    };
    let mut tap = None;
    for (name, about) in STARTERS {
        let (large, small) = (theme::label(size::LABEL), theme::text(size::SMALL));
        let high = high(ui, name, large) + high(ui, about, small) + 20.0;
        if ui.cursor().top() + high > end {
            break;
        }
        if Entry::deed(name).about(about).show(ui).clicked() {
            tap = Some(Tap::Send(name.to_owned()));
        }
    }
    tap
}

/// What can always be asked. Each has its place, also the last one, which is only there while the song plays.
fn foot(ui: &Ui, row: Rect, studio: &Studio) -> Option<&'static str> {
    /// Before and after a word.
    const AIR: f32 = 10.0;
    let is_playing = studio.status().state != TransportState::Stopped;
    let can_undo = studio.view().can_undo;
    let row = row.expand2(vec2(AIR, 0.0));
    let wide = |word: &str| {
        let words = line_width(ui.painter(), word, &theme::label(size::LABEL));
        (words + 2.0 * AIR).max(size::TOUCH)
    };
    let apart = |words: &[&str; 4]| {
        let taken: f32 = words.iter().map(|w| wide(w)).sum();
        (row.width() - taken) / 3.0
    };
    let mut words = ["Commands", "Guide", "Undo", "Stop the song"];
    if apart(&words) < size::GAP {
        words[3] = "Stop";
    }
    let (apart, mut left) = (apart(&words), row.left());
    let mut tapped = None;
    for (i, word) in words.into_iter().enumerate() {
        let at = Rect::from_min_size(pos2(left, row.top()), vec2(wide(word), row.height()));
        left = at.right() + apart;
        let (says, sends, enabled) = match i {
            0 => (word, "Commands", true),
            1 => (word, "The guide", true),
            2 => (word, "Undo", can_undo),
            _ if !is_playing => continue,
            _ => ("Stop the song", "Stop", true),
        };
        let button = Button::new(word).says(says).enabled(enabled).tag("always");
        if button.at(ui, at).clicked() {
            tapped = Some(sends);
        }
    }
    tapped
}
