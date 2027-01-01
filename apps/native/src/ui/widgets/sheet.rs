//! Things that open on top: side sheets, menus, small panels and questions.
//!
//! While one is open, nothing underneath reacts. All of them close by tapping outside or with Escape.

use super::{
    focus::{following, visit},
    icon_button,
    icons::square,
    line, line_width,
    paint::{down, fade_ends, fade_into, floating, focus_ring, ground, is_menu, lamp, touched},
    Button, Icon,
};
use crate::theme::{self, size};
use eframe::egui::{
    self, accesskit::Role, pos2, style::ScrollAnimation, text::LayoutJob, vec2, Align, Align2,
    Area, Context, FocusDirection, FontId, Galley, Id, Key, LayerId, Margin, Modifiers, Order,
    Painter, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2,
};
use std::sync::Arc;

/// What is under something that opens on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Under {
    /// The window as it is, with a shadow on it: menus and small panels.
    Window,
    /// The window is dimmed: questions.
    Dimmed,
    /// The same, beside a sheet at this side.
    Sheet(Side),
}

/// How far something that opens has come, from 0 to 1. It takes 160 ms.
fn opening(ctx: &Context, id: Id) -> f32 {
    const TIME: f64 = 0.16;
    let id = id.with("opening");
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let since = ctx.data_mut(|d| {
        let (since, last): &mut (f64, u64) = d.get_temp_mut_or_insert_with(id, || (now, frame));
        if *last + 1 < frame {
            *since = now;
        }
        *last = frame;
        *since
    });
    let share = (now - since) / TIME;
    if share >= 1.0 || !theme::motion() {
        return 1.0;
    }
    theme::keep_moving(ctx);
    share.max(0.05) as f32
}

/// What screen readers call something that opens on top.
#[derive(Clone, Copy)]
struct Says<'a> {
    role: Role,
    name: &'a str,
    about: &'a str,
}

/// Show `add` on top of everything. It hears when the focus should come to its current choice; otherwise its first
/// control gets it. Returns the result of `add` and whether the user wants to leave.
fn overlay<R>(
    ctx: &Context,
    id: Id,
    under: Under,
    panel: Rect,
    says: Says,
    add: impl FnOnce(&mut Ui, bool) -> R,
) -> (R, bool) {
    // Only for fingers and the mouse: with the Tab key these surfaces would be stops without a name.
    let surface = Sense::CLICK | Sense::DRAG;
    let layer = LayerId::new(Order::Foreground, id);
    let on_top = ctx.memory_mut(|m| {
        m.set_modal_layer(layer);
        m.top_modal_layer() == Some(layer)
    });
    let arrives = visit(ctx, layer);
    let screen = ctx.content_rect();
    let area = Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .default_size(screen.size())
        .constrain(false)
        .fade_in(false);
    area.show(ctx, |ui| {
        ui.set_clip_rect(screen);
        let outside = ui.interact(screen, id.with("outside"), surface);
        ui.set_opacity(opening(ctx, id));
        if under != Under::Window {
            let dim = theme::LOW.gamma_multiply(0.72);
            ui.painter().rect_filled(screen, 0, dim);
        }
        ui.interact(panel, id.with("panel"), surface);
        if let Under::Sheet(side) = under {
            // A part of the same enamel, behind one hairline.
            ground(ui.painter(), panel);
            let edge = match side {
                Side::Left => panel.right() - 0.5,
                Side::Right => panel.left() + 0.5,
            };
            down(ui.painter(), edge, panel.y_range(), 1.0, theme::HAIR);
        } else {
            is_menu(ui);
            floating(ui.painter(), panel);
        }
        let builder = UiBuilder::new().max_rect(panel).id_salt("inside");
        let builder = builder.accessibility_role(says.role);
        let mut inside = ui.new_child(builder.accessibility_label(says.name));
        ctx.accesskit_node_builder(inside.unique_id(), |node| {
            node.set_modal();
            if !says.about.is_empty() {
                node.set_description(says.about);
            }
        });
        inside.set_clip_rect(panel);
        if arrives {
            ctx.memory_mut(|m| m.move_focus(FocusDirection::Next));
        }
        let result = add(&mut inside, arrives);
        ui.expand_to_include_rect(screen);
        let escape = on_top && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        (result, outside.clicked() || escape)
    })
    .inner
}

