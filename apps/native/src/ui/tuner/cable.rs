//! Who plays an ordinary guitar on the cable of an audio interface is heard by Roadie already. So while that input is on
//! and no MIDI guitar is there, the tuner listens to it without being asked, and goes back to what was chosen for it
//! before when it closes. What the player chooses instead stays.

use super::{settings, Ears};
use crate::studio::Studio;
use eframe::egui::{Context, Id};
use rh_tuner::Source;

/// What the tuner listens to, and which of the audio inputs it would use.
type Listening = (Source, Option<String>);

/// Outlives the page, because a pedal can close it.
#[derive(Clone, Default)]
struct Cable {
    /// Where the tuner has turned from by itself, and where to.
    turned: Option<[Listening; 2]>,
    /// The input that the player did not want.
    declined: Option<Listening>,
}

fn id() -> Id {
    Id::unique("tuner on the cable")
}

fn listening(studio: &Studio) -> Listening {
    let input = studio.chosen_microphone().map(Into::into);
    (studio.tuner_source(), input)
}

fn listen(studio: &mut Studio, (source, input): Listening) {
    studio.set_tuner_source(source);
    studio.choose_microphone(input);
}

/// Whether the tuner listens to the input that the sound of the guitar comes from.
pub(super) fn is_heard(studio: &Studio) -> bool {
    let input = studio.guitar_input();
    input.on && listening(studio) == (Source::Microphone, input.chosen.clone())
}

/// In every frame of the tuner.
pub(super) fn follow(ctx: &Context, studio: &mut Studio) {
    let mut cable: Cable = ctx.data(|d| d.get_temp(id())).unwrap_or_default();
    let over_midi = Ears::over_midi(studio.link(), &studio.view().input, studio.status());
    let input = studio.guitar_input();
    let needed = input.on && over_midi != Ears::Guitar;
    let wanted = needed.then(|| (Source::Microphone, input.chosen.clone()));
    let now = listening(studio);
    match cable.turned.take() {
        Some([from, to]) if now != to => {
            if now.0 == Source::Guitar {
                studio.choose_microphone(from.1);
            }
            cable.declined = Some(to);
        }
        Some([from, to]) if wanted.as_ref() != Some(&to) => listen(studio, from),
        turned => cable.turned = turned,
    }
    let now = listening(studio);
    if let Some(to) = wanted.as_ref().filter(|to| **to != now) {
        if cable.declined.as_ref() != Some(to) {
            listen(studio, to.clone());
            cable.turned = Some([now, to.clone()]);
        }
    }
    ctx.data_mut(|d| d.insert_temp(id(), cable));
}

/// In every frame, as it is not only the tuner itself that closes it. A tuning of one's own is remembered here as well,
/// because it is made in the sheet "Guitar and sound".
pub fn at_rest(ctx: &Context, studio: &mut Studio) {
    settings::own_tuning(ctx, studio.view().input.tuning);
    if studio.tuner_is_open() {
        return;
    }
    let Some(mut cable) = ctx.data(|d| d.get_temp::<Cable>(id())) else {
        return;
    };
    if let Some([from, to]) = cable.turned.take() {
        if listening(studio) == to {
            listen(studio, from);
        }
    }
    // Nothing was plugged in that the tuner could have listened to instead.
    if studio.tuner_source() == Source::Guitar {
        cable.declined = None;
    }
    ctx.data_mut(|d| match cable.declined {
        Some(_) => drop(d.insert_temp(id(), cable)),
        None => d.remove::<Cable>(id()),
    });
}
