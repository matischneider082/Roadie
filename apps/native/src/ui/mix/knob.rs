//! A knob for fingers: drag up or right for more, down or left for less, from wherever it was. Only one that was turned
//! says how far, so that a desk full of them stays quiet.

use crate::{
    theme::{self, size},
    ui::{
        touch::{Finger, Fingers},
        widgets::{
            below, bubble, dial, line, line_width,
            paint::{answer, surface},
            place, Dragged, Slide,
        },
    },
};
use eframe::egui::{remap, Align2, Pos2, Rect, Ui};
use std::{
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

/// Pixels of dragging from one end to the other.
const TRAVEL: f32 = 170.0;
/// A tap must not change anything.
const SLACK: f32 = 5.0;
/// The largest ring.
const RADIUS: f32 = 28.0;

#[derive(Default)]
struct Hold {
    fingers: Fingers,
    /// Finger, where it started, the value then, and whether it has moved.
    grab: Option<(u32, Pos2, f32, bool)>,
    /// A key is down that changes it.
    keyed: bool,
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
    neutral: f32,
    value: &mut f32,
    words: impl Fn(f32) -> String,
) -> Dragged {
    let id = ui.unique_id().with(("knob", name, tag));
    let hold: Arc<Mutex<Hold>> = ui
        .ctx()
        .data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Hold>>>(id).clone());
    let mut hold = hold.lock().unwrap_or_else(|e| e.into_inner());
    let span = range.end() - range.start();
    let mut out = Dragged::default();
    for finger in hold.fingers.track(ui, rect) {
        match finger {
            Finger::Down { id, pos } if hold.grab.is_none() => {
                hold.grab = Some((id, pos, *value, false));
            }
            Finger::Down { .. } => {}
            Finger::Move { id, pos } => {
                let Some((_, from, start, moving)) = hold.grab.as_mut().filter(|g| g.0 == id)
                else {
                    continue;
                };
                let way = (pos.x - from.x) - (pos.y - from.y);
                if !*moving {
                    if from.distance(pos) >= SLACK {
                        (*moving, *from) = (true, pos);
                    }
                    continue;
                }
                let mut new = *start + way / TRAVEL * span;
                if (new - neutral).abs() < span * 0.025 {
                    new = neutral;
                }
                let new = new.clamp(*range.start(), *range.end());
                out.changed |= new != *value;
                *value = new;
            }
            Finger::Up { id, .. } => {
                if let Some((.., moving)) = hold.grab.filter(|g| g.0 == id) {
                    out.ended |= moving;
                    hold.grab = None;
                }
            }
        }
    }
    out.held = hold.grab.is_some_and(|g| g.3);
    if ui.is_rect_visible(rect) {
        surface(ui, rect, answer(ui, id, hold.grab.is_some()));
    }

    let says = format!("{name}, {of}");
    let slide = Slide {
        name: &says,
        words: &words,
        range: range.clone(),
        rest: Some(neutral),
    };
    let focused = slide.keys(ui, id, rect, value, &mut hold.keyed, &mut out);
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
            // The third one has the focus and shows even that it stands in the middle.
            (0..3).for_each(|_| room.key(Key::Tab));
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
        room.key(Key::Tab);
        room.rest(1);
        assert_eq!((room.focused(), room.heard()), ("Space, Keys", "0 %"));
        assert_eq!(
            (room.inks("R 98"), room.inks("0 %")),
            (vec![theme::QUIET], vec![theme::IVORY])
        );
    }
}
