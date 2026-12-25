//! One file per instrument. [`make_bank`] is the only place that knows them all.

pub mod drums;
pub mod electric;
pub mod grand;
pub mod live;
pub mod organ;
pub mod plucked;
pub mod sampled;
pub mod synth;

use crate::{
    bank::{Bank, Poly},
    samples,
};
use rh_model::{PlayStyle, VoiceParams};

pub fn make_bank(sample_rate: f32, voice: &VoiceParams, play: PlayStyle) -> Box<dyn Bank> {
    match voice {
        VoiceParams::Sampled(p) => match samples::installed(&p.instrument) {
            Some(set) if set.playable() => {
                Box::new(sampled::Sampler::new(sample_rate, set, p, play))
            }
            // Never silent: the modelled voice that comes closest plays until the recordings are here.
            _ => make_bank(sample_rate, &sampled::stand_in(p), play),
        },
        VoiceParams::Live(_) => Box::new(live::Nothing),
        VoiceParams::Electric(p) => Box::new(Poly::<electric::ElectricVoice>::new(
            sample_rate,
            16,
            *p,
            play,
        )),
        VoiceParams::Grand(p) => {
            Box::new(Poly::<grand::GrandVoice>::new(sample_rate, 16, *p, play))
        }
        VoiceParams::Organ(p) => {
            Box::new(Poly::<organ::OrganVoice>::new(sample_rate, 12, *p, play))
        }
        VoiceParams::Plucked(p) => Box::new(Poly::<plucked::PluckedVoice>::new(
            sample_rate,
            12,
            *p,
            play,
        )),
        VoiceParams::Synth(p) => {
            Box::new(Poly::<synth::SynthVoice>::new(sample_rate, 10, *p, play))
        }
        VoiceParams::Drums(p) => Box::new(Poly::<drums::DrumVoice>::new(sample_rate, 16, *p, play)),
    }
}
