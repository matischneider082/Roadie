//! The rules for everybody in a session.

use super::{
    seen::{Deed, Seen},
    words::{RIGHTS, TIMINGS},
};
use crate::ui::{
    ai::parts::{hint, title},
    widgets::{places, switch},
};
use eframe::egui::{vec2, Ui};

pub fn page(ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
    let about = "With Play and Stop. Otherwise only you do";
    if let Some(on) = switch(
        ui,
        "Everybody can start and stop",
        about,
        seen.everyone_may_start,
    ) {
        deeds.push(Deed::EveryoneStarts(on));
    }
    ui.add_space(14.0);
    let may = one_of(ui, "People who join may", RIGHTS, seen.newcomers_may);
    deeds.extend(may.map(Deed::NewcomersMay));
    ui.add_space(22.0);
    let hear = one_of(ui, "You hear each other", TIMINGS, seen.timing);
    deeds.extend(hear.map(Deed::Timing));
}

/// A few words beside each other with a line under the chosen one, like the pages above, and what that one means. A lamp
/// would say that something is on. Returns the one that was tapped.
fn one_of<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    ways: [(T, &str, &str); 3],
    now: T,
) -> Option<T> {
    title(ui, name);
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 50.0));
    let chosen = ways.iter().position(|way| way.0 == now);
    let picked = places(ui, row, name, &ways.map(|way| way.1), chosen);
    ui.add_space(4.0);
    hint(ui, chosen.map_or("", |i| ways[i].2));
    picked.map(|i| ways[i].0)
}
