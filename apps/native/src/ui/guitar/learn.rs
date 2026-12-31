//! Running the app without touching the screen: the fret remote, pedals and knobs.

use super::{drawings, set, Kind};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        frame::pulse,
        widgets::{focus_ring, form, icon_button, line, paint, switch, touched, Button, Icon},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Id, Key, Modifiers, Rect, Sense, Ui, WidgetInfo,
};
use rh_model::{Action, Mapping, RemoteCommand, Trigger};

/// The order is that of the numbers in which players keep their own, so nothing changes its place here.
const COMMANDS: [(RemoteCommand, &str); 19] = [
    (RemoteCommand::Record, "Record"),
    (RemoteCommand::Macro1, "Tone slider"),
    (RemoteCommand::PlayStop, "Play or stop"),
    (RemoteCommand::Macro2, "Drive slider"),
    (RemoteCommand::Capture, "Capture"),
    (RemoteCommand::Macro3, "Motion slider"),
    (RemoteCommand::Undo, "Undo"),
    (RemoteCommand::Macro4, "Space slider"),
    (RemoteCommand::Rewind, "Rewind"),
    (RemoteCommand::Macro5, "Echo slider"),
    (RemoteCommand::NextSound, "Next sound"),
    (RemoteCommand::Macro6, "Sustain slider"),
    (RemoteCommand::PrevSound, "Previous sound"),
    (RemoteCommand::TrackVolume, "Track volume"),
    (RemoteCommand::NextTrack, "Next track"),
    (RemoteCommand::ToggleCycle, "Cycle"),
    (RemoteCommand::PrevTrack, "Previous track"),
    (RemoteCommand::ToggleClick, "Click"),
    (RemoteCommand::Tuner, "Tuner"),
];

/// The pedalboard, from left to right. They work in every view.
const SWITCHES: [(RemoteCommand, &str); 6] = [
    (RemoteCommand::Stomp1, "Leveller on or off"),
    (RemoteCommand::Stomp2, "Dirt on or off"),
    (RemoteCommand::Stomp3, "Amp on or off"),
    (RemoteCommand::Stomp4, "Motion on or off"),
    (RemoteCommand::Stomp5, "Echo on or off"),
    (RemoteCommand::Stomp6, "Space on or off"),
];

/// By what they are about, as in the browser: the most useful ones first.
const GROUPS: [(&str, &[RemoteCommand]); 4] = {
    use RemoteCommand::*;
    [
        (
            "Song",
            &[
                Record,
                PlayStop,
                Capture,
                Undo,
                Tuner,
                Rewind,
                ToggleCycle,
                ToggleClick,
            ],
        ),
        (
            "Sounds and tracks",
            &[NextSound, PrevSound, NextTrack, PrevTrack, TrackVolume],
        ),
        (
            "Pedalboard",
            &[Stomp1, Stomp2, Stomp3, Stomp4, Stomp5, Stomp6],
        ),
        ("Sliders", &[Macro1, Macro2, Macro3, Macro4, Macro5, Macro6]),
    ]
};

pub(in crate::ui) fn target(index: usize) -> (RemoteCommand, &'static str) {
    if index < COMMANDS.len() {
        COMMANDS[index]
    } else {
        SWITCHES[index - COMMANDS.len()]
    }
}

fn called(command: RemoteCommand) -> &'static str {
    let mut all = COMMANDS.iter().chain(&SWITCHES);
    all.find(|known| known.0 == command)
        .map_or("", |known| known.1)
}

/// So long one waits for a pedal before it says what may be wrong.
const PATIENCE: f64 = 10.0;

#[derive(Default)]
pub struct Page {
    /// What waits for a pedal, and since when. That begins once something is connected that could answer.
    waits: Option<(RemoteCommand, f64)>,
}

