//! The controls for somebody without a pointer: what the keys do, where the focus goes, and what a screen reader says.

use super::*;
use crate::ui::{state::OpenSheet, tests::Stage, Popup};
use eframe::egui::{
    accesskit::{self, Role},
    pos2,
    style::ScrollAnimation,
    Color32, Context, Event, Id, Key, Modifiers, Order, PointerButton, RawInput, Rgba, Shape, Ui,
    Vec2,
};
use rh_model::{Action, Template};

/// A window with a few controls in it, and somebody at the keyboard.
pub(in crate::ui) struct Room<T> {
    ctx: Context,
    time: f64,
    show: fn(&mut Ui, &mut T),
    /// What the controls set, and whatever else a test wants to know.
    pub now: T,
    nodes: Vec<(accesskit::NodeId, accesskit::Node)>,
    focus: Option<accesskit::NodeId>,
    text: Vec<Line>,
}

/// A line of text in the window.
struct Line {
    words: String,
    ink: Color32,
    size: f32,
    place: Rect,
}

impl<T> Room<T> {
    pub fn new(now: T, show: fn(&mut Ui, &mut T)) -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        ctx.enable_accesskit();
        let mut room = Self {
            ctx,
            time: 0.0,
            show,
            now,
            nodes: vec![],
            focus: None,
            text: vec![],
        };
        room.rest(2);
        room
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            events,
            time: Some(self.time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            ..RawInput::default()
        };
        let (show, now) = (self.show, &mut self.now);
        let mut output = self.ctx.run_ui(input, |ui| show(ui, now));
        output.textures_delta.clear();
        self.text.clear();
        for shape in &output.shapes {
            read(&shape.shape, &mut self.text);
        }
        if let Some(update) = output.platform_output.accesskit_update {
            (self.nodes, self.focus) = (update.nodes, Some(update.focus));
        }
    }

    pub fn rest(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.frame(vec![]));
    }

    fn send(&mut self, key: Key, modifiers: Modifiers, pressed: bool, repeat: bool) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat,
            modifiers,
        }]);
    }

    fn down(&mut self, key: Key) {
        self.send(key, Modifiers::NONE, true, false);
    }

    fn up(&mut self, key: Key) {
        self.send(key, Modifiers::NONE, false, false);
    }

    /// Pressed and let go, a frame each.
    pub fn key(&mut self, key: Key) {
        self.down(key);
        self.up(key);
    }

    /// The mouse moves there.
    pub fn point(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
    }

    pub fn press(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }

    #[track_caller]
    pub fn node(&self, name: &str) -> &accesskit::Node {
        let mut nodes = self.nodes.iter().map(|(_, node)| node);
        nodes.find(|node| node.label() == Some(name)).unwrap()
    }

    /// A screen reader asks for something.
    fn ask(&mut self, name: &str, action: accesskit::Action, data: Option<accesskit::ActionData>) {
        let mut nodes = self.nodes.iter();
        let node = nodes.find(|(_, node)| node.label() == Some(name)).unwrap();
        let request = accesskit::ActionRequest {
            action,
            target_tree: accesskit::TreeId::ROOT,
            target_node: node.0,
            data,
        };
        self.frame(vec![Event::AccessKitActionRequest(request)]);
    }

    /// What a screen reader says of all controls with this name, in the order of the alphabet.
    pub fn values(&self, name: &str) -> Vec<&str> {
        let nodes = self.nodes.iter().map(|(_, node)| node);
        let here = nodes.filter(|node| node.label() == Some(name));
        let mut values: Vec<_> = here.filter_map(|node| node.value()).collect();
        values.sort();
        values
    }

    /// What a screen reader comes to, in its order: what each thing is, and its name.
    fn reads(&self) -> Vec<(Role, &str)> {
        let node = |id: &accesskit::NodeId| self.nodes.iter().find(|(other, _)| other == id);
        let mut inside: Vec<_> = self.nodes.iter().flat_map(|(_, n)| n.children()).collect();
        inside.sort();
        let top = self.nodes.iter().map(|(id, _)| id);
        let mut next: Vec<_> = top.filter(|id| inside.binary_search(id).is_err()).collect();
        let mut all = vec![];
        while let Some((_, node)) = next.pop().and_then(node) {
            all.extend(node.label().map(|name| (node.role(), name)));
            next.extend(node.children().iter().rev());
        }
        all
    }

    /// All that is written in the window, and where.
    pub fn text(&self) -> Vec<(&str, Rect)> {
        let text = self.text.iter();
        text.map(|line| (line.words.as_str(), line.place)).collect()
    }

    /// The colours in which this is written somewhere in the window.
    pub fn inks(&self, words: &str) -> Vec<Color32> {
        let here = self.text.iter().filter(|line| line.words == words);
        here.map(|line| line.ink).collect()
    }

    /// How large it is written, if it is.
    pub fn size(&self, words: &str) -> Option<f32> {
        let mut here = self.text.iter().filter(|line| line.words == words);
        here.next().map(|line| line.size)
    }

    fn on_focus(&self) -> Option<&accesskit::Node> {
        let mut nodes = self.nodes.iter();
        let has = nodes.find(|(id, _)| Some(*id) == self.focus);
        has.map(|(_, node)| node)
    }

    /// The name of what has the focus, or nothing.
    pub fn focused(&self) -> &str {
        self.on_focus()
            .and_then(|node| node.label())
            .unwrap_or_default()
    }

    /// What a screen reader says of the value of what has the focus.
    pub fn heard(&self) -> &str {
        self.on_focus()
            .and_then(|node| node.value())
            .unwrap_or_default()
    }
}

