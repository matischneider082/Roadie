//! The bar for what is selected, the menu behind `More`, and two small panels: Tidy timing and Transpose.

use super::{
    act, editor, pick, rolling, scene, scene::Scene, sections, sheets::said, status, time, words,
    Arrange, Sight,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        state::UiState,
        widgets::{
            icon_button, line, line_width, menu, places, popover, Button, Choice, Fader, Icon,
            Item, POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{
    pos2, vec2, Align2, Area, Context, FontId, Id, Order, Painter, Rangef, Rect, Sense, Ui,
};
use rh_model::{Action, Category, Chosen, ClipInfo, RegionId, SectionSpan, Tick, PPQ};

/// A small panel above the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    More { anchor: Rect },
    Tidy { region: RegionId, anchor: Rect },
    Transpose { region: RegionId, anchor: Rect },
}

const GRIDS: [(&str, Tick); 6] = [
    ("As played", 0),
    ("1/4", PPQ),
    ("1/8", PPQ / 2),
    ("1/8 triplet", PPQ / 3),
    ("1/16", PPQ / 4),
    ("1/16 triplet", PPQ / 6),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    /// The notes of a region, or the name of a section.
    Edit,
    Copy,
    Paste,
    Duplicate,
    Select,
    More,
    Delete,
    // Behind `More`.
    Cut,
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

/// What the row is about at this moment.
#[derive(Clone, Copy)]
struct Now<'a> {
    /// Where to.
    paste: &'a str,
    /// What Paste would do there, for a line under it, and all of it for a screen reader.
    landing: Option<&'a str>,
    paste_says: &'a str,
    /// A section is selected.
    section: bool,
    selecting: bool,
}

/// So much room is kept for each of them, so that the others stand still while the playhead moves on and other things
/// are selected.
const LONGEST: Now = Now {
    paste: "Paste at bar 888",
    landing: None,
    paste_says: "",
    section: true,
    selecting: false,
};

const EARLIER: &str = "Moves the rest of the song earlier";

/// One of the row.
fn button<'a>(tool: Tool, shown: Shown, now: &Now<'a>) -> Button<'a> {
    let (word, icon) = match tool {
        // The lamp says that it is on; a glyph beside it would be one sign too many.
        Tool::Select => {
            let switch = Button::new("Select").lamp(now.selecting);
            return if shown == Shown::Full {
                switch
            } else {
                switch.over()
            };
        }
        Tool::More if shown == Shown::Full => return Button::new("More").opens(),
        Tool::Paste => {
            let button = deed(shown, now.paste, "Paste", Icon::Paste).says(now.paste_says);
            // The bar changes while the song plays, maybe under a finger.
            let button = button.known_as("Paste");
            return match now.landing {
                Some(landing) if shown == Shown::Full => button.about(landing),
                _ => button,
            };
        }
        Tool::Edit if now.section => ("Rename", Icon::Pencil),
        Tool::Edit => ("Edit", Icon::Pencil),
        Tool::Copy => ("Copy", Icon::Copy),
        Tool::Duplicate => ("Duplicate", Icon::Duplicate),
        Tool::Delete => ("Delete", Icon::Trash),
        _ => ("More", Icon::More),
    };
    let button = deed(shown, word, word, icon);
    // Regions replace what they land on, and a section makes room or closes the gap.
    let (says, about) = match tool {
        Tool::Duplicate if now.section => (DUPLICATE_SECTION, "Makes room"),
        Tool::Delete if now.section => (DELETE_SECTION, "Closes the gap"),
        _ => return button,
    };
    match shown {
        Shown::Full => button.says(says).about(about),
        _ => button.says(says),
    }
}

/// The key that does the same. Enter and Delete are about blocks.
fn key(tool: Tool, section: bool) -> Option<&'static str> {
    match tool {
        Tool::Copy => Some("Ctrl + C"),
        Tool::Paste => Some("Ctrl + V"),
        Tool::Duplicate => Some("Ctrl + D"),
        Tool::Edit if !section => Some("Enter"),
        Tool::Delete if !section => Some("Delete"),
        _ => None,
    }
}

