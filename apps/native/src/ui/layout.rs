//! Layout preferences live on the device. Only move hit regions, never change a MIDI binding or a song.
use super::widgets::{line, popover, Button};
use crate::{
    files::Workspace,
    studio::Studio,
    theme::{self, Measures},
};
use eframe::egui::{self, pos2, vec2, Align2, Context, Pos2, Rect, Sense, Ui};
use rh_model::MACRO_NAMES;

pub fn content(window: Rect, look: &Measures, layout: Workspace) -> Rect {
    let offset = if layout.transport_bottom { 72.0 } else { 0.0 }
        + if layout.views_bottom {
            look.content - 72.0
        } else {
            0.0
        };
    window
        .with_min_y(window.top() + look.content - offset)
        .with_max_y(window.bottom() - offset)
}

pub fn view_line(window: Rect, look: &Measures, layout: Workspace) -> f32 {
    let content = content(window, look, layout);
    if layout.views_bottom {
        content.bottom() + 24.0
    } else {
        content.top() - 24.0
    }
}

/// Return the main area followed by the dock.
pub fn panel(rect: Rect, wide: f32, layout: Workspace) -> (Rect, Rect) {
    if layout.panel_left {
        let (left, right) = rect.split_left_right_at_x(rect.left() + wide);
        (right, left)
    } else {
        rect.split_left_right_at_x(rect.right() - wide)
    }
}

#[derive(Default)]
pub struct Editor {
    anchor: Option<Rect>,
    selected: Option<usize>,
    midi: bool,
}

impl Editor {
    pub fn open(&self) -> bool {
        self.anchor.is_some()
    }

    pub fn button(&mut self, ui: &Ui, at: Pos2) -> f32 {
        let button = Button::new("Layout").opens();
        let size = button.size(ui);
        let rect = Rect::from_min_size(at - vec2(0.0, size.y / 2.0), size);
        if button.at(ui, rect).clicked() {
            self.anchor = Some(rect);
        }
        if self.open() {
            self.anchor = Some(rect);
        }
        rect.right()
    }