/// Which side of the screen a [`Sheet`] is attached to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// A panel along the side of the screen, beside a dimmed window, with a title and a cross that closes it. Its text
/// edge is that of the window, so that lamps have a margin to hang in. The content scrolls.
///
/// ```ignore
/// if state.sheet == Some(Sheet::Songs) && Sheet::new("Songs").show(ui.ctx(), |ui| { .. }) {
///     state.sheet = None;
/// }
/// ```
#[must_use = "call show"]
pub struct Sheet<'a> {
    title: &'a str,
    width: f32,
    side: Side,
}

impl<'a> Sheet<'a> {
    /// Height of the part with the title, which does not scroll.
    pub const HEAD: f32 = 88.0;

    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            width: 560.0,
            side: Side::Right,
        }
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Returns true when the sheet should close.
    pub fn show(self, ctx: &Context, add: impl FnOnce(&mut Ui)) -> bool {
        let screen = ctx.content_rect();
        let look = theme::measures(ctx);
        let width = self.width.min(screen.width() - 64.0);
        let left = match self.side {
            Side::Left => screen.left(),
            Side::Right => screen.right() - width,
        };
        let panel = Rect::from_min_size(pos2(left, screen.top()), vec2(width, screen.height()));
        let id = Id::unique(("sheet", self.title));
        let says = Says {
            role: Role::Dialog,
            name: self.title,
            about: "",
        };
        let (closed, left_it) = overlay(ctx, id, Under::Sheet(self.side), panel, says, |ui, _| {
            let head = Rect::from_min_size(panel.min, vec2(panel.width(), Self::HEAD));
            let y = head.center().y + 4.0;
            let cross = pos2(head.right() - look.right - 8.0, y);
            let closed = close_button(ui, square(cross, size::TOUCH));
            let title = pos2(head.left() + look.left, y);
            let room = cross.x - size::TOUCH - title.x;
            let font = theme::medium(size::HEADING);
            let left = Align2::LEFT_CENTER;
            line(
                ui.painter(),
                title,
                left,
                self.title,
                &font,
                theme::IVORY,
                room,
            );
            let body = panel.with_min_y(head.bottom());
            let mut inner = ui.new_child(UiBuilder::new().max_rect(body).id_salt("body"));
            inner.set_clip_rect(body);
            let out = ScrollArea::vertical()
                .id_salt(self.title)
                .auto_shrink(false)
                .show(&mut inner, |ui| {
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: look.left as i8,
                            right: look.right as i8,
                            top: 8,
                            bottom: 36,
                        })
                        .show(ui, |ui| {
                            ui.set_width(width - look.left - look.right);
                            following(ui, add);
                        });
                });
            let above = out.state.clamped_offset().y;
            let below = out.content_size.y - above - out.inner_rect.height();
            fade_ends(ui.painter(), body, [above, below]);
            closed
        });
        closed || left_it
    }
}

/// A small panel next to `anchor`, for example under the button that opened it. Returns the result of
/// `add` and whether it should close. `size` is the size of the panel; `add` gets it minus a margin. Screen readers say
/// its name.
pub fn popover<R>(
    ctx: &Context,
    name: &str,
    anchor: Rect,
    size: Vec2,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let panel = beside(ctx.content_rect(), anchor, size);
    let id = Id::unique(("popover", name));
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let title: String = first.chain(letters).collect();
    let says = Says {
        role: Role::Dialog,
        name: &title,
        about: "",
    };
    overlay(ctx, id, Under::Window, panel, says, |ui, _| {
        let mut inner = ui.new_child(UiBuilder::new().max_rect(panel.shrink2(POPOVER_MARGIN)));
        // A field that has no name of its own is what the panel is for.
        inner.name_inputs(title.as_str(), add)
    })
}

