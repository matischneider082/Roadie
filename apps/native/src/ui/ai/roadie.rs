//! The local page does not open a provider, look up keys, or share its history with Sound design.
use super::{
    parts::{entry, field_id, hint, name_field, say, End, TALK},
    HEADER,
};
use crate::{
    studio::{AudioState, Studio},
    theme::{self, size},
    ui::{
        keys::close_ask,
        widgets::{
            field, icon_button, line,
            paint::{divider, fade_scrolled, side_cross, side_margin, side_panel},
            Button, Icon,
        },
        AskPage, UiState,
    },
};
use eframe::egui::{
    pos2, vec2, Align2, Frame, Key, Margin, Rect, RichText, ScrollArea, TextEdit, Ui, UiBuilder,
};
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Panel {
    draft: String,
    run: u32,
    turns: VecDeque<(String, String)>,
}

const STARTERS: [(&str, &str); 4] = [
    ("How do I loop?", "Find the steps in the guide"),
    ("Play backing", "Cue your drums or add eight bars"),
    ("Check my mix", "Find muted tracks and solos"),
    ("More space", "Raise reverb on the selected track"),
];

impl Panel {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        covered: f32,
    ) {
        let panel = ui.max_rect();
        side_panel(ui.painter(), panel);
        let margin = side_margin(ui);
        let inside = panel.shrink2(vec2(margin, 0.0));
        let (head, body) = panel.split_top_bottom_at_y(panel.top() + HEADER);
        let close = side_cross(ui, head);
        if state.leave_page || icon_button(Icon::Close, "Close").at(ui, close).clicked() {
            return close_ask(studio, state);
        }
        let before_place =
            super::placement_buttons(ui, head.center().y, close.left() - 4.0, studio);
        let design = Button::new("Sound design").ink(theme::QUIET).opens();
        let at = Rect::from_center_size(
            pos2(before_place - design.size(ui).x / 2.0, head.center().y),
            design.size(ui),
        );
        if design.at(ui, at).clicked() {
            state.ask = Some(AskPage::Ask);
            state.type_wish = true;
        }
        line(
            ui.painter(),
            pos2(inside.left(), head.center().y),
            Align2::LEFT_CENTER,
            "Roadie",
            &theme::medium(26.0),
            theme::IVORY,
            at.left() - inside.left(),
        );
        let view = studio.view();
        let track = view
            .project
            .tracks
            .iter()
            .find(|t| Some(t.id) == view.armed)
            .map_or("No track selected", |t| t.name.as_str());
        let info = format!("{track} · {:.0} bpm · On this device", view.project.tempo);
        line(
            ui.painter(),
            pos2(inside.left(), body.top()),
            Align2::LEFT_TOP,
            &info,
            &theme::text(16.0),
            theme::QUIET,
            inside.width(),
        );

        let bottom = (panel.bottom() - covered - 16.0).max(body.top() + 116.0);
        let (input, send) = inside
            .with_min_y(bottom - size::TOUCH)
            .with_max_y(bottom)
            .split_left_right_at_x(inside.right() - 76.0);
        let bar = input.top() - 76.0;
        divider(ui.painter(), inside.x_range(), bar);
        let mut request = None;
        let talk = body.with_min_y(body.top() + 30.0).with_max_y(bar);
        let mut part = ui.new_child(UiBuilder::new().max_rect(talk).id_salt("local history"));
        part.set_clip_rect(talk.intersect(ui.clip_rect()));
        let out = ScrollArea::vertical()
            .auto_shrink(false)
            .stick_to_bottom(!self.turns.is_empty())
            .show(&mut part, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(margin as i8, 6))
                    .show(ui, |ui| {
                        ui.set_width(inside.width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if self.turns.is_empty() {
                            say(
                                ui,
                                "Ask about Roadie or tell me what to change.",
                                theme::text(TALK),
                                theme::IVORY,
                            );
                            ui.add_space(10.0);
                            for (name, detail) in STARTERS {
                                if entry(ui, name, name, detail, End::Nothing).clicked() {
                                    request = Some(name.to_owned());
                                }
                            }
                        }
                        for (question, answer) in &self.turns {
                            hint(ui, question);
                            ui.add_space(4.0);
                            say(ui, answer, theme::text(TALK), theme::IVORY);
                            ui.add_space(16.0);
                        }
                    });
            });
        fade_scrolled(ui.painter(), &out);
        for (n, word) in ["Commands", "Undo", "Stop"].into_iter().enumerate() {
            let button = Button::new(word)
                .tag(("local", word))
                .enabled(word != "Undo" || view.can_undo);
            let width = button.size(ui).x.max(64.0);
            let x = inside.left() - Button::AIR
                + (inside.width() + 2.0 * Button::AIR - width) * n as f32 / 2.0;
            if button
                .at(
                    ui,
                    Rect::from_min_size(pos2(x, bar + 4.0), vec2(width, 64.0)),
                )
                .clicked()
            {
                request = Some(word.to_owned());
            }
        }
        let id = field_id("roadie");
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
        let response = ui.place(input.shrink2(vec2(12.0, 4.0)), edit);
        name_field(ui, id, "Ask Roadie");
        if state.type_wish && !ui.input(|i| i.pointer.any_released()) {
            response.request_focus();
            state.type_wish = false;
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let enabled = !self.draft.trim().is_empty();
        let send = Button::new("Send")
            .answer()
            .enabled(enabled)
            .at(ui, send)
            .clicked();
        if enabled && (send || enter) {
            request = Some(self.draft.trim().to_owned());
            self.draft.clear();
            response.surrender_focus();
        }
        if let Some(request) = request {
            self.run = self.run.wrapping_add(1);
            let ready = !matches!(studio.audio(), AudioState::Failed { .. });
            let events = rh_ai::roadie::run(studio, self.run, &request, ready);
            let answer = events
                .iter()
                .filter_map(|e| e.line())
                .collect::<Vec<_>>()
                .join("\n");
            if self.turns.len() == 12 {
                self.turns.pop_front();
            }
            self.turns.push_back((request, answer));
            ui.ctx().request_repaint();
        }
    }
}
