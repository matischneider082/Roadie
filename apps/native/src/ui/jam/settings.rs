//! The rules for everybody in a session.

use super::{
    seen::{Deed, Seen},
    words::{RIGHTS, TIMINGS},
};
use crate::ui::{
    ai::parts::{entry, title, End},
    widgets::switch,
};
use eframe::egui::Ui;

pub fn page(ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
    let about = "Otherwise only you do";
    if let Some(on) = switch(
        ui,
        "Everybody can start and stop",
        about,
        seen.everyone_may_start,
    ) {
        deeds.push(Deed::EveryoneStarts(on));
    }
    ui.add_space(14.0);
    title(ui, "People who join may");
    ui.add_space(6.0);
    for (rights, name, about) in RIGHTS {
        let end = chosen(seen.newcomers_may == rights);
        if entry(ui, name, name, about, end).clicked() {
            deeds.push(Deed::NewcomersMay(rights));
        }
    }
    ui.add_space(18.0);
    title(ui, "You hear each other");
    ui.add_space(6.0);
    for (timing, name, about) in TIMINGS {
        let end = chosen(seen.timing == timing);
        if entry(ui, name, name, about, end).clicked() {
            deeds.push(Deed::Timing(timing));
        }
    }
}

fn chosen<'a>(yes: bool) -> End<'a> {
    if yes {
        End::Chosen
    } else {
        End::Nothing
    }
}
