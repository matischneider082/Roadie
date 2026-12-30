//! Only what changed in a [`SessionView`], so dragging a fader in a long song stays smooth.
//!
//! The view can hold thousands of notes, and it is asked for on every drag step and 60 times a
//! second while playing. [`ViewTracker`] remembers what the page already has and writes the rest.
//! `apps/web/src/core/view.ts` puts the full view back together, reusing the old objects for
//! everything unchanged, which is also what lets React skip redrawing it.
//!
//! The JSON is a `SessionView` with these differences:
//! * `project`, `input`, `mappings` and `mySounds` are left out when unchanged.
//! * In `project.tracks`, and in a track's `regions`, an entry may be `{"same": n}`: item `n` of
//!   the list the page already has (for regions, of the track with the same id).
//! * `sections` are in every one: there are few of them, and they are short. They change only together with
//!   `project`, so by themselves they are no reason to write anything.
//! * `recording.keep` counts the leading notes the page already has; `notes` holds the others.

use rh_model::*;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ViewDelta<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<ProjectDelta<'a>>,
    revision: u32,
    armed: Option<TrackId>,
    can_undo: bool,
    can_redo: bool,
    undo_label: &'a str,
    recording: Option<RecordingDelta<'a>>,
    can_capture: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    input: Option<&'a InputConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mappings: Option<&'a [Mapping]>,
    learning: Option<RemoteCommand>,
    tuner: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    my_sounds: Option<&'a [Patch]>,
    sections: &'a [SectionSpan],
    clip: Option<&'a ClipInfo>,
    made: Option<&'a Chosen>,
    notice: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectDelta<'a> {
    version: u32,
    name: &'a str,
    tempo: f32,
    time_sig: TimeSig,
    cycle: Cycle,
    metronome: Metronome,
    master_volume: f32,
    tracks: Vec<Item<TrackDelta<'a>>>,
    sections: &'a [Section],
    next_id: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrackDelta<'a> {
    id: TrackId,
    name: &'a str,
    patch: &'a Patch,
    mix: Mix,
    regions: Vec<Item<&'a Region>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordingDelta<'a> {
    track: TrackId,
    start: Tick,
    keep: usize,
    notes: &'a [Note],
}

#[derive(Serialize)]
#[serde(untagged)]
enum Item<T> {
    Same { same: usize },
    New(T),
}

/// Remembers the view last written to the page.
#[derive(Default)]
pub struct ViewTracker {
    sent: Option<SessionView>,
}

impl ViewTracker {
    /// Append the changes since the last call to `out`. Returns false, writing nothing, when there
    /// are none. The first call writes everything.
    pub fn write_changes(
        &mut self,
        view: &SessionView,
        out: &mut Vec<u8>,
    ) -> serde_json::Result<bool> {
        let Some(sent) = &mut self.sent else {
            serde_json::to_writer(out, &view_delta(view, None))?;
            self.sent = Some(view.clone());
            return Ok(true);
        };
        if is_unchanged(view, sent) {
            return Ok(false);
        }
        serde_json::to_writer(out, &view_delta(view, Some(sent)))?;
        remember(view, sent);
        Ok(true)
    }
}

/// `revision` stands in for comparing whole projects, as the contract promises.
fn is_unchanged(view: &SessionView, sent: &SessionView) -> bool {
    // Taken apart in full so that a new field cannot be forgotten here.
    let SessionView {
        project: _,
        revision,
        armed,
        can_undo,
        can_redo,
        undo_label,
        recording,
        can_capture,
        input,
        mappings,
        learning,
        tuner,
        my_sounds,
        // Changes only together with `revision`.
        sections: _,
        clip,
        made,
        notice,
    } = view;
    *revision == sent.revision
        && *armed == sent.armed
        && *can_undo == sent.can_undo
        && *can_redo == sent.can_redo
        && *undo_label == sent.undo_label
        && *can_capture == sent.can_capture
        && *input == sent.input
        && *mappings == sent.mappings
        && *learning == sent.learning
        && *tuner == sent.tuner
        && *my_sounds == sent.my_sounds
        && *clip == sent.clip
        && *made == sent.made
        && *notice == sent.notice
        && *recording == sent.recording
}

