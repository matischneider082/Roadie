//! From fingers to gestures: tap, drag, pinch, and the glide after a flick.
//!
//! A surface owns one [`Gestures`]. It decides what a gesture means only when the finger has moved,
//! so a tap never nudges anything, and a second finger always turns a drag into a pinch.

use crate::ui::touch::{Finger, Fingers};
use eframe::egui::{Event, Pos2, Rect, Ui, Vec2};

/// How far a finger may wander and still tap.
const FINGER_SLOP: f32 = 10.0;
const MOUSE_SLOP: f32 = 4.0;
/// Seconds of movement that count for the speed of a flick.
const MEMORY: f64 = 0.09;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// A finger or the mouse button landed; what follows says what it wanted.
    Down { pos: Pos2, touch: bool },
    /// Lifted where it landed.
    Tap { pos: Pos2, touch: bool },
    /// Moved away from `from`. `first` is true once per drag.
    Drag {
        from: Pos2,
        pos: Pos2,
        delta: Vec2,
        first: bool,
        touch: bool,
    },
    /// The end of a drag, with its speed in pixels per second.
    Drop { velocity: Vec2 },
    /// A second finger landed: whatever the first was doing did not mean it.
    Cancel,
    /// Two or more fingers. `zoom` is per direction and 1 when unchanged.
    Pinch { center: Pos2, pan: Vec2, zoom: Vec2 },
}

#[derive(Clone, Copy, Debug)]
struct Held {
    id: u32,
    from: Pos2,
    pos: Pos2,
    touch: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    /// One finger, not moved yet.
    Resting,
    Dragging,
    /// Lasts until every finger is up, so lifting one of two does not scroll by accident.
    Pinching,
}

#[derive(Default)]
pub struct Gestures {
    fingers: Fingers,
    held: Vec<Held>,
    phase: Phase,
    /// Recent positions of the dragging finger.
    trail: Vec<(f64, Pos2)>,
}

impl Gestures {
    /// What happened on `rect` since the last frame.
    pub fn track(&mut self, ui: &Ui, rect: Rect) -> Vec<Gesture> {
        let fingers = self.fingers.track(ui, rect);
        if fingers.is_empty() {
            return vec![];
        }
        let (now, touch) = ui.input(|i| {
            let touched = i.events.iter().any(|e| matches!(e, Event::Touch { .. }));
            (i.time, i.any_touches() || touched)
        });
        self.feed(&fingers, now, touch)
    }

    /// Forget everything, for example because the surface is no longer shown. Returns true if a drag
    /// was going on.
    pub fn reset(&mut self) -> bool {
        self.fingers.release_all();
        self.held.clear();
        std::mem::take(&mut self.phase) == Phase::Dragging
    }

