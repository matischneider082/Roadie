//! The ruler for whoever has no pointer: the playhead and the two ends of the cycle. The Tab key leads to them before
//! the tracks, and the arrow keys take them along. Nothing of them is seen but the ring, around what the timeline draws
//! there.

use super::{
    paint, rolling,
    scene::{self, CycleGrip, Scene},
    time, words, Arrange,
};
use crate::{studio::Studio, ui::keys};
use eframe::egui::{
    accesskit, pos2, vec2, Event, EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Ui,
    WidgetInfo,
};
use rh_model::{Action, Tick};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Handle {
    Playhead,
    Start,
    End,
}

const HANDLES: [(Handle, &str); 3] = [
    (Handle::Playhead, "Playhead"),
    (Handle::Start, "Start of the cycle"),
    (Handle::End, "End of the cycle"),
];

/// Without this an arrow would move the focus instead.
const ARROWS: EventFilter = EventFilter {
    tab: false,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

const KEYS: [Key; 6] = [
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Home,
    Key::End,
];

#[derive(Debug, Default)]
pub struct Steps {
    /// Where the key that is held down has brought its handle. Until it comes up, all of it is one step to undo.
    at: Option<(Handle, Tick)>,
    /// Where the playhead was when that was last said.
    told: Tick,
    /// The one that had the focus in the last frame.
    focus: Option<Handle>,
}

impl Arrange {
    /// Call it before the ruler is drawn. Returns where the ring of the focus belongs, for drawing it on top.
    pub(super) fn ruler_keys(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        scene: &Scene,
    ) -> Option<Rect> {
        let (mut ring, had) = (None, self.steps.focus.take());
        for (handle, name) in HANDLES {
            let id = Id::unique(("ruler", name));
            let place = self.place_of(studio, scene, handle);
            let response = ui.interact(place, id, Sense::focusable_noninteractive());
            let focused = response.has_focus();
            if focused {
                ui.memory_mut(|m| m.set_focus_lock_filter(id, ARROWS));
            }
            let mut heard = self.take_steps(ui, studio, handle, id, focused);
            if focused && had != Some(handle) {
                // The arrows are held on to from the next frame on, which must not wait for the first of them.
                ui.ctx().request_repaint();
                heard = true;
            }
            let at = self.tick_of(studio, handle);
            if heard {
                self.look_at(studio, scene, at);
            }
            if handle != Handle::Playhead {
                tell(ui, studio, &response, name, at);
            } else {
                // Nobody wants every bar read out while the song plays.
                if heard || !rolling(studio) {
                    self.steps.told = at;
                }
                tell(ui, studio, &response, name, self.steps.told);
            }
            if focused {
                self.steps.focus = Some(handle);
                let place = self.place_of(studio, scene, handle);
                ring = Some(place).filter(|p| scene.lanes.x_range().contains(p.center().x));
            }
            self.end_steps(ui, studio, handle, focused);
        }
        ring
    }

    fn tick_of(&self, studio: &Studio, handle: Handle) -> Tick {
        let cycle = studio.view().project.cycle;
        match (self.steps.at, handle) {
            (Some((held, at)), _) if held == handle => at,
            (_, Handle::Playhead) => studio.status().tick.round() as Tick,
            (_, Handle::Start) => cycle.start,
            (_, Handle::End) => cycle.end,
        }
    }

    /// Around the flag of the playhead, or the repeat sign.
    fn place_of(&self, studio: &Studio, scene: &Scene, handle: Handle) -> Rect {
        let x = scene.lanes.left() + self.axis.x(self.tick_of(studio, handle) as f64);
        let sign = scene.cycle.top() + 2.0;
        let (left, top, high) = match handle {
            Handle::Playhead => (x - 13.0, scene.ruler.bottom() - paint::FLAG - 6.0, 22.0),
            Handle::Start => (x - 5.0, sign, 30.0),
            Handle::End => (x - 21.0, sign, 30.0),
        };
        Rect::from_min_size(pos2(left, top), vec2(26.0, high))
    }

    /// By bars, and with Shift by the lines that a finger would find. Returns whether there were any steps.
    fn take_steps(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        handle: Handle,
        id: Id,
        focused: bool,
    ) -> bool {
        let project = &studio.view().project;
        let sig = project.time_sig;
        let (bar, beat) = (sig.bar_ticks(), sig.beat_ticks());
        let (line, cycle) = (self.axis.step(sig), project.cycle);
        let end = (scene::last_end(project) + bar - 1) / bar * bar;
        let from = self.tick_of(studio, handle);
        let mut to = None;
        ui.input(|i| {
            for event in &i.events {
                let at = to.unwrap_or(from);
                to = Some(match event {
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if focused && (modifiers.is_none() || modifiers.shift_only()) => {
                        let step = match (modifiers.shift, handle) {
                            (false, _) => bar,
                            (true, Handle::Playhead) => line,
                            (true, _) => line.max(beat),
                        };
                        match key {
                            Key::ArrowRight | Key::ArrowUp => time::beside(at, step, 1),
                            Key::ArrowLeft | Key::ArrowDown => time::beside(at, step, -1),
                            Key::Home => 0,
                            Key::End => end,
                            _ => continue,
                        }
                    }
                    Event::AccessKitActionRequest(wish)
                        if wish.target_node == id.accesskit_id() =>
                    {
                        match wish.action {
                            accesskit::Action::Increment => time::beside(at, bar, 1),
                            accesskit::Action::Decrement => time::beside(at, bar, -1),
                            _ => continue,
                        }
                    }
                    _ => continue,
                });
            }
        });
        if focused {
            // They would otherwise be lost on whatever has the focus, and nothing else is meant here.
            for (key, action) in [(Key::Space, Action::PlayStop), (Key::Enter, Action::Rewind)] {
                if ui.input_mut(|i| keys::pressed(i, Modifiers::NONE, key)) {
                    studio.dispatch(action);
                }
            }
        }
        let Some(to) = to else { return false };
        let grip = match handle {
            Handle::Playhead => {
                self.steps.at = Some((handle, to));
                studio.dispatch(Action::Seek { tick: to });
                return true;
            }
            Handle::Start => CycleGrip::Start,
            Handle::End => CycleGrip::End,
        };
        let place = |t: f64| (t.round() as Tick).max(0);
        let now = scene::drag_cycle(cycle, grip, from as f64, to as f64, beat, place);
        if now != cycle {
            studio.dispatch(Action::SetCycle { cycle: now });
        }
        let reached = if handle == Handle::Start {
            now.start
        } else {
            now.end
        };
        self.steps.at = Some((handle, reached));
        true
    }

    fn end_steps(&mut self, ui: &Ui, studio: &mut Studio, handle: Handle, focused: bool) {
        let down = focused && ui.input(|i| KEYS.iter().any(|key| i.key_down(*key)));
        if !down && self.steps.at.is_some_and(|(held, _)| held == handle) {
            self.steps.at = None;
            if handle != Handle::Playhead {
                studio.dispatch(Action::EndGesture);
            }
        }
    }

    /// Bring a moment into view if it is not there.
    fn look_at(&mut self, studio: &Studio, scene: &Scene, tick: Tick) {
        let width = scene.lanes.width();
        if (0.0..width - 40.0).contains(&self.axis.x(tick as f64)) {
            return;
        }
        self.axis.from = tick as f64 - (width / 3.0) as f64 / self.axis.scale;
        self.axis.confine(self.song_end(studio).max(tick), width);
        self.heading = None;
        self.follow = false;
    }
}

fn tell(ui: &Ui, studio: &Studio, response: &Response, name: &str, at: Tick) {
    let sig = studio.view().project.time_sig;
    response.widget_info(|| {
        // As with a stepper the arrows lead from value to value. There is no rail that a finger could slide along.
        let mut info = WidgetInfo::labeled(accesskit::Role::SpinButton, ui.is_enabled(), name);
        info.value = Some((at / sig.bar_ticks() + 1) as f64);
        info.current_text_value = Some(words::position(at, sig));
        info
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_min_numeric_value(1.0);
        for action in [accesskit::Action::Increment, accesskit::Action::Decrement] {
            node.add_action(action);
        }
    });
}
