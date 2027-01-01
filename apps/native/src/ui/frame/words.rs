//! MIDI controller and hardware status in plain words.

use super::guitar::Surface;
use crate::{
    host::{
        instruments::{self, InstrumentState},
        system::SOUND_SETTINGS,
    },
    studio::{jam::LinkState, AudioState, GuitarLink, Studio},
    ui::ai::Staged,
};
use rh_dsp::samples::needed_by;
use rh_model::{EngineStatus, GuitarMode, InstrumentInfo};

/// What pictures show instead of the real hardware. Never set while someone plays.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    pub guitar: bool,
    /// Another controller than the usual one, by its name.
    pub plugged: Option<&'static str>,
    pub busy: bool,
    pub no_sound: bool,
    pub sound: bool,
    /// How often that sound has had a gap.
    pub gaps: u32,
    /// An AI app at the door.
    pub knock: bool,
    /// The two links into a live session. The people come with `Studio::pretend_session`.
    pub links: Option<[LinkState; 2]>,
    /// Services, answers and AI apps for the sound designer.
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
            // As the real one says it, which is the longest of them.
            AudioState::Failed {
                message: format!(
                    "No speakers or headphones were found. Plug some in, or choose them in {SOUND_SETTINGS}."
                ),
            }
        } else if self.sound {
            AudioState::Running {
                device: "Speakers (Realtek(R) Audio)".into(),
                latency_ms: 12.4,
                underruns: self.gaps,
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
        } else if let Some(name) = self.plugged {
            GuitarLink::Connected {
                name: name.into(),
                is_jamstik: false,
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

/// What the way to the settings of guitars, keyboards, pedals and the sound is called, as its sheet is.
pub const PLACE: &str = "Guitar and sound";

/// Lamp state, what stands at the way to that sheet, and optional idle hint for the connected MIDI controller.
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
                    Some("No guitar or keyboard yet. Connect one, or tap the neck to play.")
                }
                Surface::Keys => {
                    Some("No guitar or keyboard yet. Connect one, or tap the keys to play.")
                }
                Surface::None => None,
            };
            (false, PLACE.into(), help.map(String::from))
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

/// What to say when the armed track plays its stand-in for good. Nobody should have to judge an instrument by that.
pub(super) fn stand_in_words(studio: &Studio) -> Option<String> {
    let view = studio.view();
    let mut tracks = view.project.tracks.iter();
    let armed = tracks.find(|t| Some(t.id) == view.armed)?;
    let library = &studio.catalog().instruments;
    needed_by(&armed.patch).find_map(|id| {
        let state = studio.instrument_state(id)?;
        let way = way_back(&state, instruments::moved_away())?;
        let name = &library.iter().find(|i| i.id == id)?.name;
        Some(format!(
            "The recording \"{name}\" could not be loaded, so a stand-in plays. {way}"
        ))
    })
}

/// What brings a recording that is not coming by itself.
fn way_back(state: &InstrumentState, moved_away: bool) -> Option<&'static str> {
    match state {
        InstrumentState::Failed(_) => Some("Unpack Roadie again to put that right."),
        InstrumentState::Missing if moved_away => {
            Some("Open Roadie in the folder it was unpacked into.")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program built from the source has no recordings, and nobody has to hear of it. One that was dragged out of
    /// its folder has left them behind.
    #[test]
    fn a_recording_that_is_not_there_is_only_missed_where_it_was() {
        assert_eq!(way_back(&InstrumentState::Missing, false), None);
        let moved = way_back(&InstrumentState::Missing, true).unwrap();
        assert!(moved.contains("the folder it was unpacked into"), "{moved}");
        for moved in [false, true] {
            assert_eq!(way_back(&InstrumentState::Loading, moved), None);
            assert_eq!(way_back(&InstrumentState::Ready, moved), None);
            let broken = InstrumentState::Failed("the file holds something else".into());
            assert!(way_back(&broken, moved).unwrap().contains("Unpack Roadie"));
        }
        assert!(!instruments::moved_away(), "this one has its folder");
    }
}
