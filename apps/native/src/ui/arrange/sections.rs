//! Verse, chorus and so on: the row of names above the timeline, the light on their bars, and two small panels.
//!
//! The names do not stand above their bars. They are ordinary buttons in a row that scrolls, so that all of them can be
//! hit at any zoom and a screen reader finds them.

use super::{act, scene::Scene, sheets::Open, time, words, Arrange, Sight};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        ai::parts::{name_field, Chips},
        state::UiState,
        widgets::{
            form, line,
            paint::{fade_sides, Lines},
            popover, text_field, Button, Entry, POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, scroll_area::ScrollBarVisibility, vec2, Align2, Id, Key, Painter, Rect,
    ScrollArea, Sense, Ui, UiBuilder, WidgetInfo,
};
use rh_model::{Action, Chosen, SectionId, SectionSpan, SessionView, Tick, TransportState};

/// The row of names, if there is one.
pub const ROW: f32 = size::TOUCH;
/// A longer name is cut.
const WIDEST: f32 = 260.0;
/// A tap on one of these is quicker than typing.
const NAMES: [&str; 6] = ["Intro", "Verse", "Chorus", "Bridge", "Break", "Ending"];
/// As long as the core keeps.
const MAX_NAME: usize = 80;

/// The sections with a name. A mark without one only says that none goes on from there.
pub fn named(view: &SessionView) -> impl Iterator<Item = &SectionSpan> {
    view.sections.iter().filter(|s| !s.name.is_empty())
}

pub fn find(view: &SessionView, id: SectionId) -> Option<&SectionSpan> {
    view.sections.iter().find(|s| s.id == id)
}

/// `bars 13 to 20`.
fn bars(view: &SessionView, span: &SectionSpan) -> String {
    let len = span.end - span.start;
    words::bars(span.start, len, view.project.time_sig).to_lowercase()
}

impl Arrange {
    /// The names, in line with the first bar.
    pub(super) fn section_row(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        scene: &Scene,
        row: Rect,
    ) {
        let title = Rect::from_x_y_ranges(scene.text, row.y_range());
        let (at, from) = (title.left_center(), Align2::LEFT_CENTER);
        let (font, room) = (theme::text(size::SMALL), title.width());
        line(
            ui.painter(),
            at,
            from,
            "Sections",
            &font,
            theme::QUIET,
            room,
        );
        let id = ui.unique_id().with("sections title");
        let title = ui.interact(title, id, Sense::hover());
        title.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Sections"));

        let row = row.with_min_x(scene.lanes.left());
        let chosen = state.selected.section();
        // Whatever Paste has made may stand beyond the edge.
        let moved = std::mem::replace(&mut self.lit, chosen) != chosen;
        let view = studio.view();
        let mut picked = None;
        let mut part = ui.new_child(UiBuilder::new().max_rect(row).id_salt("sections"));
        part.set_clip_rect(row.intersect(ui.clip_rect()));
        // An ordinary wheel only turns up and down.
        part.style_mut().always_scroll_the_only_direction = true;
        let out = ScrollArea::horizontal()
            .id_salt("sections")
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .auto_shrink(false)
            .show(&mut part, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for span in named(view) {
                        let says = format!("{}, {}", span.name, bars(view, span));
                        let on = chosen == Some(span.id);
                        let button = Button::new(&span.name).says(&says).open(on).tag(span.id);
                        let wide = button.size(ui).x.min(WIDEST);
                        let (_, rect) = ui.allocate_space(vec2(wide, ROW));
                        let button = button.at(ui, rect);
                        if button.gained_focus() || (on && moved) {
                            button.scroll_to_me(None);
                        }
                        if button.clicked() {
                            picked = Some((span.id, span.start));
                        }
                    }
                    ui.add_space(Button::AIR);
                });
            });
        let before = out.state.clamped_offset().x;
        let after = out.content_size.x - before - out.inner_rect.width();
        fade_sides(ui.painter(), row, [before, after]);
        if let Some((id, start)) = picked {
            self.choose_section(studio, state, id, start);
        }
    }

    /// Tapping a section is the way there, also for one that Duplicate has just made and selected. Once the playhead is
    /// there, or while it has to stay where it is, another tap lets go of the section.
    fn choose_section(
        &mut self,
        studio: &mut Studio,
        state: &mut UiState,
        id: SectionId,
        start: Tick,
    ) {
        (self.slot, self.panel) = (None, None);
        let now = studio.status();
        let goes_there = matches!(now.state, TransportState::Stopped | TransportState::Playing);
        let is_there = now.tick.round() as Tick == start;
        if state.selected.section() == Some(id) && (is_there || !goes_there) {
            return state.selected.clear();
        }
        state.selected = Chosen::Section { id }.into();
        self.reveal = Some(Sight::Section(id));
        if goes_there {
            studio.dispatch(Action::Seek { tick: start });
        }
    }

    /// Light its bars on every track. A block that goes on past it is lit only as far as the section goes.
    pub(super) fn light_section(&self, painter: &Painter, scene: &Scene, span: &SectionSpan) {
        let x = |tick: Tick| scene.lanes.left() + self.axis.x(tick as f64);
        let bars = scene
            .lanes
            .with_min_x(x(span.start))
            .with_max_x(x(span.end));
        // Weak enough for the notes to keep their colours.
        painter.rect_filled(bars, 0, theme::IVORY.gamma_multiply(0.09));
        let mut edges = Lines::new(painter);
        // Quieter than the playhead, which often stands at one of them.
        for x in [bars.left(), bars.right()] {
            edges.down(x, bars.y_range(), 1.5, theme::QUIET);
        }
        edges.paint(painter);
    }

    // ------------------------------------------------------------ naming

    /// Ask for the name of a section that begins in the bar of the playhead. If one begins there already, it is that one
    /// that gets another name.
    pub(super) fn name_section(&mut self, studio: &Studio, state: &mut UiState, anchor: Rect) {
        let view = studio.view();
        let at = time::floor(studio.status().tick, view.project.time_sig.bar_ticks());
        let there = named(view).find(|s| s.start == at).map(|s| s.id);
        self.open = match there {
            Some(id) => {
                state.selected = Chosen::Section { id }.into();
                rename(view, id, anchor)
            }
            None => Some(Open::NewSection {
                at,
                anchor,
                own: String::new(),
            }),
        };
    }

    pub(super) fn rename_section(&mut self, studio: &Studio, id: SectionId, anchor: Rect) {
        self.open = rename(studio.view(), id, anchor);
    }
}

