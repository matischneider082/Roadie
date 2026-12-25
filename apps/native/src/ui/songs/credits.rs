//! "About the sounds": who recorded the instruments and drew the letters. Some licences ask for this.

use super::WIDTH;
use crate::{
    theme::{self, size},
    ui::{
        typing::shortcut,
        widgets::{form, line, Button, Icon, Sheet, Side},
    },
};
use eframe::egui::{pos2, text::LayoutJob, vec2, Align2, Context, Rect, Ui};
use rh_model::InstrumentInfo;

/// The letters on the screen, each with its makers and licence.
const FONTS: [(&str, &str); 2] = [
    (
        "Barlow",
        "By The Barlow Project Authors (https://github.com/jpt/barlow), SIL Open Font License 1.1.",
    ),
    (
        "Hack, Noto Emoji, Ubuntu",
        "For signs that Barlow lacks. Hack by Source Foundry Authors, MIT licence, from Bitstream Vera. Noto \
         Emoji by Google, SIL Open Font License 1.1. Ubuntu by Canonical, Ubuntu Font Licence 1.0. Some \
         symbols by John Slegers, MIT licence.",
    ),
];

/// Where the player goes from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Stay,
    /// Back to the songs.
    Back,
    Close,
}

pub fn show(ctx: &Context, instruments: &[InstrumentInfo]) -> Leave {
    let mut back = false;
    let sheet = Sheet::new("About the sounds").side(Side::Left).width(WIDTH);
    let close = sheet.show(ctx, |ui| {
        let row = form::row(ui, size::TOUCH);
        let button = Button::new("Back to your songs")
            .icon(Icon::ChevronLeft)
            .icon_size(16.0);
        let wide = button.size(ui).x;
        let at = row.min - vec2(Button::AIR, 0.0);
        let at = Rect::from_min_size(at, vec2(wide, row.height()));
        back = button.at(ui, at).clicked();
        ui.add_space(10.0);
        content(ui, instruments);
    });
    match (back, close) {
        (true, _) => Leave::Back,
        (_, true) => Leave::Close,
        _ => Leave::Stay,
    }
}

fn content(ui: &mut Ui, instruments: &[InstrumentInfo]) {
    form::heading(ui, "Recorded instruments", true);
    if instruments.is_empty() {
        form::note(
            ui,
            "None in this version. Every sound is made by the app itself, while you play.",
        );
    } else {
        form::note(
            ui,
            "Some sounds are built from recordings that these people made and gave away. All others are made by \
             the app itself, while you play.",
        );
        ui.add_space(4.0);
        for (names, credit) in by_credit(instruments) {
            entry(ui, &names.join(", "), credit);
        }
    }
    form::heading(ui, "Letters", false);
    for (name, credit) in FONTS {
        entry(ui, name, credit);
    }
}

/// Instruments from the same people are named together, in the order of the library.
fn by_credit(instruments: &[InstrumentInfo]) -> Vec<(Vec<&str>, &str)> {
    let mut groups: Vec<(Vec<&str>, &str)> = Vec::new();
    for info in instruments {
        match groups.iter_mut().find(|g| g.1 == info.credit) {
            Some(group) => group.0.push(&info.name),
            None => groups.push((vec![&info.name], &info.credit)),
        }
    }
    groups
}

/// A name, and under it who is to thank. Web addresses break anywhere.
fn entry(ui: &mut Ui, name: &str, credit: &str) {
    let width = ui.available_width();
    let layout = |text: &str, font, ink| {
        let mut job = LayoutJob::simple(text.into(), font, ink, width);
        job.wrap.break_anywhere = false;
        ui.painter().layout_job(job)
    };
    let first = layout(name, theme::medium(size::LABEL + 1.0), theme::IVORY);
    let second = layout(credit, theme::text(size::BODY), theme::QUIET);
    let height = first.size().y + 4.0 + second.size().y + 16.0;
    let (_, rect) = ui.allocate_space(vec2(width, height));
    let below = rect.top() + 6.0 + first.size().y + 4.0;
    ui.painter()
        .galley(pos2(rect.left(), rect.top() + 6.0), first, theme::IVORY);
    ui.painter()
        .galley(pos2(rect.left(), below), second, theme::QUIET);
}

/// What the keys of the computer keyboard do, for the songs sheet.
pub fn shortcuts(ui: &mut Ui, list: &[(&str, &str)]) {
    ui.spacing_mut().item_spacing.y = 0.0;
    for (keys, does) in list {
        let keys = shortcut(keys);
        let row = form::row(ui, 32.0);
        let font = theme::label(size::LABEL);
        let at = row.left_center();
        line(
            ui.painter(),
            at,
            Align2::LEFT_CENTER,
            &keys,
            &font,
            theme::IVORY,
            160.0,
        );
        let font = theme::text(size::LABEL);
        let at = pos2(row.left() + 170.0, row.center().y);
        let room = row.right() - at.x;
        line(
            ui.painter(),
            at,
            Align2::LEFT_CENTER,
            does,
            &font,
            theme::QUIET,
            room,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruments_of_the_same_people_are_named_together() {
        let info = |name: &str, credit: &str| InstrumentInfo {
            id: name.to_lowercase(),
            name: name.into(),
            category: rh_model::Category::Keys,
            blurb: String::new(),
            low_key: 0,
            high_key: 127,
            size_mb: 1.0,
            credit: credit.into(),
        };
        let all = [
            info("Grand", "Ana"),
            info("Cello", "Ben"),
            info("Upright", "Ana"),
        ];
        let groups = by_credit(&all);
        assert_eq!(groups[0], (vec!["Grand", "Upright"], "Ana"));
        assert_eq!(groups[1], (vec!["Cello"], "Ben"));
    }
}
