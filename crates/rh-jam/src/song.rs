//! What guests get to see and hear of the host's session, and nothing more.

use crate::{delta::Diff, Change, Ms, PlayerId};
use rh_model::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The parts of the host's `SessionView`, besides the project, that a guest's screen shows. Own
/// sounds, input settings, learned pedals and notices stay on the host's computer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct GuestView {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: String,
    /// The host's take in progress.
    pub recording: Option<RecordingPreview>,
    /// The track armed on the host's rig, mirrored by companion controllers.
    #[serde(default)]
    pub armed: Option<TrackId>,
    /// Whether the host's tuner is currently open.
    #[serde(default)]
    pub tuner: bool,
}

impl GuestView {
    pub fn of(view: &SessionView) -> Self {
        Self {
            can_undo: view.can_undo,
            can_redo: view.can_redo,
            undo_label: view.undo_label.clone(),
            recording: view.recording.clone(),
            armed: view.armed,
            tuner: view.tuner,
        }
    }

    fn differs_from(&self, view: &SessionView) -> bool {
        self.differs_in_undo(view) || self.recording != view.recording
    }

    /// True when a view field changed that guests and controllers should see right away.
    fn differs_in_undo(&self, view: &SessionView) -> bool {
        self.can_undo != view.can_undo
            || self.can_redo != view.can_redo
            || self.undo_label != view.undo_label
            || self.recording.is_some() != view.recording.is_some()
            || self.armed != view.armed
            || self.tuner != view.tuner
    }
}

/// A growing take is sent this often.
const RECORDING_MS: Ms = 120.0;

/// The song as every guest has it by now.
pub(crate) struct Song {
    pub project: Project,
    pub view: GuestView,
    revision: u32,
    pub seq: u32,
    recording_sent: Ms,
}

impl Song {
    pub fn new(view: &SessionView) -> Self {
        Self {
            project: view.project.clone(),
            view: GuestView::of(view),
            revision: view.revision,
            seq: 0,
            recording_sent: 0.0,
        }
    }

    /// What has to be told, if anything.
    pub fn follow(
        &mut self,
        now: Ms,
        by: PlayerId,
        cmds: &[EngineCmd],
        view: &SessionView,
    ) -> Option<Change> {
        let cmds: Vec<Value> = cmds
            .iter()
            .flat_map(|cmd| self.for_guests(cmd))
            .map(|cmd| compact(&cmd))
            .collect();
        let mut diff = Diff::default();
        if self.revision != view.revision || !cmds.is_empty() {
            self.revision = view.revision;
            diff.at("project", |d| projects(d, &self.project, &view.project));
            if !diff.edits.is_empty() {
                keep_up(&mut self.project, &view.project);
            }
        }
        if self.is_time_for(now, view) {
            let new = GuestView::of(view);
            diff.at("view", |d| views(d, &self.view, &new));
            self.view = new;
            self.recording_sent = now;
        }
        if cmds.is_empty() && diff.edits.is_empty() {
            return None;
        }
        self.seq = self.seq.wrapping_add(1);
        Some(Change {
            seq: self.seq,
            by,
            cmds,
            edits: diff.edits,
        })
    }

    fn is_time_for(&self, now: Ms, view: &SessionView) -> bool {
        self.view.differs_in_undo(view)
            || (now - self.recording_sent >= RECORDING_MS && self.view.differs_from(view))
    }

    /// The commands that are about the song. Where it is comes with the transport; the host's
    /// guitar, tuner and own playing are not for others. A new song arrives in parts, so that a
    /// guest's own settings, which are part of `Load`, stay as they are.
    fn for_guests(&self, cmd: &EngineCmd) -> Vec<EngineCmd> {
        match cmd {
            EngineCmd::Load { project } => self.new_song(project),
            EngineCmd::PutTrack { .. }
            | EngineCmd::RemoveTrack { .. }
            | EngineCmd::SetPatch { .. }
            | EngineCmd::SetEvents { .. }
            | EngineCmd::SetMix { .. }
            | EngineCmd::SetMacro { .. }
            | EngineCmd::SetTempo { .. }
            | EngineCmd::SetTimeSig { .. }
            | EngineCmd::SetCycle { .. }
            | EngineCmd::SetMetronome { .. }
            | EngineCmd::SetMaster { .. }
            | EngineCmd::Panic => vec![cmd.clone()],
            // Whatever is added later stays private until somebody decides otherwise.
            _ => vec![],
        }
    }

