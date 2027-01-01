//! Where the focus of the keyboard goes when something opens on top, and where it goes afterwards.

use eframe::egui::{Context, Id, LayerId, Rect, Ui};
use std::sync::Arc;

/// A control, and the layer it is on.
type Place = (Id, LayerId);

/// Something that is open on top.
#[derive(Clone, Copy)]
struct Visit {
    layer: LayerId,
    /// What had the focus before. Nothing for somebody with a pointer.
    from: Option<Place>,
    arrived: bool,
    /// The last frame in which it was open.
    seen: u64,
}

/// Everything that is open, in the order in which it was opened.
#[derive(Clone, Default)]
struct Visits(Vec<Visit>);

impl Visits {
    fn change<R>(ctx: &Context, change: impl FnOnce(&mut Vec<Visit>) -> R) -> R {
        let id = Id::unique("visits");
        if ctx.data(|d| d.get_temp::<Self>(id).is_none()) {
            ctx.on_end_pass("focus", Arc::new(|ui| leave(ui.ctx())));
        }
        ctx.data_mut(|d| change(&mut d.get_temp_mut_or_default::<Self>(id).0))
    }
}

/// Say in every frame that `layer` is open, before anything is drawn on it. The answer is true once, for somebody who
/// came with the keys: now its first control, or the current choice, should have the focus.
pub(super) fn visit(ctx: &Context, layer: LayerId) -> bool {
    enum News {
        Opens,
        Arrives { with_keys: bool },
        Nothing,
    }
    let seen = ctx.cumulative_frame_nr();
    let (on_top, has) = ctx.memory(|m| (m.top_modal_layer() == Some(layer), m.focused()));
    let from = has.and_then(|id| Some((id, ctx.read_response(id)?.layer_id)));
    let news = Visits::change(ctx, |visits| {
        let Some(visit) = visits.iter_mut().find(|v| v.layer == layer) else {
            visits.push(Visit {
                layer,
                from,
                arrived: false,
                seen,
            });
            return News::Opens;
        };
        visit.seen = seen;
        if visit.arrived || !on_top {
            return News::Nothing;
        }
        visit.arrived = true;
        News::Arrives {
            with_keys: visit.from.is_some(),
        }
    });
    match (news, has) {
        (News::Opens, Some(id)) => ctx.memory_mut(|m| m.surrender_focus(id)),
        (News::Arrives { with_keys }, _) => {
            shield(ctx);
            // A field may have asked for it already.
            return with_keys && has.is_none();
        }
        _ => {}
    }
    false
}

/// Arrows lead to the nearest control in their direction, whatever it is on. Take away all that is behind the layer on
/// top; none of it comes forward again while that is open.
fn shield(ctx: &Context) {
    let all: Vec<Place> = ctx.viewport(|v| {
        let layers = v.prev_pass.widgets.layers();
        let places = layers.flat_map(|(layer, all)| all.iter().map(|w| (w.id, *layer)));
        places.collect()
    });
    ctx.memory_mut(|m| {
        for (id, layer) in all {
            if !m.is_above_modal_layer(layer) {
                m.ignore_focus(id);
            }
        }
    });
}

/// At the end of a frame: whatever was closed gives the focus back to where it came from.
fn leave(ctx: &Context) {
    let now = ctx.cumulative_frame_nr();
    let (closed, back) = Visits::change(ctx, |visits| {
        let (mut open, closed): (Vec<_>, Vec<_>) = visits.iter().partition(|v| v.seen == now);
        // What opened something may have been closed together with it, or before.
        let before = |mut from: Option<Place>| {
            for _ in &closed {
                let gone = |v: &&Visit| from.is_some_and(|(_, layer)| v.layer == layer);
                from = closed.iter().find(gone).map_or(from, |v| v.from);
            }
            from
        };
        open.iter_mut().for_each(|v| v.from = before(v.from));
        let back = closed.last().and_then(|v| before(v.from));
        // Not to something that is behind what is still open.
        let back = back.filter(|(_, layer)| open.last().is_none_or(|v| v.layer == *layer));
        *visits = open;
        (closed, back)
    });
    let Some((id, _)) = back else {
        return;
    };
    let has = ctx
        .memory(|m| m.focused())
        .and_then(|id| ctx.read_response(id));
    if has.is_none_or(|r| closed.iter().any(|v| v.layer == r.layer_id)) {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.request_repaint();
    }
}

/// What gets the focus scrolls into sight. Call it in every frame for whatever has it.
pub(super) fn bring_into_sight(ui: &Ui, rect: Rect) {
    /// Lists fade at their ends.
    const AIR: f32 = 16.0;
    let last = Id::unique("last focus");
    let ctx = ui.ctx();
    let now = ctx.memory(|m| m.focused());
    let before = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(last), now));
    if before != now {
        ui.scroll_to_rect(rect.expand(AIR), None);
    }
}

/// Show `add`, and find what has the focus among all that it added, even if that cannot be seen.
pub(in crate::ui) fn among<R>(
    ui: &mut Ui,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, Option<(Id, Rect)>) {
    let layer = ui.layer_id();
    let before = (ui.ctx()).viewport(|v| v.this_pass.widgets.get_layer(layer).count());
    let result = add(ui);
    let has = ui.memory(|m| m.focused()).and_then(|id| {
        ui.ctx().viewport(|v| {
            let mut added = v.this_pass.widgets.get_layer(layer).skip(before);
            added.find(|w| w.id == id).map(|w| (id, w.rect))
        })
    });
    (result, has)
}

/// Show `add`, all that is in a part that scrolls. What gets the focus there comes into sight, even if it only paints
/// itself when it can be seen.
pub(super) fn following<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (result, has) = among(ui, add);
    if let Some((_, rect)) = has {
        bring_into_sight(ui, rect);
    }
    result
}