const DUPLICATE_SECTION: &str = "Duplicate. Moves the rest of the song later";
const DELETE_SECTION: &str = "Delete. Moves the rest of the song earlier";
const CUT_SECTION: &str = "Cut. Moves the rest of the song earlier";
/// The same for both above the row, where there is no room under their words.
const SECTIONS_MOVE: &str = "Duplicate makes room, Delete closes the gap";

/// How the row is shown: a window of 1180 pixels has room for words beside their glyphs, a smaller one for words under
/// them. A panel beside the view can take even that.
const WAYS: [Shown; 4] = [Shown::Full, Shown::Under, Shown::ShortUnder, Shown::Glyph];

/// Where everything in the row stands. The name of what is selected takes as much room as any other would, for the
/// same reason.
fn lay_out(ui: &Ui, foot: Rect, left: f32) -> (Row<'static>, Shown, Vec<Rect>) {
    let row = Row {
        ends: Rangef::new(left, foot.right() - theme::measures(ui.ctx()).right),
        y: foot.center().y,
        ways: &WAYS,
    };
    let name = (row.ends.span() * 0.25 - 110.0).clamp(84.0, 180.0);
    let make = |i: usize, shown| button(ROW[i], shown, &LONGEST);
    let (mut shown, mut places) = row.place(ui, name + 28.0, ROW.len(), make);
    if shown == Shown::Glyph {
        // Rather little air after the name than no words under the glyphs.
        (shown, places) = row.place(ui, name, ROW.len(), make);
    }
    (row, shown, places)
}

/// Where the first letter of the row stands: in line with bar 1.
fn first_letter(scene: &Scene) -> f32 {
    scene.lanes.left() + time::LEAD
}

/// How many lines above the row say what its deeds will do to the rest of the song: none if the buttons have room for
/// it. `sections` and `clip` are whether there are any and whether something was copied.
pub(super) fn lines_above_foot(ui: &Ui, scene: &Scene, sections: bool, clip: bool) -> usize {
    /// As much as both need beside each other.
    const BOTH: f32 = 560.0;
    if !sections && !clip {
        return 0;
    }
    let (row, shown, _) = lay_out(ui, scene.foot, first_letter(scene));
    match shown {
        Shown::Full => 0,
        _ if sections && clip && row.ends.span() < BOTH => 2,
        _ => 1,
    }
}

/// `Chorus, moves the rest later`, in so much room. A long name is cut, and never what will happen.
fn landing(painter: &Painter, clip: &ClipInfo, font: &FontId, room: f32) -> String {
    let (mut name, lands) = (words::copied(clip), words::landing(clip));
    let mut said = format!("{name}, {lands}");
    while line_width(painter, &said, font) > room && name.pop().is_some() {
        said = format!("{}…, {lands}", name.trim_end());
    }
    said
}

