//! Undo and redo.
//!
//! Every step keeps the whole project as it was, but as a [`Snapshot`] whose tracks and regions are
//! shared with its neighbours. Dragging one region in a big song costs one region per step.

use crate::compile::{self, Cost};
use rh_model::*;
use std::{collections::VecDeque, ops::Range, sync::Arc};

/// Older steps are forgotten beyond this.
const MAX_STEPS: usize = 300;

/// Everything in a [`Project`] except its tracks.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub version: u32,
    pub name: String,
    pub tempo: f32,
    pub time_sig: TimeSig,
    pub cycle: Cycle,
    pub metronome: Metronome,
    pub master_volume: f32,
    pub sections: Vec<Section>,
    pub next_id: u32,
}

#[derive(Debug, PartialEq)]
pub struct TrackShot {
    pub id: TrackId,
    pub name: String,
    pub patch: Patch,
    pub mix: Mix,
    pub regions: Vec<Arc<Region>>,
    /// What the regions ask of the engine, worked out once.
    pub cost: Cost,
}

/// An immutable project. Cloning copies a handful of pointers.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub head: Head,
    pub tracks: Vec<Arc<TrackShot>>,
}

impl Snapshot {
    pub fn new(project: &Project) -> Self {
        let head = Head {
            version: project.version,
            name: project.name.clone(),
            tempo: project.tempo,
            time_sig: project.time_sig,
            cycle: project.cycle,
            metronome: project.metronome,
            master_volume: project.master_volume,
            sections: project.sections.clone(),
            next_id: project.next_id,
        };
        Self {
            head,
            tracks: project.tracks.iter().map(|t| shoot(t, None)).collect(),
        }
    }

    /// Like [`Snapshot::new`], sharing everything that has not changed since `self`.
    pub fn next(&self, project: &Project) -> Self {
        let bare = Project {
            tracks: vec![],
            name: project.name.clone(),
            sections: project.sections.clone(),
            ..*project
        };
        let tracks = project
            .tracks
            .iter()
            .map(|t| shoot(t, self.track(t.id)))
            .collect();
        Self {
            tracks,
            ..Self::new(&bare)
        }
    }

    pub fn track(&self, id: TrackId) -> Option<&Arc<TrackShot>> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn same(&self, other: &Self) -> bool {
        self.head == other.head
            && self.tracks.len() == other.tracks.len()
            && self
                .tracks
                .iter()
                .zip(&other.tracks)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }

    pub fn restore(&self) -> Project {
        let head = self.head.clone();
        let tracks = self.tracks.iter().map(|t| Track {
            id: t.id,
            name: t.name.clone(),
            patch: t.patch.clone(),
            mix: t.mix,
            regions: t.regions.iter().map(|r| (**r).clone()).collect(),
        });
        Project {
            version: head.version,
            name: head.name,
            tempo: head.tempo,
            time_sig: head.time_sig,
            cycle: head.cycle,
            metronome: head.metronome,
            master_volume: head.master_volume,
            tracks: tracks.collect(),
            sections: head.sections,
            next_id: head.next_id,
        }
    }
}

fn shoot(track: &Track, before: Option<&Arc<TrackShot>>) -> Arc<TrackShot> {
    let old = before.map_or(&[][..], |b| &b.regions);
    // Almost always right behind the one before; look further only after a change of order.
    let mut next = 0;
    let regions: Vec<_> = track
        .regions
        .iter()
        .map(|region| {
            let found = (next..old.len())
                .chain(0..next)
                .find(|i| old[*i].id == region.id);
            next = found.map_or(next, |i| i + 1);
            found
                .map(|i| &old[i])
                .filter(|o| ***o == *region)
                .cloned()
                .unwrap_or_else(|| Arc::new(region.clone()))
        })
        .collect();
    let mut cost = None;
    if let Some(b) = before {
        let same_regions = b.regions.len() == regions.len()
            && b.regions
                .iter()
                .zip(&regions)
                .all(|(x, y)| Arc::ptr_eq(x, y));
        if same_regions && b.name == track.name && b.mix == track.mix && b.patch == track.patch {
            return b.clone();
        }
        cost = same_regions.then_some(b.cost);
    }
    let Track { id, mix, .. } = *track;
    Arc::new(TrackShot {
        id,
        name: track.name.clone(),
        patch: track.patch.clone(),
        mix,
        cost: cost.unwrap_or_else(|| compile::cost(&regions)),
        regions,
    })
}