/// Space between the edge of a [`popover`] and its content, at the sides and above and below. Lamps hang in it. Lines
/// have air of their own above and below.
pub const POPOVER_MARGIN: Vec2 = vec2(28.0, 20.0);

/// Below the anchor if there is room, otherwise above it, and always on the screen.
fn beside(screen: Rect, anchor: Rect, size: Vec2) -> Rect {
    let screen = screen.shrink(8.0);
    let below = anchor.bottom() + 8.0;
    let y = if below + size.y <= screen.bottom() {
        below
    } else {
        (anchor.top() - 8.0 - size.y).max(screen.top())
    };
    let y = y.min(screen.bottom() - size.y).max(screen.top());
    let x = anchor
        .left()
        .min(screen.right() - size.x)
        .max(screen.left());
    Rect::from_min_size(Pos2::new(x, y), size)
}

/// One line of a [`menu`].
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    pub label: &'a str,
    pub icon: Option<Icon>,
    pub detail: &'a str,
    says: Option<&'a str>,
    pub checked: bool,
    pub enabled: bool,
    /// The heading it stands under, together with its neighbours of the same group. Only for [`choices`].
    pub group: &'a str,
}

impl<'a> Item<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            detail: "",
            says: None,
            checked: false,
            enabled: true,
            group: "",
        }
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// A second, quieter line.
    pub fn detail(mut self, detail: &'a str) -> Self {
        self.detail = detail;
        self
    }
    /// What screen readers say, where the second line must not be missed.
    pub fn says(mut self, words: &'a str) -> Self {
        self.says = Some(words);
        self
    }
    /// The current choice has the lamp before it.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn group(mut self, group: &'a str) -> Self {
        self.group = group;
        self
    }
}

/// What happened to a [`menu`] this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    /// Closed without choosing.
    Closed,
    Picked(usize),
}

/// A list of commands or choices next to `anchor`. Keep calling it while it is [`Choice::Open`].
pub fn menu(
    ctx: &Context,
    name: impl std::hash::Hash + std::fmt::Debug,
    anchor: Rect,
    items: &[Item],
) -> Choice {
    let screen = ctx.content_rect();
    let painter = measure(ctx);
    let extra = beside_the_words(items);
    let wide = |i: &Item| {
        let (font, small) = (label_font(), detail_font());
        line_width(&painter, i.label, &font).max(line_width(&painter, i.detail, &small)) + extra
    };
    let least = anchor.width().clamp(200.0, 320.0);
    let width = items.iter().map(wide).fold(least, f32::max);
    let plan = Plan::new(&painter, items, 1, width.min(screen.width() - 32.0), 1);
    let high = (plan.high + 2.0 * PAD).min(screen.height() - 16.0);
    let panel = beside(screen, anchor, vec2(plan.wide + 2.0 * PAD, high));
    list(ctx, name, panel, items, &plan)
}

/// A [`menu`] for choices with something to say about them, all of which can be read. It opens below `anchor` and
/// covers nothing above it, takes a second column when one is too long, and scrolls when both are.
pub fn choices(
    ctx: &Context,
    name: impl std::hash::Hash + std::fmt::Debug,
    anchor: Rect,
    items: &[Item],
) -> Choice {
    /// The descriptions break into lines here.
    const WIDEST: f32 = 400.0;
    /// However low the anchor is, so much can be seen at once.
    const LEAST: f32 = 200.0;
    let screen = ctx.content_rect().shrink(8.0);
    let painter = measure(ctx);
    let extra = beside_the_words(items);
    let wide = |i: &Item| {
        let (font, small) = (label_font(), detail_font());
        line_width(&painter, i.label, &font).max(line_width(&painter, i.detail, &small)) + extra
    };
    let least = anchor.width().clamp(200.0, 320.0);
    let width = items.iter().map(wide).fold(least, f32::max).min(WIDEST);
    let top = (anchor.bottom() + 8.0).min(screen.bottom() - LEAST);
    let room = screen.bottom() - top - 2.0 * PAD;
    let mut plan = Plan::new(&painter, items, 1, width, usize::MAX);
    if plan.high > room {
        let half = (screen.width() - 2.0 * PAD) / 2.0;
        plan = Plan::new(&painter, items, 2, width.min(half), usize::MAX);
    }
    let size = vec2(plan.wide, plan.high.min(room)) + Vec2::splat(2.0 * PAD);
    let left = anchor.left().min(screen.right() - size.x);
    let corner = pos2(left.max(screen.left()), top);
    list(ctx, name, Rect::from_min_size(corner, size), items, &plan)
}

