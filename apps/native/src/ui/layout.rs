//! Layout preferences live on the device. Only move hit regions, never change a MIDI binding or a song.
use super::{
    frame::aloud,
    widgets::{
        focus_ring, line, line_width,
        paint::{across, touched},
        popover, Button, POPOVER_MARGIN,
    },
};
use crate::{
    files::Workspace,
    studio::Studio,
    theme::{self, size, Measures},
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Color32, Context, CursorIcon, Pos2, Rect, Response, Sense,
    Ui, WidgetInfo,
};
use rh_model::MACRO_NAMES;

/// How high the line with the transport is.
const TRANSPORT: f32 = 72.0;
/// Between the edge of the window and what can be touched, as above the transport.
const EDGE: f32 = 6.0;

pub fn content(window: Rect, look: &Measures, layout: Workspace) -> Rect {
    let views = look.content - TRANSPORT;
    // The line with the views stands at the edge of the window when the transport is at the other end.
    let (above, below) = match (layout.transport_bottom, layout.views_bottom) {
        (false, false) => (TRANSPORT + views, 0.0),
        (true, false) => (EDGE + views, TRANSPORT),
        (false, true) => (TRANSPORT, views + EDGE),
        (true, true) => (0.0, views + TRANSPORT),
    };
    window
        .with_min_y(window.top() + above)
        .with_max_y(window.bottom() - below)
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

/// How wide it is inside the panel: the places and the order of the sliders, or the order of the commands.
const PLACES: f32 = 476.0;
const COMMANDS: f32 = 700.0;
/// The button that closes it.
const DONE: f32 = 100.0;
/// Heights in the panel: a title, the name of a place above its two sides, and the line that says why a choice waits.
const TITLE: f32 = 28.0;
const CAPTION: f32 = 22.0;
const REASON: f32 = 22.0;
/// Between two parts of a page.
const APART: f32 = 8.0;
/// One place and the space above it, so that its name belongs to what is below.
const PLACE: f32 = 6.0 + CAPTION + size::TOUCH;
const SIDES: f32 = 2.0 * PLACE;
/// Both pages are as high, so that nothing jumps away from under a finger.
const HIGH: f32 = 2.0 * (TITLE + APART + size::TOUCH) + SIDES + REASON;
/// The commands are in so many columns.
const COLUMNS: usize = 5;
/// What stands on one of two sides, two in a column. The second is its name for screen readers, by which the tests of
/// the window find it.
const SIDED: [(&str, &str); 6] = [
    ("Transport", "Transport"),
    ("Views", "Views"),
    ("Neck or keys", "Neck or keys"),
    ("Sound name", "Patch display"),
    ("Sliders", "MIDI controls"),
    ("Roadie and Session", "Roadie and Session"),
];

/// Where the panel opened. It stays there until it is closed, even when the word Layout moves away.
#[derive(Clone, Copy)]
struct Spot {
    left: f32,
    /// The word was at the lower edge of the window.
    low: bool,
}

impl Spot {
    /// The edge of what is free wherever the two lines are: Stop has to be in reach at all times.
    fn anchor(self, ctx: &Context) -> Rect {
        let (window, line) = (ctx.content_rect(), theme::measures(ctx).content);
        let row = if self.low {
            window.bottom() - line..=window.bottom()
        } else {
            window.top()..=window.top() + line
        };
        Rect::from_x_y_ranges(self.left..=self.left, row)
    }
}

#[derive(Default)]
pub struct Editor {
    spot: Option<Spot>,
    selected: Option<usize>,
    midi: bool,
    /// What a reset has taken, for as long as the panel is open.
    before: Option<Workspace>,
    /// The two names that have changed places last.
    swapped: Option<[&'static str; 2]>,
    /// Why the sliders are where they are now, whichever side they should be on.
    pub sliders_stay: Option<&'static str>,
    /// The two buttons that change their words, after a key was pressed on them.
    regain: [bool; 2],
}

impl Editor {
    pub fn open(&self) -> bool {
        self.spot.is_some()
    }

    pub fn button(&mut self, ui: &Ui, at: Pos2) -> f32 {
        let button = Button::new("Layout").opens();
        let size = button.size(ui);
        let rect = Rect::from_min_size(at - vec2(0.0, size.y / 2.0), size);
        if button.at(ui, rect).clicked() {
            let low = rect.center().y > ui.ctx().content_rect().center().y;
            let left = rect.left();
            self.spot = Some(Spot { left, low });
        }
        rect.right()
    }

    pub fn show(&mut self, ctx: &Context, studio: &mut Studio) {
        let Some(spot) = self.spot else { return };
        let mut layout = studio.workspace();
        let width = if self.midi { COMMANDS } else { PLACES };
        let panel = vec2(width, HIGH) + 2.0 * POPOVER_MARGIN;
        let (done, close) = popover(ctx, "layout", spot.anchor(ctx), panel, |ui| {
            let area = ui.max_rect();
            if self.midi {
                let title = "Order of the commands in Hands-free";
                let step = vec2((COMMANDS + 2.0 * Button::AIR) / COLUMNS as f32, size::TOUCH);
                let first = area.min + vec2(-Button::AIR, TITLE);
                let all = layout.midi.iter().enumerate().map(|(i, index)| {
                    let cell = vec2((i % COLUMNS) as f32, (i / COLUMNS) as f32);
                    let word = super::guitar::learn::target(*index).1;
                    let around = Rect::from_min_size(first + cell * step, step);
                    Word {
                        says: format!("Move MIDI {word}"),
                        word,
                        left: around.left() + Button::AIR,
                        around,
                        about: "",
                    }
                });
                let all = all.collect();
                self.order(ui, area, title, all, &mut layout.midi);
            } else {
                self.places(ui, area, &mut layout);
                let part = area.with_min_y(area.top() + TITLE + SIDES + REASON + APART);
                let start = part.left_top() + vec2(0.0, TITLE + size::TOUCH / 2.0);
                let names = layout.controls.map(|index| MACRO_NAMES[index]);
                let font = theme::label(size::LABEL);
                let wide = |name: &&str| line_width(ui.painter(), name, &font);
                let free = area.width() - names.iter().map(wide).sum::<f32>();
                let gap = free / (names.len() - 1) as f32;
                let all = beside_each_other(ui, start, gap, "Move", &names);
                self.order(ui, part, "Order of the sliders", all, &mut layout.controls);
            }
            // As wide on both pages: the way back stands where the way to the other page was.
            let bottom = area.with_min_y(area.bottom() - size::TOUCH);
            let bottom = bottom.with_max_x(area.left() + PLACES);
            let resets = ["Reset layout", "Put my layout back"].map(Button::new);
            let wide = resets.iter().map(|button| button.size(ui).x);
            let widest = wide.fold(0.0, f32::max) - Button::AIR;
            let [reset, put_back] = resets;
            let reset = if self.before.is_some() {
                put_back
            } else {
                reset
            };
            let changed = self.before.is_some() || layout != Workspace::default();
            let at = bottom.translate(vec2(-Button::AIR, 0.0));
            let at = at.with_max_x(at.left() + reset.size(ui).x);
            if reset
                .enabled(changed)
                .at(ui, at)
                .keeps_the_keys(&mut self.regain[0])
                .clicked()
            {
                layout = match self.before.take() {
                    Some(mine) => mine,
                    None => {
                        self.before = Some(layout);
                        Workspace::default()
                    }
                };
                self.swapped = None;
                self.selected = None;
            }
            let switch = Button::new(if self.midi {
                "Controls"
            } else {
                "Order of the commands"
            });
            // In the middle of what the other two leave, whichever words the first one has now.
            let free = bottom.with_min_x(bottom.left() + widest);
            let free = free.with_max_x(bottom.right() - DONE);
            let at = Rect::from_center_size(free.center(), switch.size(ui));
            if switch
                .at(ui, at)
                .keeps_the_keys(&mut self.regain[1])
                .clicked()
            {
                self.swapped = None;
                self.selected = None;
                self.midi = !self.midi;
            }
            let end = area.with_min_y(bottom.top());
            Button::new("Done")
                .answer()
                .at(ui, end.with_min_x(end.right() - DONE))
                .clicked()
        });
        if layout != studio.workspace() {
            studio.place_workspace(layout);
        }
        if done || close {
            *self = Self::default();
        }
    }

    /// On which side everything stands: the bars in the first column, and what is in the views in the others.
    fn places(&self, ui: &Ui, area: Rect, layout: &mut Workspace) {
        let column = area.width() / 3.0;
        title(ui, area, "Bars");
        title(
            ui,
            area.with_min_x(area.left() + column),
            "Play and side panels",
        );
        let mut instrument_bottom = !layout.instrument_top;
        let values = [
            &mut layout.transport_bottom,
            &mut layout.views_bottom,
            &mut instrument_bottom,
            &mut layout.patch_bottom,
            &mut layout.controls_left,
            &mut layout.panel_left,
        ];
        let stay = self.sliders_stay.unwrap_or_default();
        for (i, (value, (name, says))) in values.into_iter().zip(SIDED).enumerate() {
            // The last column moves from left to right.
            let horizontal = i / 2 == 2;
            let below = TITLE + (i % 2 + 1) as f32 * PLACE - CAPTION - size::TOUCH;
            let corner = area.min + vec2(column * (i / 2) as f32, below);
            let at = corner + vec2(0.0, CAPTION / 2.0);
            quiet(ui, at, name, column);
            let sides = if horizontal {
                ["Left", "Right"]
            } else {
                ["Top", "Bottom"]
            };
            let slot = usize::from(*value != horizontal);
            let start = corner + vec2(0.0, CAPTION + size::TOUCH / 2.0);
            let mut all = beside_each_other(ui, start, 34.0, says, &sides);
            if name == "Sliders" {
                all.iter_mut().for_each(|word| word.about = stay);
            }
            let act = words(ui, &all, Some(slot), theme::CHOICE);
            if let Some(Act::Tap(side) | Act::Drop { on: side, .. }) = act {
                *value = (side == 1) != horizontal;
            }
        }
        layout.instrument_top = !instrument_bottom;
        let at = area.min + vec2(0.0, TITLE + SIDES + REASON / 2.0);
        quiet(ui, at, stay, area.width());
    }

    /// Names that can change places, under a title and beside what to do with them.
    fn order(
        &mut self,
        ui: &Ui,
        area: Rect,
        name: &str,
        all: Vec<Word<'static>>,
        order: &mut [usize],
    ) {
        let swap = match words(ui, &all, self.selected, theme::IVORY) {
            Some(Act::Tap(i)) => {
                self.swapped = None;
                let first = self.selected.take();
                if first.is_none() {
                    self.selected = Some(i);
                }
                first.map(|first| (first, i))
            }
            Some(Act::Drop { from, on }) => {
                self.selected = None;
                Some((from, on))
            }
            None => None,
        };
        if let Some((a, b)) = swap.filter(|(a, b)| a != b) {
            self.swapped = Some([all[a].word, all[b].word]);
            order.swap(a, b);
        }
        let hint = match (self.selected, self.swapped) {
            (Some(i), _) => format!("Tap another name to swap it with {}.", all[i].word),
            (None, Some([a, b])) => format!("{a} and {b} have changed places."),
            (None, None) => "Tap two names to swap them, or drag one.".to_string(),
        };
        let title = title(ui, area, name);
        let at = pos2(title.right() + 16.0, title.center().y);
        let place = quiet(ui, at, &hint, area.right() - at.x);
        let said = ui.interact(place, ui.unique_id().with("hint"), Sense::hover());
        said.widget_info(|| WidgetInfo::labeled(Role::Status, true, &hint));
        if self.selected.is_some() || self.swapped.is_some() {
            aloud(ui, &said, false);
        }
    }
}

/// A button whose words change when it is pressed is another one for egui. For somebody with the keys it is the same.
trait KeepsTheKeys {
    fn keeps_the_keys(self, regain: &mut bool) -> Self;
}

impl KeepsTheKeys for Response {
    fn keeps_the_keys(self, regain: &mut bool) -> Self {
        if std::mem::take(regain) {
            self.request_focus();
        }
        *regain = self.clicked() && self.has_focus();
        self
    }
}

/// The name of a part of the panel, at its top.
fn title(ui: &Ui, part: Rect, words: &str) -> Rect {
    let at = part.left_top() + vec2(0.0, TITLE / 2.0);
    let (font, ink) = (theme::medium(size::LABEL), theme::IVORY);
    let from = Align2::LEFT_CENTER;
    line(ui.painter(), at, from, words, &font, ink, part.width())
}

fn quiet(ui: &Ui, at: Pos2, words: &str, room: f32) -> Rect {
    let (font, ink) = (theme::text(size::SMALL), theme::QUIET);
    let from = Align2::LEFT_CENTER;
    line(ui.painter(), at, from, words, &font, ink, room)
}

/// A word that is tapped, or dragged onto one of its neighbours.
struct Word<'a> {
    word: &'a str,
    /// Its name and what else there is to say, for screen readers.
    says: String,
    about: &'a str,
    /// What can be touched, and where the word begins in it.
    around: Rect,
    left: f32,
}

/// What became of a few words.
enum Act {
    Tap(usize),
    /// One was let go on another, or on itself.
    Drop {
        from: usize,
        on: usize,
    },
}

/// The first word begins here, at half of its height, and each can be touched half the way to its neighbours, as in
/// every row of places.
fn beside_each_other<'a>(
    ui: &Ui,
    start: Pos2,
    gap: f32,
    of: &str,
    names: &[&'a str],
) -> Vec<Word<'a>> {
    let font = theme::label(size::LABEL);
    let mut from = None;
    let word = |word: &&'a str| {
        let wide = line_width(ui.painter(), word, &font);
        let cell = (wide + gap).max(size::TOUCH);
        let air = (cell - wide) / 2.0;
        let left = *from.get_or_insert(start.x - air);
        from = Some(left + cell);
        let corner = pos2(left, start.y - size::TOUCH / 2.0);
        Word {
            word,
            says: format!("{of} {word}"),
            about: "",
            around: Rect::from_min_size(corner, vec2(cell, size::TOUCH)),
            left: left + air,
        }
    };
    names.iter().map(word).collect()
}