    pub fn is_down(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Where a finger rests that has not moved yet, so that what it touches can answer at once.
    pub fn resting(&self) -> Option<Pos2> {
        let held = self.held.first().filter(|_| self.phase == Phase::Resting);
        held.map(|h| h.pos)
    }

    pub fn feed(&mut self, fingers: &[Finger], now: f64, touch: bool) -> Vec<Gesture> {
        let mut out = vec![];
        for finger in fingers {
            match *finger {
                Finger::Down { id, pos } => self.down(id, pos, touch, now, &mut out),
                Finger::Move { id, pos } => self.moved(id, pos, now, &mut out),
                Finger::Up { id, .. } => self.up(id, now, &mut out),
            }
        }
        // Each finger of a pinch reports its own movement; one step per frame is enough.
        merge_pinches(&mut out);
        out
    }

    fn down(&mut self, id: u32, pos: Pos2, touch: bool, now: f64, out: &mut Vec<Gesture>) {
        self.held.push(Held {
            id,
            from: pos,
            pos,
            touch,
        });
        match self.phase {
            Phase::Idle => {
                self.phase = Phase::Resting;
                self.trail = vec![(now, pos)];
                out.push(Gesture::Down { pos, touch });
            }
            Phase::Resting | Phase::Dragging => {
                out.push(Gesture::Cancel);
                self.phase = Phase::Pinching;
            }
            Phase::Pinching => {}
        }
    }

    fn moved(&mut self, id: u32, pos: Pos2, now: f64, out: &mut Vec<Gesture>) {
        let before = self.spread();
        let Some(held) = self.held.iter_mut().find(|h| h.id == id) else {
            return;
        };
        let last = std::mem::replace(&mut held.pos, pos);
        let Held { from, touch, .. } = *held;
        match self.phase {
            Phase::Idle => {}
            Phase::Resting => {
                let slop = if touch { FINGER_SLOP } else { MOUSE_SLOP };
                if from.distance(pos) > slop {
                    self.phase = Phase::Dragging;
                    self.trail.push((now, pos));
                    out.push(Gesture::Drag {
                        from,
                        pos,
                        delta: pos - from,
                        first: true,
                        touch,
                    });
                }
            }
            Phase::Dragging => {
                self.trail.push((now, pos));
                out.push(Gesture::Drag {
                    from,
                    pos,
                    delta: pos - last,
                    first: false,
                    touch,
                });
            }
            Phase::Pinching => {
                let after = self.spread();
                let ratio = |a: f32, b: f32| if a > 24.0 && b > 24.0 { b / a } else { 1.0 };
                out.push(Gesture::Pinch {
                    center: after.0,
                    pan: after.0 - before.0,
                    zoom: Vec2::new(ratio(before.1.x, after.1.x), ratio(before.1.y, after.1.y)),
                });
            }
        }
    }

    fn up(&mut self, id: u32, now: f64, out: &mut Vec<Gesture>) {
        let Some(i) = self.held.iter().position(|h| h.id == id) else {
            return;
        };
        let held = self.held.remove(i);
        match self.phase {
            Phase::Resting => out.push(Gesture::Tap {
                pos: held.from,
                touch: held.touch,
            }),
            Phase::Dragging => out.push(Gesture::Drop {
                velocity: self.speed(now),
            }),
            Phase::Idle | Phase::Pinching => {}
        }
        if self.held.is_empty() {
            self.phase = Phase::Idle;
        }
    }

    /// The middle of the fingers and how far apart they are in each direction.
    fn spread(&self) -> (Pos2, Vec2) {
        let mut bounds = Rect::NOTHING;
        let mut sum = Vec2::ZERO;
        for h in &self.held {
            bounds.extend_with(h.pos);
            sum += h.pos.to_vec2();
        }
        let middle = (sum / self.held.len().max(1) as f32).to_pos2();
        (middle, bounds.size())
    }

    fn speed(&mut self, now: f64) -> Vec2 {
        self.trail.retain(|(at, _)| now - at <= MEMORY);
        match (self.trail.first(), self.trail.last()) {
            (Some((t0, a)), Some((t1, b))) if t1 - t0 > 0.008 => (*b - *a) / (t1 - t0) as f32,
            _ => Vec2::ZERO,
        }
    }
}

fn merge_pinches(out: &mut Vec<Gesture>) {
    let mut merged: Vec<Gesture> = Vec::with_capacity(out.len());
    for gesture in out.drain(..) {
        if let (
            Gesture::Pinch { center, pan, zoom },
            Some(Gesture::Pinch {
                center: c,
                pan: p,
                zoom: z,
            }),
        ) = (gesture, merged.last_mut())
        {
            *c = center;
            *p += pan;
            *z = Vec2::new(z.x * zoom.x, z.y * zoom.y);
        } else {
            merged.push(gesture);
        }
    }
    *out = merged;
}

/// Movement that goes on after the finger has left and slows down by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glide(Vec2);

impl Glide {
    const SLOWEST: f32 = 24.0;
    const FASTEST: f32 = 6000.0;
    /// How quickly it slows down, per second.
    const FRICTION: f32 = 4.2;

    pub fn start(velocity: Vec2) -> Self {
        let speed = velocity.length();
        if speed < Self::SLOWEST * 4.0 {
            Self::default()
        } else {
            Self(velocity * (speed.min(Self::FASTEST) / speed))
        }
    }

    pub fn stop(&mut self) {
        self.0 = Vec2::ZERO;
    }

    pub fn moving(&self) -> bool {
        self.0 != Vec2::ZERO
    }