fn view_delta<'a>(view: &'a SessionView, sent: Option<&SessionView>) -> ViewDelta<'a> {
    let project_changed = sent.is_none_or(|s| s.revision != view.revision);
    ViewDelta {
        project: project_changed.then(|| project_delta(&view.project, sent.map(|s| &s.project))),
        revision: view.revision,
        armed: view.armed,
        can_undo: view.can_undo,
        can_redo: view.can_redo,
        undo_label: &view.undo_label,
        recording: view
            .recording
            .as_ref()
            .map(|r| recording_delta(r, sent.and_then(|s| s.recording.as_ref()))),
        can_capture: view.can_capture,
        input: sent
            .is_none_or(|s| s.input != view.input)
            .then_some(&view.input),
        mappings: sent
            .is_none_or(|s| s.mappings != view.mappings)
            .then_some(&view.mappings),
        learning: view.learning,
        tuner: view.tuner,
        my_sounds: sent
            .is_none_or(|s| s.my_sounds != view.my_sounds)
            .then_some(&view.my_sounds),
        sections: &view.sections,
        clip: view.clip.as_ref(),
        made: view.made.as_ref(),
        notice: view.notice.as_deref(),
    }
}

fn project_delta<'a>(project: &'a Project, sent: Option<&Project>) -> ProjectDelta<'a> {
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
    } = project;
    let old_tracks = sent.map_or(&[][..], |p| &p.tracks);
    ProjectDelta {
        version: *version,
        name,
        tempo: *tempo,
        time_sig: *time_sig,
        cycle: *cycle,
        metronome: *metronome,
        master_volume: *master_volume,
        tracks: tracks.iter().map(|t| track_delta(t, old_tracks)).collect(),
        sections,
        next_id: *next_id,
    }
}

fn track_delta<'a>(track: &'a Track, old_tracks: &[Track]) -> Item<TrackDelta<'a>> {
    let same_id = old_tracks.iter().position(|t| t.id == track.id);
    if let Some(same) = same_id.filter(|&i| old_tracks[i] == *track) {
        return Item::Same { same };
    }
    let Track {
        id,
        name,
        patch,
        mix,
        regions,
    } = track;
    let old_regions = same_id.map_or(&[][..], |i| &old_tracks[i].regions);
    // Almost always right behind the one before, and a track may have thousands.
    let mut next = 0;
    let regions = regions
        .iter()
        .map(|region| {
            let found = (next..old_regions.len())
                .chain(0..next)
                .find(|i| old_regions[*i].id == region.id);
            next = found.map_or(next, |i| i + 1);
            match found.filter(|i| old_regions[*i] == *region) {
                Some(same) => Item::Same { same },
                None => Item::New(region),
            }
        })
        .collect();
    Item::New(TrackDelta {
        id: *id,
        name,
        patch,
        mix: *mix,
        regions,
    })
}

fn recording_delta<'a>(
    now: &'a RecordingPreview,
    sent: Option<&RecordingPreview>,
) -> RecordingDelta<'a> {
    let keep = sent.map_or(0, |s| unchanged_notes(now, s));
    RecordingDelta {
        track: now.track,
        start: now.start,
        keep,
        notes: &now.notes[keep..],
    }
}

fn unchanged_notes(now: &RecordingPreview, sent: &RecordingPreview) -> usize {
    now.notes
        .iter()
        .zip(&sent.notes)
        .take_while(|(a, b)| a == b)
        .count()
}