/// Around what is in a menu.
const PAD: f32 = 6.0;
/// Of a line of a menu, without and with something to say about it.
const LOW: f32 = 48.0;
const HIGH: f32 = 60.0;
/// From the top of a line of a menu to the middle of its name, when something is said about it below.
const DOWN: f32 = 20.0;
/// Of the name of a group.
const GROUP: f32 = 40.0;
/// From the edge of a line to its words, with and without a lamp in between.
const EDGE: f32 = 18.0;
const LAMP_EDGE: f32 = 30.0;

fn label_font() -> FontId {
    theme::label(size::LABEL)
}

fn detail_font() -> FontId {
    theme::text(size::SMALL)
}

fn measure(ctx: &Context) -> Painter {
    ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("measure")))
}

/// The room that a line needs apart from its words.
fn beside_the_words(items: &[Item]) -> f32 {
    before_the_words(items) + EDGE
}

/// From the left edge of a line to its words.
fn before_the_words(items: &[Item]) -> f32 {
    let icon = items.iter().any(|i| i.icon.is_some());
    edge(items) + if icon { ICON } else { 0.0 }
}

/// An icon and the space after it.
const ICON: f32 = 32.0;

/// Lamps need room, if there is one.
fn edge(items: &[Item]) -> f32 {
    if items.iter().any(|i| i.checked) {
        LAMP_EDGE
    } else {
        EDGE
    }
}

/// Where everything in a menu goes, from its upper left corner.
struct Plan<'a> {
    cells: Vec<(Rect, Option<Arc<Galley>>)>,
    /// The first line of each group, from where its name takes its room, and the name.
    groups: Vec<(usize, f32, &'a str)>,
    wide: f32,
    high: f32,
}