    /// How far it goes in `dt` seconds.
    pub fn step(&mut self, dt: f32) -> Vec2 {
        let dt = dt.clamp(0.0, 0.05);
        let way = self.0 * dt;
        self.0 *= (-Self::FRICTION * dt).exp();
        if self.0.length() < Self::SLOWEST {
            self.stop();
        }
        way
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn down(id: u32, x: f32, y: f32) -> Finger {
        Finger::Down {
            id,
            pos: pos2(x, y),
        }
    }
    fn to(id: u32, x: f32, y: f32) -> Finger {
        Finger::Move {
            id,
            pos: pos2(x, y),
        }
    }
    fn up(id: u32) -> Finger {
        Finger::Up {
            id,
            pos: Pos2::ZERO,
        }
    }

    #[test]
    fn a_wobbly_finger_still_taps() {
        let mut g = Gestures::default();
        g.feed(&[down(1, 100.0, 100.0)], 0.0, true);
        assert_eq!(g.feed(&[to(1, 106.0, 104.0)], 0.1, true), []);
        assert_eq!(
            g.feed(&[up(1)], 0.2, true),
            [Gesture::Tap {
                pos: pos2(100.0, 100.0),
                touch: true
            }]
        );
        assert!(!g.is_down());
    }

    #[test]
    fn a_mouse_drags_sooner_than_a_finger_and_nothing_is_lost() {
        for (touch, starts) in [(true, false), (false, true)] {
            let mut g = Gestures::default();
            g.feed(&[down(1, 0.0, 0.0)], 0.0, touch);
            let out = g.feed(&[to(1, 6.0, 0.0)], 0.01, touch);
            assert_eq!(!out.is_empty(), starts);
            let mut moved = Vec2::ZERO;
            for g in out
                .into_iter()
                .chain(g.feed(&[to(1, 40.0, 8.0)], 0.02, touch))
            {
                if let Gesture::Drag { delta, .. } = g {
                    moved += delta;
                }
            }
            assert_eq!(moved, vec2(40.0, 8.0));
        }
    }

    #[test]
    fn a_flick_has_speed_and_a_careful_stop_has_none() {
        let flick = |pause: f64| {
            let mut g = Gestures::default();
            g.feed(&[down(1, 0.0, 0.0)], 0.0, true);
            for i in 1..=10 {
                g.feed(&[to(1, i as f32 * 10.0, 0.0)], i as f64 * 0.01, true);
            }
            g.feed(&[up(1)], 0.1 + pause, true)
        };
        let Gesture::Drop { velocity } = flick(0.005)[0] else {
            panic!()
        };
        assert!((velocity.x - 1000.0).abs() < 50.0, "{velocity:?}");
        assert_eq!(
            flick(0.3),
            [Gesture::Drop {
                velocity: Vec2::ZERO
            }]
        );
    }

    #[test]
    fn a_second_finger_turns_a_drag_into_a_pinch() {
        let mut g = Gestures::default();
        g.feed(&[down(1, 100.0, 100.0), to(1, 130.0, 100.0)], 0.0, true);
        let out = g.feed(&[down(2, 230.0, 100.0)], 0.1, true);
        assert_eq!(out, [Gesture::Cancel]);
        // Both fingers move out by 50: twice as far apart, same middle.
        let out = g.feed(&[to(1, 80.0, 100.0), to(2, 280.0, 100.0)], 0.2, true);
        let [Gesture::Pinch { center, pan, zoom }] = out[..] else {
            panic!("{out:?}")
        };
        assert_eq!((center, pan), (pos2(180.0, 100.0), Vec2::ZERO));
        assert!((zoom.x - 2.0).abs() < 1e-3);
        assert_eq!(zoom.y, 1.0, "side by side fingers do not zoom upwards");
        // One finger stays: no scrolling, no tap.
        assert_eq!(g.feed(&[up(2)], 0.3, true), []);
        assert_eq!(g.feed(&[up(1)], 0.4, true), []);
        assert!(!g.is_down());
    }

    #[test]
    fn a_glide_ends() {
        let mut glide = Glide::start(vec2(1500.0, 0.0));
        let mut way = 0.0;
        let mut frames = 0;
        while glide.moving() {
            way += glide.step(1.0 / 60.0).x;
            frames += 1;
            assert!(frames < 200);
        }
        assert!((250.0..450.0).contains(&way), "{way}");
        assert!(
            !Glide::start(vec2(30.0, 10.0)).moving(),
            "too slow to count"
        );
    }
}
