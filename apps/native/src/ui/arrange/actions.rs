//! The bar for what is selected, the menu behind `More`, and two small panels: Tidy timing and Transpose.

use super::{act, newest_region, pick, rolling, scene, scene::Scene, words, Arrange};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        state::{Selection, UiState},
        widgets::{
            icon_button, line, menu, places, popover, Button, Choice, Fader, Icon, Item,
            POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Area, Id, Order, Rangef, Rect, Sense, Ui, WidgetInfo,
};
use rh_model::{Action, Category, RegionId, Tick, PPQ};

/// A small panel above the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    More { anchor: Rect },
    Tidy { region: RegionId, anchor: Rect },
    Transpose { region: RegionId, anchor: Rect },
}

const GRIDS: [(&str, Tick); 6] = [
    ("Off", 0),
    ("1/4", PPQ),
    ("1/8", PPQ / 2),
    ("1/8 triplet", PPQ / 3),
    ("1/16", PPQ / 4),
    ("1/16 triplet", PPQ / 6),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Edit,
    Copy,
    Paste,
    Duplicate,
    Select,
    More,
    Delete,
    // Behind `More`.
    Split,
    Tidy,
    Transpose,
    Mute,
}

/// The row at the foot. Each keeps its place whatever is selected, so that a finger finds it again.
const ROW: [Tool; 7] = [
    Tool::Edit,
    Tool::Copy,
    Tool::Paste,
    Tool::Duplicate,
    Tool::Select,
    Tool::More,
    Tool::Delete,
];

/// One of the row. `paste` says where to.
fn button(tool: Tool, shown: Shown, paste: &str, selecting: bool) -> Button<'_> {
    let (word, icon) = match tool {
        // The lamp says that it is on; a glyph beside it would be one sign too many.
        Tool::Select => {
            let switch = Button::new("Select").lamp(selecting);
            return if shown == Shown::Full {
                switch
            } else {
                switch.over()
            };
        }
        Tool::More if shown == Shown::Full => return Button::new("More").opens(),
        Tool::Paste => return deed(shown, paste, "Paste", Icon::Paste),
        Tool::Edit => ("Edit", Icon::Pencil),
        Tool::Copy => ("Copy", Icon::Copy),
        Tool::Duplicate => ("Duplicate", Icon::Duplicate),
        Tool::Delete => ("Delete", Icon::Trash),
        _ => ("More", Icon::More),
    };
    deed(shown, word, word, icon)
}

/// How the row is shown: a window of 1180 pixels has room for words beside their glyphs, a smaller one for words under
/// them. A panel beside the view can take even that.
const WAYS: [Shown; 4] = [Shown::Full, Shown::Under, Shown::ShortUnder, Shown::Glyph];

/// So much room is kept for this button, so that the others stand still while the playhead moves on.
const LONGEST_PASTE: &str = "Paste at bar 888";

/// Where everything in the row stands. The name of what is selected takes as much room as any other would, for the
/// same reason.
fn lay_out(ui: &Ui, foot: Rect, left: f32) -> (Row<'static>, Shown, Vec<Rect>) {
    let row = Row {
        ends: Rangef::new(left, foot.right() - theme::measures(ui.ctx()).right),
        y: foot.center().y,
        ways: &WAYS,
    };
    let name = (row.ends.span() * 0.16).clamp(84.0, 180.0);
    let make = |i: usize, shown| button(ROW[i], shown, LONGEST_PASTE, false);
    let (shown, places) = row.place(ui, name + 28.0, ROW.len(), make);
    (row, shown, places)
}

/// Where to cut a region: at the playhead, or on the beat while it is moving.
pub fn split_at(tick: f64, rolling: bool, beat: Tick) -> Tick {
    if rolling {
        super::time::nearest(tick, beat)
    } else {
        tick.round() as Tick
    }
}

