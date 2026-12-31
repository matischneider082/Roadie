//! Several fingers at once.
//!
//! egui turns the first finger into a mouse pointer, which is right for buttons but not for a
//! fretboard. [`Fingers`] reports every finger separately, and the mouse as if it were one.
//!
//! ```ignore
//! for finger in self.fingers.track(ui, neck_rect) {
//!     match finger {
//!         Finger::Down { id, pos, .. } => studio.touch_on(id, key_at(pos), 96, string_at(pos)),
//!         Finger::Move { id, pos, .. } => studio.touch_bend(id, bend_at(pos)),
//!         Finger::Up { id, .. } => studio.touch_off(id),
//!     }
//! }
//! ```
//!
//! Give each touchable surface its own `Fingers`, call [`Fingers::track`] on every frame the surface
//! is shown, and [`Fingers::release_all`] when it goes away. Do not put other widgets inside the
//! rectangle, as a finger on them would count for both.

use eframe::egui::{
    Event, Id, PointerButton, Pos2, Rect, Sense, TouchDeviceId, TouchId, TouchPhase, Ui,
};
use std::sync::atomic::{AtomicU32, Ordering};

/// What a finger did. `id` is unique among all fingers since the program started, and is made to be
/// passed to `Studio::touch_on` and friends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finger {
    /// Landed inside the rectangle.
    Down { id: u32, pos: Pos2 },
    /// Moved, possibly out of the rectangle; a finger belongs to the place where it landed.
    Move { id: u32, pos: Pos2 },
    /// Lifted, or lost by Windows. Always follows a `Down`, exactly once.
    Up { id: u32, pos: Pos2 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Mouse,
    Touch(TouchDeviceId, TouchId),
}

#[derive(Clone, Copy, Debug)]
struct Held {
    source: Source,
    id: u32,
    pos: Pos2,
}

/// The fingers on one surface.
#[derive(Debug)]
pub struct Fingers {
    surface: u32,
    held: Vec<Held>,
}

fn next_id() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Default for Fingers {
    fn default() -> Self {
        Self::new()
    }
}

impl Fingers {
    pub fn new() -> Self {
        Self {
            surface: next_id(),
            held: Vec::new(),
        }
    }

    /// What happened inside `rect` since the last frame, in order. Also keeps scroll areas and
    /// windows underneath from reacting to the same fingers. Sheets and menus on top are respected.
    pub fn track(&mut self, ui: &Ui, rect: Rect) -> Vec<Finger> {
        // Only for fingers: with the Tab key it would be a stop without a name, and nothing would happen there.
        let id = Id::unique(("fingers", self.surface));
        ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
        let (events, touching, mouse_down) = ui.input(|i| {
            let mine = |e: &&Event| {
                matches!(
                    e,
                    Event::Touch { .. } | Event::PointerButton { .. } | Event::PointerMoved(_)
                )
            };
            (
                i.events.iter().filter(mine).cloned().collect::<Vec<_>>(),
                i.any_touches(),
                i.pointer.primary_down(),
            )
        });
        let area = rect.intersect(ui.clip_rect());
        let accepts = |pos: Pos2| {
            ui.is_enabled()
                && area.contains(pos)
                && ui
                    .ctx()
                    .layer_id_at(pos)
                    .is_none_or(|top| top == ui.layer_id())
        };
        self.feed(&events, touching, mouse_down, accepts)
    }

    /// Lift every finger, for example because the surface is no longer shown.
    pub fn release_all(&mut self) -> Vec<Finger> {
        self.held
            .drain(..)
            .map(|h| Finger::Up {
                id: h.id,
                pos: h.pos,
            })
            .collect()
    }