impl<'a> Plan<'a> {
    /// Side by side in `columns` that are `width` wide, with as many `lines` about each as it takes, but no more.
    fn new(
        painter: &Painter,
        items: &[Item<'a>],
        columns: usize,
        width: f32,
        lines: usize,
    ) -> Self {
        let room = width - beside_the_words(items);
        let about = |item: &Item| {
            let mut job = LayoutJob::simple(item.detail.into(), detail_font(), theme::QUIET, room);
            job.wrap.max_rows = lines;
            job.wrap.break_anywhere = lines == 1;
            job.wrap.overflow_character = Some('…');
            (!item.detail.is_empty()).then(|| painter.layout_job(job))
        };
        let mut plan = Self {
            cells: Vec::with_capacity(items.len()),
            groups: vec![],
            wide: columns as f32 * width,
            high: 0.0,
        };
        for group in items.chunk_by(|a, b| a.group == b.group) {
            if !group[0].group.is_empty() {
                let first = plan.cells.len();
                plan.groups.push((first, plan.high, group[0].group));
                plan.high += GROUP;
            }
            for row in group.chunks(columns) {
                let about: Vec<_> = row.iter().map(about).collect();
                let high = |about: &Option<Arc<Galley>>| match about {
                    Some(about) => (about.size().y + HIGH - 18.0).max(HIGH),
                    None => LOW,
                };
                let high = about.iter().map(high).fold(0.0, f32::max);
                for (i, about) in about.into_iter().enumerate() {
                    let corner = pos2(i as f32 * width, plan.high);
                    let cell = Rect::from_min_size(corner, vec2(width, high));
                    plan.cells.push((cell, about));
                }
                plan.high += high;
            }
        }
        plan
    }
}

/// The menu itself, in `panel`. It begins with the current choice in sight.
fn list(
    ctx: &Context,
    name: impl std::hash::Hash + std::fmt::Debug,
    panel: Rect,
    items: &[Item],
    plan: &Plan,
) -> Choice {
    let id = Id::unique(("menu", name));
    // Whether it was there in the last frame as well.
    let now = ctx.cumulative_frame_nr();
    let before: u64 = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(id), now));
    let opens = before + 1 < now;
    let current = items.iter().position(|item| item.checked && item.enabled);
    let says = Says {
        role: Role::Menu,
        name: "",
        about: "",
    };
    let (picked, closed) = overlay(ctx, id, Under::Window, panel, says, |ui, arrives| {
        let mut picked = None;
        let mut inner = ui.new_child(UiBuilder::new().max_rect(panel.shrink(PAD)));
        let area = ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut inner, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let (_, all) = ui.allocate_space(vec2(plan.wide, plan.high));
                let (edge, words) = (edge(items), before_the_words(items));
                for (n, (item, (cell, about))) in items.iter().zip(&plan.cells).enumerate() {
                    if let Some((_, top, name)) = plan.groups.iter().find(|group| group.0 == n) {
                        let at = all.min + vec2(words, top + GROUP - 14.0);
                        group_name(ui, at, name, plan.wide - words - EDGE);
                    }
                    let row = cell.translate(all.min.to_vec2());
                    if item.checked && opens {
                        let still = ScrollAnimation::none();
                        ui.scroll_to_rect_animation(row, Some(Align::Center), still);
                    }
                    if menu_row(ui, row, n, item, about.as_ref(), edge, words) {
                        picked = Some(n);
                    }
                    // Only now that it is there: whoever arrives is led to the first line anyway, and if that had been asked
                    // for before, to the second.
                    if arrives && current == Some(n) {
                        ui.memory_mut(|m| m.request_focus(row_id(ui, n)));
                    }
                }
            });
        let (seen, all) = (area.inner_rect.height(), area.content_size.y);
        if all > seen + 1.0 {
            // A finger does not find out that there is more by hovering.
            let from = panel.top() + PAD + area.state.clamped_offset().y / all * seen;
            let bar = Rect::from_min_size(
                pos2(panel.right() - 6.0, from),
                vec2(3.0, seen / all * seen),
            );
            ui.painter().rect_filled(bar, 1.5, theme::QUIET);
            let above = area.state.clamped_offset().y;
            let more = [above, all - above - seen];
            fade_into(ui.painter(), area.inner_rect, more, |_| theme::TOUCH);
        }
        picked
    });
    match picked {
        Some(n) => Choice::Picked(n),
        None if closed => Choice::Closed,
        None => Choice::Open,
    }
}

/// Over the lines that belong together. A screen reader comes to it before them.
fn group_name(ui: &Ui, at: Pos2, name: &str, room: f32) {
    let (font, left) = (theme::text(size::SMALL), Align2::LEFT_CENTER);
    let drawn = line(ui.painter(), at, left, name, &font, theme::QUIET, room);
    let heading = ui.interact(drawn, ui.unique_id().with(("group", name)), Sense::hover());
    heading.widget_info(|| egui::WidgetInfo::labeled(Role::Heading, true, name));
}

fn row_id(ui: &Ui, n: usize) -> Id {
    ui.unique_id().with(("item", n))
}