/// Copy only what differs, so an idle song is not cloned over and over.
fn remember(view: &SessionView, sent: &mut SessionView) {
    if sent.revision != view.revision {
        sent.project.clone_from(&view.project);
    }
    match (&view.recording, &mut sent.recording) {
        (Some(now), Some(old)) => {
            let keep = unchanged_notes(now, old);
            old.track = now.track;
            old.start = now.start;
            old.notes.truncate(keep);
            old.notes.extend_from_slice(&now.notes[keep..]);
        }
        (now, old) => *old = now.clone(),
    }
    sent.revision = view.revision;
    sent.armed = view.armed;
    sent.can_undo = view.can_undo;
    sent.can_redo = view.can_redo;
    sent.undo_label.clone_from(&view.undo_label);
    sent.can_capture = view.can_capture;
    sent.input = view.input;
    sent.mappings.clone_from(&view.mappings);
    sent.learning = view.learning;
    sent.tuner = view.tuner;
    sent.my_sounds.clone_from(&view.my_sounds);
    sent.sections.clone_from(&view.sections);
    sent.clip.clone_from(&view.clip);
    sent.made.clone_from(&view.made);
    sent.notice.clone_from(&view.notice);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn note(id: NoteId, len: Tick) -> Note {
        Note {
            id,
            start: id as Tick * 100,
            len,
            key: 60,
            vel: 100,
            string: 0,
            bends: vec![],
            expr: vec![],
        }
    }

    fn view_with_two_tracks() -> SessionView {
        let mut view = rh_session::Session::new().view().clone();
        let mut second = view.project.tracks[0].clone();
        second.id = 77;
        let region = |id| Region {
            id,
            start: id as Tick * 3840,
            len: 3840,
            content_len: 3840,
            name: "Take".into(),
            muted: false,
            quantize: Quantize::default(),
            transpose: 0,
            notes: vec![note(id * 10, 480)],
        };
        second.regions = vec![region(80), region(81)];
        view.project.tracks.push(second);
        view.revision += 1;
        view
    }

    fn changes(tracker: &mut ViewTracker, view: &SessionView) -> Option<Value> {
        let mut out = vec![];
        tracker
            .write_changes(view, &mut out)
            .unwrap()
            .then(|| serde_json::from_slice(&out).unwrap())
    }

    #[test]
    fn the_first_delta_is_the_whole_view() {
        let view = view_with_two_tracks();
        let first = changes(&mut ViewTracker::default(), &view).unwrap();
        let text = serde_json::to_vec(&view).unwrap();
        assert_eq!(first, serde_json::from_slice::<Value>(&text).unwrap());
    }

    #[test]
    fn nothing_is_written_when_nothing_changed() {
        let view = view_with_two_tracks();
        let mut tracker = ViewTracker::default();
        changes(&mut tracker, &view);
        assert_eq!(changes(&mut tracker, &view), None);
    }

    #[test]
    fn an_edited_region_is_the_only_one_resent() {
        let mut view = view_with_two_tracks();
        let mut tracker = ViewTracker::default();
        changes(&mut tracker, &view);
        view.project.tracks[1].regions[1].muted = true;
        view.revision += 1;
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta["project"]["tracks"][0], json!({ "same": 0 }));
        assert_eq!(
            delta["project"]["tracks"][1]["regions"][0],
            json!({ "same": 0 })
        );
        assert_eq!(
            delta["project"]["tracks"][1]["regions"][1]["muted"],
            json!(true)
        );
    }

    #[test]
    fn own_sounds_are_sent_only_when_they_change() {
        let mut view = view_with_two_tracks();
        let mut tracker = ViewTracker::default();
        view.my_sounds = vec![view.project.tracks[0].patch.clone(); 2];
        changes(&mut tracker, &view);
        view.tuner = true;
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta["tuner"], json!(true));
        assert_eq!(delta.get("mySounds"), None);
        view.my_sounds[1].name = "Attic".into();
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta["mySounds"][1]["name"], json!("Attic"));
        view.my_sounds.clear();
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta["mySounds"], json!([]));
        assert_eq!(changes(&mut tracker, &view), None);
    }

    #[test]
    fn sections_arrive_with_the_song_they_belong_to() {
        let mut view = view_with_two_tracks();
        let mut tracker = ViewTracker::default();
        changes(&mut tracker, &view);
        let mark = Section {
            id: 90,
            start: 3840,
            name: "Chorus".into(),
        };
        view.project.sections = vec![mark];
        view.sections = vec![SectionSpan {
            id: 90,
            name: "Chorus".into(),
            start: 3840,
            end: 7680,
        }];
        view.revision += 1;
        let delta = changes(&mut tracker, &view).unwrap();
        let mark = json!({ "id": 90, "start": 3840, "name": "Chorus" });
        assert_eq!(delta["project"]["sections"], json!([mark]));
        assert_eq!(delta["project"]["tracks"][1], json!({ "same": 1 }));
        let span = json!({ "id": 90, "name": "Chorus", "start": 3840, "end": 7680 });
        assert_eq!(delta["sections"], json!([span]));
        assert_eq!(changes(&mut tracker, &view), None);
        // Something else changes, and they are still told.
        view.can_undo = !view.can_undo;
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta.get("project"), None);
        assert_eq!(delta["sections"], json!([span]));
        view.project.sections.clear();
        view.sections.clear();
        view.revision += 1;
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta["project"]["sections"], json!([]));
        assert_eq!(delta["sections"], json!([]));
    }

    /// Neither changes the song, so each has to be noticed by itself.
    #[test]
    fn what_was_copied_and_what_was_made_arrive_by_themselves() {
        let mut view = view_with_two_tracks();
        let mut tracker = ViewTracker::default();
        changes(&mut tracker, &view);
        view.clip = Some(ClipInfo {
            name: "Take".into(),
            section: false,
            regions: 1,
            len: 3840,
        });
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta.get("project"), None);
        let clip = json!({ "name": "Take", "section": false, "regions": 1, "len": 3840 });
        assert_eq!((&delta["clip"], &delta["made"]), (&clip, &json!(null)));
        assert_eq!(changes(&mut tracker, &view), None);
        for (made, told) in [
            (
                Some(Chosen::Regions { ids: vec![80, 81] }),
                json!({ "type": "regions", "ids": [80, 81] }),
            ),
            (
                Some(Chosen::Section { id: 90 }),
                json!({ "type": "section", "id": 90 }),
            ),
            (None, json!(null)),
        ] {
            view.made = made;
            let delta = changes(&mut tracker, &view).unwrap();
            assert_eq!((&delta["clip"], &delta["made"]), (&clip, &told));
        }
        view.clip = None;
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta["clip"], json!(null));
        assert_eq!(changes(&mut tracker, &view), None);
    }

    #[test]
    fn five_hundred_own_sounds_do_not_slow_down_playing() {
        let mut view = view_with_two_tracks();
        view.my_sounds = (0..500)
            .map(|i| Patch {
                name: format!("Sound number {i}"),
                ..view.project.tracks[0].patch.clone()
            })
            .collect();
        let mut tracker = ViewTracker::default();
        changes(&mut tracker, &view);
        // One minute of playing: the view is asked for 60 times a second.
        let started = std::time::Instant::now();
        for _ in 0..3600 {
            assert_eq!(changes(&mut tracker, &view), None);
        }
        let took = started.elapsed();
        println!("a minute of status updates: {took:?}");
        assert!(took.as_millis() < 2000, "{took:?}");
    }

    #[test]
    fn a_growing_take_sends_only_the_notes_that_moved_on() {
        let mut view = view_with_two_tracks();
        let mut tracker = ViewTracker::default();
        changes(&mut tracker, &view);
        view.recording = Some(RecordingPreview {
            track: 1,
            start: 0,
            notes: vec![note(1, 480), note(2, 10)],
        });
        assert_eq!(
            changes(&mut tracker, &view).unwrap()["recording"]["keep"],
            json!(0)
        );
        // The held note grows and another one starts; the finished one stays put.
        view.recording.as_mut().unwrap().notes = vec![note(1, 480), note(2, 60), note(3, 5)];
        let delta = changes(&mut tracker, &view).unwrap();
        assert_eq!(delta["recording"]["keep"], json!(1));
        assert_eq!(delta["recording"]["notes"].as_array().unwrap().len(), 2);
        assert_eq!(delta.get("project"), None);
        assert_eq!(changes(&mut tracker, &view), None);
    }
}
