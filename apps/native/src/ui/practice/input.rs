//! Only pluck counts, pitch and timestamps cross the microphone boundary.
//! The input closes on pause, song change, exit and completion.
use super::{adjust, form, Button, Run};
use crate::theme;
use crate::{
    host::ear::{self, Ear, Report},
    studio::Studio,
    ui::{
        frame::note_name,
        touch::{Finger, Fingers},
        widgets::Fretboard,
    },
};
use eframe::egui::{pos2, vec2, Align2, Key, Rect, Ui};
use rh_practice::Mic;
use std::time::Instant;

const KEYS: [(Key, &str); 13] = [
    (Key::A, "A"),
    (Key::W, "W"),
    (Key::S, "S"),
    (Key::E, "E"),
    (Key::D, "D"),
    (Key::F, "F"),
    (Key::T, "T"),
    (Key::G, "G"),
    (Key::Y, "Y"),
    (Key::H, "H"),
    (Key::U, "U"),
    (Key::J, "J"),
    (Key::K, "K"),
];

#[derive(Default)]
pub(super) struct Input {
    pub keys: bool,
    pub microphone: bool,
    pub warning: String,
    ear: Option<Ear>,
    mic: Mic,
    delay: i32,
    devices: Vec<ear::Input>,
    scan: Option<std::sync::mpsc::Receiver<Vec<ear::Input>>>,
    selected: Option<String>,
    fingers: Fingers,
    voices: Vec<(u32, u8, Instant)>,
    pub bottom: u8,
}

pub(super) fn monitoring(studio: &Studio) -> bool {
    use crate::studio::guitar::InputState;
    matches!(
        studio.guitar_input().state,
        InputState::Opening | InputState::Listening { .. }
    )
}

impl Input {
    pub fn setup(&mut self, ui: &mut Ui, studio: &Studio) {
        let busy = monitoring(studio);
        if busy {
            self.microphone = false;
            form::note(ui,"Your guitar is already using an audio input. Turn it off on the pedalboard before using the microphone here.");
        }
        let [a, b] = form::cells(form::row(ui, 52.0));
        if Button::new("MIDI or touch")
            .open(!self.microphone)
            .at(ui, a)
            .clicked()
        {
            self.microphone = false;
        }
        if Button::new("Mic or line-in")
            .enabled(!busy)
            .open(self.microphone)
            .at(ui, b)
            .clicked()
        {
            self.microphone = true;
            if self.devices.is_empty() && self.scan.is_none() {
                self.selected = studio.chosen_microphone().map(str::to_owned);
                let (send, receive) = std::sync::mpsc::channel();
                let ctx = ui.ctx().clone();
                if std::thread::Builder::new()
                    .name("practice-inputs".into())
                    .spawn(move || {
                        let _ = send.send(ear::inputs());
                        ctx.request_repaint();
                    })
                    .is_ok()
                {
                    self.scan = Some(receive);
                }
            }
        }
        if self.microphone {
            form::note(ui,"Use headphones. Play one note at a time in Rhythm or Notes. Listening starts when you play and no audio is saved.");
            if let Some(Ok(inputs)) = self.scan.as_ref().map(|scan| scan.try_recv()) {
                self.devices = inputs;
                self.scan = None;
                if !self
                    .devices
                    .iter()
                    .any(|d| Some(&d.id) == self.selected.as_ref())
                {
                    self.selected = None;
                }
            }
            let current = self
                .devices
                .iter()
                .position(|d| Some(&d.id) == self.selected.as_ref())
                .map_or(0, |i| i + 1);
            let label = if current == 0 {
                "System input"
            } else {
                &self.devices[current - 1].name
            };
            let row = form::row(ui, 48.0);
            let by = form::stepper(
                ui,
                row,
                "Audio input",
                label,
                current > 0,
                current < self.devices.len(),
            );
            if by != 0 {
                let next = current.saturating_add_signed(by as isize);
                self.selected = next.checked_sub(1).map(|i| self.devices[i].id.clone());
            }
            adjust(
                ui,
                "Calibration",
                &format!("{} ms", self.delay),
                self.delay > -200,
                self.delay < 300,
                |by| self.delay += 5 * by,
            );
            form::note(
                ui,
                "If you play on the beat and see Late, increase the delay. For Early, reduce it.",
            );
            if !self.warning.is_empty() {
                form::note(ui, &self.warning);
            }
        } else {
            form::note(ui,"Play a MIDI instrument, touch the neck or switch to Keys. Type A W S E D F T G Y H U J K for a chromatic octave. Z and X move down and up. Space taps the beat in Rhythm.");
        }
    }

    pub fn begin(&mut self) {
        self.warning.clear();
        self.mic = Mic::default();
    }

    pub fn release(&mut self, studio: &mut Studio) {
        self.fingers.release_all();
        for (id, ..) in self.voices.drain(..) {
            studio.touch_off(id);
        }
        if let Some(ear) = self.ear.take() {
            let _ = std::thread::Builder::new()
                .name("close-practice-input".into())
                .spawn(move || drop(ear));
        }
    }

    fn play(&mut self, studio: &mut Studio, run: &mut Run, time: f64, key: u8) {
        run.judge.hit(time, key);
        // As with editor previews, these notes cannot enter Capture or a take.
        let id = 0xE100_0000 + u32::from(key);
        studio.touch_off(id);
        self.voices.retain(|(held, ..)| *held != id);
        studio.touch_on(id, key, 92, 0);
        self.voices.push((id, key, Instant::now()));
    }

    pub fn lower(&mut self) {
        self.bottom = if self.bottom == 115 {
            108
        } else {
            self.bottom.saturating_sub(12)
        };
    }