/// Consecutive edits with equal keys become one undo step.
#[derive(Clone, Debug, PartialEq)]
pub enum MergeKey {
    ProjectName,
    Tempo,
    TimeSig,
    Cycle,
    ClickVolume,
    Master,
    TrackName(TrackId),
    /// Choosing from the list of sounds.
    Preset(TrackId),
    /// Shaping a sound, or having a language model do it.
    Sound(TrackId),
    Volume(TrackId),
    Pan(TrackId),
    /// All that move together, in order of their ids.
    Move(Vec<RegionId>),
    Resize(RegionId),
    Trim(RegionId),
    Quantize(RegionId),
    Transpose(RegionId),
    Notes(RegionId, Vec<NoteId>),
    SectionName(SectionId),
    SectionStart(SectionId),
}

/// Which recording, and which time round the cycle, counted from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lap {
    pub recording: u32,
    pub lap: u32,
}

/// Marks a step made by recording, so that Undo during a cycle knows which one was the last pass.
#[derive(Clone, Debug)]
pub struct Pass {
    pub lap: Lap,
    /// Ids handed out while the pass was added, and for notes that came late.
    pub ids: Vec<Range<NoteId>>,
}

impl Pass {
    pub fn has(&self, id: NoteId) -> bool {
        self.ids.iter().any(|ids| ids.contains(&id))
    }
}

struct Step {
    label: String,
    /// The project on the other side of the step: before it in the undo list, after it in redo.
    other: Snapshot,
    pass: Option<Pass>,
    /// Time was put in or taken out, so whatever was played later in the song is somewhere else now.
    moves_time: bool,
}

pub struct History {
    now: Snapshot,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    open: Option<MergeKey>,
}

impl History {
    pub fn new(project: &Project) -> Self {
        Self {
            now: Snapshot::new(project),
            undo: VecDeque::new(),
            redo: vec![],
            open: None,
        }
    }

    /// The project as last committed.
    pub fn now(&self) -> &Snapshot {
        &self.now
    }

    pub fn end_gesture(&mut self) {
        self.open = None;
    }

    /// The project as it was when the gesture identified by `key` began, if it is still going on.
    pub fn gesture_base(&self, key: &MergeKey) -> Option<&Snapshot> {
        let step = self.undo.back()?;
        (self.open.as_ref() == Some(key)).then_some(&step.other)
    }

    /// Record that the project changed. Returns what it was before, or `None` if it did not.
    pub fn commit(
        &mut self,
        project: &Project,
        label: &str,
        merge: Option<MergeKey>,
        pass: Option<Pass>,
    ) -> Option<Snapshot> {
        let merging = merge.is_some() && merge == self.open;
        let next = self.now.next(project);
        if next.same(&self.now) {
            // Nothing happened, so there is no step yet that the next edit could be a part of.
            self.open.take_if(|_| !merging);
            return None;
        }
        self.open = merge;
        let before = std::mem::replace(&mut self.now, next);
        self.redo.clear();
        if !merging {
            self.undo.push_back(Step {
                label: label.to_owned(),
                other: before.clone(),
                pass,
                moves_time: false,
            });
            if self.undo.len() > MAX_STEPS {
                self.undo.pop_front();
            }
        } else if self.undo.back().is_some_and(|s| s.other.same(&self.now)) {
            // Dragged back to where it started: nothing left to undo.
            self.undo.pop_back();
            self.open = None;
        }
        Some(before)
    }

    /// The step that was just made put time in or took some out.
    pub fn time_has_moved(&mut self) {
        if let Some(step) = self.undo.back_mut() {
            step.moves_time = true;
        }
    }

    pub fn undo_moves_time(&self) -> bool {
        self.undo.back().is_some_and(|s| s.moves_time)
    }

    pub fn redo_moves_time(&self) -> bool {
        self.redo.last().is_some_and(|s| s.moves_time)
    }

    /// Is this the project as last committed?
    pub fn is_now(&self, project: &Project) -> bool {
        self.now.next(project).same(&self.now)
    }

    /// Take note of a change that is not an edit of the song, such as a new name for a sound it
    /// uses. It gets no undo step of its own. Returns what the project was before, or `None` if
    /// nothing changed.
    pub fn amend(&mut self, project: &Project) -> Option<Snapshot> {
        self.open = None;
        let next = self.now.next(project);
        if next.same(&self.now) {
            return None;
        }
        Some(std::mem::replace(&mut self.now, next))
    }

