//! MIDI controller and hardware status in plain words.

use super::guitar::Surface;
use crate::{
    studio::{jam::LinkState, AudioState, GuitarLink, Studio},
    ui::ai::Staged,
};
use rh_model::{EngineStatus, GuitarMode, InstrumentInfo};

/// What pictures show instead of the real hardware. Never set while someone plays.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    pub guitar: bool,
    pub busy: bool,
    pub no_sound: bool,
    pub sound: bool,
    /// An AI app at the door.
    pub knock: bool,
    /// The two links into a live session. The people come with `Studio::pretend_session`.
    pub links: Option<[LinkState; 2]>,
    /// Services, answers and AI apps for the panel "Ask for a sound".
    pub ai: Option<Box<Staged>>,
    /// A library of recorded instruments.
    pub instruments: Option<Vec<InstrumentInfo>>,
}

impl Pretend {
    /// Simulated AI app name waiting for permission in staged screenshots.
    pub fn knocking(&self) -> Option<&str> {
        self.knock.then_some("Claude")
    }

    /// Simulated or live audio output state.
    pub fn audio(&self, studio: &Studio) -> AudioState {
        if self.no_sound {
            AudioState::Failed {
                message: "No speakers or headphones were found. Plug some in.".into(),
            }
        } else if self.sound {
            AudioState::Running {
                device: "Speakers (Realtek(R) Audio)".into(),
                latency_ms: 12.4,
                underruns: 0,
            }
        } else {
            studio.audio().clone()
        }
    }

    /// Simulated or live MIDI controller connection state.
    pub fn link(&self, studio: &Studio) -> GuitarLink {
        let name = || "Jamstik MIDI OUT".to_string();
        if self.guitar {
            GuitarLink::Connected {
                name: name(),
                is_jamstik: true,
            }
        } else if self.busy {
            GuitarLink::Busy {
                name: name(),
                message: "Another program is using your Jamstik. Close Jamstik Creator, LOON or the other Roadie app.".into(),
            }
        } else {
            studio.link().clone()
        }
    }
}

/// Roman numeral label for single-channel (I), multi-channel (II), or MPE (III) MIDI mode.
pub fn mode_name(mode: GuitarMode) -> &'static str {
    match mode {
        GuitarMode::Single => "I",
        GuitarMode::Multi => "II",
        GuitarMode::Mpe => "III",
    }
}

/// Lamp state, short status label, and optional idle hint for the connected MIDI controller.
pub fn guitar_words(
    link: &GuitarLink,
    status: &EngineStatus,
    surface: Surface,
) -> (bool, String, Option<String>) {
    let is_jamstik = |name: &str| name.to_lowercase().contains("jamstik");
    match link {
        GuitarLink::None => {
            let help = match surface {
                Surface::Neck => {
                    "No MIDI controller yet. Connect one over USB, or tap the neck to play."
                }
                Surface::Keys => {
                    "No MIDI controller yet. Connect one over USB, or tap the keys to play."
                }
                Surface::None => return (false, "Connect controller".into(), None),
            };
            (false, "No controller".into(), Some(help.into()))
        }
        GuitarLink::Connected { name, is_jamstik } => {
            let words = match (is_jamstik, status.mode_known) {
                (true, true) => format!("Jamstik, mode {}", mode_name(status.mode)),
                (true, false) => "Jamstik".into(),
                (false, _) => name.clone(),
            };
            (true, words, None)
        }
        GuitarLink::Busy { name, message } => {
            let name = if is_jamstik(name) { "Jamstik" } else { name };
            let help = (surface != Surface::None).then(|| message.clone());
            (false, format!("{name} is busy"), help)
        }
    }
}
