//! The bar for the selected region, and its two small panels: Tidy timing and Transpose.

use super::{act, newest_region, rolling, scene, scene::Scene, words, Arrange};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        state::UiState,
        widgets::{
            icon_button, line, line_width, places, popover, Button, Fader, Icon, POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{pos2, vec2, Align2, Area, Id, Order, Rangef, Rect, Ui};
use rh_model::{Action, Category, RegionId, Tick, PPQ};

/// A small panel above the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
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

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Edit,
    Duplicate,
    Split,
    Tidy,
    Transpose,
    Mute,
    Delete,
}

/// Where to cut a region: at the playhead, or on the beat while it is moving.
pub fn split_at(tick: f64, rolling: bool, beat: Tick) -> Tick {
    if rolling {
        super::time::nearest(tick, beat)
    } else {
        tick.round() as Tick
    }
}

/// Deeds side by side in a row, in the clearest way for which there is room: with their full words, with shorter ones,
/// with those but without glyphs, or with glyphs alone. The last one stands by itself at the far right.
pub(super) struct Row {
    /// Of the first letter in the row, and where the last one ends.
    pub ends: Rangef,
    pub y: f32,
}

/// How much of itself a deed shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    Full,
    Short,
    Words,
    Glyph,
}

impl Row {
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
        let ways = [Shown::Full, Shown::Short, Shown::Words, Shown::Glyph];
        let fits = |shown: &Shown| widths(*shown).iter().sum::<f32>() <= room;
        let shown = ways.into_iter().find(fits).unwrap_or(Shown::Glyph);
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
        Shown::Glyph => return icon_button(icon, label).icon_size(22.0),
    }
    .icon_size(20.0)
}

impl Arrange {
    /// The deeds of the selected region, in the row at the foot.
    pub(super) fn action_bar(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        scene: &Scene,
    ) {
        let project = &studio.view().project;
        let found = state
            .selected_region
            .and_then(|id| scene::find(project, id));
        let Some((row, region)) = found else {
            self.panel = None;
            return;
        };
        let drums = project.tracks[row].patch.category == Category::Drums;
        let sig = project.time_sig;
        let at = split_at(studio.status().tick, rolling(studio), sig.beat_ticks());
        let inside = region.start < at && at < region.start + region.len;
        let (id, name, muted) = (region.id, region.name.clone(), region.muted);
        let bars = words::bars(region.start, region.len, sig);
        let mute = if muted {
            ("Unmute", Icon::Speaker)
        } else {
            ("Mute", Icon::Mute)
        };
        let tools = [
            (Tool::Edit, "Edit", "Edit", Icon::Pencil, true),
            (
                Tool::Duplicate,
                "Duplicate",
                "Duplicate",
                Icon::Duplicate,
                true,
            ),
            (
                Tool::Split,
                "Split at playhead",
                "Split",
                Icon::Split,
                inside,
            ),
            (Tool::Tidy, "Tidy timing", "Tidy", Icon::Clock, true),
            (
                Tool::Transpose,
                "Transpose",
                "Transpose",
                Icon::Transpose,
                !drums,
            ),
            (Tool::Mute, mute.0, mute.0, mute.1, true),
            (Tool::Delete, "Delete", "Delete", Icon::Trash, true),
        ];
        let make = |i: usize, shown: Shown| {
            let (tool, label, short, icon, enabled) = tools[i];
            let button = deed(shown, label, short, icon).enabled(enabled);
            let opens = matches!(tool, Tool::Tidy | Tool::Transpose) && shown != Shown::Glyph;
            if opens {
                button.opens()
            } else {
                button
            }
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
                ui.allocate_rect(bar, eframe::egui::Sense::click_and_drag());
                let painter = ui.painter();
                let row = Row {
                    ends: Rangef::new(left, bar.right() - theme::measures(ui.ctx()).right),
                    y: bar.center().y,
                };
                let (font, small) = (theme::medium(size::LABEL), theme::text(size::SMALL));
                let most = (row.ends.span() * 0.16).clamp(84.0, 180.0);
                let wide =
                    line_width(painter, &name, &font).max(line_width(painter, &bars, &small));
                let wide = (wide + 1.0).min(most);
                let from = Align2::LEFT_CENTER;
                let place = |dy: f32| pos2(left, row.y + dy);
                line(
                    painter,
                    place(-10.0),
                    from,
                    &name,
                    &font,
                    theme::IVORY,
                    wide,
                );
                line(
                    painter,
                    place(12.0),
                    from,
                    &bars,
                    &small,
                    theme::QUIET,
                    wide,
                );
                let (shown, places) = row.place(ui, wide + 30.0, tools.len(), make);
                let mut picked = None;
                for (i, rect) in places.into_iter().enumerate() {
                    if make(i, shown).at(ui, rect).clicked() {
                        picked = Some((tools[i].0, rect));
                    }
                }
                picked
            })
            .inner;
        if let Some((tool, anchor)) = picked {
            self.use_tool(studio, state, id, tool, anchor, at, muted);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn use_tool(
        &mut self,
        studio: &mut Studio,
        state: &mut UiState,
        region: RegionId,
        tool: Tool,
        anchor: Rect,
        at: Tick,
        muted: bool,
    ) {
        let next_id = studio.view().project.next_id;
        match tool {
            Tool::Edit => self.open_editor(studio, state, region),
            Tool::Duplicate => {
                act(studio, Action::DuplicateRegion { region });
                let copy = newest_region(&studio.view().project, next_id);
                state.selected_region = copy.or(Some(region));
                self.reveal = state.selected_region;
            }
            Tool::Split => act(studio, Action::SplitRegion { region, at }),
            Tool::Tidy => self.panel = Some(Panel::Tidy { region, anchor }),
            Tool::Transpose => self.panel = Some(Panel::Transpose { region, anchor }),
            Tool::Mute => act(
                studio,
                Action::MuteRegion {
                    region,
                    muted: !muted,
                },
            ),
            Tool::Delete => {
                state.selected_region = None;
                act(studio, Action::DeleteRegion { region });
            }
        }
    }

    pub(super) fn open_tidy(&mut self, region: RegionId, anchor: Rect) {
        self.panel = Some(Panel::Tidy { region, anchor });
    }

    pub(super) fn panels(&mut self, ui: &Ui, studio: &mut Studio) {
        let close = match self.panel {
            None => return,
            Some(Panel::Tidy { region, anchor }) => tidy(ui, studio, region, anchor),
            Some(Panel::Transpose { region, anchor }) => transpose(ui, studio, region, anchor),
        };
        if close {
            self.panel = None;
            studio.dispatch(Action::EndGesture);
        }
    }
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
        Button::new(label).icon(icon).salt(way)
    };
    button.at(ui, rect).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moving_playhead_cuts_on_the_beat() {
        assert_eq!(split_at(1003.4, false, PPQ), 1003);
        assert_eq!(split_at(1003.4, true, PPQ), 960);
    }
}
