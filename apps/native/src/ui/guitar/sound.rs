//! The sound device.

use super::live;
use crate::{
    host::{
        audio::{open_settings, HAS_SETTINGS},
        system::SOUND_SETTINGS,
    },
    studio::{AudioState, Studio},
    theme::{self, size},
    ui::{
        frame::Pretend,
        widgets::{form, line, switch_if, Button},
    },
};
use eframe::egui::{Align2, Ui};

pub fn show(ui: &mut Ui, studio: &mut Studio, pretend: &Pretend) {
    match pretend.audio(studio) {
        AudioState::Starting => form::note(ui, "Starting the sound."),
        AudioState::Failed { message } => {
            form::note(ui, &format!("No sound. {message}"));
            ui.add_space(12.0);
            if Button::new("Try again").answer().show(ui).clicked() {
                studio.retry_audio();
            }
            ui.add_space(8.0);
            settings(ui);
        }
        AudioState::Running {
            device,
            latency_ms,
            underruns,
        } => {
            fact(ui, "Playing through", &device);
            // A sound made of real strings has nothing to play by itself.
            if !live::is_armed(studio) && Button::new("Play a note").under(ui).clicked() {
                studio.play_demo();
            }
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
            if underruns > 0 {
                let about = match studio.fast_response() {
                    true => {
                        "Switch Fast response off. The computer then has more time for each sound."
                    }
                    false => "Close other programs, or choose lighter sounds on the other tracks.",
                };
                form::note(ui, about);
            }
            ui.add_space(8.0);
            fast_response(ui, studio);
            ui.add_space(8.0);
            form::note(
                ui,
                &format!("To use another device, choose it in {SOUND_SETTINGS}. Roadie follows."),
            );
            settings(ui);
        }
    }
}

/// Where a system has an address for that page. If it does not open, the sentence above says where it is.
fn settings(ui: &mut Ui) {
    if HAS_SETTINGS && Button::new("Open the sound settings").under(ui).clicked() {
        let _ = open_settings();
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
