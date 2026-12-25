//! Which recorded instruments the song needs, and what to do once one has been loaded.

use crate::Session;
use rh_dsp::samples::needed_by;
use rh_model::*;

impl Session {
    /// Ids of the recorded instruments that tracks of this song use, each once: the armed track's
    /// first, then those that can be heard, then muted ones. Load them in this order, and call
    /// [`Session::refresh_instrument`] for each. Includes what is already loaded, and ids this
    /// version's library may not know. All of them are safe to use as file names.
    pub fn instruments_needed(&self) -> Vec<String> {
        let rank = |t: &&Track| (Some(t.id) != self.view.armed, t.mix.mute);
        let mut tracks: Vec<&Track> = self.view.project.tracks.iter().collect();
        tracks.sort_by_key(rank);
        let mut ids: Vec<String> = vec![];
        for id in tracks.into_iter().flat_map(|t| needed_by(&t.patch)) {
            if !id.is_empty() && ids.iter().all(|known| known != id) {
                ids.push(id.to_owned());
            }
        }
        ids
    }

    /// Call when an instrument's recordings have become available to the engine. The commands build
    /// the sounds that use it again, now with the recordings.
    pub fn refresh_instrument(&self, id: &str) -> Vec<EngineCmd> {
        let tracks = self.view.project.tracks.iter();
        tracks
            .filter(|t| needed_by(&t.patch).any(|needed| needed == id))
            .map(|t| EngineCmd::SetPatch {
                id: t.id,
                patch: t.patch.clone(),
            })
            .collect()
    }
}
