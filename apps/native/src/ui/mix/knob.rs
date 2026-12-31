//! A knob for fingers: drag up or right for more, down or left for less, from wherever it was. Only one that was turned
//! says how far, so that a desk full of them stays quiet, and only that one leads back in one tap.

use crate::{
    theme::{self, size},
    ui::{
        touch::{Finger, Fingers},
        widgets::{
            below, bubble, dial, line, line_width,
            paint::{answer, focus_ring, ground_at, stroke, surface},
            place, square, Dragged, Icon, Slide,
        },
    },
};
use eframe::egui::{
    accesskit::Role, remap, vec2, Align2, Id, PointerButton, Pos2, Rect, Sense, Ui, Vec2,
    WidgetInfo,
};
use std::{
    f32::consts::PI,
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

/// Pixels of dragging from one end to the other.
const TRAVEL: f32 = 170.0;
/// A tap must not change anything.
const SLACK: f32 = 5.0;
/// The largest ring.
const RADIUS: f32 = 28.0;
/// The arrow that leads back.
const SIGN: f32 = 15.0;
/// Nobody could have made a smaller difference by hand.
const SAME: f32 = 0.004;

#[derive(Default)]
struct Hold {
    fingers: Fingers,
    grab: Option<Grab>,
    /// A key is down that changes it.
    keyed: bool,
}

/// A finger on a knob.
#[derive(Clone, Copy)]
struct Grab {
    finger: u32,
    /// Where it was, and the value then. The way is counted from there.
    from: Pos2,
    start: f32,
    /// It was no tap.
    moving: bool,
    /// Shift is held, and the knob turns a tenth as far.
    fine: bool,
}

/// Where a knob rests, and where one tap leads back to, if anybody knows.
pub struct Rest {
    neutral: f32,
    usual: Option<f32>,
}

/// The same for both, such as the middle.
impl From<f32> for Rest {
    fn from(neutral: f32) -> Self {
        Self {
            neutral,
            usual: Some(neutral),
        }
    }
}

/// It rests at nothing, say, but the sound came with something.
impl From<(f32, Option<f32>)> for Rest {
    fn from((neutral, usual): (f32, Option<f32>)) -> Self {
        Self { neutral, usual }
    }
}

/// The id of a knob in this `ui`.
pub fn id(ui: &Ui, name: &str, tag: u32) -> Id {
    ui.unique_id().with(("knob", name, tag))
}

/// Draw a knob with its name below, and let a finger change `value`. The arc starts at `neutral`,
/// which also holds on a little. `words` say where it stands. A screen reader also says `of` what it is.
#[allow(clippy::too_many_arguments)]
pub fn knob(
    ui: &Ui,
    rect: Rect,
    name: &str,
    of: &str,
    tag: u32,
    range: RangeInclusive<f32>,
    neutral: impl Into<Rest>,
    value: &mut f32,
    words: impl Fn(f32) -> String,
) -> Dragged {
    let Rest { neutral, usual } = neutral.into();
    let id = id(ui, name, tag);
    let hold: Arc<Mutex<Hold>> = ui
        .ctx()
        .data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Hold>>>(id).clone());
    let mut hold = hold.lock().unwrap_or_else(|e| e.into_inner());
    let span = range.end() - range.start();
    let fine = ui.input(|i| i.modifiers.shift);
    let mut out = Dragged::default();
    for finger in hold.fingers.track(ui, rect) {
        match finger {
            Finger::Down { id, pos } if hold.grab.is_none() => {
                hold.grab = Some(Grab {
                    finger: id,
                    from: pos,
                    start: *value,
                    moving: false,
                    fine,
                });
            }
            Finger::Down { .. } => {}
            Finger::Move { id, pos } => {
                let Some(grab) = hold.grab.as_mut().filter(|g| g.finger == id) else {
                    continue;
                };
                let starts = !grab.moving && grab.from.distance(pos) >= SLACK;
                if starts || (grab.moving && grab.fine != fine) {
                    // From here on, so that neither the slack nor the key is a jump.
                    *grab = Grab {
                        from: pos,
                        start: *value,
                        moving: true,
                        fine,
                        ..*grab
                    };
                    continue;
                }
                if !grab.moving {
                    continue;
                }
                let way = (pos.x - grab.from.x) - (pos.y - grab.from.y);
                let travel = if fine { 10.0 * TRAVEL } else { TRAVEL };
                let mut new = grab.start + way / travel * span;
                if !fine && (new - neutral).abs() < span * 0.025 {
                    new = neutral;
                }
                let new = new.clamp(*range.start(), *range.end());
                out.changed |= new != *value;
                *value = new;
            }
            Finger::Up { id, .. } => {
                if let Some(grab) = hold.grab.filter(|g| g.finger == id) {
                    out.ended |= grab.moving;
                    hold.grab = None;
                }
            }
        }
    }
    out.held = hold.grab.is_some();
    if ui.is_rect_visible(rect) {
        surface(ui, rect, answer(ui, id, out.held));
    }

    let says = format!("{name}, {of}");
    let slide = Slide {
        name: &says,
        words: &words,
        range: range.clone(),
        rest: Some(neutral),
    };
    let focused = slide.keys(ui, id, rect, value, &mut hold.keyed, &mut out);
    let changed = usual.filter(|usual| (*value - usual).abs() > SAME * span);
    if let Some(usual) = changed {
        // A finger that has turned it came to do that.
        if goes_back(ui, id, rect, slide.name) && !out.ended {
            *value = usual;
            (out.changed, out.ended) = (true, true);
        }
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let share = |v: f32| remap(v, range.clone(), 0.0..=1.0);
        let (middle, radius) = place(rect, RADIUS.min(rect.width() / 2.0 - 2.0));
        dial(
            painter,
            middle,
            radius,
            share(neutral),
            share(*value),
            theme::IVORY,
        );
        if let Some(usual) = changed {
            let at = middle + Vec2::angled(angle(share(usual))) * radius;
            let ink = stroke(painter, 1.5, theme::IVORY);
            painter.circle(at, 4.0, ground_at(painter, at.y), ink);
            // Inside the ring, a little away from the pointer: beside the number there is no room among many tracks.
            let aside = (0.5 - share(*value)) * 0.3;
            let at = middle + vec2(aside, 0.48) * radius;
            Icon::Reset.paint(painter, square(at, SIGN), theme::QUIET);
        }
        let [under, foot] = below(middle, radius);
        let center = Align2::CENTER_CENTER;
        if focused || *value != neutral {
            let (font, room) = (theme::label(size::SMALL), rect.width() - 4.0);
            let fits = line_width(painter, &words(*range.end()), &font) <= room;
            let words = words(*value);
            let words = if fits { words } else { shorter(&words) };
            let ink = if focused { theme::IVORY } else { theme::QUIET };
            line(painter, under, center, &words, &font, ink, room);
        }
        let font = theme::label(size::DENSE);
        line(
            painter,
            foot,
            center,
            name,
            &font,
            theme::QUIET,
            rect.width(),
        );
        if hold.grab.is_some() {
            bubble(ui, id, rect, &words(*value));
        }
    }
    out
}