/// Deeds side by side in a row, in the clearest way for which there is room. The last one stands by itself at the far
/// right.
pub(super) struct Row<'a> {
    /// Of the first letter in the row, and where the last one ends.
    pub ends: Rangef,
    pub y: f32,
    /// From the clearest to the narrowest.
    pub ways: &'a [Shown],
}

/// How much of itself a deed shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// The word after its glyph.
    Full,
    Short,
    /// A shorter word without a glyph.
    Words,
    /// The word under its glyph.
    Under,
    ShortUnder,
    Glyph,
}

impl Row<'_> {
    /// Lay out these deeds after something that is `before` wide. `make` draws one of them.
    pub fn place<'a>(
        &self,
        ui: &Ui,
        before: f32,
        count: usize,
        make: impl Fn(usize, Shown) -> Button<'a>,
    ) -> (Shown, Vec<Rect>) {
        let room = self.ends.span() - before + 2.0 * Button::AIR;
        let widths =
            |shown| -> Vec<f32> { (0..count).map(|i| make(i, shown).size(ui).x).collect() };
        let fits = |shown: &Shown| widths(*shown).iter().sum::<f32>() <= room;
        let shown = self.ways.iter().copied().find(fits);
        let shown = shown.unwrap_or(Shown::Glyph);
        let widths = widths(shown);
        // What is left goes between the words, up to a point, so that they do not stand in a heap.
        let spare = room - widths.iter().sum::<f32>();
        let gap = (spare / count.max(1) as f32).clamp(0.0, 12.0);
        let mut x = self.ends.min + before - Button::AIR;
        let cell = |left: f32, wide: f32| {
            let corner = pos2(left, self.y - 26.0);
            Rect::from_min_size(corner, vec2(wide, 52.0))
        };
        let mut places = vec![];
        for (i, wide) in widths.into_iter().enumerate() {
            let last = i + 1 == count;
            let left = if last {
                (self.ends.max + Button::AIR - wide).max(x)
            } else {
                x
            };
            places.push(cell(left, wide));
            x = left + wide + gap;
        }
        (shown, places)
    }
}

/// A deed of a row. `short` is for when its word does not fit.
pub(super) fn deed<'a>(shown: Shown, label: &'a str, short: &'a str, icon: Icon) -> Button<'a> {
    match shown {
        Shown::Full => Button::new(label).icon(icon),
        Shown::Short => Button::new(short).icon(icon).says(label),
        Shown::Words => Button::new(short).says(label),
        Shown::Under => return Button::new(label).icon(icon).over(),
        Shown::ShortUnder => return Button::new(short).icon(icon).over().says(label),
        Shown::Glyph => return icon_button(icon, label).icon_size(22.0),
    }
    .icon_size(20.0)
}