    fn new_song(&self, new: &EngineProject) -> Vec<EngineCmd> {
        let old = self.project.tracks.iter();
        let mut cmds: Vec<_> = old.map(|t| EngineCmd::RemoveTrack { id: t.id }).collect();
        cmds.extend([
            EngineCmd::SetTempo { bpm: new.tempo },
            EngineCmd::SetTimeSig { sig: new.time_sig },
            EngineCmd::SetCycle { cycle: new.cycle },
            EngineCmd::SetMetronome {
                metronome: new.metronome,
            },
            EngineCmd::SetMaster {
                volume: new.master_volume,
            },
        ]);
        let tracks = new.tracks.iter().cloned();
        cmds.extend(tracks.map(|track| EngineCmd::PutTrack { track }));
        cmds
    }
}

/// JSON with numbers as short as in a file: 0.8 rather than 0.800000011920929.
pub(crate) fn compact<T: Serialize>(value: &T) -> Value {
    serde_json::to_string(value)
        .and_then(|text| serde_json::from_str(&text))
        .unwrap_or_default()
}

// ---------------------------------------------------------------- differences
//
// Comparing the Rust values first keeps long songs cheap: only what changed becomes JSON. Structs are
// taken apart in full so that a new field cannot be forgotten here.

fn projects(diff: &mut Diff, old: &Project, new: &Project) {
    diff.value(&project_head(old), &project_head(new));
    diff.at("tracks", |d| {
        d.list(&old.tracks, &new.tracks, |t| id(t.id), compact, tracks)
    });
}

fn project_head(project: &Project) -> Value {
    let Project {
        version,
        name,
        tempo,
        time_sig,
        cycle,
        metronome,
        master_volume,
        tracks: _,
        sections,
        next_id,
    } = project;
    json!({
        "version": version,
        "name": name,
        "tempo": compact(tempo),
        "timeSig": time_sig,
        "cycle": cycle,
        "metronome": compact(metronome),
        "masterVolume": compact(master_volume),
        // Always there, also when empty: a guest's copy must agree with the host's about it.
        "sections": sections,
        "nextId": next_id,
    })
}

/// Copy only what is different. Copying all of a long song takes longer than a frame of the screen.
fn keep_up(old: &mut Project, new: &Project) {
    let Project {
        version,
        name,
        tempo,
        time_sig,
        cycle,
        metronome,
        master_volume,
        tracks,
        sections,
        next_id,
    } = new;
    let same_tracks = old
        .tracks
        .iter()
        .map(|t| t.id)
        .eq(tracks.iter().map(|t| t.id));
    let mut kept = std::mem::take(&mut old.tracks);
    if same_tracks {
        let pairs = kept.iter_mut().zip(tracks);
        pairs.for_each(|(old, new)| keep_up_track(old, new));
    } else {
        kept.clone_from(tracks);
    }
    *old = Project {
        version: *version,
        name: name.clone(),
        tempo: *tempo,
        time_sig: *time_sig,
        cycle: *cycle,
        metronome: *metronome,
        master_volume: *master_volume,
        tracks: kept,
        sections: sections.clone(),
        next_id: *next_id,
    };
}

fn keep_up_track(old: &mut Track, new: &Track) {
    let Track {
        id,
        name,
        patch,
        mix,
        regions,
    } = new;
    let mut kept = std::mem::take(&mut old.regions);
    if kept.len() == regions.len() {
        let pairs = kept.iter_mut().zip(regions).filter(|(old, new)| old != new);
        pairs.for_each(|(old, new)| old.clone_from(new));
    } else {
        kept.clone_from(regions);
    }
    *old = Track {
        id: *id,
        name: name.clone(),
        patch: patch.clone(),
        mix: *mix,
        regions: kept,
    };
}

fn tracks(diff: &mut Diff, old: &Track, new: &Track) {
    diff.value(&track_head(old), &track_head(new));
    diff.at("regions", |d| {
        d.list(&old.regions, &new.regions, |r| id(r.id), compact, regions)
    });
}

fn track_head(track: &Track) -> Value {
    let Track {
        id,
        name,
        patch,
        mix,
        regions: _,
    } = track;
    json!({ "id": id, "name": name, "patch": compact(patch), "mix": compact(mix) })
}

fn regions(diff: &mut Diff, old: &Region, new: &Region) {
    diff.value(&region_head(old), &region_head(new));
    notes(diff, &old.notes, &new.notes);
}

