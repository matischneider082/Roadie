//! What is painted on these pages is also said, for whoever reads them with a screen reader.

pub(super) use crate::ui::ai::parts::aloud;
use crate::{theme, ui::widgets::form};
use eframe::egui::{accesskit::Role, Id, Response, Ui};

/// More about a control than its name.
pub(super) fn describe(ui: &Ui, control: &Response, words: &str) {
    if words.is_empty() {
        return;
    }
    ui.ctx()
        .accesskit_node_builder(control.id, |node| node.set_description(words));
}

/// The title of a part of a column.
pub(super) fn heading(ui: &mut Ui, text: &str, first: bool) {
    here(ui, Role::Heading, text, |ui| form::heading(ui, text, first));
}

/// Running text in a column.
pub(super) fn note(ui: &mut Ui, text: &str) {
    here(ui, Role::Label, text, |ui| form::note(ui, text));
}

/// What has just come to be so, brighter than what always stands there. It scrolls into sight when it is new.
pub(super) fn news(ui: &mut Ui, role: Role, text: &str) {
    let width = ui.available_width();
    let font = theme::text(theme::size::DENSE);
    let galley = ui.painter().layout(text.into(), font, theme::IVORY, width);
    let (_, rect) = ui.allocate_space(eframe::egui::vec2(width, galley.size().y));
    ui.painter().galley(rect.min, galley, theme::IVORY);
    aloud(ui, rect, "news", role, text);
    let last = Id::unique("play a song: last news");
    let (now, words) = (ui.ctx().cumulative_frame_nr(), text.to_owned());
    let before: Option<(u64, String)> = ui.ctx().data(|d| d.get_temp(last));
    if before.is_none_or(|(frame, said)| frame + 1 < now || said != words) {
        ui.scroll_to_rect(rect.expand(16.0), None);
    }
    ui.ctx().data_mut(|d| d.insert_temp(last, (now, words)));
}

fn here(ui: &mut Ui, role: Role, text: &str, paint: impl FnOnce(&mut Ui)) {
    let top = ui.cursor().top();
    paint(ui);
    let bottom = ui.min_rect().bottom();
    let rect = ui.max_rect().with_min_y(top).with_max_y(bottom.max(top));
    aloud(ui, rect, text, role, text);
}