impl Arrange {
    /// What is selected and what can be done with it, in the row at the foot.
    pub(super) fn action_bar(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        scene: &Scene,
    ) {
        let project = &studio.view().project;
        let found = pick::found(project, state.selected.regions());
        if found.is_empty() {
            self.panel = None;
            if !state.selecting && project.tracks.iter().all(|t| t.regions.is_empty()) {
                return;
            }
        }
        let [name, about, says] = self.said(studio, state, &found);
        let offered = |tool| match tool {
            Tool::Select => true,
            Tool::Edit => found.len() == 1,
            // Their places are kept for them until the core can do it.
            Tool::Copy | Tool::Paste => false,
            _ => !found.is_empty(),
        };
        let left = scene.lanes.left() + super::time::LEAD;
        let bar = scene.foot.with_min_x(left - Button::AIR);
        let area = Area::new(Id::unique("region actions"))
            .order(Order::Middle)
            .fixed_pos(bar.min)
            .constrain(false)
            .fade_in(false);
        let picked = area
            .show(ui.ctx(), |ui| {
                ui.set_clip_rect(bar);
                ui.allocate_rect(bar, Sense::click_and_drag());
                let (row, shown, places) = lay_out(ui, bar, left);
                // As far as the first of them.
                let mut there = ROW.iter().zip(&places).filter(|(tool, _)| offered(**tool));
                let end = there.next().map_or(row.ends.max, |(_, place)| place.left());
                let room = end - left - 8.0;
                let small = theme::text(size::SMALL);
                let (font, ink) = match found.len() {
                    0 => (small.clone(), theme::QUIET),
                    _ => (theme::medium(size::LABEL), theme::IVORY),
                };
                let (painter, from) = (ui.painter(), Align2::LEFT_CENTER);
                let place = |dy: f32| pos2(left, row.y + dy);
                // One line alone stands beside the words of the buttons.
                let first = if about.is_empty() { 0.0 } else { -10.0 };
                line(painter, place(first), from, &name, &font, ink, room);
                line(
                    painter,
                    place(12.0),
                    from,
                    &about,
                    &small,
                    theme::QUIET,
                    room,
                );
                let words = Rect::from_min_max(pos2(left, bar.top()), pos2(end, bar.bottom()));
                let status = ui.interact(words, ui.unique_id().with("selected"), Sense::hover());
                status.widget_info(|| WidgetInfo::labeled(Role::Status, true, &says));
                let mut picked = None;
                for (tool, rect) in ROW.into_iter().zip(places) {
                    let button = button(tool, shown, LONGEST_PASTE, state.selecting);
                    if offered(tool) && button.at(ui, rect).clicked() {
                        picked = Some((tool, rect));
                    }
                }
                picked
            })
            .inner;
        if let Some((tool, anchor)) = picked {
            self.use_tool(studio, state, tool, anchor);
        }
    }

    /// What is selected, in two lines and in one for a screen reader. If nothing is, what to do about it.
    fn said(
        &self,
        studio: &Studio,
        state: &UiState,
        found: &[(usize, &rh_model::Region)],
    ) -> [String; 3] {
        let project = &studio.view().project;
        let Some(group) = pick::Group::of(found) else {
            let (first, second) = if state.selecting {
                (
                    "Tap blocks to select them, or draw a box.",
                    "Two fingers scroll.",
                )
            } else {
                ("Tap a block to move, loop or edit it.", "")
            };
            let says = format!("Nothing selected. {first} {second}");
            return [first.into(), second.into(), says.trim_end().into()];
        };
        let bars = words::bars(group.start, group.end - group.start, project.time_sig);
        let low = bars.to_lowercase();
        let (name, says) = match found {
            [(row, region)] => {
                let says = format!("{}, {low}, on {}", region.name, project.tracks[*row].name);
                (region.name.clone(), says)
            }
            several => {
                let name = words::blocks(several.len());
                let says = format!("{name}, {low}");
                (name, says)
            }
        };
        [name, bars, says]
    }

    fn use_tool(&mut self, studio: &mut Studio, state: &mut UiState, tool: Tool, anchor: Rect) {
        let one = state.selected.only();
        match (tool, one) {
            (Tool::Edit, Some(region)) => self.open_editor(studio, state, region),
            (Tool::Duplicate, _) => self.duplicate(studio, state),
            (Tool::Select, _) => {
                state.selecting = !state.selecting;
                self.slot = None;
            }
            (Tool::More, _) => self.panel = Some(Panel::More { anchor }),
            (Tool::Delete, _) => self.delete(studio, state),
            (Tool::Split, Some(region)) => {
                let at = self.cut(studio);
                act(studio, Action::SplitRegion { region, at });
            }
            (Tool::Tidy, Some(region)) => self.panel = Some(Panel::Tidy { region, anchor }),
            (Tool::Transpose, Some(region)) => {
                self.panel = Some(Panel::Transpose { region, anchor });
            }
            (Tool::Mute, _) => {
                let muted = !all_muted(studio, state);
                let action = match one {
                    Some(region) => Action::MuteRegion { region, muted },
                    None => Action::MuteRegions {
                        regions: state.selected.regions().to_vec(),
                        muted,
                    },
                };
                act(studio, action);
            }
            _ => {}
        }
    }

