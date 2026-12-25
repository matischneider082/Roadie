//! Stands for `rh_session::Session`: enough of the actions to see whether everybody has the same song.

use crate::fixtures;
use rh_model::*;

pub struct Session {
    pub view: SessionView,
    pub playing: bool,
    /// Set by a jump, taken by whoever moves the playhead.
    pub seek: Option<Tick>,
}

impl Session {
    pub fn new() -> Self {
        Self {
            view: fixtures::view(),
            playing: false,
            seek: None,
        }
    }

    pub fn dispatch(&mut self, action: Action) -> Vec<EngineCmd> {
        let before = self.view.project.clone();
        self.apply(action);
        let p = &self.view.project;
        if *p == before {
            return vec![];
        }
        self.view.revision += 1;
        self.view.can_undo = true;
        // Not the fewest commands, but real ones, private ones among them.
        let put = |t: &Track| EngineCmd::PutTrack {
            track: EngineTrack {
                id: t.id,
                patch: t.patch.clone(),
                mix: t.mix,
                events: vec![],
            },
        };
        let changed = p.tracks.iter().filter(|t| !before.tracks.contains(t));
        let mut cmds: Vec<EngineCmd> = changed.map(put).collect();
        cmds.push(EngineCmd::SetArmed {
            id: self.view.armed,
        });
        cmds
    }

    fn apply(&mut self, action: Action) {
        let p = &mut self.view.project;
        match action {
            Action::PlayStop => self.playing = !self.playing,
            Action::Rewind => self.seek = Some(0),
            Action::Seek { tick } => self.seek = Some(tick),
            Action::SetTempo { bpm } => p.tempo = bpm,
            Action::SetCycle { cycle } if cycle.end - cycle.start >= PPQ => p.cycle = cycle,
            Action::RenameProject { name } => p.name = name,
            Action::SetMaster { volume } => p.master_volume = volume,
            Action::AddTrack { .. } if p.tracks.len() < MAX_TRACKS => {
                p.next_id += 1;
                p.tracks.push(fixtures::track(p.next_id, vec![]));
            }
            Action::DeleteTrack { track } => p.tracks.retain(|t| t.id != track),
            Action::RenameTrack { track, name } => on(p, track, |t| t.name = name),
            Action::SetMacro {
                track,
                index,
                value,
            } => on(p, track, |t| t.patch.macros[index as usize] = value),
            Action::SetMix { track, mix } => on(p, track, |t| t.mix = mix),
            Action::AddRegion { track, start, .. } => {
                p.next_id += 1;
                let region = fixtures::region(p.next_id, start, vec![]);
                on(p, track, |t| t.regions.push(region));
            }
            Action::DeleteRegion { region } => {
                let tracks = p.tracks.iter_mut();
                tracks.for_each(|t| t.regions.retain(|r| r.id != region));
            }
            Action::MoveRegion {
                region,
                to_track,
                start,
            } => move_region(p, region, to_track, start),
            Action::AddNote { region, note } => {
                p.next_id += 1;
                let note = fixtures::note(p.next_id, note.start);
                in_region(p, region, |r| r.notes.push(note));
            }
            Action::DeleteNotes { region, notes } => {
                in_region(p, region, |r| r.notes.retain(|n| !notes.contains(&n.id)))
            }
            Action::DuplicateRegion { region } => {
                p.next_id += 1;
                let id = p.next_id;
                let tracks = p.tracks.iter_mut();
                tracks.for_each(|t| {
                    let copy = t.regions.iter().find(|r| r.id == region).cloned();
                    t.regions.extend(copy.map(|r| Region { id, ..r }));
                });
            }
            // The rest makes no difference here. What must never get this far is checked elsewhere.
            _ => {}
        }
    }

    /// Another song.
    pub fn load(&mut self, first_track: TrackId) -> Vec<EngineCmd> {
        let mut project = fixtures::project();
        for (i, track) in project.tracks.iter_mut().enumerate() {
            track.id = first_track + i as u32;
        }
        project.next_id = first_track + 1000;
        self.view.armed = Some(first_track);
        self.view.project = project;
        self.view.revision += 1;
        self.playing = false;
        self.seek = Some(0);
        vec![]
    }
}

fn on(p: &mut Project, id: TrackId, change: impl FnOnce(&mut Track)) {
    if let Some(track) = p.tracks.iter_mut().find(|t| t.id == id) {
        change(track);
    }
}

fn in_region(p: &mut Project, id: RegionId, change: impl FnOnce(&mut Region)) {
    let mut regions = p.tracks.iter_mut().flat_map(|t| &mut t.regions);
    if let Some(region) = regions.find(|r| r.id == id) {
        change(region);
    }
}

fn move_region(p: &mut Project, id: RegionId, to: TrackId, start: Tick) {
    let mut moved = None;
    for track in &mut p.tracks {
        if let Some(i) = track.regions.iter().position(|r| r.id == id) {
            moved = Some(track.regions.remove(i));
        }
    }
    if let Some(region) = moved {
        on(p, to, |t| t.regions.push(Region { start, ..region }));
    }
}