fn read(shape: &Shape, text: &mut Vec<Line>) {
    match shape {
        Shape::Text(it) => {
            let own = &it.galley.job.sections[0].format;
            text.push(Line {
                words: it.galley.text().into(),
                ink: it.override_text_color.unwrap_or(own.color),
                size: own.font_id.size,
                place: it.galley.rect.translate(it.pos.to_vec2()),
            });
        }
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| read(shape, text)),
        _ => {}
    }
}

/// Every kind of control that is dragged, side by side.
#[derive(Default)]
struct Desk {
    values: [f32; 4],
    /// Steps to undo so far.
    steps: usize,
}

const NAMES: [&str; 4] = ["Volume", "Tone", "Click", "Gain"];

fn desk(ui: &mut Ui, now: &mut Desk) {
    let place = |i: usize| {
        let corner = pos2(40.0 + 200.0 * i as f32, 200.0);
        Rect::from_min_size(corner, vec2(120.0, 300.0))
    };
    let [volume, tone, click, gain] = &mut now.values;
    let done = [
        Fader::vertical(NAMES[0]).at(ui, place(0), volume),
        Fader::column(NAMES[1]).at(ui, place(1), tone),
        Fader::horizontal(NAMES[2]).at(ui, place(2), click),
        Knob::new(NAMES[3]).at(ui, place(3), gain),
    ];
    now.steps += done.iter().filter(|drag| drag.ended).count();
}

#[track_caller]
fn near(value: f32, wanted: f32) {
    assert!((value - wanted).abs() < 1e-5, "{value} instead of {wanted}");
}

#[test]
fn tab_goes_from_control_to_control() {
    let mut room = Room::new(Desk::default(), desk);
    let seen = NAMES.map(|_| {
        room.key(Key::Tab);
        room.focused().to_owned()
    });
    assert_eq!(seen, NAMES);
}

#[test]
fn an_arrow_moves_the_same_control_again_and_again() {
    let mut room = Room::new(Desk::default(), desk);
    for (i, name) in NAMES.into_iter().enumerate() {
        room.key(Key::Tab);
        for key in [Key::ArrowUp, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown] {
            room.key(key);
            assert_eq!(room.focused(), name, "after {key:?}");
        }
        near(room.now.values[i], 0.02);
        room.key(Key::ArrowLeft);
        near(room.now.values[i], 0.01);
    }
}

#[test]
fn a_page_is_ten_steps_and_home_and_end_are_the_ends() {
    let mut room = Room::new(Desk::default(), desk);
    for i in 0..NAMES.len() {
        room.key(Key::Tab);
        let mut after = |key| {
            room.key(key);
            room.now.values[i]
        };
        near(after(Key::PageUp), 0.1);
        near(after(Key::PageUp), 0.2);
        near(after(Key::PageDown), 0.1);
        near(after(Key::End), 1.0);
        near(after(Key::ArrowUp), 1.0);
        near(after(Key::Home), 0.0);
        near(after(Key::PageDown), 0.0);
    }
}

#[test]
fn shift_makes_the_steps_small_and_other_shortcuts_are_left_alone() {
    let mut room = Room::new(Desk::default(), desk);
    for i in 0..NAMES.len() {
        room.key(Key::Tab);
        for modifiers in [Modifiers::CTRL, Modifiers::ALT, Modifiers::COMMAND] {
            room.send(Key::ArrowUp, modifiers, true, false);
            room.send(Key::ArrowUp, modifiers, false, false);
        }
        near(room.now.values[i], 0.0);
        room.send(Key::ArrowUp, Modifiers::SHIFT, true, false);
        room.send(Key::ArrowUp, Modifiers::SHIFT, false, false);
        near(room.now.values[i], 0.001);
    }
}

#[test]
fn a_key_that_is_held_is_one_step_to_undo() {
    let mut room = Room::new(Desk::default(), desk);
    for i in 0..NAMES.len() {
        room.key(Key::Tab);
        room.now.steps = 0;
        room.down(Key::ArrowUp);
        for _ in 0..9 {
            room.send(Key::ArrowUp, Modifiers::NONE, true, true);
        }
        near(room.now.values[i], 0.1);
        assert_eq!(room.now.steps, 0, "it is still down");
        room.up(Key::ArrowUp);
        room.rest(3);
        assert_eq!(room.now.steps, 1);
        // Whoever leaves with the key still down is done as well.
        room.down(Key::ArrowUp);
        room.key(Key::Tab);
        assert_eq!(room.now.steps, 2);
        room.up(Key::ArrowUp);
        assert_eq!(room.now.steps, 2);
        room.send(Key::Tab, Modifiers::SHIFT, true, false);
        room.send(Key::Tab, Modifiers::SHIFT, false, false);
    }
}