/// Words of which one may have a line under it. While one is dragged, the line is under the one where it would go.
/// `others` is the colour of those without.
fn words(ui: &Ui, all: &[Word], marked: Option<usize>, others: Color32) -> Option<Act> {
    let grip = |(i, word): (usize, &Word)| {
        let grip = ui
            .interact(
                word.around,
                ui.unique_id().with(&word.says),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Grab);
        let on = marked == Some(i);
        grip.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &word.says));
        if !word.about.is_empty() {
            ui.ctx()
                .accesskit_node_builder(grip.id, |node| node.set_description(word.about));
        }
        grip
    };
    let grips: Vec<Response> = all.iter().enumerate().map(grip).collect();
    let (mut act, mut under) = (None, marked);
    for (from, grip) in grips.iter().enumerate() {
        let let_go = grip.drag_stopped();
        let finger = grip.interact_pointer_pos();
        let finger = finger.filter(|_| let_go || grip.dragged());
        let on = finger.and_then(|at| all.iter().position(|word| word.around.contains(at)));
        under = on.or(under);
        if grip.clicked() {
            act = Some(Act::Tap(from));
        } else if let Some(on) = on.filter(|_| let_go) {
            act = Some(Act::Drop { from, on });
        }
    }
    let painter = ui.painter();
    for (i, (word, grip)) in all.iter().zip(&grips).enumerate() {
        touched(ui, word.around.shrink2(vec2(2.0, 0.0)), grip);
        if grip.has_focus() {
            focus_ring(ui, word.around);
        }
        let on = under == Some(i);
        let ink = if on { theme::IVORY } else { others };
        let at = pos2(word.left, word.around.center().y);
        let (font, from) = (theme::label(size::LABEL), Align2::LEFT_CENTER);
        let room = word.around.right() - at.x;
        let drawn = line(painter, at, from, word.word, &font, ink, room);
        if on {
            across(painter, drawn.x_range(), at.y + 15.0, 2.0, ink);
        }
    }
    if act.is_some() {
        ui.ctx().request_repaint();
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        files::Folded,
        ui::{
            frame::by_eye::{inside, Text},
            tests::Stage,
            widgets::by_keyboard::walk,
            View,
        },
    };
    use eframe::egui::{accesskit::Live, Key, Modifiers, Order, Shape, Vec2};

    const SMALLEST: Vec2 = vec2(1140.0, 660.0);
    /// From the smallest window to the one of the design.
    const SCREENS: [Vec2; 4] = [
        SMALLEST,
        vec2(1180.0, 720.0),
        vec2(1399.0, 800.0),
        vec2(1536.0, 864.0),
    ];

    /// The panel as somebody sees it.
    struct Panel {
        body: Rect,
        words: Vec<Text>,
        /// The thin lines that mark a choice.
        lines: Vec<Rect>,
        /// What is filled with another colour than the panel.
        boxes: Vec<Color32>,
    }

    impl Panel {
        fn says(&self) -> String {
            inside(&self.words, self.body)
        }
        fn is_marked(&self, control: Rect) -> bool {
            self.lines.iter().any(|line| control.contains_rect(*line))
        }
        /// In which colour the word of a control is written.
        #[track_caller]
        fn ink(&self, control: Rect) -> Color32 {
            let mut here = self.words.iter();
            let word = here.find(|text| control.contains(text.place.center()));
            word.expect("nothing is written there").ink
        }
    }

    #[track_caller]
    fn panel(s: &mut Stage) -> Panel {
        let (all, output) = (s.read(), s.drawn(true, vec![]));
        let shapes: Vec<&Shape> = output.shapes.iter().map(|shape| &shape.shape).collect();
        let filled = |shape: &Shape| match shape {
            Shape::Rect(it) if it.fill.a() == 255 => Some((it.rect, it.fill)),
            _ => None,
        };
        let is_body = |shape: &&Shape| {
            filled(shape).is_some_and(|(at, fill)| fill == theme::TOUCH && at.height() > 100.0)
        };
        let from = shapes.iter().rposition(is_body);
        let own = &shapes[from.expect("the panel is not open")..];
        let body = filled(own[0]).unwrap().0;
        let line = |shape: &&Shape| match shape {
            Shape::Mesh(it) if it.vertices.iter().all(|v| v.color == theme::IVORY) => {
                Some(it.calc_bounds()).filter(|at| at.height() < 3.0 && body.contains_rect(*at))
            }
            _ => None,
        };
        let mut words = all;
        words.retain(|text| !text.covered && body.contains(text.place.center()));
        Panel {
            body,
            words,
            lines: own.iter().filter_map(line).collect(),
            boxes: own[1..].iter().filter_map(|s| Some(filled(s)?.1)).collect(),
        }
    }

    /// Go there with the Tab key.
    #[track_caller]
    fn go_to(s: &mut Stage, name: &str) {
        for _ in 0..90 {
            if s.focused() == name {
                return;
            }
            s.key(Modifiers::NONE, Key::Tab);
        }
        panic!("the keys never come to {name}");
    }

    fn opened(name: &str, screen: Vec2, layout: Workspace) -> Stage {
        let mut s = Stage::new(name);
        s.screen = screen;
        s.studio().place_workspace(layout);
        s.rest(3);
        s.tap(Role::Button, "Layout");
        s.rest(30);
        s
    }

    /// Whoever moves the bars taps in the panel again, and Stop has to be within reach all the time.
    #[test]
    fn the_panel_stays_where_it_opened_and_leaves_both_lines_free() {
        for screen in SCREENS {
            for views_bottom in [false, true] {
                let layout = Workspace {
                    views_bottom,
                    ..Workspace::default()
                };
                let name = format!("layout-stays-{}-{views_bottom}", screen.x);
                let mut s = opened(&name, screen, layout);
                let place = panel(&mut s).body;
                // The way to the other page stands where the way back is.
                let page = s.find(Role::Button, "Order of the commands").center();
                let (window, look) = (
                    Rect::from_min_size(Pos2::ZERO, screen),
                    theme::measures_at(screen.x),
                );
                for step in [
                    Some("Transport Bottom"),
                    Some("Views Top"),
                    None,
                    None,
                    Some("Views Bottom"),
                    None,
                    None,
                    Some("Transport Top"),
                    None,
                ] {
                    match step {
                        Some(name) => s.tap(Role::Button, name),
                        None => s.tap_at(page),
                    }
                    let now = panel(&mut s);
                    let bars = s.studio().workspace();
                    let told = format!("{screen:?}, {step:?}, {bars:?}: {:?}", now.body);
                    assert_eq!(now.body.min, place.min, "{told}");
                    assert_eq!(now.body.bottom(), place.bottom(), "{told}");
                    let view = content(window, look, bars);
                    assert!(view.contains_rect(now.body), "{told} in {view:?}");
                    for name in ["Play", "Stop", "Record", "Layout"] {
                        let at = s
                            .controls
                            .iter()
                            .find(|c| (c.0, c.1.as_str()) == (Role::Button, name));
                        assert!(
                            at.is_none_or(|c| !c.2.intersects(now.body)),
                            "{told}, {name}"
                        );
                    }
                    let cut: Vec<_> = now
                        .words
                        .iter()
                        .filter(|t| t.cut || t.size < 15.0)
                        .collect();
                    assert!(cut.is_empty(), "{told}: {cut:?}");
                    assert!(now.says().ends_with("Done"), "{told}: {}", now.says());
                }
            }
        }
    }

    /// A line under an ivory word, as in every other choice. A lamp is for what is on.
    #[test]
    fn the_chosen_side_is_marked_like_every_choice() {
        let mut s = opened("layout-marks", SMALLEST, Workspace::default());
        for (chosen, other) in [
            ("Transport Top", "Transport Bottom"),
            ("Neck or keys Bottom", "Neck or keys Top"),
            ("MIDI controls Right", "MIDI controls Left"),
        ] {
            for (on, off) in [(chosen, other), (other, chosen)] {
                let seen = panel(&mut s);
                let (at, beside) = (s.find(Role::Button, on), s.find(Role::Button, off));
                assert!(seen.is_marked(at) && !seen.is_marked(beside), "{on}");
                assert_eq!(seen.ink(at), theme::IVORY, "{on}");
                assert_eq!(seen.ink(beside), theme::CHOICE, "{off}");
                s.tap(Role::Button, off);
            }
        }
        // Only the answer is filled, and nothing is lit.
        let seen = panel(&mut s);
        assert_eq!(seen.boxes, [theme::IVORY]);
        assert!(seen.words.iter().all(|text| text.ink != theme::LAMP));
    }

    #[test]
    fn it_speaks_of_what_can_be_seen() {
        let mut s = opened("layout-words", SMALLEST, Workspace::default());
        let says = panel(&mut s).says();
        for name in [
            "Bars",
            "Transport",
            "Views",
            "Play and side panels",
            "Neck or keys",
            "Sound name",
            "Sliders",
            "Roadie and Session",
            "Order of the sliders",
        ] {
            assert!(says.contains(name), "{name}: {says}");
        }
        for name in ["Patch", "MIDI controls", "controls"] {
            assert!(!says.contains(name), "{name}: {says}");
        }
        s.tap(Role::Button, "Order of the commands");
        let says = panel(&mut s).says();
        assert!(
            says.contains("Order of the commands in Hands-free"),
            "{says}"
        );
    }

    /// The layout is no part of the song, so its Undo does not bring it back.
    #[test]
    fn a_reset_can_be_taken_back_until_the_panel_is_closed() {
        let mut s = opened("layout-reset", SMALLEST, Workspace::default());
        assert!(
            s.node("Reset layout").is_disabled(),
            "there is nothing to reset"
        );
        for name in [
            "Neck or keys Top",
            "Move Tone",
            "Move Echo",
            "Order of the commands",
            "Move MIDI Record",
            "Move MIDI Undo",
        ] {
            s.tap(Role::Button, name);
        }
        let own = s.studio().workspace();
        s.tap(Role::Button, "Reset layout");
        assert_eq!(s.studio().workspace(), Workspace::default());
        assert!(!s.has("Reset layout"));
        s.tap(Role::Button, "Put my layout back");
        assert_eq!(s.studio().workspace(), own);
        // It is one button, so the keys stay on it.
        go_to(&mut s, "Reset layout");
        s.key(Modifiers::NONE, Key::Enter);
        assert_eq!(s.focused(), "Put my layout back");
        s.key(Modifiers::NONE, Key::Enter);
        assert_eq!(s.focused(), "Reset layout");
        assert_eq!(s.studio().workspace(), own);
        s.key(Modifiers::NONE, Key::Enter);
        s.tap(Role::Button, "Done");
        s.tap(Role::Button, "Layout");
        assert!(s.has("Reset layout") && !s.has("Put my layout back"));
        assert_eq!(s.studio().workspace(), Workspace::default());
    }

    /// The first of the three has longer words after a reset.
    #[test]
    fn the_buttons_at_the_foot_keep_their_distance() {
        let layout = Workspace {
            views_bottom: true,
            ..Workspace::default()
        };
        let mut s = opened("layout-foot", SMALLEST, layout);
        let page = s.find(Role::Button, "Order of the commands");
        let done = s.find(Role::Button, "Done");
        for reset in ["Reset layout", "Put my layout back"] {
            let reset = s.find(Role::Button, reset);
            assert!(
                page.left() - reset.right() >= size::GAP,
                "{reset:?} {page:?}"
            );
            assert!(done.left() - page.right() >= size::GAP, "{page:?} {done:?}");
            s.tap_at(reset.center());
            s.rest(3);
            assert_eq!(s.find(Role::Button, "Order of the commands"), page);
        }
        s.tap_at(page.center());
        assert_eq!(s.find(Role::Button, "Controls").center(), page.center());
    }

    #[test]
    fn two_names_that_change_places_are_told() {
        let mut s = opened("layout-swap", SMALLEST, Workspace::default());
        let says = panel(&mut s).says();
        assert!(
            says.contains("Tap two names to swap them, or drag one."),
            "{says}"
        );
        s.tap(Role::Button, "Move Tone");
        let seen = panel(&mut s);
        let told = "Tap another name to swap it with Tone.";
        assert!(seen.says().contains(told), "{}", seen.says());
        assert!(seen.is_marked(s.find(Role::Button, "Move Tone")));
        // Another tap lets go of it.
        s.tap(Role::Button, "Move Tone");
        assert!(!panel(&mut s).is_marked(s.find(Role::Button, "Move Tone")));
        assert_eq!(s.studio().workspace(), Workspace::default());
        s.tap(Role::Button, "Move Tone");
        s.tap(Role::Button, "Move Echo");
        let told = "Tone and Echo have changed places.";
        let says = panel(&mut s).says();
        assert!(says.contains(told), "{says}");
        assert_eq!(s.node(told).live(), Some(Live::Polite));
        assert_eq!(s.studio().workspace().controls, [4, 1, 2, 3, 0, 5]);
        // What is said belongs to what one sees.
        s.tap(Role::Button, "Order of the commands");
        assert!(!s.has(told));
    }

    /// The guide says that a side or a name can be dragged. The line shows where it will be.
    #[test]
    fn a_word_is_dragged_onto_another() {
        let mut s = opened("layout-drag", SMALLEST, Workspace::default());
        for (from, onto) in [
            ("Move Tone", "Move Echo"),
            ("Transport Top", "Transport Bottom"),
            ("MIDI controls Right", "MIDI controls Left"),
        ] {
            let (start, end) = (s.find(Role::Button, from), s.find(Role::Button, onto));
            s.press(1, start.center());
            (1..=4).for_each(|i| s.drag(1, start.center().lerp(end.center(), i as f32 / 4.0)));
            let seen = panel(&mut s);
            assert!(seen.is_marked(end) && !seen.is_marked(start), "{from}");
            s.lift(1, end.center());
            s.rest(4);
        }
        let layout = s.studio().workspace();
        assert_eq!(layout.controls, [4, 1, 2, 3, 0, 5]);
        assert!(layout.transport_bottom && layout.controls_left);
        // Let go beside everything, nothing has changed.
        let start = s.find(Role::Button, "Views Top").center();
        s.press(1, start);
        (1..=4).for_each(|i| s.drag(1, start + vec2(0.0, 60.0 * i as f32)));
        s.lift(1, start + vec2(0.0, 240.0));
        assert_eq!(s.studio().workspace(), layout);
    }

    /// Where a choice has no effect at the moment, somebody would think that it is broken.
    #[test]
    fn it_says_why_the_sliders_stay_where_they_are() {
        let tone = |s: &Stage| {
            let mut all = s.controls.iter();
            let found = all.find(|c| (c.0, c.1.as_str()) == (Role::Slider, "Tone"));
            found.map(|c| c.2)
        };
        for screen in [SMALLEST, vec2(1536.0, 864.0), vec2(1920.0, 1080.0)] {
            for (what, beside, board, folded) in [
                ("nothing", false, false, Folded::None),
                ("a panel", true, false, Folded::None),
                ("the board", false, true, Folded::None),
                ("both", true, true, Folded::None),
                ("collapsed sounds", false, false, Folded::Sounds),
                ("a collapsed neck", false, false, Folded::Instrument),
            ] {
                let mut s = Stage::new(&format!("layout-why-{what}-{}", screen.x));
                s.screen = screen;
                let layout = Workspace {
                    folded,
                    ..Workspace::default()
                };
                s.studio().place_workspace(layout);
                (s.ui.state.session, s.ui.state.board) = (beside, board);
                s.rest(3);
                s.tap(Role::Button, "Layout");
                s.rest(30);
                let before = tone(&s);
                s.tap(Role::Button, "MIDI controls Left");
                let moved = tone(&s) != before;
                let seen = panel(&mut s);
                let says = seen.says();
                let said = ["The sliders are away", "the sliders take the whole width"];
                let told = said.iter().any(|words| says.contains(words));
                assert_eq!(told, !moved, "{screen:?}, {what}: {says}");
                let whole = seen.words.iter().all(|text| !text.cut);
                assert!(whole, "{screen:?}, {what}: {says}");
                let about = s.described("MIDI controls Left");
                assert_eq!(about.is_empty(), moved, "{screen:?}, {what}: {about}");
            }
            // Elsewhere there are no sliders, and nobody expects to see them move.
            for view in [View::Arrange, View::Mix] {
                let mut s = Stage::new(&format!("layout-why-{view:?}-{}", screen.x));
                s.screen = screen;
                (s.ui.state.view, s.ui.state.session) = (view, true);
                s.rest(3);
                s.tap(Role::Button, "Layout");
                s.rest(30);
                let says = panel(&mut s).says();
                assert!(!says.contains("the sliders take"), "{view:?}: {says}");
            }
        }
    }

    #[test]
    fn the_keys_come_in_and_go_back_to_where_they_were() {
        let mut s = Stage::new("layout-keys");
        s.screen = SMALLEST;
        s.rest(3);
        go_to(&mut s, "Layout");
        s.key(Modifiers::NONE, Key::Enter);
        assert_eq!(s.focused(), "Transport Top");
        go_to(&mut s, "Transport Bottom");
        s.key(Modifiers::NONE, Key::Space);
        assert!(s.studio().workspace().transport_bottom);
        assert_eq!(s.focused(), "Transport Bottom");
        go_to(&mut s, "Move Drive");
        s.key(Modifiers::NONE, Key::Enter);
        go_to(&mut s, "Move Sustain");
        s.key(Modifiers::NONE, Key::Enter);
        assert_eq!(s.studio().workspace().controls, [0, 5, 2, 3, 4, 1]);
        go_to(&mut s, "Order of the commands");
        s.key(Modifiers::NONE, Key::Enter);
        assert!(s.has("Move MIDI Record"));
        // It is the same button, whatever it is called now.
        s.key(Modifiers::NONE, Key::Enter);
        assert_eq!(s.focused(), "Order of the commands");
        s.key(Modifiers::NONE, Key::Escape);
        assert_eq!(s.focused(), "Layout");
        assert!(!s.ui.shell.layout.open());
    }

    #[test]
    fn every_word_can_be_reached_with_a_finger_and_with_the_keys() {
        for screen in SCREENS {
            let mut s = opened(
                &format!("layout-reach-{}", screen.x),
                screen,
                Workspace::default(),
            );
            let page = s.find(Role::Button, "Order of the commands").center();
            for (first, count) in [("Transport Top", 12 + 6 + 2), ("Move MIDI Record", 25 + 2)] {
                let body = panel(&mut s).body;
                let on_top: Vec<Rect> = s.ctx.viewport(|view| {
                    let layers = view.prev_pass.widgets.layers();
                    let on_top = layers.filter(|(id, _)| id.order == Order::Foreground);
                    on_top
                        .flat_map(|(_, all)| all.iter().map(|w| w.rect))
                        .collect()
                });
                let own = |c: &&(Role, String, Rect)| c.0 == Role::Button && on_top.contains(&c.2);
                let all: Vec<_> = s.controls.iter().filter(own).cloned().collect();
                assert!(all.len() >= count, "{screen:?}: {all:?}");
                for (i, (_, name, at)) in all.iter().enumerate() {
                    assert!(body.contains_rect(*at), "{screen:?}: {name} {at:?}");
                    let size = at.size() + Vec2::splat(0.1);
                    assert!(size.x >= 48.0 && size.y >= 48.0, "{name} {at:?}");
                    for (_, other, there) in &all[i + 1..] {
                        let both = at.intersect(*there);
                        let apart = both.width() < 0.6 || both.height() < 0.6;
                        assert!(apart, "{screen:?}: {name} {at:?} and {other} {there:?}");
                    }
                }
                let stops = walk(&mut s);
                let names: Vec<_> = stops.iter().map(|stop| stop.name.as_str()).collect();
                assert_eq!(names.len(), count, "{names:?}");
                let from = names.iter().position(|name| *name == first).unwrap();
                assert!(
                    from == 0 || names.last() == Some(&names[from - 1]),
                    "{names:?}"
                );
                assert!(stops.iter().all(|stop| stop.rect == stop.seen));
                s.tap_at(page);
            }
        }
    }
}