fn region_head(region: &Region) -> Value {
    let Region {
        id,
        start,
        len,
        content_len,
        name,
        muted,
        quantize,
        transpose,
        notes: _,
    } = region;
    json!({
        "id": id,
        "start": start,
        "len": len,
        "contentLen": content_len,
        "name": name,
        "muted": muted,
        "quantize": compact(quantize),
        "transpose": transpose,
    })
}

fn notes(diff: &mut Diff, old: &[Note], new: &[Note]) {
    let change = |d: &mut Diff, old: &Note, new: &Note| d.value(&compact(old), &compact(new));
    diff.at("notes", |d| d.list(old, new, |n| id(n.id), compact, change));
}

fn views(diff: &mut Diff, old: &GuestView, new: &GuestView) {
    let head = |view: &GuestView| {
        let GuestView {
            can_undo,
            can_redo,
            undo_label,
            recording: _,
            armed,
            tuner,
        } = view;
        json!({
            "canUndo": can_undo,
            "canRedo": can_redo,
            "undoLabel": undo_label,
            "armed": armed,
            "tuner": tuner,
        })
    };
    diff.value(&head(old), &head(new));
    diff.at("recording", |d| match (&old.recording, &new.recording) {
        (Some(old), Some(new)) => takes(d, old, new),
        (old, new) => d.value(&compact(old), &compact(new)),
    });
}

fn takes(diff: &mut Diff, old: &RecordingPreview, new: &RecordingPreview) {
    let head = |take: &RecordingPreview| {
        let RecordingPreview {
            track,
            start,
            notes: _,
        } = take;
        json!({ "track": track, "start": start })
    };
    diff.value(&head(old), &head(new));
    notes(diff, &old.notes, &new.notes);
}