    /// Where `Split at playhead` cuts now.
    fn cut(&self, studio: &Studio) -> Tick {
        let beat = studio.view().project.time_sig.beat_ticks();
        split_at(studio.status().tick, rolling(studio), beat)
    }

    /// The copies are selected afterwards, so that they can be moved on at once.
    pub(super) fn duplicate(&mut self, studio: &mut Studio, state: &mut UiState) {
        let Some(region) = state.selected.only() else {
            let what = state.selected.what().clone();
            act(studio, Action::Duplicate { what });
            if let Some(made) = studio.view().made.clone() {
                state.selected = made.into();
            }
            return;
        };
        let next_id = studio.view().project.next_id;
        act(studio, Action::DuplicateRegion { region });
        let copy = newest_region(&studio.view().project, next_id);
        state.selected = Selection::of(copy.unwrap_or(region));
        self.reveal = state.selected.only();
    }

    pub(super) fn delete(&mut self, studio: &mut Studio, state: &mut UiState) {
        let what = std::mem::take(&mut state.selected);
        let action = match what.only() {
            Some(region) => Action::DeleteRegion { region },
            None => Action::Delete {
                what: what.what().clone(),
            },
        };
        act(studio, action);
    }

    /// The menu behind `More`. Several regions can be muted together, and nothing else.
    fn more(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState, anchor: Rect) {
        let project = &studio.view().project;
        let mute = match all_muted(studio, state) {
            true => Item::new("Unmute").icon(Icon::Speaker),
            false => Item::new("Mute").icon(Icon::Mute),
        };
        let mut items = vec![];
        let one = state.selected.only();
        if let Some((row, region)) = one.and_then(|id| scene::find(project, id)) {
            let at = self.cut(studio);
            let inside = region.start < at && at < region.start + region.len;
            let drums = project.tracks[row].patch.category == Category::Drums;
            let split = Item::new("Split at playhead").icon(Icon::Split);
            items.push((Tool::Split, split.enabled(inside)));
            items.push((Tool::Tidy, Item::new("Tidy timing").icon(Icon::Clock)));
            let transpose = Item::new("Transpose").icon(Icon::Transpose);
            items.push((Tool::Transpose, transpose.enabled(!drums)));
        }
        items.push((Tool::Mute, mute));
        let (tools, items): (Vec<Tool>, Vec<Item>) = items.into_iter().unzip();
        match menu(ui.ctx(), "more deeds", anchor, &items) {
            Choice::Open => {}
            Choice::Closed => self.panel = None,
            Choice::Picked(i) => {
                self.panel = None;
                self.use_tool(studio, state, tools[i], anchor);
            }
        }
    }

    pub(super) fn open_tidy(&mut self, region: RegionId, anchor: Rect) {
        self.panel = Some(Panel::Tidy { region, anchor });
    }

    pub(super) fn panels(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState) {
        let close = match self.panel {
            None => return,
            Some(Panel::More { anchor }) => return self.more(ui, studio, state, anchor),
            Some(Panel::Tidy { region, anchor }) => tidy(ui, studio, region, anchor),
            Some(Panel::Transpose { region, anchor }) => transpose(ui, studio, region, anchor),
        };
        if close {
            self.panel = None;
            studio.dispatch(Action::EndGesture);
        }
    }
}

/// Whether everything that is selected is muted, so that it can only be heard again.
fn all_muted(studio: &Studio, state: &UiState) -> bool {
    let found = pick::found(&studio.view().project, state.selected.regions());
    found.iter().all(|(_, r)| r.muted)
}

