//! An ordinary electric guitar: a track of its own, and the audio input it is plugged into.

use super::setup::way;
use crate::{
    studio::{guitar::InputState, Studio},
    ui::{board::input::Panel, widgets::Button},
};
use eframe::egui::{pos2, Rect, Ui};
use rh_model::{Action, AmpKind, Category, LiveParams, Patch, Track, VoiceParams, MAX_TRACKS};

/// What its sound is called, and its track.
const NAME: &str = "Your guitar";
const ABOUT: &str =
    "Plug it into your audio interface. It gets a track of its own and plays through the \
    pedalboard. You hear it, but it is not recorded.";

/// The list of audio inputs hangs so far below the top of what it is shown for, which is the head of a unit on the
/// pedalboard, where it is at home.
const HEAD: f32 = 42.0;

/// The row of the first page that leads to it.
#[derive(Default)]
pub(super) struct Row {
    /// The list of audio inputs, with the switch that lets the app listen.
    input: Option<Panel>,
    /// The button is called something else since it was pressed with the keys, and should have them again.
    regain: bool,
}

/// Whether a track plays what arrives at the audio input.
fn is_live(track: &Track) -> bool {
    let mut layers = track.patch.layers.iter();
    layers.any(|layer| matches!(layer.voice, VoiceParams::Live(_)))
}

/// Whether that is the track one plays now.
pub(super) fn is_armed(studio: &Studio) -> bool {
    let view = studio.view();
    let mut tracks = view.project.tracks.iter();
    tracks.any(|track| Some(track.id) == view.armed && is_live(track))
}

impl Row {
    pub(super) fn show(&mut self, ui: &mut Ui, studio: &mut Studio) {
        let armed = is_armed(studio);
        let tracks = &studio.view().project.tracks;
        let full = tracks.len() >= MAX_TRACKS && !tracks.iter().any(is_live);
        let input = studio.guitar_input();
        let listening = armed && matches!(input.state, InputState::Listening { .. });
        let (title, about, button) = if armed {
            let button = Button::new("Audio input").says("Audio input of your guitar");
            (NAME, input.sentence().unwrap_or_default(), button)
        } else {
            let about = match full {
                true => format!(
                    "It needs a track of its own. A song can hold {MAX_TRACKS} tracks. Delete one to make room."
                ),
                false => ABOUT.into(),
            };
            let button = Button::new("Set it up").says("Set up an ordinary electric guitar");
            ("An ordinary electric guitar", about, button.enabled(!full))
        };
        let button = way(ui, listening, title, &about, button.opens());
        if std::mem::take(&mut self.regain) {
            button.request_focus();
        }
        if let Some(panel) = &mut self.input {
            let corner = pos2(button.rect.left(), button.rect.bottom() - HEAD);
            let unit = Rect::from_min_max(corner, button.rect.max);
            if panel.show(ui.ctx(), unit, studio) {
                self.input = None;
            }
        }
        if button.clicked() {
            take_up(studio);
            self.regain = button.has_focus();
            self.input = Some(Panel::open(studio));
            ui.ctx().request_repaint();
        }
    }
}

/// Play the track with the real guitar: the one that is there, or a new one.
fn take_up(studio: &mut Studio) {
    let tracks = &studio.view().project.tracks;
    if let Some(track) = tracks.iter().find(|track| is_live(track)) {
        let track = track.id;
        return studio.dispatch(Action::ArmTrack { track });
    }
    // A track is called after its sound as long as nobody has given it another name. So it begins with a sound whose
    // name is not taken yet, and is called what the next one is.
    let before = tracks.len();
    let free = |patch: &&Patch| tracks.iter().all(|track| track.name != patch.name);
    let preset = studio.catalog().patches.iter().find(free);
    let (Some(patch), Some(preset)) = (sound(studio), preset.map(|patch| patch.id.clone())) else {
        return;
    };
    studio.dispatch(Action::AddTrack { preset });
    let view = studio.view();
    if let Some(track) = view.armed.filter(|_| view.project.tracks.len() > before) {
        studio.dispatch(Action::SetSound { track, patch });
        studio.dispatch(Action::EndGesture);
    }
}

/// The strings of the player through the amplifier and the pedals of the current sound, if that is a guitar with an
/// amplifier, and otherwise of the first one in the catalogue that is.
fn sound(studio: &Studio) -> Option<Patch> {
    let fits =
        |patch: &&Patch| patch.category == Category::Guitar && patch.shape.amp != AmpKind::None;
    let view = studio.view();
    let mut tracks = view.project.tracks.iter();
    let current = tracks.find(|track| Some(track.id) == view.armed);
    let current = current.map(|track| &track.patch).filter(fits);
    let mut patch = current
        .or_else(|| studio.catalog().patches.iter().find(fits))?
        .clone();
    patch.layers.truncate(1);
    let strings = patch.layers.first_mut()?;
    strings.voice = VoiceParams::Live(LiveParams::default());
    strings.transpose = 0;
    patch.name = NAME.into();
    patch.blurb = "Your real strings, through the pedalboard.".into();
    Some(patch)
}
