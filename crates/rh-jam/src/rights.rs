//! Who may do what.
//!
//! [`grant`] is the only way for a guest's wish to reach the host's session. It decides by what an
//! action touches, brings numbers into range, and refuses everything it does not know.

use crate::{transport::MAX_TICK, Refusal, Why};
use rh_model::*;
use serde::{Deserialize, Serialize};

/// What the host allows somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Rights {
    Listen,
    /// Control the host's rig, pedalboard and transport without owning a track.
    Control,
    /// Play, and do as they like with their own track.
    #[default]
    Play,
    /// Play, and change the whole song.
    Change,
}

impl Rights {
    /// True when this seat plays notes on an instrument track of its own.
    pub fn plays_notes(self) -> bool {
        matches!(self, Rights::Play | Rights::Change)
    }

    /// True when this seat may edit any track and the song as a whole.
    pub fn can_change_song(self) -> bool {
        self == Rights::Change
    }
}

/// Where somebody stands when they wish for something.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Standing<'a> {
    pub rights: Rights,
    pub muted: bool,
    pub track: Option<TrackId>,
    /// Everyone can start and stop.
    pub transport: bool,
    /// Tracks other people play on, the host included.
    pub taken: &'a [TrackId],
}

/// What an action touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touches {
    /// One track, by its number, or something on it.
    Track(TrackId),
    /// The song as everybody has it.
    Song,
    /// Whether the song runs and where.
    Transport,
    /// Starts or ends a recording, which is both.
    Recording,
    /// Nothing anybody notices.
    Nothing,
    /// The host's computer, or something only the host can mean.
    Host,
    /// Something that is not there.
    Gone,
}

fn touches(action: &Action, p: &Project) -> Touches {
    let track = |id: TrackId| match p.tracks.iter().any(|t| t.id == id) {
        true => Touches::Track(id),
        false => Touches::Gone,
    };
    let region = |id: RegionId| home(p, id).map_or(Touches::Gone, |t| Touches::Track(t.id));
    match *action {
        Action::RenameTrack { track: id, .. }
        | Action::SetPreset { track: id, .. }
        | Action::StepPreset { track: id, .. }
        | Action::SetMacro { track: id, .. }
        | Action::SetMix { track: id, .. }
        | Action::SetSound { track: id, .. }
        | Action::AddRegion { track: id, .. } => track(id),

        Action::ResizeRegion { region: id, .. }
        | Action::TrimRegionStart { region: id, .. }
        | Action::SplitRegion { region: id, .. }
        | Action::DuplicateRegion { region: id }
        | Action::DeleteRegion { region: id }
        | Action::MuteRegion { region: id, .. }
        | Action::QuantizeRegion { region: id, .. }
        | Action::TransposeRegion { region: id, .. }
        | Action::AddNote { region: id, .. }
        | Action::UpdateNotes { region: id, .. }
        | Action::DeleteNotes { region: id, .. } => region(id),
        Action::MoveRegion {
            region: id,
            to_track,
            ..
        } => match (region(id), track(to_track)) {
            (Touches::Gone, _) | (_, Touches::Gone) => Touches::Gone,
            (from, to) if from == to => to,
            _ => Touches::Song,
        },

        Action::DuplicateTrack { track: id }
        | Action::DeleteTrack { track: id }
        | Action::MoveTrack { track: id, .. } => match track(id) {
            Touches::Gone => Touches::Gone,
            _ => Touches::Song,
        },
        Action::RenameProject { .. }
        | Action::SetTempo { .. }
        | Action::SetTimeSig { .. }
        | Action::SetCycle { .. }
        | Action::SetMetronome { .. }
        | Action::SetMaster { .. }
        | Action::AddTrack { .. }
        | Action::AddGroove { .. }
        | Action::Undo
        | Action::Redo => Touches::Song,

        Action::PlayStop | Action::Rewind | Action::Seek { .. } | Action::Panic => {
            Touches::Transport
        }
        Action::ToggleRecord | Action::RecordOnFirstNote => Touches::Recording,
        Action::EndGesture => Touches::Nothing,

        // Whole parts at once, for the host's own AI app. Guests edit region by region, where every size is
        // checked.
        Action::TidyTrack { .. }
        | Action::FixTiming { .. }
        | Action::EditNotes { .. }
        | Action::AddPart { .. }
        | Action::SetTrack { .. } => Touches::Host,

        // Several regions and whole sections. There is one clipboard, and it is the host's. Most of the others
        // touch every track, or move the song under everybody. Guests edit region by region.
        Action::Copy { .. }
        | Action::Cut { .. }
        | Action::Paste { .. }
        | Action::Duplicate { .. }
        | Action::Delete { .. }
        | Action::MuteRegions { .. }
        | Action::MoveRegions { .. }
        | Action::AddSection { .. }
        | Action::RenameSection { .. }
        | Action::MoveSection { .. }
        | Action::RemoveSection { .. } => Touches::Host,

        // Other songs, files, settings, the host's guitar and own sounds. Whatever is added to the
        // list of actions later is the host's alone until somebody decides otherwise here.
        _ => Touches::Host,
    }
}