/// A fader that rests at nought decibels, a pan, and a gain in decibels.
fn resting(ui: &mut Ui, now: &mut Desk) {
    let place = |x: f32| Rect::from_min_size(pos2(x, 200.0), vec2(120.0, 300.0));
    let [volume, pan, gain, _] = &mut now.values;
    Fader::vertical("Volume")
        .neutral(0.8)
        .at(ui, place(40.0), volume);
    let knob = Knob::new("Pan").range(-1.0..=1.0).origin(0.0);
    knob.at(ui, place(240.0), pan);
    let knob = Knob::new("Gain").range(-24.0..=36.0).origin(0.0);
    knob.at(ui, place(440.0), gain);
}

#[test]
fn keys_stop_where_a_control_rests_and_go_on_from_there() {
    let start = [0.7951, -0.031, 0.4, 0.0];
    let now = Desk {
        values: start,
        steps: 0,
    };
    let mut room = Room::new(now, resting);
    let mut presses = |i: usize, key: Key, wanted: [f32; 3]| {
        room.key(Key::Tab);
        for wanted in wanted {
            room.key(key);
            near(room.now.values[i], wanted);
        }
    };
    presses(0, Key::ArrowUp, [0.8, 0.81, 0.82]);
    presses(1, Key::ArrowUp, [-0.011, 0.0, 0.02]);
    // Decibels are counted in whole ones.
    presses(2, Key::ArrowDown, [0.0, -1.0, -2.0]);
    let exact = |value: f32, rest: f32| assert!(value == rest, "{value} is not quite {rest}");
    room.key(Key::Home);
    room.key(Key::End);
    exact(room.now.values[2], 36.0);
    for _ in 0..36 {
        room.key(Key::ArrowDown);
    }
    exact(room.now.values[2], 0.0);
}

#[test]
fn a_screen_reader_hears_the_value_and_can_change_it() {
    use accesskit::{Action, ActionData};
    let start = [0.8, -0.36, 0.0, 0.0];
    let mut room = Room::new(
        Desk {
            values: start,
            steps: 0,
        },
        |ui, now| {
            let place = |x: f32| Rect::from_min_size(pos2(x, 200.0), vec2(120.0, 300.0));
            let [volume, pan, note, _] = &mut now.values;
            let done = [
                Fader::vertical("Volume").at(ui, place(40.0), volume),
                Knob::new("Pan")
                    .range(-1.0..=1.0)
                    .words(|pan| format!("{:.0} to the right", pan * 100.0))
                    .at(ui, place(240.0), pan),
                Fader::horizontal("Note")
                    .range(0.0..=40.0)
                    .at(ui, place(440.0), note),
            ];
            now.steps += done.iter().filter(|drag| drag.ended).count();
        },
    );
    assert_eq!(room.values("Volume"), ["80"]);
    assert_eq!(room.values("Pan"), ["-36 to the right"]);
    assert_eq!(room.values("Note"), ["0"]);
    let volume = room.node("Volume");
    assert_eq!(volume.min_numeric_value(), Some(0.0));
    assert_eq!(volume.max_numeric_value(), Some(1.0));
    assert!(volume.supports_action(Action::Increment) && volume.supports_action(Action::Decrement));

    room.ask("Volume", Action::Increment, None);
    assert_eq!(room.values("Volume"), ["81"], "at once");
    room.ask("Pan", Action::Decrement, None);
    near(room.now.values[1], -0.38);
    room.ask(
        "Note",
        Action::SetValue,
        Some(ActionData::NumericValue(900.0)),
    );
    assert_eq!(room.values("Note"), ["40"]);
    assert_eq!(room.now.steps, 3, "each is a step to undo");
    // The key does the same, and is heard in the same moment.
    room.key(Key::Tab);
    room.down(Key::ArrowUp);
    assert_eq!((room.focused(), room.heard()), ("Volume", "82"));
}

/// A large knob and one for which there is little room.
fn knobs(ui: &mut Ui, now: &mut [f32; 2]) {
    let boost = |value: f32| format!("{:+.0} dB", value * 12.0);
    let [large, small] = now;
    let place = Rect::from_min_size(pos2(40.0, 200.0), vec2(78.0, 100.0));
    let _ = Knob::new("Bass").words(boost).at(ui, place, large);
    let place = Rect::from_min_size(pos2(240.0, 200.0), vec2(58.0, 58.0));
    let _ = Knob::new("Gain").at(ui, place, small);
}

