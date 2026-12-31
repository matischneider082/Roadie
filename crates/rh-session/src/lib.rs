//! The document layer: edits, undo, recording into regions, capture, grooves, import and export.
//! Runs on the UI thread. Both apps call exactly this API.
//!
//! ```text
//! dispatch(Action) --> edit.rs        changes the project
//!                      chosen.rs      several regions at once, copy and paste
//!                      sections.rs    verse and chorus, and whatever moves the rest of the song
//!                      notes.rs       of whole tracks: timing, single notes, new parts
//!                      timing.rs      find the rhythm of a track and pull its notes toward it
//!                  --> transport.rs   play, record, rewind
//!                  --> tuner.rs       open and close the tuner
//!                  --> my_sounds.rs   keep, name, delete and import own sounds
//!                  --> record.rs      undo during recording, capture
//! on_event         --> record.rs      take.rs + overdub.rs: notes become regions
//!                  --> remote.rs      footswitches, knobs, fret remote
//!                  --> guests.rs      what others play in a live session, into their own tracks
//! dispatch_as(..)                     the same as dispatch, for one of them
//! ```
//!
//! No edit talks to the engine itself. Every change ends in `Session::commit`, which compares the
//! project with the last snapshot (`history.rs`), stores an undo step, and derives the fewest
//! engine commands from the difference (`compile.rs`). Undo and redo go through the same
//! comparison, so document and engine cannot drift apart.
//!
//! Sounds from outside pass through [`sanitize`] before anything else sees them.

mod brief;
mod chosen;
mod compile;
mod compose;
mod curve;
mod edit;
mod file_names;
mod files;
mod grooves;
mod guests;
mod history;
mod instruments;
mod memory;
mod my_sounds;
mod notes;
mod overdub;
mod record;
mod regions;
mod remote;
mod repair;
mod sanitize;
mod sections;
mod smf;
pub mod songs;
pub mod sounds;
mod stations;
mod strain;
mod take;
mod templates;
mod timing;
mod track_files;
mod transport;
mod tuner;
mod wav;

pub use brief::{understand, Brief, Length, Part, Understood};
use compile::LeftOut;
pub use compile::{cost, engine_project, nearest_line};
pub use compose::{compose, styles, StyleInfo};
pub use file_names::file_stem;
pub use files::{read_project, MAX_FILE_BYTES};
use history::{History, MergeKey, Pass, Snapshot};
pub use notes::{heard, HeardNote};
pub use record::PREVIEW_TOUCH;
pub use regions::MAX_TICK;
use rh_dsp::factory_patches;
use rh_model::*;
pub use sanitize::sanitize;
pub use timing::{find_timing, Timing};
pub use track_files::{Made, TrackFiles, TrackNow, NOTHING_TO_EXPORT};

pub struct Session {
    view: SessionView,
    history: History,
    transport: transport::Transport,
    /// Everything played in the last minutes.
    memory: memory::Memory,
    /// The recording in progress. Its notes are in `view.recording`.
    take: Option<take::Take>,
    /// What the others in a live session play into it.
    guests: guests::Guests,
    /// Recordings started so far.
    recordings: u32,
    /// Whose action is being carried out, if it is not the player's own, and whose the last one was.
    author: Option<String>,
    last_author: Option<String>,
    /// The last new track that was given the guitar, and the one that had it.
    handed_over: Option<[TrackId; 2]>,
    /// What was copied last. It belongs to this song: another one has other tracks.
    clip: Option<chosen::Clip>,
    /// What of the song the engine cannot play, as last told.
    left_out: LeftOut,
    /// How hard the computer finds it to play the song.
    strain: strain::Strain,
    knobs: remote::Knobs,
    sound_row: remote::SoundRow,
    /// Own sounds only a newer version of the app can read. Kept so that saving loses nothing.
    unreadable_sounds: Vec<serde_json::Value>,
}