/// The track a region is on.
fn home(p: &Project, id: RegionId) -> Option<&Track> {
    p.tracks
        .iter()
        .find(|t| t.regions.iter().any(|r| r.id == id))
}

/// Whether a companion controller may run this action, and which track must exist if any.
fn control_target(action: &Action, p: &Project) -> Option<Result<(), Why>> {
    let has_track = |id: TrackId| match p.tracks.iter().any(|t| t.id == id) {
        true => Ok(()),
        false => Err(Why::Pointless),
    };
    Some(match *action {
        // Transport, recording, tempo, cycle, click, history and gesture boundaries.
        Action::PlayStop
        | Action::ToggleRecord
        | Action::RecordOnFirstNote
        | Action::Rewind
        | Action::Seek { .. }
        | Action::Capture
        | Action::Panic
        | Action::SetCycle { .. }
        | Action::SetMetronome { .. }
        | Action::SetTempo { .. }
        | Action::Undo
        | Action::Redo
        | Action::EndGesture => Ok(()),
        // Rig, pedalboard, tuner, sound row and armed track stepping.
        Action::RunRemote { .. }
        | Action::ArmNeighbour { .. }
        | Action::SetTuner { .. }
        | Action::SetSoundRow { .. } => Ok(()),
        // Rig controls aimed at a specific track.
        Action::ArmTrack { track }
        | Action::SetPreset { track, .. }
        | Action::StepPreset { track, .. }
        | Action::SetMacro { track, .. }
        | Action::SetSound { track, .. }
        | Action::SetMix { track, .. } => has_track(track),
        _ => return None,
    })
}

/// Check a wish. What comes back is safe to dispatch, and may be a little less than was asked for.
pub(crate) fn grant(action: Action, who: Standing, p: &Project) -> Result<Action, Why> {
    if who.rights == Rights::Control {
        return grant_control(action, who, p);
    }
    let touched = touches(&action, p);
    match touched {
        Touches::Host => return Err(Why::HostOnly),
        _ if who.muted => return Err(Why::Muted),
        _ if who.rights == Rights::Listen => return Err(Why::Listening),
        Touches::Gone => return Err(Why::Pointless),
        Touches::Transport if !who.transport => return Err(Why::Transport),
        Touches::Recording if !who.transport => return Err(Why::Transport),
        Touches::Song | Touches::Recording if !who.rights.can_change_song() => {
            return Err(Why::ChangesTheSong)
        }
        Touches::Track(id) if !who.rights.can_change_song() && who.track != Some(id) => {
            return Err(Why::NotYours)
        }
        _ => {}
    }
    if matches!(action, Action::DeleteTrack { track } if who.taken.contains(&track)) {
        return Err(Why::NotYours);
    }
    if !p_has_room(&action, p) {
        return Err(Why::Pointless);
    }
    tidy(action, who, p).ok_or(Why::Pointless)
}

/// Check a wish from a companion controller: rig and transport only, never host files or destructive edits.
fn grant_control(action: Action, who: Standing, p: &Project) -> Result<Action, Why> {
    match control_target(&action, p) {
        Some(target) => {
            if who.muted {
                return Err(Why::Muted);
            }
            target?;
            tidy(action, who, p).ok_or(Why::Pointless)
        }
        None => match touches(&action, p) {
            Touches::Host => Err(Why::HostOnly),
            _ if who.muted => Err(Why::Muted),
            Touches::Gone => Err(Why::Pointless),
            _ => Err(Why::ChangesTheSong),
        },
    }
}

/// Guests cannot make a song grow without end.
const MAX_NOTES: usize = 60_000;
const MAX_REGIONS: usize = 2_000;
/// Maximum bend + expression points on one note, matching `rh-session`.
const MAX_POINTS: usize = 10_000;
/// Maximum total bend + expression points across an entire song.
const MAX_SONG_POINTS: usize = 200_000;

/// Count bend and expression automation points on a single note.
fn note_points(note: &Note) -> usize {
    note.bends.len().saturating_add(note.expr.len())
}