#[test]
fn a_knob_says_where_it_stands_without_being_touched() {
    let mut room = Room::new([0.5, 0.4], knobs);
    assert_eq!(
        room.inks("+6 dB"),
        [theme::QUIET],
        "in the opening of its ring"
    );
    assert_eq!(room.inks("40"), [], "there is no room for it");
    // Whoever comes with the keys reads both.
    room.key(Key::Tab);
    room.rest(1);
    assert_eq!(room.inks("+6 dB"), [theme::IVORY]);
    room.key(Key::Tab);
    room.rest(1);
    assert_eq!(room.inks("+6 dB"), [theme::QUIET]);
    assert_eq!(room.inks("40"), [theme::IVORY]);
}

#[test]
fn the_value_of_a_knob_stands_clear_of_its_name() {
    let room = Room::new([1.0; 3], |ui, now| {
        for (i, (value, wide)) in now.iter_mut().zip([50.0, 64.0, 78.0]).enumerate() {
            let corner = pos2(40.0 + 200.0 * i as f32, 200.0);
            let place = Rect::from_min_size(corner, vec2(wide, 100.0));
            let _ = Knob::new(NAMES[i]).at(ui, place, value);
        }
    });
    let text = room.text();
    for (lines, wanted) in text.chunks(2).zip(NAMES) {
        let [(value, above), (name, below)] = lines else {
            panic!("{text:?}");
        };
        assert_eq!((*value, *name), ("100", wanted));
        assert!(below.center().y - above.center().y > 16.5, "{text:?}");
    }
}

#[test]
fn a_finger_on_a_knob_shows_its_value_before_it_moves() {
    let mut room = Room::new([0.5, 0.4], knobs);
    let pos = pos2(269.0, 220.0);
    room.point(pos);
    room.press(pos, true);
    room.rest(1);
    assert_eq!(room.inks("40"), [theme::IVORY]);
    room.press(pos, false);
    room.rest(1);
    assert_eq!(room.inks("40"), []);
    assert_eq!(room.now, [0.5, 0.4], "and nothing has changed");
}

#[test]
fn a_minus_and_a_plus_are_one_control_that_says_its_value() {
    let mut room = Room::new(0, |ui, capo| {
        let place = Rect::from_min_size(pos2(40.0, 40.0), vec2(300.0, 56.0));
        let words = format!("Fret {capo}");
        *capo += form::stepper(ui, place, "Capo", &words, *capo > 0, *capo < 3);
        Button::new("Done").at(ui, place.translate(vec2(0.0, 100.0)));
    });
    assert_eq!(room.node("Capo").role(), Role::SpinButton);
    assert_eq!(room.values("Capo"), ["Fret 0"]);
    room.key(Key::Tab);
    let [up, down] = [Key::ArrowUp, Key::ArrowDown];
    let [left, right] = [Key::ArrowLeft, Key::ArrowRight];
    for (key, wanted) in [
        (down, 0),
        (up, 1),
        (right, 2),
        (up, 3),
        (up, 3),
        (down, 2),
        (left, 1),
    ] {
        room.key(key);
        assert_eq!(
            (room.now, room.focused()),
            (wanted, "Capo"),
            "after {key:?}"
        );
    }
    assert_eq!(room.heard(), "Fret 1");
    room.ask("Capo", accesskit::Action::Increment, None);
    assert_eq!(room.now, 2);
    room.ask("Capo", accesskit::Action::Decrement, None);
    assert_eq!(room.now, 1);
    room.key(Key::Tab);
    assert_eq!(room.focused(), "Done", "past the two signs");
    // They are there for a finger, and for a screen reader that goes from thing to thing.
    for (name, wanted) in [
        ("Capo, more", 2),
        ("Capo, less", 1),
        ("Capo, less", 0),
        ("Capo, less", 0),
    ] {
        let place = room.node(name).bounds().unwrap();
        let middle = pos2((place.x0 + place.x1) as f32, (place.y0 + place.y1) as f32) / 2.0;
        room.point(middle);
        room.press(middle, true);
        room.press(middle, false);
        assert_eq!(room.now, wanted, "after {name}");
        room.rest(1);
    }
    room.ask("Capo, more", accesskit::Action::Click, None);
    assert_eq!(room.now, 1);
}

#[test]
fn a_sign_that_is_held_down_goes_on_by_itself() {
    let mut room = Room::new(0, |ui, pitch| {
        let place = Rect::from_min_size(pos2(40.0, 40.0), vec2(300.0, 56.0));
        let words = format!("{pitch} Hz");
        *pitch += form::stepper(ui, place, "Pitch", &words, *pitch > 0, *pitch < 30);
    });
    let place = room.node("Pitch, more").bounds().unwrap();
    let plus = pos2((place.x0 + place.x1) as f32, (place.y0 + place.y1) as f32) / 2.0;
    room.point(plus);
    // A short tap is one step, when the finger comes up, also one that takes its time.
    for frames in [1, 20] {
        let before = room.now;
        room.press(plus, true);
        room.rest(frames);
        assert_eq!(room.now, before);
        room.press(plus, false);
        room.rest(2);
        assert_eq!(room.now, before + 1);
    }
    // Held for half a second, for one and for two: letting go is no step of its own.
    for (frames, wanted) in [(30, 1..=2), (60, 6..=7), (120, 15..=17)] {
        room.now = 0;
        room.press(plus, true);
        room.rest(frames);
        let far = room.now;
        assert!(wanted.contains(&far), "{far} steps after {frames} frames");
        room.press(plus, false);
        room.rest(2);
        assert_eq!(room.now, far);
    }
    // At the end it stops.
    room.now = 28;
    room.press(plus, true);
    room.rest(90);
    assert_eq!(room.now, 30);
    room.press(plus, false);
    room.rest(2);
    // A finger that moves the page goes on over it without a word, and comes back to it.
    room.now = 0;
    room.press(plus, true);
    room.point(plus + vec2(0.0, 24.0));
    room.point(plus);
    room.rest(60);
    room.press(plus, false);
    room.rest(2);
    assert!(room.now <= 1, "{}", room.now);
}

