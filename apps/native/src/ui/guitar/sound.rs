//! The sound device.

use crate::{
    host::system::SOUND_SETTINGS,
    studio::{AudioState, Studio},
    theme::{self, size},
    ui::{
        frame::Pretend,
        widgets::{form, line, switch_if, Button},
    },
};
use eframe::egui::{vec2, Align2, Rect, Ui};

pub fn show(ui: &mut Ui, studio: &mut Studio, pretend: &Pretend) {
    match pretend.audio(studio) {
        AudioState::Starting => form::note(ui, "Starting the sound."),
        AudioState::Failed { message } => {
            form::note(ui, &format!("No sound. {message}"));
            let row = form::row(ui, 56.0);
            let rect = Rect::from_min_size(row.min, vec2(150.0, row.height()));
            if Button::new("Try again").answer().at(ui, rect).clicked() {
                studio.retry_audio();
            }
        }
        AudioState::Running {
            device,
            latency_ms,
            underruns,
        } => {
            fact(ui, "Playing through", &device);
            fact(
                ui,
                "Delay from note to sound",
                &format!("{latency_ms:.1} ms"),
            );
            let gaps = match underruns {
                0 => "None".to_string(),
                n => n.to_string(),
            };
            fact(ui, "Dropouts since the start", &gaps);
            ui.add_space(8.0);
            fast_response(ui, studio);
            ui.add_space(8.0);
            form::note(
                ui,
                &format!("To use another device, choose it in {SOUND_SETTINGS}. Roadie follows."),
            );
        }
    }
}

/// A shorter delay, at the price of silence everywhere else.
fn fast_response(ui: &mut Ui, studio: &mut Studio) {
    let on = studio.fast_response();
    let available = studio.fast_response_available();
    let detail = if !available {
        "Your sound device cannot do this."
    } else if studio.fast_response_silences_others() {
        "A shorter delay. Other programs make no sound meanwhile."
    } else {
        "A shorter delay. It gives the computer more to do."
    };
    // Whoever has it on can always switch it off.
    let changed = switch_if(ui, available || on, "Fast response", detail, on);
    if let Some(on) = changed {
        studio.set_fast_response(on);
    }
}

/// A name on the left and its value on the right.
fn fact(ui: &mut Ui, name: &str, value: &str) {
    let row = form::row(ui, 40.0);
    let painter = ui.painter();
    let font = theme::text(size::LABEL);
    let name = line(
        painter,
        row.left_center(),
        Align2::LEFT_CENTER,
        name,
        &font,
        theme::QUIET,
        row.width() * 0.5,
    );
    let font = theme::medium(size::LABEL);
    let room = row.right() - name.right() - 24.0;
    let at = row.right_center();
    line(
        painter,
        at,
        Align2::RIGHT_CENTER,
        value,
        &font,
        theme::IVORY,
        room,
    );
}