fn rename(view: &SessionView, section: SectionId, anchor: Rect) -> Option<Open> {
    let name = find(view, section)?.name.clone();
    Some(Open::Section {
        section,
        anchor,
        name,
    })
}

const INSIDE: f32 = 484.0;
const TITLE: f32 = size::TOUCH;
const FIELD: f32 = 52.0;
/// Something to do with a line about it.
const DEED: f32 = 62.0;
const GAP: f32 = 12.0;

fn title(ui: &Ui, text: &str) -> Rect {
    let area = ui.max_rect();
    let row = area.with_max_y(area.top() + TITLE);
    let (at, font) = (row.left_center(), theme::medium(size::TITLE));
    let (from, room) = (Align2::LEFT_CENTER, row.width());
    line(ui.painter(), at, from, text, &font, theme::IVORY, room);
    let id = ui.unique_id().with("title");
    let title = ui.interact(row, id, Sense::hover());
    title.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    row
}

/// The usual names in one row. Returns the one that was tapped.
fn names(ui: &Ui, top: f32, current: Option<&str>) -> Option<&'static str> {
    let area = ui.max_rect();
    let corner = pos2(area.left(), top);
    let chips = Chips::new(ui, &NAMES, corner, area.width());
    let mut picked = None;
    for (name, place) in NAMES.into_iter().zip(chips.places) {
        let button = Button::new(name);
        let button = match current {
            Some(current) => button.open(name == current),
            None => button,
        };
        if button.at(ui, place).clicked() {
            picked = Some(name);
        }
    }
    picked
}

/// Any other name. Returns true when Enter was pressed in it.
fn own_name(ui: &mut Ui, rect: Rect, text: &mut String) -> bool {
    let id = Id::unique("section name");
    let font = theme::text(size::LABEL);
    let field = text_field(ui, rect, id, text, font.clone());
    name_field(ui, id, "Own name");
    if text.chars().count() > MAX_NAME {
        *text = text.chars().take(MAX_NAME).collect();
    }
    if text.is_empty() {
        let at = pos2(rect.left() + 14.0, rect.center().y);
        let (from, room) = (Align2::LEFT_CENTER, rect.width() - 28.0);
        line(
            ui.painter(),
            at,
            from,
            "Own name",
            &font,
            theme::QUIET,
            room,
        );
    }
    field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// `at` stays what it was when this opened, even while the song plays on.
pub fn new_section(
    ui: &Ui,
    studio: &mut Studio,
    state: &mut UiState,
    at: Tick,
    anchor: Rect,
    mut own: String,
) -> Option<Open> {
    let view = studio.view();
    let bar = words::position(at, view.project.time_sig).to_lowercase();
    // The one that goes on here, and could end.
    let around = named(view).find(|s| s.start < at && at < s.end);
    let ends = around.map(|s| format!("{} stops before {bar}", s.name));
    let deed = ends.as_ref().map_or(0.0, |_| GAP + DEED);
    let high = TITLE + GAP + size::TOUCH + GAP + FIELD + deed;
    let size = vec2(INSIDE, high) + 2.0 * POPOVER_MARGIN;
    let (picked, close) = popover(ui.ctx(), "new section", anchor, size, |ui| {
        let top = title(ui, &format!("New section at {bar}"));
        let area = ui.max_rect();
        let mut picked = names(ui, top.bottom() + GAP, None).map(String::from);
        let y = top.bottom() + GAP + size::TOUCH + GAP;
        let row = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), FIELD));
        let button = Button::new("Add");
        let wide = button.size(ui).x;
        let field = row.with_max_x(row.right() + Button::AIR - wide - size::GAP);
        let enter = own_name(ui, field, &mut own);
        let place = Rect::from_min_max(pos2(field.right() + size::GAP, row.top()), row.max)
            .with_max_x(row.right() + Button::AIR);
        let is_name = !own.trim().is_empty();
        let add = button.enabled(is_name).at(ui, place).clicked();
        if is_name && (add || enter) {
            picked = Some(own.clone());
        }
        if let Some(ends) = &ends {
            let row = area.with_min_y(row.bottom() + GAP);
            let deed = Entry::deed("Section ends here").about(ends);
            if deed.at(ui, row).clicked() {
                picked = Some(String::new());
            }
        }
        picked
    });
    if let Some(name) = picked {
        act(studio, Action::AddSection { at, name });
        // It lights up, so that everybody sees how far it goes.
        let added = named(studio.view()).find(|s| s.start == at);
        if let Some(id) = added.map(|s| s.id) {
            state.selected = Chosen::Section { id }.into();
        }
        return None;
    }
    (!close).then_some(Open::NewSection { at, anchor, own })
}