/// The lower part of a knob that was turned is a button too, and much taller than its sign, as a finger needs that.
fn goes_back(ui: &Ui, knob: Id, rect: Rect, name: &str) -> bool {
    let foot = rect.with_min_y((rect.bottom() - size::TOUCH).max(rect.top()));
    let response = ui.interact(foot, knob.with("reset"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Reset {name}")));
    if response.has_focus() {
        focus_ring(ui, foot);
    }
    let back = response.clicked();
    if back && !response.clicked_by(PointerButton::Primary) {
        // The button goes away, and the keys stay with the knob.
        ui.memory_mut(|m| m.request_focus(knob));
    }
    back
}

/// Where a knob in this cell says what it is set to while a finger is on it, for anything that wants to be read as well.
pub fn bubble_of(ui: &Ui, cell: Rect) -> Rect {
    let font = theme::label(theme::measures(ui.ctx()).value);
    let wide = line_width(ui.painter(), "Right 100", &font) + 28.0;
    let foot = cell.center_top() - vec2(0.0, 8.0);
    Align2::CENTER_BOTTOM.anchor_size(foot, vec2(wide, 40.0))
}

/// Where a share of the way points to; clockwise from the lower left.
fn angle(share: f32) -> f32 {
    PI * (0.75 + 1.5 * share)
}

/// `Right 36` where there is no room for the word.
fn shorter(words: &str) -> String {
    let short = |(word, number): (&str, &str)| Some(format!("{} {number}", word.get(..1)?));
    words
        .split_once(' ')
        .and_then(short)
        .unwrap_or_else(|| words.into())
}

#[cfg(test)]
mod tests {
    use super::{super::pan_words, *};
    use crate::ui::widgets::by_keyboard::Room;
    use eframe::egui::{pos2, vec2, Key, Vec2};

    /// Pan and Space of two tracks beside each other.
    type Values = [f32; 4];

    fn cells(ui: &Ui, now: &mut Values, size: Vec2) {
        for (i, value) in now.iter_mut().enumerate() {
            let corner = pos2(40.0 + size.x * i as f32, 200.0);
            let (rect, tag) = (Rect::from_min_size(corner, size), i as u32 / 2);
            if i % 2 == 0 {
                knob(
                    ui,
                    rect,
                    "Pan",
                    "Keys",
                    tag,
                    -1.0..=1.0,
                    0.0,
                    value,
                    pan_words,
                );
            } else {
                let percent = |v: f32| format!("{:.0} %", v * 100.0);
                knob(
                    ui,
                    rect,
                    "Space",
                    "Keys",
                    tag,
                    0.0..=1.0,
                    0.0,
                    value,
                    percent,
                );
            }
        }
    }

    /// As they stand beside the fader of a wide strip.
    fn wide(ui: &mut Ui, now: &mut Values) {
        cells(ui, now, vec2(80.0, 80.0));
    }

    /// As close together as many tracks have them.
    fn narrow(ui: &mut Ui, now: &mut Values) {
        cells(ui, now, vec2(48.0, 80.0));
    }

    fn words(room: &Room<Values>) -> Vec<&str> {
        room.text().iter().map(|line| line.0).collect()
    }

    #[test]
    fn what_was_turned_says_how_far_and_the_rest_is_quiet() {
        let room = Room::new([0.36, 0.0, 0.0, 0.4], wide);
        assert_eq!(
            words(&room),
            ["Right 36", "Pan", "Space", "Pan", "40 %", "Space"]
        );
        let room = Room::new([0.36, 0.0, -0.05, 0.4], narrow);
        assert_eq!(
            words(&room),
            ["R 36", "Pan", "Space", "L 5", "Pan", "40 %", "Space"]
        );
    }

    #[test]
    fn no_value_runs_into_its_neighbour() {
        let shows: [fn(&mut Ui, &mut Values); 3] = [wide, narrow, narrow];
        for (show, pan) in shows.into_iter().zip([1.0, 1.0, 0.0]) {
            let mut room = Room::new([-1.0, 1.0, pan, 1.0], show);
            // The third one has the focus and shows even that it stands in the middle. Those before it lead back as well.
            (0..5).for_each(|_| room.key(Key::Tab));
            room.rest(1);
            let text = room.text();
            assert_eq!(text.len(), 8);
            for (i, (a, here)) in text.iter().enumerate() {
                for (b, there) in &text[i + 1..] {
                    let down = (here.center().y - there.center().y).abs();
                    let across = (there.left() - here.right()).max(here.left() - there.right());
                    assert!(
                        down > 16.5 || across >= 4.0,
                        "{a} {here:?} and {b} {there:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_knob_keeps_its_name_while_it_is_held() {
        let mut room = Room::new([0.0; 4], narrow);
        let from = pos2(64.0, 230.0);
        room.point(from);
        room.press(from, true);
        room.rest(1);
        assert_eq!(words(&room), ["Pan", "Space", "Pan", "Space", "Centre"]);
        room.point(from + vec2(10.0, 0.0));
        room.point(from + vec2(10.0 + 0.18 * TRAVEL, 0.0));
        room.rest(1);
        assert_eq!(
            words(&room),
            ["R 36", "Pan", "Space", "Pan", "Space", "Right 36"]
        );
        room.press(from, false);
        room.rest(1);
        assert_eq!(words(&room), ["R 36", "Pan", "Space", "Pan", "Space"]);
    }

    #[test]
    fn the_keys_turn_a_knob_and_hear_what_it_says() {
        let mut room = Room::new([-0.015, 0.0, 0.0, 0.0], narrow);
        room.key(Key::Tab);
        for (key, wanted) in [
            (Key::ArrowRight, "Centre"),
            (Key::ArrowUp, "Right 2"),
            (Key::PageUp, "Right 22"),
            (Key::End, "Right 100"),
            (Key::ArrowLeft, "Right 98"),
        ] {
            room.key(key);
            assert_eq!(
                (room.focused(), room.heard()),
                ("Pan, Keys", wanted),
                "after {key:?}"
            );
        }
        assert_eq!(room.inks("R 98"), [theme::IVORY], "it can be read as well");
        // First to what leads back to the middle.
        room.key(Key::Tab);
        assert!(room.focused().starts_with("Reset Pan"));
        room.key(Key::Tab);
        room.rest(1);
        assert_eq!((room.focused(), room.heard()), ("Space, Keys", "0 %"));
        assert_eq!(
            (room.inks("R 98"), room.inks("0 %")),
            (vec![theme::QUIET], vec![theme::IVORY])
        );
    }
}
