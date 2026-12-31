//! Recorded instruments: asks for the ones the song needs, and has sounds built again once theirs are there.
//!
//! Until then a modelled voice plays, so there is nothing to wait for and nothing that can fail for the
//! player. What the library offers, with who recorded it, is in [`rh_model::Catalog::instruments`].

use super::Studio;
use crate::host::instruments::{InstrumentState, Instruments};
use rh_dsp::samples;
use rh_model::*;

#[derive(Default)]
pub(super) struct Shelf {
    /// Started with the first frame.
    host: Option<Instruments>,
    /// The song's revision, the armed track and `wanted` when it was last asked for instruments.
    asked: Option<(u32, Option<TrackId>, Vec<String>)>,
    /// For sounds that are not on a track yet, such as a language model's ideas.
    wanted: Vec<String>,
}

impl Studio {
    /// A simulated UI clock can advance minutes before a pack finishes loading in real time.
    /// Keep that fixture independent of which release packs the developer downloaded.
    #[cfg(test)]
    pub(crate) fn use_modelled_instruments(&mut self) {
        self.shelf.host = Some(Instruments::modelled_only());
    }

    /// How far an instrument is. `None` when no sound has needed it yet.
    pub fn instrument_state(&self, id: &str) -> Option<InstrumentState> {
        self.shelf.host.as_ref()?.state(id)
    }

    /// The instrument that is being loaded for the sounds in use, for showing that they will get better in a
    /// moment.
    pub fn instrument_loading(&self) -> Option<&InstrumentInfo> {
        let id = self.shelf.host.as_ref()?.loading()?;
        self.catalog.instruments.iter().find(|i| i.id == id)
    }

    pub(super) fn look_after_instruments(&mut self) {
        let waker = self._wake.waker();
        let start = || Instruments::start(move || waker.wake());
        let host = self.shelf.host.get_or_insert_with(start);
        let ready = host.take_ready();
        for id in ready {
            self.bridge.send(self.session.refresh_instrument(&id));
        }
        let view = self.session.view();
        let up_to_date = |(revision, armed, wanted): &(u32, Option<TrackId>, Vec<String>)| {
            (*revision, *armed) == (view.revision, view.armed) && *wanted == self.shelf.wanted
        };
        if self.shelf.asked.as_ref().is_some_and(up_to_date) {
            return;
        }
        self.shelf.asked = Some((view.revision, view.armed, self.shelf.wanted.clone()));
        let mut ids = self.session.instruments_needed();
        ids.extend(self.shelf.wanted.iter().cloned());
        ids.extend(self.neighbours());
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        if let Some(host) = &self.shelf.host {
            host.need(ids);
        }
    }

    /// What the sounds before and after the current one need, so that stepping through them goes smoothly.
    fn neighbours(&self) -> Vec<String> {
        let view = self.session.view();
        let armed = view
            .project
            .tracks
            .iter()
            .find(|t| Some(t.id) == view.armed);
        let Some(armed) = armed else {
            return Vec::new();
        };
        let all: Vec<&Patch> = self.catalog.patches.iter().chain(&view.my_sounds).collect();
        let Some(at) = all.iter().position(|p| p.id == armed.patch.id) else {
            return Vec::new();
        };
        let near = [at + 1, at + all.len() - 1].map(|i| all[i % all.len()]);
        let ids = near.iter().flat_map(|p| samples::needed_by(p));
        ids.map(str::to_owned).collect()
    }

    /// Have the instruments of sounds loaded that are not on a track yet. True once there is nothing to wait
    /// for; call it again on a later frame until then.
    pub(super) fn fetch_instruments(&mut self, sounds: &[Patch]) -> bool {
        let ids = sounds.iter().flat_map(samples::needed_by);
        let mut ids: Vec<String> = ids.map(str::to_owned).collect();
        ids.sort();
        ids.dedup();
        ids.retain(|id| self.catalog.instruments.iter().any(|i| i.id == *id));
        if ids.iter().all(|id| self.is_settled(id)) {
            return true;
        }
        self.shelf.wanted = ids;
        self.look_after_instruments();
        false
    }

    /// Ready, or never going to be.
    fn is_settled(&self, id: &str) -> bool {
        !matches!(
            self.instrument_state(id),
            None | Some(InstrumentState::Loading)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::tests::Bench;

    fn sampled(id: &str) -> Patch {
        let mut patch = rh_dsp::factory_patches()[0].clone();
        patch.id = "recorded".into();
        patch.layers.truncate(1);
        patch.layers[0].voice = VoiceParams::Sampled(SampledParams {
            instrument: id.into(),
            ..SampledParams::default()
        });
        patch
    }

    #[test]
    fn a_missing_recording_is_nothing_to_wait_for() {
        let mut b = Bench::new("instruments");
        let known = b.studio().catalog.instruments.first().map(|i| i.id.clone());
        assert!(b
            .studio()
            .fetch_instruments(&[sampled("no-such-instrument")]));
        let track = b.studio().view().armed.unwrap();
        let patch = sampled("no-such-instrument");
        b.studio().dispatch(Action::SetSound { track, patch });
        b.until("a verdict", |s| {
            s.instrument_state("no-such-instrument") == Some(InstrumentState::Missing)
        });
        assert!(b.studio().instrument_loading().is_none());
        // Without a library yet there is nothing more to see.
        if let Some(known) = known {
            let sounds = [sampled(&known)];
            b.until("the instrument", |s| {
                !matches!(s.instrument_state(&known), Some(InstrumentState::Loading))
            });
            b.studio().fetch_instruments(&sounds);
            b.until("the instrument", |s| s.is_settled(&known));
            assert!(b.studio().fetch_instruments(&sounds));
        }
    }
}