/// A corridor of buttons, each of which opens something else.
#[derive(Default)]
struct Hall {
    open: Option<&'static str>,
    answer: Option<usize>,
}

const DOORS: [&str; 4] = ["Songs", "Tempo", "Tracks", "Leave"];
const QUESTION: &str = "Save this song first?";
const ABOUT: &str = "Quiet river has changes that are not saved.";

fn hall(ui: &mut Ui, now: &mut Hall) {
    let place = |i: usize| {
        let corner = pos2(40.0 + 200.0 * i as f32, 40.0);
        Rect::from_min_size(corner, vec2(160.0, 48.0))
    };
    for (i, name) in DOORS.into_iter().enumerate() {
        if Button::new(name).at(ui, place(i)).clicked() {
            now.open = Some(name);
        }
    }
    let ctx = ui.ctx();
    let rows = |ui: &mut Ui, names: &[&str]| {
        for name in names {
            Button::new(name).show(ui);
        }
    };
    let leaves = match now.open {
        Some("Songs") => {
            let many: Vec<String> = (1..=30).map(|i| format!("Song {i}")).collect();
            let many: Vec<&str> = many.iter().map(String::as_str).collect();
            Sheet::new("Songs").show(ctx, |ui| rows(ui, &many))
        }
        Some("Tempo") => {
            let size = vec2(300.0, 240.0);
            popover(ctx, "tempo", place(1), size, |ui| {
                rows(ui, &["Slower", "Faster"])
            })
            .1
        }
        Some("Tracks") => {
            let items = [
                Item::new("Drums").detail("Four on the floor"),
                Item::new("Bass").checked(true),
                Item::new("Keys"),
            ];
            menu(ctx, "tracks", place(2), &items) != Choice::Open
        }
        Some("Leave") => {
            now.answer = ask(
                ctx,
                QUESTION,
                ABOUT,
                &["Cancel", "Don't save", "Save first"],
            );
            now.answer.is_some()
        }
        _ => false,
    };
    if leaves {
        now.open = None;
    }
}

/// Goes to the `i`th door with the Tab key and opens it.
fn open(i: usize) -> Room<Hall> {
    let mut room = Room::new(Hall::default(), hall);
    (0..=i).for_each(|_| room.key(Key::Tab));
    assert_eq!(room.focused(), DOORS[i]);
    room.key(Key::Enter);
    assert_eq!(room.now.open, Some(DOORS[i]));
    room.rest(20);
    room
}

#[test]
fn the_focus_goes_into_what_opens_and_comes_back() {
    for (i, first) in ["Close", "Slower", "Bass", "Cancel"]
        .into_iter()
        .enumerate()
    {
        let mut room = open(i);
        assert_eq!(room.focused(), first, "in {}", DOORS[i]);
        room.key(Key::Escape);
        assert_eq!(room.now.open, None);
        room.rest(3);
        assert_eq!(room.focused(), DOORS[i]);
    }
}

#[test]
fn whoever_has_a_pointer_sees_no_ring() {
    let mut room = Room::new(Hall::default(), hall);
    let nobody = room.focus;
    for door in DOORS {
        room.now.open = Some(door);
        room.rest(20);
        assert_eq!(room.focus, nobody, "in {door}");
        room.now.open = None;
        room.rest(3);
        assert_eq!(room.focus, nobody, "after {door}");
    }
}

#[test]
fn keys_do_not_lead_out_of_what_is_open() {
    let arrows = [
        Key::ArrowUp,
        Key::ArrowLeft,
        Key::ArrowDown,
        Key::ArrowRight,
    ];
    for (i, door) in DOORS.into_iter().enumerate() {
        for key in arrows.into_iter().chain([Key::Tab]) {
            let mut room = open(i);
            for _ in 0..6 {
                room.key(key);
                room.rest(2);
                let name = room.focused();
                assert!(!name.is_empty(), "{key:?} in {} loses the focus", door);
                assert!(
                    !DOORS.contains(&name),
                    "{key:?} in {} leads to {name}",
                    door
                );
            }
        }
    }
}