const FINISH_RECORDING: &str = "Finish recording first. This moves the rest of the song.";
const TAKE_WOULD_BE_LOST: &str =
    "Finish recording first. Opening another song would lose what you are recording.";

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// Starts with [`Template::JustPlay`].
    pub fn new() -> Self {
        let project = templates::build(Template::JustPlay);
        Self {
            history: History::new(&project),
            transport: Default::default(),
            memory: Default::default(),
            take: None,
            guests: Default::default(),
            recordings: 0,
            author: None,
            last_author: None,
            handed_over: None,
            clip: None,
            left_out: LeftOut::Nothing,
            strain: Default::default(),
            knobs: Default::default(),
            sound_row: Default::default(),
            unreadable_sounds: vec![],
            view: SessionView {
                armed: project.tracks.first().map(|t| t.id),
                project,
                revision: 1,
                can_undo: false,
                can_redo: false,
                undo_label: String::new(),
                recording: None,
                can_capture: false,
                input: InputConfig::default(),
                mappings: vec![],
                learning: None,
                tuner: false,
                my_sounds: vec![],
                sections: vec![],
                clip: None,
                made: None,
                notice: None,
            },
        }
    }

    /// Commands that bring a fresh engine to the current state. Call after creating one.
    pub fn full_sync(&self) -> Vec<EngineCmd> {
        let project =
            compile::engine_project(&self.view.project, self.view.armed, self.engine_input());
        let mut cmds = vec![EngineCmd::Load { project }];
        if self.view.tuner {
            cmds.push(EngineCmd::SetTuner { on: true });
        }
        cmds
    }

    /// Apply an action of somebody else in a live session. It is the same as if the player at this
    /// computer had done it, but the undo button says whose it was, "Ana: change sound", it never
    /// becomes one step with somebody else's, and a track they add does not take the guitar away.
    pub fn dispatch_as(&mut self, player: &str, action: Action) -> Vec<EngineCmd> {
        self.author = Some(repair::name(player, "A guest"));
        let cmds = self.dispatch(action);
        self.author = None;
        cmds
    }

    /// Apply one remote document edit, including compound changes like a patch and a mix.
    /// No intermediate state reaches the engine or history, and the player keeps their instrument.
    pub fn apply_edits(&mut self, author: &str, actions: Vec<Action>) -> Vec<EngineCmd> {
        self.view.notice = None;
        if self.is_recording() {
            self.view.notice = Some("Finish recording before editing remotely.".into());
            return vec![];
        }
        let mut label = None;
        let mut moves_time = false;
        for action in actions {
            // Remote edits never read the player's local clipboard.
            match edit::apply(
                &mut self.view.project,
                action,
                self.view.armed,
                &self.view.my_sounds,
                None,
            ) {
                Ok(done) => {
                    label = Some(done.label);
                    moves_time |= done.moves_time;
                }
                // One field of a compound edit may already have its requested value.
                Err(edit::Refusal::Ignored) => (),
                Err(edit::Refusal::Because(reason)) => {
                    self.view.project = self.history.now().restore();
                    self.view.notice = Some(reason);
                    return vec![];
                }
            }
        }
        let Some(label) = label else { return vec![] };
        self.author = Some(repair::name(author, "A guest"));
        self.history.end_gesture();
        let revision = self.view.revision;
        let cmds = self.commit(label, None, None);
        if moves_time && self.view.revision != revision {
            self.history.time_has_moved();
            self.time_has_moved();
        }
        self.author = None;
        self.refresh();
        cmds
    }

    /// Give somebody who has joined a live session a track of their own. It carries their name and
    /// plays the sound with this id, or the first one if there is no such sound. The guitar stays
    /// where it is. `Err` says in plain words why there is no track.
    ///
    /// Coming in is nothing to undo. All earlier versions of the song get the track as well, so the
    /// player at this computer can undo whatever they did before, and a drag simply goes on.
    pub fn add_player_track(
        &mut self,
        player: &str,
        preset: &str,
    ) -> Result<(TrackId, Vec<EngineCmd>), String> {
        self.view.notice = None;
        let sound = sounds::find(&self.view.my_sounds, preset);
        let sound = sound.unwrap_or(&factory_patches()[0]).clone();
        let name = repair::name(player, "A guest");
        let project = &mut self.view.project;
        let next_id = project.next_id;
        project.next_id = next_id.max(self.history.next_free_id());
        let track = edit::add_named_track(project, sound, &name)
            .inspect_err(|_| project.next_id = next_id)?;
        let before = self.history.add_everywhere(&self.view.project);
        let cmds = before.map_or(vec![], |before| self.changed_from(before));
        self.refresh();
        Ok((track, cmds))
    }

    /// Two people's edits are never one step to undo.
    fn take_turns(&mut self) {
        if self.author != self.last_author {
            self.last_author.clone_from(&self.author);
            self.history.end_gesture();
        }
    }

    /// Apply a user action. Never panics on stale ids; it ignores them.
    pub fn dispatch(&mut self, action: Action) -> Vec<EngineCmd> {
        self.take_turns();
        self.view.notice = None;
        // Identify transport auditioning actions before match moves fields out of `action`.
        let auditioning = matches!(
            action,
            Action::PlayStop
                | Action::Seek { .. }
                | Action::Rewind
                | Action::Panic
                | Action::RunRemote {
                    command: RemoteCommand::PlayStop | RemoteCommand::Rewind
                }
        );
        let cmds = match action {
            // Also while it counts in or waits for the first note, which the view does not show.
            Action::NewProject { .. } | Action::LoadProject { .. } if self.is_recording() => {
                self.view.notice = Some(TAKE_WOULD_BE_LOST.into());
                vec![]
            }
            Action::NewProject { template } => self.open(templates::build(template)),
            Action::LoadProject { json } => self.load(&json),
            Action::PreviewGroove { groove } => vec![groove
                .as_deref()
                .and_then(grooves::find)
                .map_or(EngineCmd::StopGroove, grooves::Groove::preview)],
            Action::PlayStop => self.play_stop(),
            Action::ToggleRecord => self.toggle_record(),
            Action::RecordOnFirstNote => self.record_on_first_note(),
            Action::Rewind => self.rewind(),
            Action::Seek { tick } => self.seek(tick),
            Action::Capture => self.capture(),
            Action::Panic => vec![EngineCmd::Panic],
            Action::ArmTrack { track } => self.arm(track),
            Action::ArmNeighbour { offset } => self.arm_neighbour(offset),
            Action::Undo => match &self.take {
                Some(take) => self.undo_pass(take.id),
                None => self.undo(),
            },
            Action::Redo => self.redo(),
            Action::EndGesture => vec![],
            Action::Copy { what } => {
                match chosen::copy(&self.view.project, &what) {
                    Ok(clip) => self.remember(clip),
                    Err(edit::Refusal::Because(notice)) => self.view.notice = Some(notice),
                    Err(edit::Refusal::Ignored) => {}
                }
                vec![]
            }
            Action::SetInput { config } => self.set_input(config),
            Action::SetTuner { open } => self.set_tuner(open),
            Action::SetSoundRow { presets } => {
                self.sound_row = remote::SoundRow::new(presets);
                vec![]
            }
            Action::SaveSound { patch } => self.save_sound(patch),
            Action::RenameSound { id, name } => self.rename_sound(&id, &name),
            Action::DeleteSound { id } => {
                self.delete_sound(&id);
                vec![]
            }
            Action::ImportSounds { json } => {
                self.import_sounds(&json);
                vec![]
            }
            Action::Learn { command } => {
                self.view.learning = command;
                vec![]
            }
            Action::RemoveMapping { trigger } => {
                self.change_input(|view| view.mappings.retain(|m| m.trigger != trigger))
            }
            Action::RunRemote { command } => self.run_remote(command),
            edit => {
                let cmds = self.edit(edit);
                self.refresh();
                return cmds;
            }
        };
        // Keep live quantize previews open across transport auditioning so Cancel and 1-step Undo still merge.
        let keep_quantize_preview = auditioning && self.in_quantize_preview();
        // Doing something else in between ends a drag.
        if !keep_quantize_preview {
            self.history.end_gesture();
        }
        self.refresh();
        cmds
    }

    /// True while a live `QuantizeRegion` preview gesture is open for any region.
    fn in_quantize_preview(&self) -> bool {
        if self.history.undo_label() != Some("Tidy timing") {
            return false;
        }
        self.view.project.tracks.iter().any(|t| {
            t.regions.iter().any(|r| {
                self.history
                    .gesture_base(&MergeKey::Quantize(r.id))
                    .is_some()
            })
        })
    }

    /// Feed every event polled from the engine, in order.
    pub fn on_event(&mut self, event: EngineEvent) -> Vec<EngineCmd> {
        let cmds = match event {
            EngineEvent::Performed {
                time,
                tick,
                recording,
                ev,
            } => self.performed(time, tick, recording, ev),
            EngineEvent::RecordStarted { tick } => {
                self.recording_started(tick);
                Vec::from_iter(self.close_tuner())
            }
            EngineEvent::CycleWrapped => self.cycle_wrapped(),
            EngineEvent::RecordStopped { tick } => self.recording_stopped(tick),
            EngineEvent::Control { trigger, value } => self.controller_moved(trigger, value),
            EngineEvent::Remote { command } => {
                self.drop_remote_plucks();
                self.run_remote(command)
            }
            EngineEvent::Guest {
                player,
                track,
                tick,
                recording,
                ev,
            } => self.guest_played(player, track, tick, recording, ev),
            EngineEvent::ModeChanged { .. } => vec![],
        };
        self.refresh();
        cmds
    }

    /// Keep the transport state current; call with each status snapshot.
    pub fn on_status(&mut self, status: &EngineStatus) {
        self.transport.observe(status);
        if let (Some(take), Some(preview)) = (&self.take, &mut self.view.recording) {
            take.grow(preview, self.transport.tick());
        }
        self.strain.observe(status.load);
        if self.view.notice.is_none() && self.strain.is_news() {
            self.view.notice = Some(strain::TOO_MUCH_FOR_THIS_COMPUTER.into());
        }
    }

    pub fn view(&self) -> &SessionView {
        &self.view
    }

    /// Recording, counting in, or waiting for the first note. True from the moment that somebody asks for it, a little
    /// before the engine's status says so.
    pub fn is_recording(&self) -> bool {
        self.take.is_some() || self.transport.recording()
    }

    /// Includes a play request that the engine has not yet acknowledged.
    pub fn is_playing(&self) -> bool {
        self.transport.rolling()
    }

    /// `.roadie.json` text.
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.view.project).unwrap_or_default()
    }

    /// Input settings, mappings and own sounds, stored per device rather than per song. Save them
    /// whenever one of these three changes in the view.
    pub fn settings_json(&self) -> String {
        files::write_settings(&self.view, &self.unreadable_sounds)
    }

    pub fn load_settings(&mut self, json: &str) -> Vec<EngineCmd> {
        let Some(settings) = files::read_settings(json) else {
            self.view.notice =
                Some("Your settings could not be read, so nothing was changed.".into());
            return vec![];
        };
        if let Some(saved) = settings.my_sounds {
            (self.view.my_sounds, self.unreadable_sounds) = my_sounds::restore(&saved);
        }
        self.change_input(|view| (view.mappings, view.input) = (settings.mappings, settings.input))
    }

    /// True when `json` can be parsed as session settings; lets hosts preserve unreadable text first.
    pub fn settings_readable(json: &str) -> bool {
        files::read_settings(json).is_some()
    }

    /// Standard MIDI File, format 1, one track per track, with tempo and per-note bends.
    pub fn export_midi(&self) -> Vec<u8> {
        smf::export(&self.view.project)
    }

    /// 24-bit stereo WAV of the whole song. Empty if there is nothing to play in it; say
    /// [`NOTHING_TO_EXPORT`] then.
    pub fn export_wav(&self, sample_rate: u32) -> Vec<u8> {
        let sample_rate = sane_rate(sample_rate);
        let project = compile::engine_project(&self.view.project, None, self.engine_input());
        let samples = rh_engine::render_project(&project, sample_rate as f32);
        if samples.is_empty() {
            return vec![];
        }
        wav::write(&samples, sample_rate)
    }

    /// The song as it is now as one file for each track that can be heard, see [`TrackFiles`]. `Err` says in
    /// plain words why there is none.
    pub fn track_files(&self, sample_rate: u32) -> Result<TrackFiles, &'static str> {
        let project = &self.view.project;
        // From the whole song, because the tracks share what the engine can take of repeats and bends.
        let song = compile::engine_project(project, None, self.engine_input());
        TrackFiles::new(project, song, sane_rate(sample_rate))
    }

    // ------------------------------------------------------------ the document

    /// Replace the song. This cannot be undone, so history starts over.
    fn open(&mut self, project: Project) -> Vec<EngineCmd> {
        self.history = History::new(&project);
        self.transport.reset();
        self.take = None;
        self.guests.forget();
        self.memory.release_takes();
        self.clip = None;
        self.view.recording = None;
        self.view.armed = project.tracks.first().map(|t| t.id);
        self.view.project = project;
        self.follow_song();
        self.left_out = compile::left_out(self.history.now());
        self.strain = Default::default();
        self.view.revision = self.view.revision.wrapping_add(1);
        let tuner = self.close_tuner();
        let mut cmds = self.full_sync();
        cmds.push(EngineCmd::Seek { tick: 0 });
        cmds.extend(tuner);
        cmds
    }

    fn load(&mut self, json: &str) -> Vec<EngineCmd> {
        match files::read_project(json) {
            Ok((project, notice)) => {
                let cmds = self.open(project);
                let too_full = self.left_out.notice().map(str::to_owned);
                self.view.notice = notice
                    .into_iter()
                    .chain(too_full)
                    .reduce(|a, b| a + " " + &b);
                cmds
            }
            Err(notice) => {
                self.view.notice = Some(notice);
                vec![]
            }
        }
    }

    fn remember(&mut self, clip: chosen::Clip) {
        self.view.clip = Some(clip.info(self.view.project.time_sig.bar_ticks()));
        self.clip = Some(clip);
    }

    /// Notes that are being recorded have places in the song but are not in it yet, so the song must not move
    /// under them.
    fn may_move_time(&mut self) -> bool {
        let recording = self.is_recording();
        if recording {
            self.view.notice = Some(FINISH_RECORDING.into());
        }
        !recording
    }

    /// Everything else that remembers places in the song has old ones now: notes of guests that are still on their
    /// way, and what was played along and can be captured.
    fn time_has_moved(&mut self) {
        self.guests.forget();
        self.memory.forget_places();
    }

    fn edit(&mut self, action: Action) -> Vec<EngineCmd> {
        if edit::moves_time(&action, self.clip.as_ref()) && !self.may_move_time() {
            return vec![];
        }
        let cut = match &action {
            Action::Cut { what } => chosen::copy(&self.view.project, what).ok(),
            _ => None,
        };
        // Rebase live quantize previews onto the gesture's starting snapshot so explicit apply is one undo step.
        let preview_key = edit::tidy_region_key(&self.view.project, &action)
            .filter(|key| self.history.gesture_base(key).is_some());
        let base = edit::drag_key(&action)
            .or_else(|| preview_key.clone())
            .and_then(|key| self.history.gesture_base(&key));
        let rebased = base.map(Snapshot::restore);
        if let Some(project) = rebased {
            self.view.project = project;
        }
        let (armed, mine) = (self.view.armed, &self.view.my_sounds);
        match edit::apply(
            &mut self.view.project,
            action,
            armed,
            mine,
            self.clip.as_ref(),
        ) {
            Ok(edit::Done {
                label,
                merge,
                arm,
                made,
                notice,
                moves_time,
            }) => {
                let revision = self.view.revision;
                let mut cmds = self.commit(label, merge.or(preview_key), None);
                if moves_time && self.view.revision != revision {
                    self.history.time_has_moved();
                    self.time_has_moved();
                }
                if let Some(clip) = cut {
                    self.remember(clip);
                }
                // What somebody else has made is not for the player at this computer to go on with.
                self.view.made = made
                    .filter(|_| self.author.is_none())
                    .or(self.view.made.take());
                let said = self.view.notice.take();
                self.view.notice = said.into_iter().chain(notice).reduce(|a, b| a + " " + &b);
                // Adding a track in the middle of a take does not take the guitar away, and nor does
                // somebody else's.
                let free = self.take.is_none() && self.author.is_none();
                if let Some(track) = arm.filter(|_| free) {
                    self.handed_over = self.view.armed.map(|from| [track, from]);
                    cmds.extend(self.arm(track));
                }
                cmds
            }
            Err(refusal) => {
                // Some edits find out half way that they cannot be done, and a drag has begun again from its start.
                if !self.history.is_now(&self.view.project) {
                    self.view.project = self.history.now().restore();
                }
                if let edit::Refusal::Because(notice) = refusal {
                    self.view.notice = Some(notice);
                }
                vec![]
            }
        }
    }

    /// The project has been changed: store an undo step and tell the engine.
    fn commit(
        &mut self,
        label: &str,
        merge: Option<MergeKey>,
        pass: Option<Pass>,
    ) -> Vec<EngineCmd> {
        // A pass is everybody's.
        let theirs = self.author.as_ref().filter(|_| pass.is_none());
        let label = match theirs {
            Some(player) => format!("{player}: {}", lower_first(label)),
            None => label.to_owned(),
        };
        match self.history.commit(&self.view.project, &label, merge, pass) {
            Some(before) => self.changed_from(before),
            None => vec![],
        }
    }

    /// The project has been changed by something that is not an edit of the song, so there is
    /// nothing to undo.
    fn amend(&mut self) -> Vec<EngineCmd> {
        match self.history.amend(&self.view.project) {
            Some(before) => self.changed_from(before),
            None => vec![],
        }
    }

    fn undo(&mut self) -> Vec<EngineCmd> {
        let moves_time = self.history.undo_moves_time();
        if moves_time && !self.may_move_time() {
            return vec![];
        }
        let armed = self.view.armed;
        let before = self.history.undo();
        if moves_time {
            self.time_has_moved();
        }
        let mut cmds = self.went_to_another_step(before);
        // Without the new track the guitar goes back to where it was, not to a neighbour.
        let came_from = self.handed_over.filter(|[to, _]| Some(*to) == armed);
        if let Some([_, from]) = came_from.filter(|[to, _]| !self.has_track(*to)) {
            cmds.extend(self.arm(from));
        }
        cmds
    }

    fn redo(&mut self) -> Vec<EngineCmd> {
        let moves_time = self.history.redo_moves_time();
        if moves_time && !self.may_move_time() {
            return vec![];
        }
        let before = self.history.redo();
        if moves_time {
            self.time_has_moved();
        }
        self.went_to_another_step(before)
    }

    fn went_to_another_step(&mut self, before: Option<Snapshot>) -> Vec<EngineCmd> {
        let Some(before) = before else { return vec![] };
        self.view.project = self.history.now().restore();
        self.changed_from(before)
    }

    fn changed_from(&mut self, before: Snapshot) -> Vec<EngineCmd> {
        self.view.revision = self.view.revision.wrapping_add(1);
        self.follow_song();
        let mut cmds = compile::difference(&before, self.history.now());
        cmds.extend(self.replace_missing_armed(&before));
        let left_out = compile::left_out(self.history.now());
        if left_out > self.left_out {
            self.view.notice = left_out.notice().map(str::to_owned);
        }
        self.left_out = left_out;
        cmds
    }

    /// Bring those parts of the view up to date that change only with the song.
    fn follow_song(&mut self) {
        let project = &self.view.project;
        let bar = project.time_sig.bar_ticks();
        self.view.sections = sections::spans(project);
        self.view.clip = self.clip.as_ref().map(|c| c.info(bar));
        self.view.made = None;
    }

    // ------------------------------------------------------------ the armed track

    fn has_track(&self, id: TrackId) -> bool {
        self.view.project.tracks.iter().any(|t| t.id == id)
    }

    fn arm(&mut self, track: TrackId) -> Vec<EngineCmd> {
        if self.view.armed == Some(track) || !self.has_track(track) {
            return vec![];
        }
        self.view.armed = Some(track);
        let mut cmds = self.hand_over_take(track);
        cmds.push(EngineCmd::SetArmed { id: Some(track) });
        cmds
    }

    fn arm_neighbour(&mut self, offset: i32) -> Vec<EngineCmd> {
        let tracks = &self.view.project.tracks;
        let Some(now) = tracks.iter().position(|t| Some(t.id) == self.view.armed) else {
            return vec![];
        };
        let next = (now as i64 + offset as i64).rem_euclid(tracks.len() as i64);
        self.arm(tracks[next as usize].id)
    }

    /// When the armed track is gone, the one that took its place is next.
    fn replace_missing_armed(&mut self, before: &Snapshot) -> Option<EngineCmd> {
        if self.view.armed.is_some_and(|id| self.has_track(id)) {
            return None;
        }
        let tracks = &self.view.project.tracks;
        let place = before
            .tracks
            .iter()
            .position(|t| Some(t.id) == self.view.armed)
            .unwrap_or(0);
        let next = tracks.get(place).or(tracks.last()).map(|t| t.id);
        if next == self.view.armed {
            return None;
        }
        self.view.armed = next;
        match (&mut self.take, &mut self.view.recording, next) {
            // What was played on the deleted track went with it.
            (Some(take), Some(preview), Some(id)) => {
                take.discard(preview);
                preview.track = id;
            }
            _ => {
                if self.take.take().is_some() {
                    self.guests.forget();
                }
                self.view.recording = None;
            }
        }
        Some(EngineCmd::SetArmed { id: next })
    }

    fn set_input(&mut self, config: InputConfig) -> Vec<EngineCmd> {
        self.change_input(|view| view.input = repair::input(config))
    }

    /// Change input settings or mappings, and tell the engine if that changes what it should do.
    fn change_input(&mut self, change: impl FnOnce(&mut SessionView)) -> Vec<EngineCmd> {
        let before = self.engine_input();
        change(&mut self.view);
        let config = self.engine_input();
        if config == before {
            return vec![];
        }
        vec![EngineCmd::SetInput { config }]
    }

    /// The player's settings, except that a sustain pedal that has learned a command no longer holds
    /// notes: pressing it for "record" would otherwise blur everything played until it comes up. The
    /// view keeps the setting as the player left it.
    fn engine_input(&self) -> InputConfig {
        let is_pedal = |m: &Mapping| matches!(m.trigger, Trigger::Cc { number: 64, .. });
        let taken = self.view.mappings.iter().any(is_pedal);
        InputConfig {
            sustain_pedal: self.view.input.sustain_pedal && !taken,
            ..self.view.input
        }
    }

    /// Bring the derived parts of the view up to date.
    fn refresh(&mut self) {
        let label = match (&self.take, &self.view.recording) {
            (Some(take), Some(preview)) => {
                let something = !preview.notes.is_empty()
                    || self.guests.have_played()
                    || self.history.last_pass(take.id).is_some();
                something.then_some(record::TAKE)
            }
            _ => self.history.undo_label(),
        };
        let label = label.unwrap_or("");
        if self.view.undo_label != label {
            self.view.undo_label = label.to_owned();
        }
        self.view.can_undo = !label.is_empty();
        self.view.can_redo = self.history.can_redo();
        self.view.can_capture = self.memory.has_news() && self.view.armed.is_some();
    }
}

/// Of an audio file.
fn sane_rate(sample_rate: u32) -> u32 {
    sample_rate.clamp(8_000, 192_000)
}

/// "Change sound" as the end of a sentence.
fn lower_first(label: &str) -> String {
    let mut letters = label.chars();
    let first = letters.next().map(|c| c.to_ascii_lowercase());
    first.into_iter().chain(letters).collect()
}

/// Look up a drummer without building the full song and instrument catalogue.
pub fn groove_info(id: &str) -> Option<GrooveInfo> {
    grooves::find(id).map(grooves::Groove::info)
}

/// Sounds, drummer patterns, and which of them go with which radio station.
pub fn catalog() -> Catalog {
    Catalog {
        patches: factory_patches().to_vec(),
        grooves: grooves::all().iter().map(grooves::Groove::info).collect(),
        instruments: rh_dsp::samples::library().to_vec(),
        stations: stations::all().to_vec(),
        songs: songs::catalog(),
    }
}