/// Would the song still have a sensible size?
fn p_has_room(action: &Action, p: &Project) -> bool {
    let regions = || p.tracks.iter().flat_map(|t| &t.regions);
    let region_notes = |id| regions().find(|r| r.id == id).map_or(0, |r| r.notes.len());
    let region_points = |id| {
        regions().find(|r| r.id == id).map_or(0usize, |r| {
            r.notes
                .iter()
                .map(note_points)
                .fold(0usize, usize::saturating_add)
        })
    };
    let all_points = || -> usize {
        regions()
            .flat_map(|r| &r.notes)
            .map(note_points)
            .fold(0usize, usize::saturating_add)
    };
    if let Action::UpdateNotes { region, notes } = action {
        let mut total = all_points();
        if let Some(target) = regions().find(|r| r.id == *region) {
            // Subtract replaced notes once each so editing an existing expressive note stays fair.
            let mut seen = std::collections::BTreeSet::new();
            for incoming in notes {
                if !seen.insert(incoming.id) {
                    continue;
                }
                if let Some(existing) = target.notes.iter().find(|n| n.id == incoming.id) {
                    total = total.saturating_sub(note_points(existing));
                }
            }
        }
        let added = notes
            .iter()
            .map(note_points)
            .fold(0usize, usize::saturating_add);
        return total.saturating_add(added) <= MAX_SONG_POINTS;
    }
    let (more_notes, more_points) = match action {
        Action::AddNote { .. } => (1, 0),
        Action::AddRegion { .. } | Action::SplitRegion { .. } => (0, 0),
        Action::DuplicateRegion { region } => (region_notes(*region), region_points(*region)),
        Action::DuplicateTrack { track } => {
            let copied = p.tracks.iter().filter(|t| t.id == *track);
            let notes: usize = copied
                .clone()
                .flat_map(|t| &t.regions)
                .map(|r| r.notes.len())
                .sum();
            let points: usize = copied
                .flat_map(|t| &t.regions)
                .flat_map(|r| &r.notes)
                .map(note_points)
                .fold(0usize, usize::saturating_add);
            (notes, points)
        }
        Action::AddGroove { bars, .. } => (*bars as usize * 32, 0),
        _ => return true,
    };
    let notes: usize = regions().map(|r| r.notes.len()).sum();
    notes.saturating_add(more_notes) <= MAX_NOTES
        && regions().count() < MAX_REGIONS
        && all_points().saturating_add(more_points) <= MAX_SONG_POINTS
}

const MAX_NAME: usize = 80;
const MAX_ID: usize = 64;
/// Notes in one wish.
const MAX_BATCH: usize = 4096;

/// Bring everything into range. `None` when no sense can be made of it. The session does much of
/// this again; doing it here means that nothing wild travels any further than this function.
fn tidy(mut action: Action, who: Standing, p: &Project) -> Option<Action> {
    let track = |id: TrackId| p.tracks.iter().find(|t| t.id == id);
    match &mut action {
        Action::RenameProject { name } | Action::RenameTrack { name, .. } => {
            *name = crate::names::line(name, MAX_NAME)
        }
        Action::SetTimeSig { sig } => sig.num = sig.num.clamp(1, 16),
        Action::SetTempo { bpm } => *bpm = finite(*bpm)?.clamp(30.0, 300.0),
        Action::SetMaster { volume } => *volume = finite(*volume)?.clamp(0.0, 1.0),
        Action::SetMetronome { metronome } => {
            metronome.volume = finite(metronome.volume)?.clamp(0.0, 1.0)
        }
        Action::SetCycle { cycle } => {
            tick(&mut cycle.start);
            tick(&mut cycle.end);
        }
        Action::Seek { tick: at }
        | Action::SplitRegion { at, .. }
        | Action::MoveRegion { start: at, .. }
        | Action::TrimRegionStart { start: at, .. }
        | Action::ResizeRegion { len: at, .. } => tick(at),
        Action::AddRegion { start, len, .. } => {
            tick(start);
            tick(len);
        }
        Action::AddGroove {
            groove,
            start,
            bars,
        } => {
            tick(start);
            *bars = (*bars).clamp(1, 64);
            fits(groove, MAX_ID)?;
        }
        Action::AddTrack { preset } | Action::SetPreset { preset, .. } => fits(preset, MAX_ID)?,
        Action::ArmNeighbour { offset } | Action::StepPreset { offset, .. } => {
            *offset = (*offset).clamp(-100, 100)
        }
        Action::SetSoundRow { presets } => {
            (presets.len() <= 16 && presets.iter().all(|id| fits(id, MAX_ID).is_some()))
                .then_some(())?;
        }
        Action::SetMacro { index, value, .. } => {
            *value = finite(*value)?.clamp(0.0, 1.0);
            ((*index as usize) < MACRO_COUNT).then_some(())?;
        }
        Action::SetMix { track: id, mix } => {
            mix.volume = finite(mix.volume)?.clamp(0.0, 1.0);
            mix.pan = finite(mix.pan)?.clamp(-1.0, 1.0);
            // Solo silences everybody else, so it is not a matter of one's own track.
            if !matches!(who.rights, Rights::Change | Rights::Control) {
                mix.solo = track(*id)?.mix.solo;
            }
        }
        Action::SetSound { patch, .. } => (patch.layers.len() <= 4).then_some(())?,
        Action::QuantizeRegion { quantize, .. } => {
            quantize.grid = quantize.grid.clamp(0, PPQ * 4);
            quantize.strength = finite(quantize.strength)?.clamp(0.0, 1.0);
            quantize.swing = finite(quantize.swing)?.clamp(0.0, 1.0);
        }
        Action::TransposeRegion { semitones, .. } => *semitones = (*semitones).clamp(-48, 48),
        Action::AddNote { note, .. } => {
            tick(&mut note.start);
            tick(&mut note.len);
            note.key = note.key.min(127);
            note.vel = note.vel.clamp(1, 127);
        }
        Action::UpdateNotes { notes, .. } => {
            let sane = |n: &Note| {
                note_points(n) <= MAX_POINTS
                    && n.bends.iter().chain(&n.expr).all(|p| p.value.is_finite())
            };
            (notes.len() <= MAX_BATCH && notes.iter().all(sane)).then_some(())?;
            for note in notes {
                tick(&mut note.start);
                tick(&mut note.len);
                note.key = note.key.min(127);
                note.vel = note.vel.clamp(1, 127);
                let points = note.bends.iter_mut().chain(&mut note.expr);
                points.for_each(|point| tick(&mut point.at));
            }
        }
        Action::DeleteNotes { notes, .. } => {
            notes.sort_unstable();
            notes.dedup();
            (notes.len() <= MAX_BATCH).then_some(())?;
        }
        _ => {}
    }
    Some(action)
}