#[test]
fn arrows_walk_through_a_menu() {
    let mut room = open(2);
    let mut after = |key| {
        room.key(key);
        room.rest(1);
        room.focused().to_owned()
    };
    assert_eq!(after(Key::ArrowDown), "Keys");
    assert_eq!(after(Key::ArrowDown), "Keys");
    assert_eq!(after(Key::ArrowUp), "Bass");
    assert_eq!(after(Key::ArrowUp), "Drums");
    assert_eq!(after(Key::ArrowUp), "Drums");
}

/// A button with a menu, whose current choice is the first line that can be chosen.
#[derive(Default)]
struct Way {
    open: bool,
    picked: Option<usize>,
    /// Nobody can choose the line above it.
    shut: bool,
}

fn way(ui: &mut Ui, now: &mut Way) {
    let place = Rect::from_min_size(pos2(40.0, 40.0), vec2(160.0, 48.0));
    now.open |= Button::new("Way").at(ui, place).clicked();
    if !now.open {
        return;
    }
    let mut items = vec![
        Item::new("Up").checked(true),
        Item::new("Down"),
        Item::new("Both"),
    ];
    if now.shut {
        items.insert(0, Item::new("Neither").enabled(false));
    }
    let choice = menu(ui.ctx(), "way", place, &items);
    now.open = choice == Choice::Open;
    if let Choice::Picked(i) = choice {
        now.picked = Some(i);
    }
}

#[test]
fn a_menu_begins_at_the_current_choice_also_where_nothing_stands_above_it() {
    for shut in [false, true] {
        let now = Way {
            shut,
            ..Way::default()
        };
        let mut room = Room::new(now, way);
        room.key(Key::Tab);
        room.key(Key::Enter);
        room.rest(20);
        assert_eq!(room.focused(), "Up");
        room.key(Key::Enter);
        assert_eq!(room.now.picked, Some(usize::from(shut)), "nothing changes");
    }
}

#[test]
fn a_screen_reader_hears_to_which_group_a_line_of_a_menu_belongs() {
    let mut room = Room::new((), |ui, ()| {
        let long = "A name of a group that needs more room than three hundred pixels";
        let wide = "A line that is as wide as it takes for the name of its group to stand in one";
        let items = [
            Item::new("None"),
            Item::new("Small").group("Clean"),
            Item::new("Large").group("Clean"),
            Item::new(wide).group(long),
        ];
        let place = Rect::from_min_size(pos2(40.0, 40.0), vec2(160.0, 48.0));
        menu(ui.ctx(), "amps", place, &items);
    });
    room.rest(20);
    let order = room.reads();
    let at = |words: &str| {
        let place = order.iter().position(|(_, name)| name.starts_with(words));
        place.unwrap_or_else(|| panic!("nobody hears {words}: {order:?}"))
    };
    assert_eq!(order[at("Clean")].0, Role::Heading);
    let places = ["None", "Clean", "Small", "Large", "A name of", "A line"].map(at);
    assert!(places.is_sorted(), "{order:?}");
    let drawn = room.text();
    let whole = |words: &str| {
        drawn
            .iter()
            .any(|(line, _)| line.starts_with(words) && !line.ends_with('…'))
    };
    assert!(whole("A name of"), "{drawn:?}");
}

