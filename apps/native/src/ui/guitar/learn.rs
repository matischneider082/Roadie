//! Running the app without touching the screen: the fret remote, pedals and knobs.

use super::{drawings, set};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        frame::pulse,
        widgets::{form, icon_button, line, switch, Button, Icon},
    },
};
use eframe::egui::{pos2, vec2, Align2, Rect, Ui};
use rh_model::{Action, Mapping, RemoteCommand, Trigger};

const COMMANDS: [(RemoteCommand, &str); 19] = [
    (RemoteCommand::Record, "Record"),
    (RemoteCommand::Macro1, "Tone"),
    (RemoteCommand::PlayStop, "Play or stop"),
    (RemoteCommand::Macro2, "Drive"),
    (RemoteCommand::Capture, "Capture"),
    (RemoteCommand::Macro3, "Motion"),
    (RemoteCommand::Undo, "Undo"),
    (RemoteCommand::Macro4, "Space"),
    (RemoteCommand::Rewind, "Rewind"),
    (RemoteCommand::Macro5, "Echo"),
    (RemoteCommand::NextSound, "Next sound"),
    (RemoteCommand::Macro6, "Sustain"),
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
    (RemoteCommand::Stomp1, "Leveler on or off"),
    (RemoteCommand::Stomp2, "Dirt on or off"),
    (RemoteCommand::Stomp3, "Amp on or off"),
    (RemoteCommand::Stomp4, "Motion on or off"),
    (RemoteCommand::Stomp5, "Echo on or off"),
    (RemoteCommand::Stomp6, "Space on or off"),
];

pub(in crate::ui) fn target(index: usize) -> (RemoteCommand, &'static str) {
    if index < COMMANDS.len() {
        COMMANDS[index]
    } else {
        SWITCHES[index - COMMANDS.len()]
    }
}

pub fn show(ui: &mut Ui, studio: &mut Studio) {
    form::heading(ui, "Frets as buttons", true);
    let on = studio.view().input.fret_remote;
    let detail = "Pluck one of these frets twice, quickly, and nothing in between: on the A string for the footswitches of the pedalboard, on the low E for the rest. They make no sound while this is on.";
    if let Some(on) = switch(ui, "Use the two lowest strings as a remote", detail, on) {
        set(studio, |c| c.fret_remote = on);
    }
    ui.add_space(6.0);
    drawings::remote_neck(ui, on);

    form::heading(ui, "Pedals and knobs", false);
    form::note(
        ui,
        "Tap Learn, then press the pedal or turn the knob you want to use.",
    );
    let midi = studio.workspace().midi;
    if midi != crate::files::Workspace::default().midi {
        controls(ui, studio, &midi.map(target));
        return;
    }
    controls(ui, studio, &COMMANDS);

    form::heading(ui, "Footswitches of the pedalboard", false);
    form::note(
        ui,
        "They switch parts of the current sound, whichever view is open. Frets 15 to 20 on the A string do the same.",
    );
    controls(ui, studio, &SWITCHES);
}

/// Two in a row, each with its button.
fn controls(ui: &mut Ui, studio: &mut Studio, commands: &[(RemoteCommand, &str)]) {
    for pair in commands.chunks(2) {
        let row = form::row(ui, 62.0);
        let half = (row.width() - 40.0) / 2.0;
        for (i, (command, name)) in pair.iter().enumerate() {
            let corner = row.min + vec2((half + 40.0) * i as f32, 0.0);
            let rect = Rect::from_min_size(corner, vec2(half, row.height()));
            control(ui, rect, studio, *command, name);
        }
    }
}

fn control(ui: &Ui, rect: Rect, studio: &mut Studio, command: RemoteCommand, name: &str) {
    let view = studio.view();
    let learning = view.learning == Some(command);
    let mapped: Vec<Trigger> = view
        .mappings
        .iter()
        .filter(|m: &&Mapping| m.command == command)
        .map(|m| m.trigger)
        .collect();
    let y = rect.center().y;
    let label = if learning { "Cancel" } else { "Learn" };
    let says = format!("{label}: {name}");
    let button = Button::new(label).tag(name).says(&says);
    // The word ends where the column does.
    let wide = button.size(ui).x.max(Button::new("Cancel").size(ui).x);
    let end = rect.right() + Button::AIR;
    let at = Rect::from_min_max(pos2(end - button.size(ui).x, y - 25.0), pos2(end, y + 25.0));
    if button.at(ui, at).clicked() {
        let command = (!learning).then_some(command);
        studio.dispatch(Action::Learn { command });
    }
    let mut right = end - wide - 8.0;
    if let Some(trigger) = mapped.last().copied().filter(|_| !learning) {
        let at = Rect::from_center_size(pos2(right - 24.0, y), vec2(48.0, 50.0));
        let says = format!("Forget the control for {name}");
        let button = icon_button(Icon::Close, &says).icon_size(20.0);
        if button.ink(theme::QUIET).at(ui, at).clicked() {
            studio.dispatch(Action::RemoveMapping { trigger });
        }
        right = at.left() - 4.0;
    }
    let below = if learning {
        "Press or turn it now".to_string()
    } else {
        match mapped.as_slice() {
            [] => String::new(),
            [one] => trigger_words(*one),
            [.., last] => format!("{} and {} more", trigger_words(*last), mapped.len() - 1),
        }
    };
    let painter = ui.painter();
    let left = rect.left();
    let room = right - left;
    let font = theme::medium(size::LABEL);
    let up = if below.is_empty() { 0.0 } else { 11.0 };
    let at = pos2(left, y - up);
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        name,
        &font,
        theme::IVORY,
        room,
    );
    let ink = if learning {
        theme::IVORY.gamma_multiply(0.55 + 0.45 * pulse(ui))
    } else {
        theme::QUIET
    };
    let font = theme::text(15.0);
    let at = pos2(left, y + 12.0);
    line(painter, at, Align2::LEFT_CENTER, &below, &font, ink, room);
}

fn trigger_words(trigger: Trigger) -> String {
    match trigger {
        Trigger::Cc { channel, number } => format!("Control {number}, channel {channel}"),
        Trigger::Program { channel, number } => format!("Program {number}, channel {channel}"),
    }
}