fn finite(value: f32) -> Option<f32> {
    value.is_finite().then_some(value)
}

fn tick(tick: &mut Tick) {
    *tick = (*tick).clamp(0, MAX_TICK);
}

fn fits(text: &str, max: usize) -> Option<()> {
    (text.len() <= max).then_some(())
}

impl Why {
    /// What the person who wished for it reads.
    pub fn text(self) -> &'static str {
        match self {
            Why::Listening => "You are listening. The host can let you play.",
            Why::Muted => "The host has muted you for now.",
            Why::NotYours => "Somebody else plays on this track. You can change your own.",
            Why::ChangesTheSong => {
                "This changes the song for everybody. The host can allow you to do that."
            }
            Why::Transport => "Only the host starts and stops the song at the moment.",
            Why::HostOnly => "Only the host can do this, on their own computer.",
            Why::Pointless => "That did not work. It may have changed in the meantime.",
            Why::TooFast => "That was a lot at once. Wait a moment and try again.",
            Why::Session => "The host's computer could not do that.",
        }
    }
}

impl From<Why> for Refusal {
    fn from(why: Why) -> Self {
        Self {
            why,
            text: why.text().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{note, patch, project};

    /// A player on track 2; the host is on track 1.
    fn standing(rights: Rights) -> Standing<'static> {
        Standing {
            rights,
            muted: false,
            track: Some(2),
            transport: false,
            taken: &[1],
        }
    }

    fn ask(action: Action, rights: Rights) -> Result<Action, Why> {
        grant(action, standing(rights), &project())
    }

    /// Every action, aimed at the player's own track 2 where it can be aimed.
    fn on_own_track() -> Vec<Action> {
        let new = NewNote {
            start: 0,
            len: 240,
            key: 60,
            vel: 90,
            string: 0,
        };
        vec![
            Action::RenameTrack {
                track: 2,
                name: "Solo".into(),
            },
            Action::SetPreset {
                track: 2,
                preset: "velvet-room".into(),
            },
            Action::StepPreset {
                track: 2,
                offset: 1,
            },
            Action::SetMacro {
                track: 2,
                index: 0,
                value: 0.5,
            },
            Action::SetMix {
                track: 2,
                mix: Mix::default(),
            },
            Action::SetSound {
                track: 2,
                patch: patch("x"),
            },
            Action::AddRegion {
                track: 2,
                start: 9000,
                len: 960,
            },
            Action::MoveRegion {
                region: 21,
                to_track: 2,
                start: 960,
            },
            Action::ResizeRegion {
                region: 21,
                len: 960,
            },
            Action::TrimRegionStart {
                region: 21,
                start: 960,
            },
            Action::SplitRegion {
                region: 21,
                at: 960,
            },
            Action::DuplicateRegion { region: 21 },
            Action::DeleteRegion { region: 21 },
            Action::MuteRegion {
                region: 21,
                muted: true,
            },
            Action::QuantizeRegion {
                region: 21,
                quantize: Quantize::default(),
            },
            Action::TransposeRegion {
                region: 21,
                semitones: 2,
            },
            Action::AddNote {
                region: 21,
                note: new,
            },
            Action::UpdateNotes {
                region: 21,
                notes: vec![note(120, 5)],
            },
            Action::DeleteNotes {
                region: 21,
                notes: vec![120],
            },
        ]
    }

    fn on_the_song() -> Vec<Action> {
        vec![
            Action::RenameProject {
                name: "Ours".into(),
            },
            Action::SetTempo { bpm: 90.0 },
            Action::SetTimeSig {
                sig: TimeSig::default(),
            },
            Action::SetCycle {
                cycle: Cycle::default(),
            },
            Action::SetMetronome {
                metronome: Metronome::default(),
            },
            Action::SetMaster { volume: 0.5 },
            Action::AddTrack {
                preset: "velvet-room".into(),
            },
            Action::DuplicateTrack { track: 2 },
            Action::DeleteTrack { track: 2 },
            Action::MoveTrack {
                track: 2,
                to_index: 0,
            },
            Action::MoveRegion {
                region: 21,
                to_track: 3,
                start: 0,
            },
            Action::AddGroove {
                groove: "slow".into(),
                start: 0,
                bars: 4,
            },
            Action::Undo,
            Action::Redo,
        ]
    }

    fn on_the_host() -> Vec<Action> {
        vec![
            Action::NewProject {
                template: Template::Empty,
            },
            Action::LoadProject { json: "{}".into() },
            Action::Capture,
            Action::ArmTrack { track: 2 },
            Action::ArmNeighbour { offset: 1 },
            Action::SaveSound { patch: patch("x") },
            Action::RenameSound {
                id: "x".into(),
                name: "y".into(),
            },
            Action::DeleteSound { id: "x".into() },
            Action::ImportSounds { json: "[]".into() },
            Action::SetInput {
                config: InputConfig::default(),
            },
            Action::SetTuner { open: true },
            Action::Learn { command: None },
            Action::RemoveMapping {
                trigger: Trigger::Cc {
                    channel: 1,
                    number: 64,
                },
            },
            Action::RunRemote {
                command: RemoteCommand::Record,
            },
            Action::TidyTrack {
                track: 2,
                from: 0,
                to: 9000,
                tidy: Tidy {
                    quantize: Quantize::default(),
                    roll: 0,
                    behind: 0,
                    drop_touches: false,
                },
                copy: false,
            },
            Action::EditNotes {
                track: 2,
                edits: vec![NoteEdit {
                    id: 120,
                    delete: true,
                    ..NoteEdit::default()
                }],
            },
            Action::AddPart {
                name: "Mine".into(),
                patch: Box::new(patch("x")),
                notes: vec![],
                mute: Some(2),
            },
            Action::SetTrack {
                track: 2,
                name: "Mine".into(),
                mix: Mix {
                    solo: true,
                    ..Mix::default()
                },
            },
        ]
    }

    /// Several blocks or a section, aimed at the player's own track where that is possible.
    fn on_several() -> Vec<Action> {
        let own = || Chosen::Regions { ids: vec![21] };
        let section = || Chosen::Section { id: 31 };
        vec![
            Action::Copy { what: own() },
            Action::Copy { what: section() },
            Action::Cut { what: own() },
            Action::Cut { what: section() },
            Action::Paste { at: 0 },
            Action::Duplicate { what: own() },
            Action::Duplicate { what: section() },
            Action::Delete { what: own() },
            Action::Delete { what: section() },
            Action::MuteRegions {
                regions: vec![21],
                muted: true,
            },
            Action::MoveRegions {
                regions: vec![21],
                lead: 21,
                to_track: 2,
                start: 0,
            },
            Action::AddSection {
                at: 0,
                name: "Verse".into(),
            },
            Action::RenameSection {
                section: 31,
                name: "Verse".into(),
            },
            Action::MoveSection {
                section: 31,
                start: 0,
            },
            Action::RemoveSection { section: 31 },
        ]
    }

    fn transport() -> Vec<Action> {
        vec![
            Action::PlayStop,
            Action::Rewind,
            Action::Seek { tick: 0 },
            Action::Panic,
        ]
    }

    fn recording() -> Vec<Action> {
        vec![Action::ToggleRecord, Action::RecordOnFirstNote]
    }

    fn all_refused(actions: Vec<Action>, rights: Rights, why: Why) {
        for action in actions {
            assert_eq!(ask(action.clone(), rights), Err(why), "{action:?}");
        }
    }

    fn all_granted(actions: Vec<Action>, rights: Rights) {
        for action in actions {
            assert_eq!(ask(action.clone(), rights), Ok(action));
        }
    }

    #[test]
    fn what_belongs_to_the_host_is_never_granted() {
        for rights in [Rights::Listen, Rights::Play, Rights::Change] {
            all_refused(on_the_host(), rights, Why::HostOnly);
        }
    }

    #[test]
    fn several_blocks_and_sections_are_the_hosts() {
        use Rights::*;
        for rights in [Listen, Control, Play, Change] {
            all_refused(on_several(), rights, Why::HostOnly);
            let anywhere = Standing {
                transport: true,
                taken: &[],
                ..standing(rights)
            };
            let mut project = project();
            project.sections = vec![Section {
                id: 31,
                start: 0,
                name: "Verse".into(),
            }];
            for action in on_several() {
                assert_eq!(grant(action, anywhere, &project), Err(Why::HostOnly));
            }
        }
    }

    #[test]
    fn a_listener_changes_nothing() {
        for actions in [on_own_track(), on_the_song(), transport(), recording()] {
            all_refused(actions, Rights::Listen, Why::Listening);
        }
    }

    #[test]
    fn a_player_does_as_they_like_on_their_own_track_only() {
        all_granted(on_own_track(), Rights::Play);
        all_refused(on_the_song(), Rights::Play, Why::ChangesTheSong);
        let elsewhere = Standing {
            track: Some(3),
            ..standing(Rights::Play)
        };
        for action in on_own_track() {
            let answer = grant(action.clone(), elsewhere, &project());
            assert_eq!(answer, Err(Why::NotYours), "{action:?}");
        }
        let nowhere = Standing {
            track: None,
            ..elsewhere
        };
        for action in on_own_track() {
            assert_eq!(grant(action, nowhere, &project()), Err(Why::NotYours));
        }
    }

    #[test]
    fn who_may_change_the_song_may_change_all_tracks() {
        all_granted(on_own_track(), Rights::Change);
        all_granted(on_the_song(), Rights::Change);
        let name = Action::RenameTrack {
            track: 1,
            name: "Yours".into(),
        };
        all_granted(vec![name], Rights::Change);
    }

    #[test]
    fn a_track_somebody_plays_on_cannot_be_deleted_by_a_guest() {
        let action = Action::DeleteTrack { track: 1 };
        assert_eq!(ask(action, Rights::Change), Err(Why::NotYours));
    }

    #[test]
    fn starting_and_stopping_is_the_hosts_unless_everyone_can() {
        for rights in [Rights::Play, Rights::Change] {
            all_refused(transport(), rights, Why::Transport);
            all_refused(recording(), rights, Why::Transport);
            let everyone = Standing {
                transport: true,
                ..standing(rights)
            };
            for action in transport() {
                assert_eq!(grant(action.clone(), everyone, &project()), Ok(action));
            }
            for action in recording() {
                let allowed = grant(action, everyone, &project()).is_ok();
                assert_eq!(allowed, rights == Rights::Change);
            }
        }
    }

    #[test]
    fn who_is_muted_is_as_good_as_not_there() {
        let muted = Standing {
            muted: true,
            transport: true,
            ..standing(Rights::Change)
        };
        for action in [on_own_track(), on_the_song(), transport(), recording()].concat() {
            assert_eq!(grant(action, muted, &project()), Err(Why::Muted));
        }
    }

    #[test]
    fn numbers_are_brought_into_range_or_refused() {
        let ok = |action| ask(action, Rights::Change).unwrap();
        assert_eq!(
            ok(Action::SetTempo { bpm: 1e9 }),
            Action::SetTempo { bpm: 300.0 }
        );
        assert_eq!(ok(Action::Undo), Action::Undo);
        let cycle = Cycle {
            on: true,
            start: i64::MIN,
            end: i64::MAX,
        };
        let Action::SetCycle { cycle } = ok(Action::SetCycle { cycle }) else {
            panic!()
        };
        assert_eq!((cycle.start, cycle.end), (0, MAX_TICK));
        let bad = [
            Action::SetTempo { bpm: f32::INFINITY },
            Action::SetMaster { volume: f32::NAN },
            Action::SetMacro {
                track: 2,
                index: 6,
                value: 0.5,
            },
            Action::SetPreset {
                track: 2,
                preset: "x".repeat(1000),
            },
            Action::DeleteNotes {
                region: 21,
                notes: (0..100_000).collect(),
            },
            Action::DeleteTrack { track: 999 },
            Action::DeleteRegion { region: 999 },
        ];
        all_refused(bad.to_vec(), Rights::Change, Why::Pointless);
    }

    #[test]
    fn solo_needs_the_right_to_change_the_song() {
        let mix = Mix {
            solo: true,
            volume: 0.4,
            ..Mix::default()
        };
        let action = Action::SetMix { track: 2, mix };
        let Ok(Action::SetMix { mix: got, .. }) = ask(action.clone(), Rights::Play) else {
            panic!()
        };
        assert_eq!((got.solo, got.volume), (false, 0.4));
        assert_eq!(ask(action.clone(), Rights::Change), Ok(action));
    }

    #[test]
    fn a_song_cannot_be_blown_up() {
        let mut p = project();
        p.tracks[1].regions[0].notes = (0..MAX_NOTES as u32).map(|id| note(id, 0)).collect();
        let action = Action::DuplicateRegion { region: 21 };
        assert_eq!(
            grant(action, standing(Rights::Play), &p),
            Err(Why::Pointless)
        );
        let action = Action::DeleteRegion { region: 21 };
        assert!(grant(action, standing(Rights::Play), &p).is_ok());
    }

    #[test]
    fn rights_ordering_keeps_listen_play_change_and_fails_closed_for_control() {
        assert!(Rights::Listen < Rights::Play);
        assert!(Rights::Play < Rights::Change);
        assert!(Rights::Control < Rights::Play);
        assert!(Rights::Control < Rights::Change);
        assert!(!Rights::Control.plays_notes());
        assert!(!Rights::Control.can_change_song());
    }

    #[test]
    fn a_controller_controls_rig_and_transport_only() {
        let ctrl = Standing {
            rights: Rights::Control,
            muted: false,
            track: None,
            transport: false,
            taken: &[1, 2],
        };
        let allowed_transport_and_rig = vec![
            Action::PlayStop,
            Action::ToggleRecord,
            Action::RecordOnFirstNote,
            Action::Rewind,
            Action::Seek { tick: 960 },
            Action::Capture,
            Action::Panic,
            Action::SetCycle {
                cycle: Cycle::default(),
            },
            Action::SetMetronome {
                metronome: Metronome::default(),
            },
            Action::SetTempo { bpm: 112.0 },
            Action::Undo,
            Action::Redo,
            Action::EndGesture,
            Action::SetPreset {
                track: 1,
                preset: "velvet-room".into(),
            },
            Action::StepPreset {
                track: 1,
                offset: 1,
            },
            Action::SetMacro {
                track: 1,
                index: 2,
                value: 0.75,
            },
            Action::SetSound {
                track: 1,
                patch: patch("x"),
            },
            Action::ArmTrack { track: 3 },
            Action::ArmNeighbour { offset: -1 },
            Action::SetMix {
                track: 1,
                mix: Mix {
                    solo: true,
                    mute: true,
                    volume: 0.6,
                    pan: -0.2,
                },
            },
            Action::SetTuner { open: true },
            Action::SetSoundRow {
                presets: vec!["velvet-room".into()],
            },
        ];
        for action in &allowed_transport_and_rig {
            assert_eq!(
                grant(action.clone(), ctrl, &project()),
                Ok(action.clone()),
                "{action:?}"
            );
        }

        // Every RemoteCommand variant is permitted for a controller.
        let all_remotes = [
            RemoteCommand::Record,
            RemoteCommand::PlayStop,
            RemoteCommand::Undo,
            RemoteCommand::NextSound,
            RemoteCommand::PrevSound,
            RemoteCommand::Capture,
            RemoteCommand::ToggleCycle,
            RemoteCommand::ToggleClick,
            RemoteCommand::Rewind,
            RemoteCommand::NextTrack,
            RemoteCommand::PrevTrack,
            RemoteCommand::Macro1,
            RemoteCommand::Macro2,
            RemoteCommand::Macro3,
            RemoteCommand::Macro4,
            RemoteCommand::Macro5,
            RemoteCommand::Macro6,
            RemoteCommand::TrackVolume,
            RemoteCommand::Tuner,
            RemoteCommand::Stomp1,
            RemoteCommand::Stomp2,
            RemoteCommand::Stomp3,
            RemoteCommand::Stomp4,
            RemoteCommand::Stomp5,
            RemoteCommand::Stomp6,
        ];
        for command in all_remotes {
            let action = Action::RunRemote { command };
            assert_eq!(
                grant(action.clone(), ctrl, &project()),
                Ok(action),
                "{command:?}"
            );
        }

        // Host-only filesystem, input, learning, and AI-whole-part actions remain refused.
        let host_only = vec![
            Action::NewProject {
                template: Template::Empty,
            },
            Action::LoadProject { json: "{}".into() },
            Action::SaveSound { patch: patch("x") },
            Action::RenameSound {
                id: "x".into(),
                name: "y".into(),
            },
            Action::DeleteSound { id: "x".into() },
            Action::ImportSounds { json: "[]".into() },
            Action::SetInput {
                config: InputConfig::default(),
            },
            Action::Learn { command: None },
            Action::RemoveMapping {
                trigger: Trigger::Cc {
                    channel: 1,
                    number: 64,
                },
            },
            Action::PreviewGroove { groove: None },
            Action::TidyTrack {
                track: 1,
                from: 0,
                to: 9000,
                tidy: Tidy {
                    quantize: Quantize::default(),
                    roll: 0,
                    behind: 0,
                    drop_touches: false,
                },
                copy: false,
            },
            Action::EditNotes {
                track: 1,
                edits: vec![NoteEdit {
                    id: 100,
                    delete: true,
                    ..NoteEdit::default()
                }],
            },
            Action::AddPart {
                name: "Mine".into(),
                patch: Box::new(patch("x")),
                notes: vec![],
                mute: Some(1),
            },
            Action::SetTrack {
                track: 1,
                name: "Mine".into(),
                mix: Mix::default(),
            },
        ];
        for action in host_only {
            assert_eq!(
                grant(action.clone(), ctrl, &project()),
                Err(Why::HostOnly),
                "{action:?}"
            );
        }

        // Destructive song, track, region, and note mutations stay refused for controllers.
        let new_note = NewNote {
            start: 0,
            len: 240,
            key: 60,
            vel: 90,
            string: 0,
        };
        let forbidden_song_edits = vec![
            Action::RenameProject {
                name: "Hijacked".into(),
            },
            Action::SetTimeSig {
                sig: TimeSig::default(),
            },
            Action::SetMaster { volume: 0.1 },
            Action::AddTrack {
                preset: "velvet-room".into(),
            },
            Action::DuplicateTrack { track: 1 },
            Action::DeleteTrack { track: 1 },
            Action::RenameTrack {
                track: 1,
                name: "Nope".into(),
            },
            Action::MoveTrack {
                track: 1,
                to_index: 2,
            },
            Action::AddRegion {
                track: 1,
                start: 0,
                len: 960,
            },
            Action::MoveRegion {
                region: 11,
                to_track: 2,
                start: 0,
            },
            Action::ResizeRegion {
                region: 11,
                len: 960,
            },
            Action::TrimRegionStart {
                region: 11,
                start: 480,
            },
            Action::SplitRegion {
                region: 11,
                at: 480,
            },
            Action::DuplicateRegion { region: 11 },
            Action::DeleteRegion { region: 11 },
            Action::MuteRegion {
                region: 11,
                muted: true,
            },
            Action::QuantizeRegion {
                region: 11,
                quantize: Quantize::default(),
            },
            Action::TransposeRegion {
                region: 11,
                semitones: 2,
            },
            Action::AddGroove {
                groove: "slow".into(),
                start: 0,
                bars: 4,
            },
            Action::AddNote {
                region: 11,
                note: new_note,
            },
            Action::UpdateNotes {
                region: 11,
                notes: vec![note(100, 0)],
            },
            Action::DeleteNotes {
                region: 11,
                notes: vec![100],
            },
        ];
        for action in forbidden_song_edits {
            assert_eq!(
                grant(action.clone(), ctrl, &project()),
                Err(Why::ChangesTheSong),
                "{action:?}"
            );
        }

        // Muted controller is refused every controller action.
        let muted = Standing {
            muted: true,
            ..ctrl
        };
        for action in allowed_transport_and_rig {
            assert_eq!(
                grant(action.clone(), muted, &project()),
                Err(Why::Muted),
                "{action:?}"
            );
        }

        // Bad targets and oversized sound rows are refused cleanly.
        assert_eq!(
            grant(Action::ArmTrack { track: 999 }, ctrl, &project()),
            Err(Why::Pointless)
        );
        assert_eq!(
            grant(
                Action::SetSoundRow {
                    presets: vec!["x".into(); 17]
                },
                ctrl,
                &project()
            ),
            Err(Why::Pointless)
        );
        assert_eq!(
            grant(Action::ArmNeighbour { offset: 500 }, ctrl, &project()),
            Ok(Action::ArmNeighbour { offset: 100 })
        );
    }

    /// UpdateNotes enforces both the per-note bend/expr point cap and the song-wide point cap.
    #[test]
    fn update_notes_caps_bend_and_expression_points() {
        let mut p = project();
        let make_points = |count: usize| -> Vec<Point> {
            (0..count)
                .map(|i| Point {
                    at: i as Tick,
                    value: 0.25,
                })
                .collect()
        };

        // Exactly 10,000 combined points on one note is permitted.
        let mut at_limit = note(200, 0);
        at_limit.bends = make_points(6_000);
        at_limit.expr = make_points(4_000);
        assert!(grant(
            Action::UpdateNotes {
                region: 21,
                notes: vec![at_limit],
            },
            standing(Rights::Play),
            &p
        )
        .is_ok());

        // 10,001 points on a single note is refused cleanly.
        let mut over_note_limit = note(200, 0);
        over_note_limit.bends = make_points(6_000);
        over_note_limit.expr = make_points(4_001);
        assert_eq!(
            grant(
                Action::UpdateNotes {
                    region: 21,
                    notes: vec![over_note_limit],
                },
                standing(Rights::Play),
                &p
            ),
            Err(Why::Pointless)
        );

        // Existing notes totalling 195,000 points allow replacing a note in place,
        // while adding 10,000 new points beyond the 200,000 song-wide cap is refused.
        let region21 = &mut p.tracks[1].regions[0];
        region21.notes.clear();
        for i in 0..20usize {
            let mut heavy = note(1000 + i as NoteId, (i * 10) as Tick);
            heavy.bends = make_points(if i == 19 { 5_000 } else { 10_000 });
            region21.notes.push(heavy);
        }

        // Replacing note 1019 (5,000 -> 10,000) hits exactly 200,000 and succeeds.
        let mut exact_replace = note(1019, 190);
        exact_replace.bends = make_points(10_000);
        assert!(grant(
            Action::UpdateNotes {
                region: 21,
                notes: vec![exact_replace],
            },
            standing(Rights::Play),
            &p
        )
        .is_ok());

        // Adding 6,000 points on a fresh note ID pushes total to 201,000 and is refused.
        let mut over_song = note(2000, 200);
        over_song.bends = make_points(6_000);
        assert_eq!(
            grant(
                Action::UpdateNotes {
                    region: 21,
                    notes: vec![over_song],
                },
                standing(Rights::Play),
                &p
            ),
            Err(Why::Pointless)
        );
    }
}