impl Page {
    /// `kind` is what is connected, if anything is.
    pub(super) fn show(&mut self, ui: &mut Ui, studio: &mut Studio, kind: Option<Kind>) {
        if studio.view().learning.is_none() {
            self.waits = None;
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            // The first Escape takes back the last thing, and the next one closes the sheet.
            studio.dispatch(Action::Learn { command: None });
        }
        let strings = kind != Some(Kind::Keyboard);
        if strings {
            frets(ui, studio);
        }
        form::heading(ui, "Pedals and knobs", !strings);
        form::note(
            ui,
            "Choose what it should do, then press a pedal or turn a knob.",
        );
        let own = studio.workspace().midi;
        if own == crate::files::Workspace::default().midi {
            for (i, (about, commands)) in GROUPS.into_iter().enumerate() {
                ui.add_space(if i == 0 { 2.0 } else { 12.0 });
                let row = form::row(ui, 28.0);
                let (font, left) = (theme::text(size::BODY), Align2::LEFT_CENTER);
                let room = row.width();
                let at = row.left_center();
                line(ui.painter(), at, left, about, &font, theme::QUIET, room);
                self.commands(ui, studio, kind, commands);
            }
        } else {
            ui.add_space(8.0);
            let own = own.map(|index| target(index).0);
            self.commands(ui, studio, kind, &own);
        }
        ui.add_space(20.0);
        form::note(
            ui,
            "A sustain pedal holds notes until you teach it something else.",
        );
    }

    /// Three in a row. Below the row with the one that is learned it says what it waits for.
    fn commands(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        kind: Option<Kind>,
        commands: &[RemoteCommand],
    ) {
        for three in commands.chunks(3) {
            let row = form::row(ui, 56.0);
            let size = vec2(row.width() / 3.0, row.height());
            for (i, command) in three.iter().enumerate() {
                // The words begin at the edge of the text, and what can be touched a little before it.
                let left = row.left() - Button::AIR + size.x * i as f32;
                let rect = Rect::from_min_size(pos2(left, row.top()), size);
                teach(ui, rect, studio, *command);
            }
            let learning = studio.view().learning;
            if let Some(command) = learning.filter(|command| three.contains(command)) {
                self.prompt(ui, studio, command, kind.is_some());
            }
        }
    }

    /// What to do now, or what may be wrong, and the way out.
    fn prompt(&mut self, ui: &mut Ui, studio: &mut Studio, command: RemoteCommand, there: bool) {
        let now = ui.input(|i| i.time);
        let before = self.waits.filter(|waits| waits.0 == command);
        let since = before.filter(|_| there).map_or(now, |waits| waits.1);
        self.waits = Some((command, since));
        let left = PATIENCE - (now - since);
        let name = called(command);
        let mut ink = theme::IVORY;
        let words = if !there {
            format!("Connect a controller first, then press the pedal or turn the knob for {name}.")
        } else if left > 0.0 {
            ui.ctx().request_repaint_after_secs(left as f32);
            ink = ink.gamma_multiply(0.7 + 0.3 * pulse(ui));
            format!("Press the pedal or turn the knob for {name} now.")
        } else {
            "Nothing has arrived. Pads that send notes cannot be used here.".into()
        };
        let cancel = Button::new("Cancel");
        let wide = cancel.size(ui).x;
        let room = ui.available_width() + Button::AIR - wide - 20.0;
        let font = theme::text(size::DENSE);
        let text = ui.painter().layout(words.clone(), font, ink, room);
        let row = form::row(ui, (text.size().y + 20.0).max(56.0));
        let at = pos2(row.left(), row.center().y - text.size().y / 2.0);
        let place = Rect::from_min_size(at, text.size());
        ui.painter().galley(at, text, ink);
        let said = ui.interact(place, ui.unique_id().with("prompt"), Sense::hover());
        said.widget_info(|| WidgetInfo::labeled(Role::Status, true, &words));
        let end = row.right_center() + vec2(Button::AIR - wide, -size::TOUCH / 2.0);
        let rect = Rect::from_min_size(end, vec2(wide, size::TOUCH));
        let cancel = cancel.at(ui, rect);
        if cancel.clicked() {
            studio.dispatch(Action::Learn { command: None });
            // The keys go back to where they came from.
            if cancel.has_focus() {
                ui.memory_mut(|m| m.request_focus(id_of(ui, command)));
            }
        }
        if before.is_none() {
            ui.scroll_to_rect(row.expand(16.0), None);
        }
    }
}