fn id(id: u32) -> Option<u64> {
    Some(id as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{delta, dice::Dice, fixtures};

    fn document(view: &SessionView) -> Value {
        json!({ "project": compact(&view.project), "view": compact(&GuestView::of(view)) })
    }

    /// Follow a change the way a guest does.
    fn told(song: &mut Song, now: Ms, before: &SessionView, after: &SessionView) -> Change {
        let change = song.follow(now, 1, &[], after).expect("something changed");
        let mut doc = document(before);
        delta::apply(&mut doc, &change.edits).unwrap();
        assert_eq!(doc, document(after));
        assert_eq!(song.project, after.project);
        change
    }

    #[test]
    fn nothing_changed_costs_nothing() {
        let view = fixtures::view();
        let mut song = Song::new(&view);
        assert_eq!(song.follow(0.0, 1, &[], &view), None);
        assert_eq!(song.seq, 0);
    }

    #[test]
    fn a_fader_in_a_long_song_is_a_small_message() {
        let before = fixtures::view();
        let mut song = Song::new(&before);
        let mut after = before.clone();
        after.project.tracks[1].mix.volume = 0.31;
        after.revision += 1;
        let change = told(&mut song, 0.0, &before, &after);
        let text = serde_json::to_string(&change).unwrap();
        assert!(text.len() < 200, "{text}");
        assert!(text.contains("0.31}"), "short numbers: {text}");
    }

    /// Somebody who joined before the first section was named follows all of it, and so does the way back.
    #[test]
    fn sections_come_and_go() {
        let bare = fixtures::view();
        let mut song = Song::new(&bare);
        let mark = |id: SectionId, start: Tick, name: &str| Section {
            id,
            start,
            name: name.into(),
        };
        let steps = [
            vec![mark(31, 0, "Verse")],
            vec![mark(31, 0, "Verse"), mark(32, 3840, "Chorus")],
            vec![mark(31, 0, "Strophe"), mark(32, 7680, "Chorus")],
            vec![mark(33, 0, ""), mark(32, 7680, "Chorus")],
            vec![],
        ];
        let mut before = bare.clone();
        for (i, sections) in steps.into_iter().enumerate() {
            let mut after = before.clone();
            after.project.sections = sections;
            after.revision += 1;
            let change = told(&mut song, i as f64, &before, &after);
            let text = serde_json::to_string(&change).unwrap();
            assert!(!text.contains("tracks"), "{text}");
            before = after;
        }
        assert_eq!(document(&before), document(&bare));
    }

    /// What the host has copied, and what they will go on with, is their own business.
    #[test]
    fn the_clipboard_stays_with_the_host() {
        let mut view = fixtures::view();
        let mut song = Song::new(&view);
        view.clip = Some(ClipInfo {
            name: "Private".into(),
            section: false,
            regions: 1,
            len: 3840,
        });
        view.made = Some(Chosen::Regions { ids: vec![11] });
        assert_eq!(song.follow(0.0, 1, &[], &view), None);
        let text = compact(&GuestView::of(&view)).to_string();
        assert!(
            !text.contains("Private") && !text.contains("made"),
            "{text}"
        );
    }

    #[test]
    fn any_edit_of_the_song_arrives() {
        let mut dice = Dice::new(11);
        let mut before = fixtures::view();
        let mut song = Song::new(&before);
        for step in 0..400 {
            let mut after = before.clone();
            fixtures::scramble(&mut dice, &mut after.project);
            after.revision += 1;
            after.can_undo = dice.one_in(2);
            if after.project != before.project {
                let change = told(&mut song, step as f64 * 1000.0, &before, &after);
                assert_eq!(change.seq, song.seq);
                before = after;
            }
        }
        assert!(song.seq > 200);
    }

    #[test]
    fn a_growing_take_is_sent_now_and_then() {
        let mut view = fixtures::view();
        let mut song = Song::new(&view);
        view.recording = Some(RecordingPreview {
            track: 1,
            start: 0,
            notes: vec![],
        });
        assert!(song.follow(0.0, 1, &[], &view).is_some());
        let mut sent = 0;
        for frame in 1..=60 {
            let note = |id: u32| Note {
                id,
                ..fixtures::note(id, 0)
            };
            if let Some(take) = &mut view.recording {
                take.notes = (0..frame / 6).map(note).collect();
            }
            sent += song.follow(frame as f64 * 16.0, 1, &[], &view).is_some() as u32;
        }
        assert!((5..=9).contains(&sent), "{sent} in a second");
        view.recording = None;
        assert!(
            song.follow(961.0, 1, &[], &view).is_some(),
            "the end at once"
        );
    }

    #[test]
    fn what_is_private_stays_with_the_host() {
        let mut view = fixtures::view();
        view.my_sounds = vec![view.project.tracks[0].patch.clone()];
        view.my_sounds[0].name = "Private sound".into();
        view.notice = Some("Private notice".into());
        let song = Song::new(&view);
        let (project, rest) = (compact(&song.project), compact(&song.view));
        let text = format!("{project}{rest}");
        assert!(!text.contains("Private"), "{text}");
        for key in ["mySounds", "input", "mappings", "learning", "notice"] {
            assert_eq!(rest.get(key), None);
        }
        let private = [
            EngineCmd::SetInput {
                config: InputConfig::default(),
            },
            EngineCmd::SetArmed { id: Some(1) },
            EngineCmd::SetTuner { on: true },
            EngineCmd::Record,
            EngineCmd::Play,
            EngineCmd::GuestLeft { player: 2 },
        ];
        for cmd in private {
            assert_eq!(song.for_guests(&cmd), vec![], "{cmd:?}");
        }
    }

    #[test]
    fn a_new_song_comes_in_parts_without_the_hosts_settings() {
        let view = fixtures::view();
        let song = Song::new(&view);
        let load = EngineCmd::Load {
            project: EngineProject {
                tempo: 90.0,
                time_sig: TimeSig::default(),
                cycle: Cycle::default(),
                metronome: Metronome::default(),
                master_volume: 0.8,
                armed: Some(9),
                tracks: vec![EngineTrack {
                    id: 9,
                    patch: view.project.tracks[0].patch.clone(),
                    mix: Mix::default(),
                    events: vec![],
                }],
                input: InputConfig::default(),
            },
        };
        let cmds = song.for_guests(&load);
        let gone = |id| cmds.contains(&EngineCmd::RemoveTrack { id });
        assert!(view.project.tracks.iter().all(|t| gone(t.id)));
        assert!(cmds.contains(&EngineCmd::SetTempo { bpm: 90.0 }));
        assert!(matches!(cmds.last(), Some(EngineCmd::PutTrack { track }) if track.id == 9));
    }

    #[test]
    fn armed_track_and_tuner_sync_immediately_for_controllers() {
        let before = fixtures::view();
        let mut song = Song::new(&before);
        let mut after = before.clone();
        after.armed = Some(3);
        after.tuner = true;
        let change = told(&mut song, 0.0, &before, &after);
        let text = serde_json::to_string(&change).unwrap();
        assert!(text.contains("\"armed\""), "{text}");
        assert!(text.contains("\"tuner\""), "{text}");
        assert_eq!(song.view.armed, Some(3));
        assert!(song.view.tuner);
    }
}
