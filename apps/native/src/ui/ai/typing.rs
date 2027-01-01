//! Who gets the next letters: the field at the foot of a conversation, or the studio.

use eframe::egui::{Event, Id, Ui};

/// Whether a finger does what is done in this frame.
pub fn by_finger(ui: &Ui) -> bool {
    let touches = |e: &Event| matches!(e, Event::Touch { .. });
    ui.input(|i| i.any_touches() || i.events.iter().any(touches))
}

/// Enter sends, and whoever types goes on typing: the studio would take the next letters for its keys, and R records.
/// The first Escape after that gives the keys back, the next one leaves. After a finger, or with the touch keyboard over
/// the window, the field lets go by itself, because the answer needs the room.
#[derive(Default)]
pub struct Typing {
    has_sent: bool,
}

impl Typing {
    /// What stood in this field is on its way.
    pub fn sent(&mut self, ui: &Ui, field: Id, covered: f32) {
        self.has_sent = true;
        let needs_room = by_finger(ui) || covered > 0.0;
        ui.memory_mut(|m| match needs_room {
            true => m.surrender_focus(field),
            false => m.request_focus(field),
        });
    }

    /// Whether Escape was meant for the field. egui has already taken the keys from it.
    pub fn takes_escape(&mut self, ui: &Ui, field: Id) -> bool {
        let had_keys = ui.memory(|m| m.had_focus_last_frame(field));
        had_keys && std::mem::take(&mut self.has_sent)
    }

    /// Somebody comes to the field anew. Until something is sent, Escape leads back at once.
    pub fn begin(&mut self) {
        self.has_sent = false;
    }
}