/// How well one colour can be read on the other: from 1, not at all, to 21.
fn contrast(ink: Color32, ground: Color32) -> f32 {
    let light = |color: Color32| {
        let [r, g, b, _] = Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (ink, ground) = (light(ink), light(ground));
    ink.max(ground) / ink.min(ground)
}

#[test]
fn what_a_choice_means_can_be_read_on_the_row_one_points_at() {
    let about = "Four on the floor";
    #[track_caller]
    fn is_clear(room: &Room<Hall>, about: &str, ground: Color32) {
        let contrast = contrast(room.inks(about)[0], ground);
        assert!(contrast >= 4.5, "{contrast}");
    }
    // The lamp stands at "Bass", so this is a row like any other.
    let mut room = open(2);
    is_clear(&room, about, theme::TOUCH);
    room.key(Key::ArrowUp);
    room.rest(1);
    assert_eq!(room.focused(), "Drums");
    is_clear(&room, about, theme::TOUCH_TWICE);

    let mut room = open(2);
    let row = room.node("Drums").bounds().unwrap();
    let middle = pos2(row.x0 as f32 + 40.0, row.y0 as f32 + 20.0);
    room.point(middle);
    room.rest(1);
    is_clear(&room, about, theme::TOUCH_TWICE);
    room.press(middle, true);
    room.rest(1);
    is_clear(&room, about, theme::TOUCH_TWICE);
}

#[test]
fn a_sign_says_what_it_is_to_a_mouse_and_to_the_keys() {
    let place = |x: f32| Rect::from_min_size(pos2(x, 40.0), vec2(48.0, 48.0));
    let mut room = Room::new((), |ui, ()| {
        let place = |x: f32| Rect::from_min_size(pos2(x, 40.0), vec2(48.0, 48.0));
        icon_button(Icon::Undo, "Undo").at(ui, place(40.0));
        icon_button(Icon::Redo, "Redo")
            .enabled(false)
            .at(ui, place(140.0));
        Button::new("Songs").at(ui, place(240.0).with_max_x(400.0));
    });
    let seen = |room: &Room<()>| ["Undo", "Redo", "Songs"].map(|name| room.inks(name).len());
    room.rest(60);
    assert_eq!(seen(&room), [0, 0, 1], "a word needs no other");
    room.key(Key::Tab);
    room.rest(2);
    assert_eq!(room.focused(), "Undo");
    assert_eq!(seen(&room), [1, 0, 1]);
    room.key(Key::Tab);
    room.rest(2);
    assert_eq!(room.focused(), "Songs");
    assert_eq!(seen(&room), [0, 0, 1]);
    // A mouse has to rest on it, and learns what cannot be used now as well.
    room.rest(30);
    room.point(place(140.0).center());
    room.rest(5);
    assert_eq!(seen(&room), [0, 0, 1]);
    room.rest(60);
    assert_eq!(seen(&room), [0, 1, 1]);
    room.point(pos2(600.0, 600.0));
    room.rest(5);
    assert_eq!(seen(&room), [0, 0, 1]);
}

#[test]
fn the_focus_is_always_in_sight() {
    let mut room = open(0);
    for _ in 0..30 {
        room.key(Key::Tab);
        room.rest(30);
        let name = room.focused().to_owned();
        let place = room.node(&name).bounds().unwrap();
        let seen = place.y0 >= Sheet::HEAD as f64 - 1.0 && place.y1 <= 801.0;
        assert!(seen, "{name} is at {place:?}");
    }
    assert_eq!(room.focused(), "Song 30");
}

#[test]
fn a_question_is_read_out_and_answered_from_left_to_right() {
    let mut room = open(3);
    let question = room.node(QUESTION);
    assert_eq!(question.role(), Role::AlertDialog);
    assert_eq!(question.description(), Some(ABOUT));
    assert!(question.is_modal());
    let mut seen = vec![room.focused().to_owned()];
    for _ in 0..2 {
        room.key(Key::Tab);
        seen.push(room.focused().to_owned());
    }
    assert_eq!(seen, ["Cancel", "Don't save", "Save first"]);
    room.key(Key::Enter);
    assert_eq!(room.now.open, None);
}

#[test]
fn what_opens_says_what_it_is() {
    let room = open(0);
    let sheets = room
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == Role::Dialog);
    let names: Vec<_> = sheets
        .map(|(_, node)| node.label().unwrap_or("?"))
        .collect();
    assert_eq!(names, ["Songs"]);
    let room = open(1);
    assert!(room
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Dialog && node.label() == Some("Tempo")));
    let room = open(2);
    assert!(room.nodes.iter().any(|(_, node)| node.role() == Role::Menu));
    assert_eq!(room.node("Drums").description(), Some("Four on the floor"));
}

/// A control that the Tab key leads to.
pub(in crate::ui) struct Stop {
    pub name: String,
    pub rect: Rect,
    /// As much of it as can be seen.
    pub seen: Rect,
}

/// The Tab key leads to the next control. Nothing has the focus for a moment after the last one.
fn tab(s: &mut Stage) -> Option<(Id, Stop)> {
    s.key(Modifiers::NONE, Key::Tab);
    s.rest(2);
    let id = s.ctx.memory(|m| m.focused())?;
    let response = s.ctx.read_response(id).unwrap();
    let (rect, seen) = (response.rect, response.interact_rect);
    let mut here = s.controls.iter().filter(|c| c.2 == rect);
    let name = here.find(|c| !c.1.is_empty()).map(|c| c.1.clone());
    let name = name.unwrap_or_default();
    Some((id, Stop { name, rect, seen }))
}

/// Goes once around the window with the Tab key.
pub(in crate::ui) fn walk(s: &mut Stage) -> Vec<Stop> {
    let mut seen = vec![];
    let mut stops = vec![];
    s.ctx.memory_mut(|m| m.stop_text_input());
    loop {
        let Some((id, stop)) = tab(s) else {
            continue;
        };
        if seen.contains(&id) {
            return stops;
        }
        seen.push(id);
        stops.push(stop);
    }
}