/// A title and a button that plays the region, so that a change can be heard without leaving.
fn panel_head(ui: &Ui, studio: &mut Studio, title: &str, start: Tick) {
    let area = ui.max_rect();
    let top = Rect::from_min_size(area.min, vec2(area.width(), size::TOUCH));
    line(
        ui.painter(),
        pos2(top.left(), top.center().y),
        Align2::LEFT_CENTER,
        title,
        &theme::medium(size::TITLE),
        theme::IVORY,
        top.width() - 140.0,
    );
    let playing = rolling(studio);
    let button = Button::new(if playing { "Stop" } else { "Listen" })
        .icon(if playing { Icon::Stop } else { Icon::Play })
        .icon_size(18.0);
    // Its word ends where everything else does.
    let wide = button.size(ui).x;
    let corner = pos2(top.right() + Button::AIR - wide, top.top());
    let rect = Rect::from_min_size(corner, vec2(wide, size::TOUCH));
    if button.at(ui, rect).clicked() {
        if !playing {
            studio.dispatch(Action::Seek { tick: start });
        }
        studio.dispatch(Action::PlayStop);
    }
}

/// A labelled fader: its name and value, and below them the rail.
const FADER: f32 = 74.0;

fn share(ui: &Ui, rect: Rect, name: &str, value: &mut f32) {
    let painter = ui.painter();
    let y = rect.top() + 12.0;
    let font = theme::label(size::LABEL);
    let half = rect.width() / 2.0;
    let at = pos2(rect.left(), y);
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        name,
        &font,
        theme::IVORY,
        half,
    );
    let words = format!("{:.0} %", *value * 100.0);
    let at = pos2(rect.right(), y);
    line(
        painter,
        at,
        Align2::RIGHT_CENTER,
        &words,
        &font,
        theme::QUIET,
        half,
    );
    let rail = Rect::from_min_max(pos2(rect.left(), rect.bottom() - size::TOUCH), rect.max);
    Fader::horizontal(name).at(ui, rail, value);
}

fn tidy(ui: &Ui, studio: &mut Studio, region: RegionId, anchor: Rect) -> bool {
    let Some((_, found)) = scene::find(&studio.view().project, region) else {
        return true;
    };
    let (start, was) = (found.start, found.quantize);
    let inner = vec2(600.0, size::TOUCH + 12.0 + 52.0 + 16.0 + FADER);
    let size = inner + 2.0 * POPOVER_MARGIN;
    let (now, close) = popover(ui.ctx(), "tidy timing", anchor, size, |ui| {
        panel_head(ui, studio, "Tidy timing", start);
        let area = ui.max_rect();
        let mut now = was;
        let grids = Rect::from_min_size(
            pos2(area.left(), area.top() + size::TOUCH + 12.0),
            vec2(area.width(), 52.0),
        );
        let labels = GRIDS.map(|(label, _)| label);
        let active = GRIDS.iter().position(|(_, g)| *g == was.grid);
        if let Some(i) = places(ui, grids, "grid", &labels, active.unwrap_or(usize::MAX)) {
            now.grid = GRIDS[i].1;
        }
        const BETWEEN: f32 = 32.0;
        let half = (area.width() - BETWEEN) / 2.0;
        let left = Rect::from_min_size(pos2(area.left(), grids.bottom() + 16.0), vec2(half, FADER));
        let on = was.grid > 0;
        ui.scope(|ui| {
            if !on {
                ui.disable();
            }
            share(ui, left, "Strength", &mut now.strength);
            let right = left.translate(vec2(half + BETWEEN, 0.0));
            share(ui, right, "Swing", &mut now.swing);
        });
        now
    });
    if now != was {
        studio.dispatch(Action::QuantizeRegion {
            region,
            quantize: now,
        });
    }
    close
}