/// Where Paste puts things: at the start of the bar that the playhead is in.
pub(super) fn bar_of_the_playhead(studio: &Studio) -> Tick {
    let bar = studio.view().project.time_sig.bar_ticks();
    time::floor(studio.status().tick, bar)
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
        let view = studio.view();
        let project = &view.project;
        let found = pick::found(project, state.selected.regions());
        let section = state.selected.section();
        let section = section.and_then(|id| sections::find(view, id));
        let nothing = found.is_empty() && section.is_none();
        let clip = view.clip.as_ref();
        if nothing {
            self.panel = None;
            let empty = project.tracks.iter().all(|t| t.regions.is_empty());
            if empty && clip.is_none() && !state.selecting {
                return;
            }
        }
        let [name, about, says] = self.said(studio, state, &found, section);
        let offered = |tool| match tool {
            Tool::Select => true,
            Tool::Paste => clip.is_some(),
            Tool::Edit => found.len() == 1 || section.is_some(),
            _ => !nothing,
        };
        // While a finger is on it, it goes where it said.
        let at = self.aimed.take();
        let at = at.unwrap_or_else(|| bar_of_the_playhead(studio));
        let place = words::position(at, project.time_sig).to_lowercase();
        let paste = format!("Paste at {place}");
        let paste_says = clip.map_or(String::new(), |clip| {
            let (name, lands) = (words::copied(clip), words::landing(clip));
            format!("{paste}. {name}, {lands}")
        });

        let left = first_letter(scene);
        // Together with the lines above it, if there are any.
        let bar = scene.foot.with_min_x(left - Button::AIR);
        let all = bar.with_min_y(scene.lanes.bottom());
        let area = Area::new(Id::unique("region actions"))
            .order(Order::Middle)
            .fixed_pos(all.min)
            .constrain(false)
            .fade_in(false);
        let (picked, aimed) = area
            .show(ui.ctx(), |ui| {
                ui.set_clip_rect(all);
                ui.allocate_rect(all, Sense::CLICK | Sense::DRAG);
                let (row, shown, places) = lay_out(ui, bar, left);
                // As far as the first of them.
                let mut there = ROW.iter().zip(&places).filter(|(tool, _)| offered(**tool));
                let end = there.next().map_or(row.ends.max, |(_, place)| place.left());
                let room = end - left - 8.0;
                let small = theme::text(size::SMALL);
                let (font, ink) = match nothing {
                    true => (small.clone(), theme::QUIET),
                    false => (theme::medium(size::LABEL), theme::IVORY),
                };
                let (painter, from) = (ui.painter(), Align2::LEFT_CENTER);
                let place = |dy: f32| pos2(left, row.y + dy);
                // One line alone stands beside the words of the buttons.
                let first = if about.is_empty() { 0.0 } else { -10.0 };
                line(painter, place(first), from, &name, &font, ink, room);
                // Beside a panel in a small window the numbers have to do.
                let numbers = about.strip_prefix("Bars ");
                let fits = line_width(painter, &about, &small) <= room;
                let about = numbers.filter(|_| !fits).unwrap_or(&about);
                line(
                    painter,
                    place(12.0),
                    from,
                    about,
                    &small,
                    theme::QUIET,
                    room,
                );
                let words = Rect::from_min_max(pos2(left, bar.top()), pos2(end, bar.bottom()));
                status(ui, words, "selected", &says);

                let font = theme::label(size::SMALL);
                // Of the lines above the row, the lowest first.
                let above = |n: f32| bar.top() - 9.0 - n * scene::LINE_ABOVE_FOOT;
                let mut above_room = row.ends.span();
                if section.is_some() && shown != Shown::Full {
                    let text = SECTIONS_MOVE;
                    let at = if lines_above_foot(ui, scene, true, clip.is_some()) > 1 {
                        pos2(left, above(1.0))
                    } else {
                        // From Duplicate on, so that it stays when Paste gets its own words beside it.
                        let wide = line_width(painter, text, &font);
                        let word = places[3].left() + Button::OVER_AIR;
                        let x = word.min(row.ends.max - wide).max(left);
                        above_room = x - left - 16.0;
                        pos2(x, above(0.0))
                    };
                    let room = row.ends.max - at.x;
                    line(painter, at, from, text, &font, theme::QUIET, room);
                }
                let will = clip.map(|clip| {
                    let room = if shown == Shown::Full {
                        places[2].width() + 2.0 * Button::OVERHANG
                    } else {
                        // The colon and the space are less than eight.
                        above_room - line_width(painter, &paste, &font) - 8.0
                    };
                    landing(painter, clip, &font, room)
                });
                if let Some(will) = will.as_ref().filter(|_| shown != Shown::Full) {
                    let (text, at) = (format!("{paste}: {will}"), pos2(left, above(0.0)));
                    line(painter, at, from, &text, &font, theme::QUIET, above_room);
                }
                let now = Now {
                    paste: &paste,
                    landing: will.as_deref(),
                    paste_says: &paste_says,
                    section: section.is_some(),
                    selecting: state.selecting,
                };
                let (mut picked, mut aimed) = (None, None);
                for (tool, rect) in ROW.into_iter().zip(places) {
                    if !offered(tool) {
                        continue;
                    }
                    let button = button(tool, shown, &now).key(key(tool, now.section));
                    let response = button.at(ui, rect);
                    if std::mem::take(&mut self.back_to_row) {
                        response.request_focus();
                    }
                    if tool == Tool::Paste && response.is_pointer_button_down_on() {
                        aimed = Some(at);
                    }
                    if response.clicked() {
                        picked = Some((tool, rect));
                    }
                }
                (picked, aimed)
            })
            .inner;
        self.aimed = aimed;
        match picked {
            Some((Tool::Paste, _)) => self.paste(studio, state, at),
            Some((tool, anchor)) => self.use_tool(ui.ctx(), studio, state, tool, anchor),
            None => {}
        }
    }

    /// What is selected, in two lines and in one for a screen reader. If nothing is, what to do about it.
    fn said(
        &self,
        studio: &Studio,
        state: &UiState,
        found: &[(usize, &rh_model::Region)],
        section: Option<&SectionSpan>,
    ) -> [String; 3] {
        let project = &studio.view().project;
        let sig = project.time_sig;
        if let Some(span) = section {
            let bars = words::bars(span.start, span.end - span.start, sig);
            let says = format!("Section {}, {}", span.name, bars.to_lowercase());
            return [span.name.clone(), bars, says];
        }
        let Some(group) = pick::Group::of(found) else {
            let (first, second) = if state.selecting {
                (
                    "Tap blocks to select them, or draw a box.",
                    "Two fingers scroll.",
                )
            } else if sections::named(studio.view()).next().is_some() {
                (
                    "Tap a block to move, loop or edit it.",
                    "Tap a section to select all of it.",
                )
            } else {
                ("Tap a block to move, loop or edit it.", "")
            };
            let says = format!("Nothing selected. {first} {second}");
            return [first.into(), second.into(), says.trim_end().into()];
        };
        let bars = words::bars(group.start, group.end - group.start, sig);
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

    fn use_tool(
        &mut self,
        ctx: &Context,
        studio: &mut Studio,
        state: &mut UiState,
        tool: Tool,
        anchor: Rect,
    ) {
        if let (Tool::Edit, Some(section)) = (tool, state.selected.section()) {
            return self.rename_section(studio, section, anchor);
        }
        let one = state.selected.only();
        match (tool, one) {
            (Tool::Edit, Some(region)) => {
                self.open_editor(studio, state, region);
                // Whoever came with the keys goes on to the notes.
                ctx.memory_mut(|m| {
                    if m.focused().is_some() {
                        m.request_focus(editor::keys::place());
                    }
                });
            }
            (Tool::Copy, _) => self.copy(ctx, studio, state),
            (Tool::Cut, _) => self.cut(ctx, studio, state),
            (Tool::Duplicate, _) => self.duplicate(studio, state),
            (Tool::Select, _) => {
                state.selecting = !state.selecting;
                self.slot = None;
            }
            (Tool::More, _) => self.panel = Some(Panel::More { anchor }),
            (Tool::Delete, _) => self.delete(studio, state),
            (Tool::Split, Some(region)) => {
                let at = self.split_here(studio);
                act(studio, Action::SplitRegion { region, at });
            }
            (Tool::Tidy, Some(region)) => self.panel = Some(Panel::Tidy { region, anchor }),
            (Tool::Transpose, Some(region)) if on_drums(studio, region) => {
                // Refused, and the notice says why.
                let semitones = 0;
                act(studio, Action::TransposeRegion { region, semitones });
            }
            (Tool::Transpose, Some(region)) => {
                self.panel = Some(Panel::Transpose { region, anchor });
            }
            (Tool::Mute, _) => {
                let muted = !all_muted(studio, state);
                let regions = state.selected.regions().to_vec();
                act(studio, Action::MuteRegions { regions, muted });
            }
            _ => {}
        }
    }

    /// Where `Split at playhead` cuts now.
    fn split_here(&self, studio: &Studio) -> Tick {
        let beat = studio.view().project.time_sig.beat_ticks();
        split_at(studio.status().tick, rolling(studio), beat)
    }

    pub(super) fn copy(&self, ctx: &Context, studio: &mut Studio, state: &UiState) {
        if !state.selected.is_empty() {
            let what = state.selected.what().clone();
            act(studio, Action::Copy { what });
            say_what_was_copied(ctx, studio);
        }
    }

    /// What was selected leaves the selection by itself. If it could not be cut, it stays selected.
    pub(super) fn cut(&self, ctx: &Context, studio: &mut Studio, state: &UiState) {
        let before = studio.view().revision;
        if !state.selected.is_empty() {
            let what = state.selected.what().clone();
            act(studio, Action::Cut { what });
        }
        if studio.view().revision != before {
            say_what_was_copied(ctx, studio);
        }
    }

    pub(super) fn paste(&mut self, studio: &mut Studio, state: &mut UiState, at: Tick) {
        self.make(studio, state, Action::Paste { at });
    }

    pub(super) fn duplicate(&mut self, studio: &mut Studio, state: &mut UiState) {
        if !state.selected.is_empty() {
            let what = state.selected.what().clone();
            self.make(studio, state, Action::Duplicate { what });
        }
    }

    /// The copies are selected afterwards, so that they can be moved or repeated at once.
    fn make(&mut self, studio: &mut Studio, state: &mut UiState, action: Action) {
        let before = studio.view().revision;
        act(studio, action);
        let view = studio.view();
        if view.revision == before {
            // Refused. What an earlier one has made is still there.
            return;
        }
        let Some(made) = view.made.clone() else {
            return;
        };
        self.reveal = match &made {
            Chosen::Section { id } => Some(Sight::Section(*id)),
            Chosen::Regions { ids } => pick::Group::of(&pick::found(&view.project, ids))
                .map(|group| Sight::Region(group.first)),
        };
        self.slot = None;
        state.selected = made.into();
    }

    pub(super) fn delete(&mut self, studio: &mut Studio, state: &mut UiState) {
        let what = state.selected.what().clone();
        act(studio, Action::Delete { what });
    }

    /// The menu behind `More`. Several regions can only be muted together or cut out, and a section only the latter.
    fn more(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState, anchor: Rect) {
        let project = &studio.view().project;
        let mute = match all_muted(studio, state) {
            true => Item::new("Unmute").icon(Icon::Speaker),
            false => Item::new("Mute").icon(Icon::Mute),
        };
        let is_section = state.selected.section().is_some();
        let cut = Item::new("Cut").icon(Icon::Cut);
        let cut = match is_section {
            true => cut.detail(EARLIER).says(CUT_SECTION),
            false => cut,
        };
        let mut items = vec![(Tool::Cut, cut)];
        let one = state.selected.only();
        if let Some((_, region)) = one.and_then(|id| scene::find(project, id)) {
            let at = self.split_here(studio);
            let inside = region.start < at && at < region.start + region.len;
            let split = Item::new("Split at playhead").icon(Icon::Split);
            let transpose = Item::new("Transpose").icon(Icon::Transpose);
            // Whoever chooses one of them all the same is told the rest.
            let split = match inside {
                true => split,
                false => split.detail("The playhead is not in this block"),
            };
            let transpose = match on_drums(studio, region.id) {
                true => transpose.detail("Drums stay where they are"),
                false => transpose,
            };
            items.push((Tool::Split, split));
            items.push((Tool::Tidy, Item::new("Tidy timing").icon(Icon::Clock)));
            items.push((Tool::Transpose, transpose));
        }
        if !is_section {
            items.push((Tool::Mute, mute));
        }
        let (tools, items): (Vec<Tool>, Vec<Item>) = items.into_iter().unzip();
        match menu(ui.ctx(), "more deeds", anchor, &items) {
            Choice::Open => {}
            Choice::Closed => self.panel = None,
            Choice::Picked(i) => {
                self.panel = None;
                self.use_tool(ui.ctx(), studio, state, tools[i], anchor);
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

/// egui hears Ctrl + V only while the clipboard of the system holds something. And whoever pastes it elsewhere finds out
/// what it was.
fn say_what_was_copied(ctx: &Context, studio: &Studio) {
    if let Some(clip) = &studio.view().clip {
        ctx.copy_text(format!("Copied in Roadie: {}", words::copied(clip)));
    }
}

fn on_drums(studio: &Studio, region: RegionId) -> bool {
    let project = &studio.view().project;
    scene::find(project, region)
        .is_some_and(|(row, _)| project.tracks[row].patch.category == Category::Drums)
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
        .icon_size(18.0)
        .known_as("Listen");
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

/// Above `Done`, which ends it: what a panel changes counts at once.
const ABOVE_DONE: f32 = 12.0;

fn done(ui: &Ui) -> bool {
    let (area, button) = (ui.max_rect(), Button::new("Done").answer());
    let corner = area.max - button.size(ui);
    button
        .at(ui, Rect::from_min_max(corner, area.max))
        .clicked()
}

/// Close to the beat, and still played by somebody.
const FOUND_STRENGTH: f32 = 0.8;

fn tidy(ui: &Ui, studio: &mut Studio, region: RegionId, anchor: Rect) -> bool {
    let project = &studio.view().project;
    let Some((row, found)) = scene::find(project, region) else {
        return true;
    };
    let track = project.tracks[row].id;
    let (start, was) = (found.start, found.quantize);
    let high = size::TOUCH + 12.0 + 52.0 + 16.0 + FADER + ABOVE_DONE + size::TOUCH;
    let size = vec2(620.0, high) + 2.0 * POPOVER_MARGIN;
    let (mut find, mut finished) = (false, false);
    let (now, close) = popover(ui.ctx(), "tidy timing", anchor, size, |ui| {
        panel_head(ui, studio, "Tidy timing", start);
        let area = ui.max_rect();
        let mut now = was;
        let row = Rect::from_min_size(
            pos2(area.left(), area.top() + size::TOUCH + 12.0),
            vec2(area.width(), 52.0),
        );
        let fix = Button::new("Fix it");
        let left = row.left() - Button::AIR;
        let right = left + fix.size(ui).x;
        let place = Rect::from_x_y_ranges(left..=right, row.y_range());
        find = fix.at(ui, place).clicked();
        let labels = GRIDS.map(|(label, _)| label);
        let active = GRIDS.iter().position(|(_, g)| *g == was.grid);
        if let Some(i) = places(ui, row.with_min_x(right + 12.0), "grid", &labels, active) {
            now.grid = GRIDS[i].1;
        }
        let corner = pos2(area.left(), row.bottom() + 16.0);
        let below = Rect::from_min_size(corner, vec2(area.width(), FADER));
        if was.grid == 0 {
            let words = "Choose a grid, or tap Fix it to find the one you played in.";
            said(ui, below, words, "");
        } else {
            const BETWEEN: f32 = 32.0;
            let half = (area.width() - BETWEEN) / 2.0;
            let left = below.with_max_x(below.left() + half);
            share(ui, left, "Strength", &mut now.strength);
            let right = left.translate(vec2(half + BETWEEN, 0.0));
            share(ui, right, "Swing", &mut now.swing);
        }
        finished = done(ui);
        now
    });
    if find {
        studio.dispatch(Action::FixTiming {
            track,
            region: Some(region),
            strength: FOUND_STRENGTH,
        });
    } else if now != was {
        studio.dispatch(Action::QuantizeRegion {
            region,
            quantize: now,
        });
    }
    close || finished
}

fn transpose(ui: &Ui, studio: &mut Studio, region: RegionId, anchor: Rect) -> bool {
    let Some((_, found)) = scene::find(&studio.view().project, region) else {
        return true;
    };
    let (start, was) = (found.start, found.transpose);
    let high = size::TOUCH + 12.0 + 60.0 + ABOVE_DONE + size::TOUCH;
    let size = vec2(620.0, high) + 2.0 * POPOVER_MARGIN;
    let mut finished = false;
    let (now, close) = popover(ui.ctx(), "transpose", anchor, size, |ui| {
        panel_head(ui, studio, "Transpose", start);
        let area = ui.max_rect();
        let row = Rect::from_min_size(
            pos2(area.left(), area.top() + size::TOUCH + 12.0),
            vec2(area.width(), 60.0),
        );
        let steps = [
            (Button::new("Octave down").icon(Icon::ChevronDown), -12),
            (icon_button(Icon::Minus, "Semitone down"), -1),
            (icon_button(Icon::Plus, "Semitone up"), 1),
            (Button::new("Octave up").icon(Icon::ChevronUp), 12),
        ];
        let wide = (steps.each_ref()).map(|(button, _)| button.size(ui).x.max(row.height()));
        let (from, to) = (row.left() - Button::AIR, row.right() + Button::AIR);
        let lefts = [
            from,
            from + wide[0] + size::GAP,
            to - wide[3] - size::GAP - wide[2],
            to - wide[3],
        ];
        let mut now = was as i32;
        for (((button, by), wide), left) in steps.into_iter().zip(wide).zip(lefts) {
            let place = Rect::from_min_size(pos2(left, row.top()), vec2(wide, row.height()));
            now += by * button.at(ui, place).clicked() as i32;
        }
        let between = Rect::from_x_y_ranges(lefts[1] + wide[1]..=lefts[2], row.y_range());
        let words = words::transposed(was);
        line(
            ui.painter(),
            between.center(),
            Align2::CENTER_CENTER,
            &words,
            &theme::label(size::LABEL),
            theme::IVORY,
            between.width(),
        );
        status(ui, between, "transposed", &words);
        finished = done(ui);
        now.clamp(-48, 48) as i8
    });
    if now != was {
        studio.dispatch(Action::TransposeRegion {
            region,
            semitones: now,
        });
    }
    close || finished
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_has_room_for_the_whole_row() {
        use eframe::egui::{Context, Pos2, RawInput};
        // The last two are beside a panel.
        for (window, wide, wanted) in [
            (1140.0, 1140.0, Shown::Under),
            (1180.0, 1180.0, Shown::Full),
            (1536.0, 1536.0, Shown::Full),
            (1180.0, 780.0, Shown::ShortUnder),
            (1140.0, 740.0, Shown::ShortUnder),
        ] {
            let ctx = Context::default();
            theme::install(&ctx);
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(window, 500.0));
            let area = screen.with_max_x(wide);
            let mut laid = None;
            let input = RawInput {
                screen_rect: Some(screen),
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
    fn a_long_name_is_cut_and_never_what_paste_will_do() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let font = theme::label(size::SMALL);
            let said = |name: &str, room: f32| {
                let clip = ClipInfo {
                    name: name.into(),
                    section: true,
                    regions: 5,
                    len: 8 * 4 * PPQ,
                };
                let said = landing(ui.painter(), &clip, &font, room);
                assert!(line_width(ui.painter(), &said, &font) <= room, "{said}");
                said
            };
            assert_eq!(said("Chorus", 187.0), "Chorus, moves the rest later");
            let long = said("The part with the choir and all the bells", 187.0);
            assert!(long.starts_with("The part") && long.ends_with("…, moves the rest later"));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn a_moving_playhead_cuts_on_the_beat() {
        assert_eq!(split_at(1003.4, false, PPQ), 1003);
        assert_eq!(split_at(1003.4, true, PPQ), 960);
    }
}