fn menu_row(
    ui: &Ui,
    row: Rect,
    n: usize,
    item: &Item,
    about: Option<&Arc<Galley>>,
    edge: f32,
    words: f32,
) -> bool {
    let sense = if item.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(row, row_id(ui, n), sense);
    response.widget_info(|| {
        let role = egui::accesskit::Role::MenuItem;
        let words = item.says.unwrap_or(item.label);
        egui::WidgetInfo::selected(role, item.enabled, item.checked, words)
    });
    touched(ui, row, &response);
    if !item.detail.is_empty() {
        let about = |node: &mut egui::accesskit::Node| node.set_description(item.detail);
        ui.ctx().accesskit_node_builder(response.id, about);
    }
    if response.has_focus() {
        focus_ring(ui, row);
    }
    let painter = ui.painter();
    let ink = |usual| if item.enabled { usual } else { theme::ENGRAVED };
    // Names beside each other are at the same height, however much there is to say about each.
    let y = match about {
        Some(_) => row.top() + DOWN,
        None => row.center().y,
    };
    if item.checked {
        lamp(painter, pos2(row.left() + edge - 14.0, y), true, 1.0);
    }
    if let Some(icon) = item.icon {
        let at = pos2(row.left() + edge + 11.0, y);
        icon.paint(painter, square(at, 22.0), ink(theme::IVORY));
    }
    let x = row.left() + words;
    let room = row.right() - x - EDGE;
    let (at, left) = (pos2(x, y), Align2::LEFT_CENTER);
    line(
        painter,
        at,
        left,
        item.label,
        &label_font(),
        ink(theme::IVORY),
        room,
    );
    if let Some(about) = about {
        let at = pos2(x, y + 11.0);
        // The surface under a finger is lighter, and that is the row that is being read.
        let read = response.hovered() || response.has_focus();
        let ink = ink(if read { theme::CHOICE } else { theme::QUIET });
        painter.galley_with_override_text_color(at, about.clone(), ink);
    }
    response.clicked()
}

/// Ask before something is lost. `Some(true)` means go ahead, `Some(false)` means keep things as they
/// are, `None` means there is no answer yet.
pub fn confirm(ctx: &Context, title: &str, body: &str, yes: &str, no: &str) -> Option<bool> {
    ask(ctx, title, body, &[no, yes]).map(|answer| answer == 1)
}

/// A question with a button for every answer, in a row at the right. The first one changes nothing and is also the
/// answer when the user taps outside; the last one is the recommended one, which is filled. `None` until answered.
pub fn ask(ctx: &Context, title: &str, body: &str, answers: &[&str]) -> Option<usize> {
    const EDGE: f32 = 32.0;
    let width = 520.0;
    let layer = LayerId::new(Order::Foreground, Id::unique("measure"));
    let text = ctx.layer_painter(layer).layout(
        body.into(),
        theme::text(size::LABEL),
        theme::QUIET,
        width - 2.0 * EDGE,
    );
    let height = EDGE + 30.0 + 12.0 + text.size().y + 30.0 + size::TOUCH + EDGE;
    let panel = Rect::from_center_size(ctx.content_rect().center(), vec2(width, height));
    let id = Id::unique(("confirm", title));
    let says = Says {
        role: Role::AlertDialog,
        name: title,
        about: body,
    };
    let (answer, closed) = overlay(ctx, id, Under::Dimmed, panel, says, |ui, _| {
        let inside = panel.shrink(EDGE);
        let at = pos2(inside.left(), inside.top() + 15.0);
        let (font, left) = (theme::medium(24.0), Align2::LEFT_CENTER);
        line(
            ui.painter(),
            at,
            left,
            title,
            &font,
            theme::IVORY,
            inside.width(),
        );
        let below = inside.left_top() + vec2(0.0, 42.0);
        ui.painter().galley(below, text, theme::QUIET);
        let button = |i: usize| match answers.len() - 1 - i {
            0 => Button::new(answers[i]).answer(),
            _ => Button::new(answers[i]).second(),
        };
        // They end at the right, and the keys go through them as one reads.
        let wide: Vec<f32> = (0..answers.len()).map(|i| button(i).size(ui).x).collect();
        let all = wide.iter().sum::<f32>() + 12.0 * (wide.len() - 1) as f32;
        let mut corner = pos2(inside.right() - all, inside.bottom() - size::TOUCH);
        let mut picked = None;
        for (i, wide) in wide.into_iter().enumerate() {
            let rect = Rect::from_min_size(corner, vec2(wide, size::TOUCH));
            if button(i).at(ui, rect).clicked() {
                picked = Some(i);
            }
            corner.x = rect.right() + 12.0;
        }
        picked
    });
    answer.or(closed.then_some(0))
}

/// The cross that closes a sheet or a panel.
pub fn close_button(ui: &Ui, rect: Rect) -> bool {
    icon_button(Icon::Close, "Close").at(ui, rect).clicked()
}