    pub fn show(&mut self, ctx: &Context, studio: &mut Studio) {
        let Some(anchor) = self.anchor else { return };
        let mut layout = studio.workspace();
        let width = if self.midi { 752.0 } else { 538.0 };
        let (done, close) = popover(ctx, "workspace", anchor, vec2(width, 506.0), |ui| {
            let area = ui.max_rect();
            let row = |n: f32| {
                Rect::from_min_size(area.min + vec2(0.0, 52.0 * n), vec2(area.width(), 48.0))
            };
            let label = |at: Rect, text: &str| {
                line(
                    ui.painter(),
                    at.left_center(),
                    Align2::LEFT_CENTER,
                    text,
                    &theme::text(18.0),
                    theme::CHOICE,
                    at.width(),
                );
            };
            if self.midi {
                label(
                    row(0.0),
                    "Hands-free MIDI commands. Drag or tap two names to swap.",
                );
                self.grid(ui, row(1.0), 4, &mut layout.midi, |i| {
                    super::guitar::learn::target(i).1
                });
            } else {
                let mut instrument_bottom = !layout.instrument_top;
                for (i, (title, horizontal, value)) in [
                    ("Transport", false, &mut layout.transport_bottom),
                    ("Views", false, &mut layout.views_bottom),
                    ("Neck or keys", false, &mut instrument_bottom),
                    ("Patch display", false, &mut layout.patch_bottom),
                    ("MIDI controls", true, &mut layout.controls_left),
                    ("Roadie and Session", true, &mut layout.panel_left),
                ]
                .into_iter()
                .enumerate()
                {
                    let rect = row(i as f32);
                    label(rect, title);
                    let names = if horizontal {
                        ["Left", "Right"]
                    } else {
                        ["Top", "Bottom"]
                    };
                    let mut slot = usize::from(*value != horizontal);
                    let mut picked = None;
                    for (j, word) in names.iter().enumerate() {
                        let cell = Rect::from_min_size(
                            rect.right_top() - vec2(274.0 - 140.0 * j as f32, 0.0),
                            vec2(134.0, 48.0),
                        );
                        let response = tile(ui, cell, &format!("{title} {word}"), word, slot == j);
                        if response.clicked() {
                            picked = Some(j);
                        }
                        if response.dragged() || response.drag_stopped() {
                            if let Some(pos) = response.interact_pointer_pos() {
                                let target = usize::from(pos.x > rect.right() - 137.0);
                                marker(
                                    ui,
                                    rect.right() - 274.0 + 140.0 * target as f32,
                                    rect,
                                    134.0,
                                );
                                if response.drag_stopped() && rect.contains(pos) {
                                    picked = Some(target);
                                }
                            }
                        }
                    }
                    if let Some(pick) = picked {
                        slot = pick;
                    }
                    *value = (slot == 1) != horizontal;
                }
                layout.instrument_top = !instrument_bottom;
                label(row(6.0), "Drag controls to swap them, or tap two names.");
                self.grid(ui, row(7.0), MACRO_NAMES.len(), &mut layout.controls, |i| {
                    MACRO_NAMES[i]
                });
            }
            let bottom = row(8.0);
            if Button::new("Reset layout")
                .at(ui, bottom.with_max_x(bottom.left() + 148.0))
                .clicked()
            {
                layout = Workspace::default();
                self.selected = None;
            }
            let switch = if self.midi { "Sections" } else { "MIDI learn" };
            if Button::new(switch)
                .at(
                    ui,
                    Rect::from_center_size(bottom.center(), vec2(150.0, 48.0)),
                )
                .clicked()
            {
                self.selected = None;
                self.midi = !self.midi;
            }
            Button::new("Done")
                .answer()
                .at(ui, bottom.with_min_x(bottom.right() - 100.0))
                .clicked()
        });
        if layout != studio.workspace() {
            studio.place_workspace(layout);
        }
        if done || close {
            *self = Self::default();
        }
    }
    fn grid(
        &mut self,
        ui: &Ui,
        first: Rect,
        columns: usize,
        order: &mut [usize],
        name: impl Fn(usize) -> &'static str,
    ) {
        let width = first.width() / columns as f32;
        let cell = |i: usize| {
            Rect::from_min_size(
                first.min + vec2(width * (i % columns) as f32, 52.0 * (i / columns) as f32),
                vec2(width - 4.0, 48.0),
            )
        };
        let mut swap = None;
        let mut target = None;
        let action = if self.midi { "Move MIDI" } else { "Move" };
        for (i, index) in order.iter().copied().enumerate() {
            let name = name(index);
            let response = tile(
                ui,
                cell(i),
                &format!("{action} {name}"),
                name,
                self.selected == Some(i),
            );
            if response.clicked() {
                if let Some(first) = self.selected.take() {
                    swap = Some((first, i));
                } else {
                    self.selected = Some(i);
                }
            }
            if response.dragged() || response.drag_stopped() {
                if let Some(pos) = response.interact_pointer_pos() {
                    target = (0..order.len()).find(|j| cell(*j).contains(pos));
                    if response.drag_stopped() {
                        swap = target.map(|j| (i, j));
                        self.selected = None;
                    }
                }
            }
        }
        if let Some(j) = target {
            marker(ui, cell(j).left(), cell(j), cell(j).width());
        }
        if let Some((first, last)) = swap {
            order.swap(first, last);
        }
    }
}

fn tile(ui: &Ui, rect: Rect, label: &str, word: &str, on: bool) -> egui::Response {
    let response = ui
        .interact(rect, ui.unique_id().with(label), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::Grab);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    let fill = if on || response.hovered() {
        theme::TOUCH
    } else {
        theme::LOW
    };
    ui.painter().rect_filled(rect, 6, fill);
    if response.has_focus() {
        super::widgets::focus_ring(ui, rect);
    }
    let ink = if on { theme::LAMP } else { theme::IVORY };
    line(
        ui.painter(),
        rect.center(),
        Align2::CENTER_CENTER,
        word,
        &theme::label(18.0),
        ink,
        rect.width(),
    );
    response
}

fn marker(ui: &Ui, x: f32, row: Rect, width: f32) {
    let rect = Rect::from_min_size(pos2(x, row.top()), vec2(width, row.height()));
    ui.painter()
        .rect_stroke(rect, 6, (2.0, theme::LAMP), egui::StrokeKind::Outside);
}