    /// The fingers now down, with their latest positions.
    pub fn held(&self) -> impl Iterator<Item = (u32, Pos2)> + '_ {
        self.held.iter().map(|h| (h.id, h.pos))
    }

    /// `touching` and `mouse_down` describe the moment after `events`.
    fn feed(
        &mut self,
        events: &[Event],
        touching: bool,
        mouse_down: bool,
        accepts: impl Fn(Pos2) -> bool,
    ) -> Vec<Finger> {
        let mut out = Vec::new();
        // While the screen is being touched, pointer events are only egui's echo of the first finger.
        let mouse_is_real = !touching && !events.iter().any(|e| matches!(e, Event::Touch { .. }));
        for event in events {
            match *event {
                Event::Touch {
                    device_id,
                    id,
                    phase,
                    pos,
                    ..
                } => {
                    let source = Source::Touch(device_id, id);
                    match phase {
                        TouchPhase::Start => self.press(source, pos, &accepts, &mut out),
                        TouchPhase::Move => self.slide(source, pos, &mut out),
                        TouchPhase::End | TouchPhase::Cancel => {
                            self.lift(|s| s == source, &mut out)
                        }
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    ..
                } if mouse_is_real => {
                    if pressed {
                        self.press(Source::Mouse, pos, &accepts, &mut out);
                    } else {
                        self.lift(|s| s == Source::Mouse, &mut out);
                    }
                }
                Event::PointerMoved(pos) if mouse_is_real => {
                    self.slide(Source::Mouse, pos, &mut out)
                }
                _ => {}
            }
        }
        // Windows sometimes swallows the end of a touch or click, for example when another window
        // takes over. Notes must not hang because of that.
        if !touching {
            self.lift(|s| s != Source::Mouse, &mut out);
        }
        if !mouse_down {
            self.lift(|s| s == Source::Mouse, &mut out);
        }
        out
    }

    fn press(
        &mut self,
        source: Source,
        pos: Pos2,
        accepts: &impl Fn(Pos2) -> bool,
        out: &mut Vec<Finger>,
    ) {
        self.lift(|s| s == source, out);
        if accepts(pos) {
            let id = next_id();
            self.held.push(Held { source, id, pos });
            out.push(Finger::Down { id, pos });
        }
    }

    fn slide(&mut self, source: Source, pos: Pos2, out: &mut Vec<Finger>) {
        if let Some(h) = self
            .held
            .iter_mut()
            .find(|h| h.source == source && h.pos != pos)
        {
            h.pos = pos;
            out.push(Finger::Move { id: h.id, pos });
        }
    }

    fn lift(&mut self, which: impl Fn(Source) -> bool, out: &mut Vec<Finger>) {
        self.held.retain(|h| {
            let gone = which(h.source);
            if gone {
                out.push(Finger::Up {
                    id: h.id,
                    pos: h.pos,
                });
            }
            !gone
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, pos2, Modifiers};

    fn touch(finger: u64, phase: TouchPhase, x: f32) -> Event {
        Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(finger),
            phase,
            pos: pos2(x, 10.0),
            force: None,
        }
    }
    fn button(pressed: bool, x: f32) -> Event {
        Event::PointerButton {
            pos: pos2(x, 10.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    fn moved(x: f32) -> Event {
        Event::PointerMoved(pos2(x, 10.0))
    }
    /// The surface covers x from 0 to 100.
    fn inside(pos: Pos2) -> bool {
        (0.0..100.0).contains(&pos.x)
    }
    fn summary(fingers: &[Finger]) -> String {
        fingers
            .iter()
            .map(|f| match f {
                Finger::Down { pos, .. } => format!("down {} ", pos.x),
                Finger::Move { pos, .. } => format!("move {} ", pos.x),
                Finger::Up { pos, .. } => format!("up {} ", pos.x),
            })
            .collect::<String>()
            .trim_end()
            .into()
    }

    #[test]
    fn a_finger_and_its_mouse_echo_count_once() {
        use TouchPhase::*;
        let mut f = Fingers::new();
        // Exactly what egui-winit sends for one tap and drag.
        let down = f.feed(
            &[touch(7, Start, 20.0), moved(20.0), button(true, 20.0)],
            true,
            true,
            inside,
        );
        assert_eq!(summary(&down), "down 20");
        assert_eq!(
            summary(&f.feed(&[touch(7, Move, 30.0), moved(30.0)], true, true, inside)),
            "move 30"
        );
        let up = f.feed(
            &[touch(7, End, 30.0), button(false, 30.0), Event::PointerGone],
            false,
            false,
            inside,
        );
        assert_eq!(summary(&up), "up 30");
        assert_eq!(f.held().count(), 0);
    }

    #[test]
    fn fingers_are_independent() {
        use TouchPhase::*;
        let mut f = Fingers::new();
        let down = f.feed(
            &[
                touch(1, Start, 10.0),
                moved(10.0),
                button(true, 10.0),
                touch(2, Start, 50.0),
            ],
            true,
            true,
            inside,
        );
        let [Finger::Down { id: a, .. }, Finger::Down { id: b, .. }] = down[..] else {
            panic!("{down:?}")
        };
        assert_ne!(a, b);
        // The first finger lifts; the second keeps going, now as the mouse echo.
        let next = f.feed(
            &[
                touch(1, End, 10.0),
                button(false, 10.0),
                touch(2, Move, 60.0),
                moved(60.0),
            ],
            true,
            false,
            inside,
        );
        assert_eq!(
            next,
            [
                Finger::Up {
                    id: a,
                    pos: pos2(10.0, 10.0)
                },
                Finger::Move {
                    id: b,
                    pos: pos2(60.0, 10.0)
                }
            ]
        );
        assert_eq!(
            summary(&f.feed(&[touch(2, End, 60.0)], false, false, inside)),
            "up 60"
        );
    }

    #[test]
    fn a_quick_tap_within_one_frame_is_complete() {
        use TouchPhase::*;
        let mut f = Fingers::new();
        let tap = [
            touch(3, Start, 5.0),
            moved(5.0),
            button(true, 5.0),
            touch(3, End, 5.0),
            button(false, 5.0),
        ];
        assert_eq!(summary(&f.feed(&tap, false, false, inside)), "down 5 up 5");
    }

    #[test]
    fn the_mouse_works_like_a_finger() {
        let mut f = Fingers::new();
        assert_eq!(
            summary(&f.feed(&[moved(20.0), button(true, 20.0)], false, true, inside)),
            "down 20"
        );
        assert_eq!(
            summary(&f.feed(&[moved(150.0)], false, true, inside)),
            "move 150",
            "may leave the surface"
        );
        assert_eq!(
            summary(&f.feed(&[button(false, 150.0)], false, false, inside)),
            "up 150"
        );
        assert_eq!(
            summary(&f.feed(&[moved(40.0)], false, false, inside)),
            "",
            "hovering is not touching"
        );
    }

    #[test]
    fn only_what_lands_inside_counts() {
        use TouchPhase::*;
        let mut f = Fingers::new();
        assert!(f
            .feed(
                &[touch(1, Start, 200.0), moved(200.0), button(true, 200.0)],
                true,
                true,
                inside
            )
            .is_empty());
        assert!(
            f.feed(&[touch(1, Move, 50.0), moved(50.0)], true, true, inside)
                .is_empty(),
            "slid in from outside"
        );
    }

    #[test]
    fn lost_endings_do_not_leave_notes_hanging() {
        use TouchPhase::*;
        let mut f = Fingers::new();
        f.feed(
            &[touch(1, Start, 10.0), touch(2, Start, 20.0)],
            true,
            true,
            inside,
        );
        assert_eq!(summary(&f.feed(&[], false, false, inside)), "up 10 up 20");
        f.feed(&[button(true, 30.0)], false, true, inside);
        assert_eq!(summary(&f.feed(&[], false, false, inside)), "up 30");
        f.feed(&[touch(4, Start, 10.0)], true, true, inside);
        assert_eq!(summary(&f.release_all()), "up 10");
        assert!(
            f.feed(&[touch(4, End, 10.0)], false, false, inside)
                .is_empty(),
            "already lifted"
        );
    }

    /// Through a real egui pass: a sheet on top must keep its touches to itself.
    #[test]
    fn a_sheet_on_top_shields_the_surface() {
        let ctx = egui::Context::default();
        let surface = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 400.0));
        let sheet = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 300.0));
        let mut fingers = Fingers::new();
        let mut frame = |events: Vec<Event>| {
            let mut seen = Vec::new();
            let input = egui::RawInput {
                events,
                screen_rect: Some(surface),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                seen.extend(fingers.track(ui, surface));
                egui::Area::new(Id::unique("sheet"))
                    .fixed_pos(sheet.min)
                    .show(ui.ctx(), |ui| {
                        ui.allocate_exact_size(sheet.size(), Sense::click());
                    });
            });
            output.textures_delta.clear();
            seen
        };
        // Two frames for egui to learn where the sheet is.
        frame(vec![]);
        frame(vec![]);
        let at = |finger, x, y| Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(finger),
            phase: TouchPhase::Start,
            pos: pos2(x, y),
            force: None,
        };
        let seen = frame(vec![at(1, 200.0, 200.0), at(2, 50.0, 50.0)]);
        assert_eq!(summary(&seen), "down 50");
    }
}