pub fn section(
    ui: &Ui,
    studio: &mut Studio,
    section: SectionId,
    anchor: Rect,
    mut name: String,
) -> Option<Open> {
    let view = studio.view();
    let bar = view.project.time_sig.bar_ticks();
    let at = view.sections.iter().position(|s| s.id == section)?;
    let span = &view.sections[at];
    let (start, current) = (span.start, span.name.clone());
    // It stays a bar away from the marks on both sides. The core sees to that, and this dims the buttons.
    let before = at.checked_sub(1).map(|i| view.sections[i].start);
    let less = start - bar > before.unwrap_or(-bar);
    let more = view
        .sections
        .get(at + 1)
        .is_none_or(|s| start + bar < s.start);
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));

    let high = TITLE + GAP + size::TOUCH + GAP + FIELD + GAP + FIELD + GAP + DEED;
    let size = vec2(INSIDE, high) + 2.0 * POPOVER_MARGIN;
    let mut action = None;
    let (done, close) = popover(ui.ctx(), "rename section", anchor, size, |ui| {
        let top = title(ui, "Rename section");
        let area = ui.max_rect();
        if let Some(picked) = names(ui, top.bottom() + GAP, Some(&current)) {
            name = picked.into();
            let name = name.clone();
            action = Some(Action::RenameSection { section, name });
        }
        let row = |y: f32| Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), FIELD));
        let field = row(top.bottom() + GAP + size::TOUCH + GAP);
        let enter = own_name(ui, field, &mut name);

        let place = row(field.bottom() + GAP);
        let words = "Starts at bar";
        let font = theme::label(size::LABEL);
        let (from, room) = (Align2::LEFT_CENTER, place.width() - 200.0);
        let at = place.left_center();
        line(ui.painter(), at, from, words, &font, theme::IVORY, room);
        let steps = place.with_min_x(place.right() - 180.0);
        let number = (start / bar + 1).to_string();
        let step = form::stepper(ui, steps, words, &number, less, more);
        // Between its buttons it is only drawn.
        let id = ui.unique_id().with("start");
        let read = ui.interact(steps.shrink2(vec2(FIELD, 0.0)), id, Sense::hover());
        read.widget_info(|| WidgetInfo::labeled(Role::Status, true, format!("{words} {number}")));
        if step != 0 {
            let start = start + Tick::from(step) * bar;
            action = Some(Action::MoveSection { section, start });
        }

        let last = area.with_min_y(place.bottom() + GAP);
        let button = Button::new("Done").answer();
        let wide = button.size(ui).x;
        let corner = pos2(last.right() - wide, last.center().y - FIELD / 2.0);
        let done = Rect::from_min_size(corner, vec2(wide, FIELD));
        let deed = Entry::deed("Remove name").about("The blocks stay where they are");
        let deed = deed.at(ui, last.with_max_x(done.left() - 24.0));
        if deed.clicked() {
            action = Some(Action::RemoveSection { section });
        }
        button.at(ui, done).clicked() || enter
    });
    let gone = matches!(action, Some(Action::RemoveSection { .. }));
    match action {
        // However often it is pressed, moving is one step until the panel closes.
        Some(action @ Action::MoveSection { .. }) => studio.dispatch(action),
        Some(action) => act(studio, action),
        None => {}
    }
    let leaves = done || (close && !escaped);
    if leaves && !gone && !name.trim().is_empty() && name.trim() != current {
        act(studio, Action::RenameSection { section, name });
        return None;
    }
    if done || close || gone {
        studio.dispatch(Action::EndGesture);
        return None;
    }
    Some(Open::Section {
        section,
        anchor,
        name,
    })
}