    pub fn raise(&mut self) {
        self.bottom = (self.bottom + 12).min(115);
    }

    pub fn judgement_time(&self, time: f64) -> f64 {
        if self.microphone {
            time - f64::from(self.delay.max(0)) / 1000.0
        } else {
            time
        }
    }

    pub fn collect(&mut self, ui: &Ui, studio: &mut Studio, run: &mut Run, time: f64) {
        let now = Instant::now();
        self.voices.retain(|(id, _, start)| {
            if now.duration_since(*start).as_secs_f32() < 0.2 {
                return true;
            }
            studio.touch_off(*id);
            false
        });
        let when = |at| time - now.saturating_duration_since(at).as_secs_f64();
        while let Ok((at, key)) = studio.practice_player().notes.pop() {
            if !self.microphone {
                let key = key
                    .saturating_add_signed(studio.view().input.transpose)
                    .min(127);
                self.play(studio, run, when(at), key);
            }
        }
        if self.microphone {
            let ear = self
                .ear
                .get_or_insert_with(|| studio.practice_ear(self.selected.clone()));
            while let Some(report) = ear.next_report() {
                match report {
                    Report::Inputs(devices) => self.devices = devices,
                    Report::Listening(_) | Report::Silent(false) => self.warning.clear(),
                    Report::Silent(true) => self.warning = ear::SILENT.into(),
                    Report::Failed(trouble) => self.warning = trouble.explain(),
                }
            }
            while let Some((sound, at)) = ear.next_heard() {
                if let Some((hit, key)) = self.mic.hear(
                    when(at) - f64::from(self.delay) / 1000.0,
                    sound.pluck,
                    sound.hz,
                    sound.clarity,
                ) {
                    run.judge.hit(hit, key);
                }
            }
            return;
        }
        let pressed = |wanted| {
            ui.input(|i| {
                i.events.iter().any(|event| {
                    matches!(event,
            eframe::egui::Event::Key { key,pressed:true,repeat:false,modifiers,.. }
                if *key==wanted && !modifiers.command && !modifiers.alt)
                })
            })
        };
        if pressed(Key::Z) {
            self.lower();
        }
        if pressed(Key::X) {
            self.raise();
        }
        if run.judge.chart.level == 0 && pressed(Key::Space) {
            self.play(studio, run, time, self.bottom);
        }
        for (index, (key, _)) in KEYS.iter().enumerate() {
            if pressed(*key) {
                self.play(studio, run, time, self.bottom + index as u8);
            }
        }
    }

    pub fn surface(
        &mut self,
        ui: &Ui,
        rect: Rect,
        studio: &mut Studio,
        run: &mut Run,
        time: f64,
        notes: &[u8],
    ) {
        let tuning = studio.view().input.tuning.map(|v| {
            v.saturating_add_signed(studio.view().input.transpose)
                .min(127)
        });
        let board = Fretboard::new(rect, rect.left() + 52.0);
        if self.keys {
            let width = rect.width() / KEYS.len() as f32;
            for (i, (_, letter)) in KEYS.iter().enumerate() {
                let key = self.bottom + i as u8;
                let x = rect.left() + width * i as f32;
                let cell = rect.with_min_x(x + 2.0).with_max_x(x + width - 2.0);
                let selected = notes.contains(&key);
                let tint = if self.voices.iter().any(|v| v.1 == key) {
                    theme::LAMP
                } else if selected {
                    theme::IVORY
                } else if matches!(key % 12, 1 | 3 | 6 | 8 | 10) {
                    theme::NECK
                } else {
                    theme::BODY
                };
                let ink = if selected || tint == theme::LAMP {
                    theme::NECK
                } else {
                    theme::IVORY
                };
                ui.painter().rect_filled(cell, 6, tint);
                ui.painter().text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    note_name(key),
                    theme::medium(22.0),
                    ink,
                );
                ui.painter().text(
                    cell.center_bottom() - vec2(0.0, 22.0),
                    Align2::CENTER_CENTER,
                    letter,
                    theme::text(17.0),
                    ink,
                );
            }
        } else {
            let p = ui.painter();
            board.paint_board(p, &[]);
            board.paint_numbers(p, rect.bottom() + 12.0);
            board.paint_letters(
                p,
                rect.left() + 4.0,
                tuning.map(crate::ui::frame::note_names),
            );
            for string in 1..=6 {
                let y = board.string_y(string);
                p.line_segment(
                    [pos2(board.nut, y), pos2(rect.right(), y)],
                    (1.5 + f32::from(string) * 0.22, theme::string_color(string)),
                );
            }
            for key in notes {
                if let Some((string, fret)) = rh_guitar::place_on_neck(*key, &tuning, 5) {
                    if fret > board.frets {
                        continue;
                    }
                    let mid = pos2(board.spot(fret), board.string_y(string));
                    p.circle_filled(mid, board.radius().max(12.0), theme::string_color(string));
                    p.text(
                        mid,
                        Align2::CENTER_CENTER,
                        crate::ui::frame::note_names(*key),
                        theme::medium(16.0),
                        theme::NECK,
                    );
                }
            }
        }
        if !run.clock.paused.load(std::sync::atomic::Ordering::Acquire) && !self.microphone {
            for finger in self.fingers.track(ui, rect) {
                if let Finger::Down { pos, .. } = finger {
                    let key = if self.keys {
                        self.bottom + (((pos.x - rect.left()) / rect.width() * 13.0) as u8).min(12)
                    } else {
                        tuning[usize::from(board.string_at(pos.y)) - 1]
                            .saturating_add(board.fret_at(pos.x))
                            .min(127)
                    };
                    self.play(studio, run, time, key);
                }
            }
        }
    }
}