fn transpose(ui: &Ui, studio: &mut Studio, region: RegionId, anchor: Rect) -> bool {
    let Some((_, found)) = scene::find(&studio.view().project, region) else {
        return true;
    };
    let (start, was) = (found.start, found.transpose);
    let inner = vec2(470.0, size::TOUCH + 12.0 + 60.0);
    let size = inner + 2.0 * POPOVER_MARGIN;
    let (now, close) = popover(ui.ctx(), "transpose", anchor, size, |ui| {
        panel_head(ui, studio, "Transpose", start);
        let area = ui.max_rect();
        let row = Rect::from_min_max(pos2(area.left(), area.bottom() - 60.0), area.max);
        let mut now = was as i32;
        let steps = [("Octave", Icon::ChevronDown, -12), ("", Icon::Minus, -1)];
        let wide = [104.0, 60.0];
        let mut x = row.left() - Button::AIR;
        for ((label, icon, by), w) in steps.into_iter().zip(wide) {
            let rect = Rect::from_min_size(pos2(x, row.top()), vec2(w, 60.0));
            now += by * step(ui, rect, label, icon, "down") as i32;
            x += w + size::GAP;
        }
        let mut right = row.right() + Button::AIR;
        for ((label, icon, by), w) in [("Octave", Icon::ChevronUp, 12), ("", Icon::Plus, 1)]
            .into_iter()
            .zip(wide)
        {
            let rect = Rect::from_min_size(pos2(right - w, row.top()), vec2(w, 60.0));
            now += by * step(ui, rect, label, icon, "up") as i32;
            right -= w + size::GAP;
        }
        let middle = pos2((x + right) / 2.0, row.center().y);
        let font = theme::label(size::LABEL);
        let words = words::transposed(was);
        line(
            ui.painter(),
            middle,
            Align2::CENTER_CENTER,
            &words,
            &font,
            theme::IVORY,
            right - x,
        );
        now.clamp(-48, 48) as i8
    });
    if now != was {
        studio.dispatch(Action::TransposeRegion {
            region,
            semitones: now,
        });
    }
    close
}

fn step(ui: &Ui, rect: Rect, label: &str, icon: Icon, way: &str) -> bool {
    let button = if label.is_empty() {
        let name = if way == "up" {
            "One semitone up"
        } else {
            "One semitone down"
        };
        crate::ui::widgets::icon_button(icon, name)
    } else {
        Button::new(label).icon(icon).tag(way)
    };
    button.at(ui, rect).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All seven of them, although two still wait for the core.
    #[test]
    fn every_window_has_room_for_the_whole_row() {
        use eframe::egui::{Context, Pos2, RawInput};
        for (window, wanted) in [
            (1140.0, Shown::Under),
            (1180.0, Shown::Full),
            (1536.0, Shown::Full),
        ] {
            let ctx = Context::default();
            theme::install(&ctx);
            let area = Rect::from_min_size(Pos2::ZERO, vec2(window, 500.0));
            let mut laid = None;
            let input = RawInput {
                screen_rect: Some(area),
                ..RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let scene = Scene::new(area, window, 4, false);
                let left = scene.lanes.left() + crate::ui::arrange::time::LEAD;
                laid = Some(lay_out(ui, scene.foot, left));
            });
            output.textures_delta.clear();
            let (row, shown, places) = laid.unwrap();
            assert_eq!(shown, wanted, "{window}: {places:?}");
            assert_eq!(places.len(), ROW.len());
            for (i, place) in places.iter().enumerate() {
                assert!(
                    place.size().min_elem() >= size::TOUCH - 0.1,
                    "{window}: {place:?}"
                );
                assert!(
                    place.right() <= row.ends.max + Button::AIR,
                    "{window}: {place:?}"
                );
                let next = places.get(i + 1);
                assert!(next.is_none_or(|n| n.left() >= place.right() - 0.1));
            }
        }
    }

    #[test]
    fn a_moving_playhead_cuts_on_the_beat() {
        assert_eq!(split_at(1003.4, false, PPQ), 1003);
        assert_eq!(split_at(1003.4, true, PPQ), 960);
    }
}