/// The two lowest strings as a remote control. The switch says what this is about, so it needs no heading.
fn frets(ui: &mut Ui, studio: &mut Studio) {
    let on = studio.view().input.fret_remote;
    let detail = "Pluck one of these frets twice, quickly, and nothing in between: on the A string for the footswitches of the pedalboard, on the low E for the rest. They make no sound while this is on.";
    if let Some(on) = switch(ui, "Use the two lowest strings as a remote", detail, on) {
        set(studio, |c| c.fret_remote = on);
    }
    ui.add_space(6.0);
    drawings::remote_neck(ui, on);
}

fn id_of(ui: &Ui, command: RemoteCommand) -> Id {
    ui.unique_id().with(("learn", called(command)))
}

/// Something that a pedal can do. A tap waits for the pedal; below the name is the one that does it already.
fn teach(ui: &Ui, rect: Rect, studio: &mut Studio, command: RemoteCommand) {
    let view = studio.view();
    let name = called(command);
    let learning = view.learning == Some(command);
    let mapped: Vec<Trigger> = view
        .mappings
        .iter()
        .filter(|m: &&Mapping| m.command == command)
        .map(|m| m.trigger)
        .collect();
    let last = mapped.last().copied().filter(|_| !learning);
    let (all, cross) = match last {
        Some(_) => rect.split_left_right_at_x(rect.right() - size::TOUCH),
        None => (rect, rect),
    };
    let button = ui.interact(all, id_of(ui, command), Sense::click());
    let says = format!("Learn: {name}");
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, learning, &says));
    let below = match mapped.as_slice() {
        [] => String::new(),
        [one] => trigger_words(*one),
        [.., last] => format!("{} and {} more", in_short(*last), mapped.len() - 1),
    };
    ui.ctx().accesskit_node_builder(button.id, |node| {
        if !below.is_empty() {
            node.set_description(below.as_str());
        }
    });
    touched(ui, all, &button);
    if button.has_focus() {
        focus_ring(ui, all);
    }
    let painter = ui.painter();
    let (x, y) = (all.left() + Button::AIR, all.center().y);
    let room = all.right() - x;
    let (font, left) = (theme::medium(size::LABEL), Align2::LEFT_CENTER);
    let up = if last.is_some() { 11.0 } else { 0.0 };
    let at = pos2(x, y - up);
    let said = line(painter, at, left, name, &font, theme::IVORY, room);
    if learning {
        paint::across(painter, said.x_range(), y + 15.0, 2.0, theme::IVORY);
    } else {
        let font = theme::text(size::SMALL);
        let at = pos2(x, y + 12.0);
        line(painter, at, left, &below, &font, theme::QUIET, room);
    }
    if button.clicked() {
        let command = (!learning).then_some(command);
        studio.dispatch(Action::Learn { command });
    }
    if let Some(trigger) = last {
        let says = format!("Forget the control for {name}");
        let forget = icon_button(Icon::Close, &says).icon_size(20.0);
        let forget = forget.ink(theme::QUIET).at(ui, cross);
        if forget.clicked() {
            studio.dispatch(Action::RemoveMapping { trigger });
            if forget.has_focus() {
                ui.memory_mut(|m| m.request_focus(button.id));
            }
        }
    }
}

fn in_short(trigger: Trigger) -> String {
    match trigger {
        Trigger::Cc { number, .. } => format!("Control {number}"),
        Trigger::Program { number, .. } => format!("Program {number}"),
    }
}

fn trigger_words(trigger: Trigger) -> String {
    match trigger {
        Trigger::Cc { channel, number } => format!("Control {number}, channel {channel}"),
        Trigger::Program { channel, number } => format!("Program {number}, channel {channel}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_stands_under_one_heading() {
        let mut all: Vec<_> = COMMANDS.iter().chain(&SWITCHES).map(|c| c.0).collect();
        for command in GROUPS.iter().flat_map(|group| group.1) {
            let at = all.iter().position(|c| c == command);
            all.remove(at.unwrap_or_else(|| panic!("{command:?} stands there twice")));
        }
        assert!(all.is_empty(), "nowhere: {all:?}");
    }
}