    /// The first id that no version of the project has given away.
    pub fn next_free_id(&self) -> u32 {
        let others = self.undo.iter().chain(&self.redo).map(|s| &s.other);
        let ids = others.chain([&self.now]).map(|v| v.head.next_id);
        ids.max().unwrap_or(1)
    }

    /// The last track of `project` is new, and belongs to somebody who has just come in. That is not a
    /// step in the story of the song, so every version gets the track: undo goes on to whatever was
    /// done before, and never takes the track away. Its id must come from [`History::next_free_id`].
    /// A version that has no room for another track cannot be gone back to any more.
    ///
    /// Returns what the project was before.
    pub fn add_everywhere(&mut self, project: &Project) -> Option<Snapshot> {
        let next = self.now.next(project);
        let track = next.tracks.last()?.clone();
        let is_full = |s: &Step| s.other.tracks.len() >= MAX_TRACKS;
        if let Some(full) = self.undo.iter().rposition(is_full) {
            self.undo.drain(..=full);
        }
        if let Some(full) = self.redo.iter().rposition(is_full) {
            self.redo.drain(..=full);
        }
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.other.tracks.push(track.clone());
            step.other.head.next_id = next.head.next_id;
        }
        Some(std::mem::replace(&mut self.now, next))
    }

    /// Is this pass in the project, and can it be undone?
    pub fn has_pass(&self, lap: Lap) -> bool {
        self.undo.iter().any(|s| s.is_from(lap))
    }

    /// Ids handed out for that pass so far.
    pub fn ids_of(&self, lap: Lap) -> Vec<Range<NoteId>> {
        let step = self.undo.iter().rfind(|s| s.is_from(lap));
        let pass = step.and_then(|s| s.pass.as_ref());
        pass.map_or(vec![], |pass| pass.ids.clone())
    }

    /// Something that belongs to a pass comes when the pass has been in the project for a moment:
    /// a note that was slow to arrive. `project` has it already. `change` puts it into every other
    /// version since that pass, so that undoing the pass takes it out, and undoing anything newer
    /// does not. `ids` were handed out for it. Returns what the project was before.
    pub fn amend_pass(
        &mut self,
        lap: Lap,
        project: &Project,
        ids: Range<NoteId>,
        change: &dyn Fn(&mut Project),
    ) -> Option<Snapshot> {
        let at = self.undo.iter().rposition(|s| s.is_from(lap))?;
        let next = self.now.next(project);
        if next.same(&self.now) {
            return None;
        }
        if let Some(pass) = &mut self.undo[at].pass {
            pass.ids.push(ids);
        }
        for step in self.undo.iter_mut().skip(at + 1).chain(&mut self.redo) {
            let mut version = step.other.restore();
            change(&mut version);
            step.other = step.other.next(&version);
        }
        Some(std::mem::replace(&mut self.now, next))
    }

    /// Step back. Returns the project that was current until now.
    pub fn undo(&mut self) -> Option<Snapshot> {
        self.open = None;
        let step = self.undo.pop_back()?;
        let left = std::mem::replace(&mut self.now, step.other);
        self.redo.push(Step {
            other: left.clone(),
            ..step
        });
        Some(left)
    }

    pub fn redo(&mut self) -> Option<Snapshot> {
        self.open = None;
        let step = self.redo.pop()?;
        let left = std::mem::replace(&mut self.now, step.other);
        self.undo.push_back(Step {
            other: left.clone(),
            ..step
        });
        Some(left)
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What Undo would revert, or `None` when there is nothing.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|s| s.label.as_str())
    }

    /// The newest pass of `recording` that is still in the project, and whether Undo would hit it.
    pub fn last_pass(&self, recording: u32) -> Option<(&Pass, bool)> {
        let newest = self.undo.len().checked_sub(1)?;
        self.undo.iter().enumerate().rev().find_map(|(i, step)| {
            let pass = step.pass.as_ref();
            let pass = pass.filter(|p| p.lap.recording == recording)?;
            Some((pass, i == newest))
        })
    }

    /// The pass with these ids was taken out by hand; do not offer it again.
    pub fn forget_pass(&mut self, ids: &[Range<NoteId>]) {
        for step in &mut self.undo {
            step.pass.take_if(|p| p.ids == ids);
        }
    }
}

impl Step {
    fn is_from(&self, lap: Lap) -> bool {
        self.pass.as_ref().is_some_and(|p| p.lap == lap)
    }
}