#[test]
fn a_key_held_on_a_control_of_the_app_is_one_step_back() {
    let mut s = Stage::new("held key");
    let sound = |s: &mut Stage| {
        let track = s.studio().view().project.tracks[0].clone();
        (track.patch.macros, track.mix)
    };
    for (view, control) in [
        ("Sounds", "Tone"),
        ("Pedalboard", "Gain"),
        ("Mix", "Pan"),
        ("Mix", "Volume"),
    ] {
        s.tap(Role::RadioButton, view);
        let mut stops: Vec<String> = vec![];
        // A control of a strip may add whose it is: "Pan, Velvet Room".
        let found = |name: &String| name.split(',').next() == Some(control);
        while !stops.last().is_some_and(found) {
            assert!(stops.len() < 90, "no {control} among {stops:?}");
            stops.extend(tab(&mut s).map(|(_, stop)| stop.name));
        }
        let before = sound(&mut s);
        let mut after = before;
        for i in 0..12 {
            s.frame(vec![Event::Key {
                key: Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: i > 0,
                modifiers: Modifiers::NONE,
            }]);
            assert!(sound(&mut s) != after, "{control} after {i} steps");
            after = sound(&mut s);
        }
        s.frame(vec![Event::Key {
            key: Key::ArrowDown,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        s.rest(3);
        s.studio().dispatch(Action::Undo);
        s.rest(1);
        assert_eq!(sound(&mut s), before, "{control}");
        s.ctx.memory_mut(|m| m.stop_text_input());
    }
}

#[test]
fn a_mouse_learns_once_what_a_sign_beside_the_pinned_song_does() {
    let mut s = Stage::new("signs");
    s.screen = vec2(1140.0, 660.0);
    let studio = s.studio.as_mut().unwrap();
    s.ui.play.pin(studio, "Electric Feel");
    // Beside the panel there is no room for words.
    s.tap(Role::Button, "Roadie");
    s.rest(20);
    let words = |s: &Stage| {
        let layers = s.ctx.memory(|m| m.areas().visible_layer_ids());
        layers
            .iter()
            .filter(|layer| layer.order == Order::Tooltip)
            .count()
    };
    assert_eq!(words(&s), 0);
    let sign = s.find(Role::Button, "Find the original on YouTube Music");
    assert!(sign.width() < 60.0, "{sign:?} is not a mere sign");
    s.frame(vec![Event::PointerMoved(sign.center())]);
    s.wait(1.0);
    s.rest(20);
    assert_eq!(words(&s), 1);
}

/// Everything in the app that has controls of its own, one after the other. The row of deeds below a chosen region is
/// left out: the surface that catches its fingers is a stop without a name.
fn tour(name: &str, screen: Vec2, mut look: impl FnMut(&str, Vec<Stop>)) {
    let mut s = Stage::new(name);
    s.screen = screen;
    s.ctx
        .all_styles_mut(|style| style.scroll_animation = ScrollAnimation::none());
    let template = Template::SlowSoul;
    s.studio().dispatch(Action::NewProject { template });
    s.rest(3);
    let mut look = |s: &mut Stage, what: &str| {
        s.rest(20);
        let stops = walk(s);
        assert!(stops.len() > 1, "{what} has {} stops", stops.len());
        look(what, stops);
    };
    look(&mut s, "Sounds");
    s.tap(Role::RadioButton, "Keys");
    look(&mut s, "Keys");
    s.tap(Role::RadioButton, "Learn");
    look(&mut s, "Learn");
    s.tap(Role::RadioButton, "Neck");
    s.tap(Role::RadioButton, "Pedalboard");
    look(&mut s, "Pedalboard");
    s.tap(Role::RadioButton, "Arrange");
    look(&mut s, "Arrange");
    let region = s.studio().view().project.tracks[1].regions[0].id;
    s.ui.state.open_region = Some(region);
    look(&mut s, "Notes");
    s.ui.state.open_region = None;
    s.tap(Role::RadioButton, "Mix");
    look(&mut s, "Mix");
    for panel in ["Session", "Roadie", "Tuner"] {
        s.tap(Role::Button, panel);
        look(&mut s, panel);
        s.tap(Role::Button, "Close");
    }
    for sheet in [OpenSheet::Songs, OpenSheet::Credits, OpenSheet::Guitar] {
        s.ui.state.sheet = Some(sheet);
        look(&mut s, &format!("{sheet:?}"));
    }
    s.ui.state.sheet = None;
    for popup in [Popup::Tracks, Popup::Record, Popup::Click, Popup::Tempo] {
        s.ui.popup = Some(popup);
        look(&mut s, &format!("{popup:?}"));
        s.ui.popup = None;
    }
}

#[test]
fn every_stop_of_the_tab_key_has_a_name() {
    let mut nameless = vec![];
    tour("names of stops", vec2(1536.0, 864.0), |what, stops| {
        let mut before = "the beginning";
        for stop in &stops {
            if stop.name.is_empty() {
                nameless.push(format!("{what}, after {before}: {:?}", stop.rect));
            }
            before = &stop.name;
        }
    });
    // The name of the song has no name itself.
    nameless.retain(|stop| !stop.starts_with("Songs, after Close"));
    assert!(nameless.is_empty(), "{nameless:#?}");
}

#[test]
fn every_stop_of_the_tab_key_can_be_seen() {
    let mut hidden = vec![];
    tour("sight of stops", vec2(1140.0, 660.0), |what, stops| {
        for Stop { name, rect, seen } in stops {
            // The tracks move behind the open notes in a way of their own.
            if what != "Notes" && !seen.expand(1.0).contains_rect(rect) {
                hidden.push(format!("{what}: {name} at {rect:?}, seen {seen:?}"));
            }
        }
    });
    assert!(hidden.is_empty(), "{hidden:#?}");
}
