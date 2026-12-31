//! [`Studio`]: the one object the interface talks to.
//!
//! It holds the session and connects it to the audio thread, the guitar and the disk. The interface
//! calls [`Studio::tick`] once per frame, draws [`Studio::view`] and [`Studio::status`], and
//! dispatches [`Action`]s. Nothing here waits for anything, but for a moment for the file of the last song, see
//! [`Look`].
//!
//! * [`ai`]: asking a language model for sounds.
//! * [`agents`]: AI apps that connect from outside.
//! * [`guitar`]: a real guitar on an audio input, for sounds that are made from it.
//! * [`held_back`]: a song the app did not survive opening.
//! * [`instruments`]: loading recordings when a sound needs them.
//! * [`jam`]: other people joining from their browsers.
//! * [`tuner`]: tuning by the guitar's own messages or through a microphone.
//! * [`phrase`]: a few notes played by the app, to hear a sound.

pub mod agents;
pub mod ai;
mod clip;
pub mod guitar;
pub mod held_back;
mod instruments;
pub mod jam;
mod phrase;
mod tuner;

use crate::{
    files::{
        self, Clerk, ExportKind, Look, Places, RecentSong, Recovery, Reply, Save, Seen, SetAside,
        Settings, SongFile,
    },
    host::{
        audio::{AudioHost, Refusal, Report, StreamInfo, FAST_SILENCES_OTHERS},
        bridge::{self, is_moving, AudioEnd, Ends, EngineId, GuestLine, UiEnd},
        guitar::Way,
        keys::KeyRing,
        midi::{MidiHost, MidiState},
        system,
        wake::WakeThread,
    },
    theme,
};
use agents::Agents;
use ai::Ai;
use eframe::egui;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use rh_model::*;
use rh_session::{Session, TrackNow};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub use crate::host::{ear::Input, instruments::InstrumentState, midi::GuitarLink};

/// How long an on-screen note may outlive the last finger.
pub const LOST_AFTER: Duration = Duration::from_secs(2);
/// What the core says when another song would replace the one that is being recorded.
const FINISH_RECORDING: &str =
    "Finish recording first. Opening another song would lose what you are recording.";
/// How long closing the program may wait for the end of a recording.
const FAREWELL: Duration = Duration::from_millis(400);

/// Whether there is sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum AudioState {
    #[default]
    Starting,
    Running {
        device: String,
        /// From playing a note to hearing it, without the guitar's own delay.
        latency_ms: f32,
        /// Times the sound ran out since the program started.
        underruns: u32,
    },
    /// `message` is ready to show, next to a button that calls [`Studio::retry_audio`].
    Failed { message: String },
}

/// An export under way. How long it takes is not known, so show that something is happening rather
/// than how much is left.
#[derive(Clone, Debug)]
pub struct Exporting {
    pub kind: ExportKind,
    pub since: Instant,
    /// Which track, when each gets a file.
    pub track: Option<TrackNow>,
    /// The player has cancelled it, and it is clearing up.
    pub stopping: bool,
}

pub struct Studio {
    ctx: egui::Context,
    session: Session,
    catalog: Catalog,
    status: EngineStatus,
    // The hosts come before the bridge and the waker they use, so they are dropped first.
    audio_host: Option<AudioHost>,
    midi_host: Option<MidiHost>,
    guitar: guitar::GuitarDesk,
    bridge: UiEnd,
    clip: clip::Recorder,
    /// Lent to live sessions: the network's own way to the engine.
    guest_line: GuestLine,
    audio: AudioState,
    stream: Option<StreamInfo>,
    /// As last heard from the sound device.
    can_be_fast: bool,
    presence: Presence,
    midi: MidiState,
    touches: Vec<u32>,
    /// Since when on-screen notes sound although nothing is being touched.
    untouched_since: Option<Instant>,
    notices: VecDeque<String>,
    /// The session's notice when it was last looked at, so that each is shown once.
    session_notice: Option<String>,
    disk: Disk,
    ai: Ai,
    agents: Agents,
    phrase: phrase::Phrase,
    tuner: tuner::TunerDesk,
    shelf: instruments::Shelf,
    jam: jam::Jam,
    trial: held_back::Trial,
    songs_opened: u32,
    _wake: WakeThread,
}

/// Decides whether to hold on to the sound device for fast response. Other programs are silent
/// meanwhile, so it is only held while somebody is here to play.
struct Presence {
    here: bool,
    /// Since when the window has been in the background without a sound.
    away_since: Option<Instant>,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            here: true,
            away_since: None,
        }
    }
}

impl Presence {
    const PATIENCE: Duration = Duration::from_secs(15);

    /// Whether to hold the device, and when to ask again at the latest. A song that is playing
    /// keeps it, but only coming back to the window takes it again: another program may be in use.
    fn update(
        &mut self,
        now: Instant,
        minimized: bool,
        focused: bool,
        sounding: bool,
    ) -> (bool, Option<Duration>) {
        if minimized || focused {
            self.here = !minimized;
            self.away_since = None;
        } else if sounding || !self.here {
            self.away_since = None;
        } else {
            let since = *self.away_since.get_or_insert(now);
            let left = (since + Self::PATIENCE).saturating_duration_since(now);
            if !left.is_zero() {
                return (true, Some(left));
            }
            self.here = false;
        }
        (self.here, None)
    }
}

/// The open song's file and everything else that is kept on disk.
struct Disk {
    places: Places,
    clerk: Clerk,
    song: SongFile,
    /// The revision that is safely in the song's file, or that a new song started with.
    clean: Option<u32>,
    /// How many times the song is being saved right now.
    saving: u32,
    /// What the clerk answered when the window was closed already, for the next start.
    unsaid: Vec<String>,
    /// The revision of this song when another one was asked for. The player may lose that much and no more.
    given_up: Option<u32>,
    /// A song that was read, but this one had changed by then. See [`Studio::take_late_song`].
    late_song: Option<PathBuf>,
    recent: Vec<RecentSong>,
    settings: Settings,
    /// As last written.
    settings_on_disk: Settings,
    /// False when settings could not be read or moved aside at startup, preventing overwrites.
    settings_writable: bool,
    /// False while the recovery file still holds a last song that did not open and could not be set aside.
    recovery_writable: bool,
    /// Avoid repeating encode-failure notices on every autosave tick.
    settings_encode_warned: bool,
    recovery_encode_warned: bool,
    /// Guitar set-up, mappings and own sounds as last copied into `settings`.
    input: InputConfig,
    mappings: Vec<Mapping>,
    my_sounds: Vec<Patch>,
    autosave: Autosave,
    /// The template for dialogs, tied to the main window.
    dialog: rfd::FileDialog,
    dialog_open: bool,
    exporting: Option<Exporting>,
    exported: Option<PathBuf>,
    /// What there is to say about it besides its name.
    about_exported: Option<String>,
}

/// Decides when to write the recovery file: shortly after the last change, but during a long run of
/// changes now and then as well.
#[derive(Default)]
struct Autosave {
    revision: Option<u32>,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Autosave {
    const QUIET: Duration = Duration::from_millis(1500);
    const LONGEST: Duration = Duration::from_secs(10);

    /// Something changed that the recovery file should know.
    fn touch(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    fn saw(&mut self, revision: u32, now: Instant) {
        if self
            .revision
            .replace(revision)
            .is_some_and(|r| r != revision)
        {
            self.touch(now);
        }
    }

    /// True when it is time to write; false starts nothing. The second value is when to ask again.
    fn due(&mut self, now: Instant) -> (bool, Option<Duration>) {
        let (Some(first), Some(last)) = (self.first, self.last) else {
            return (false, None);
        };
        let wait = (last + Self::QUIET)
            .min(first + Self::LONGEST)
            .saturating_duration_since(now);
        if wait.is_zero() {
            (self.first, self.last) = (None, None);
            (true, None)
        } else {
            (false, Some(wait))
        }
    }
}

impl rh_ai::roadie::Workstation for Studio {
    fn session(&self) -> &Session {
        &self.session
    }

    fn dispatch(&mut self, action: Action) {
        Studio::dispatch(self, action);
    }
}

impl Studio {
    /// Open the sound device and the guitar, and restore the last song.
    pub fn new(ctx: egui::Context) -> Self {
        Self::with_places(ctx, Places::standard())
    }

    /// Like [`Studio::new`] with songs and settings kept elsewhere.
    pub fn with_places(ctx: egui::Context, places: Places) -> Self {
        let (mut studio, end, midi) = Self::assemble(ctx, places);
        let waker = studio._wake.waker();
        let fast = studio.disk.settings.fast_response;
        match AudioHost::start_with(end, waker.clone(), fast) {
            Ok(host) => studio.audio_host = Some(host),
            Err(message) => studio.audio = AudioState::Failed { message },
        }
        let wanted = studio.disk.settings.midi_port.clone();
        studio.midi_host = Some(MidiHost::start(midi, wanted, waker));
        studio.guitar.use_hardware(Way::SYSTEM);
        studio.open_agent_link();
        studio
    }

    /// Without any hardware. The caller renders through the returned [`AudioEnd`] and must
    /// [`Studio::attach`] an engine first.
    pub fn detached(ctx: egui::Context, places: Places) -> (Self, AudioEnd) {
        let (studio, end, _) = Self::assemble(ctx, places);
        (studio, end)
    }

    fn assemble(
        ctx: egui::Context,
        places: Places,
    ) -> (Self, AudioEnd, rtrb::Producer<bridge::MidiPacket>) {
        let repaint = ctx.clone();
        // A request without any delay would draw two frames.
        let wake = WakeThread::start(move || repaint.request_repaint_after_secs(0.001));
        let Ends {
            ui: bridge,
            audio: end,
            midi,
            guests: guest_line,
            input,
        } = bridge::bridge(wake.waker());
        let mut disk = Disk::new(places, wake.waker());
        disk.settings.workspace = disk.settings.workspace.checked();
        let agents = Agents::new(wake.waker());
        let mut studio = Self {
            ctx,
            session: Session::new(),
            catalog: rh_session::catalog(),
            status: EngineStatus::default(),
            audio_host: None,
            midi_host: None,
            guitar: guitar::GuitarDesk::new(input),
            bridge,
            clip: Default::default(),
            guest_line,
            audio: AudioState::Starting,
            stream: None,
            can_be_fast: false,
            presence: Presence::default(),
            midi: MidiState::default(),
            touches: Vec::new(),
            untouched_since: None,
            notices: VecDeque::new(),
            session_notice: None,
            disk,
            ai: Ai::default(),
            agents,
            phrase: Default::default(),
            tuner: Default::default(),
            shelf: Default::default(),
            jam: Default::default(),
            trial: Default::default(),
            songs_opened: 0,
            _wake: wake,
        };
        studio.restore();
        (studio, end, midi)
    }

    /// Dialogs opened from now on belong to this window.
    pub fn set_window(&mut self, window: &(impl HasWindowHandle + HasDisplayHandle)) {
        self.disk.dialog = rfd::FileDialog::new().set_parent(window);
    }

    // ------------------------------------------------------------ every frame

    /// Call once per frame, before drawing.
    pub fn tick(&mut self) {
        self.hear_from_audio();
        self.poll_clip();
        if let Some(state) = self.midi_host.as_mut().and_then(MidiHost::changed) {
            self.midi = state;
        }
        while let Some(reply) = self.disk.clerk.next_reply() {
            self.hear_from_clerk(reply);
        }
        self.hear_from_ai();
        self.hear_from_agents();
        self.hear_from_jam();
        self.carry_on_phrase();
        self.tune();
        self.look_after_guitar();
        self.look_after_instruments();
        self.hold_device();
        self.keep_safe();
        self.outlast_the_song();
        if let Some(notice) = KeyRing::take_notice() {
            self.notify(notice);
        }
        if !self.bridge.flush() {
            // The audio thread takes some more every few milliseconds.
            self.ctx.request_repaint_after(Duration::from_millis(4));
        }
        if is_moving(&self.status) {
            theme::keep_moving(&self.ctx);
        }
    }

    /// Do what the user asked.
    pub fn dispatch(&mut self, action: Action) {
        let replaces_song = matches!(
            action,
            Action::NewProject { .. } | Action::LoadProject { .. }
        );
        let before = self.session.view().revision;
        self.carry_out(rh_jam::HOST, action);
        // A dispatch clears the previous notice, so whatever is there now is new.
        self.session_notice = None;
        self.pick_up_notice();
        // The core may refuse: a damaged song, or any other song during a recording.
        if replaces_song && self.session.view().revision != before {
            self.songs_opened = self.songs_opened.wrapping_add(1);
            self.disk.song = SongFile::default();
            self.disk.clean = Some(self.session.view().revision);
        }
        self.ctx.request_repaint();
    }

    /// An action that is a step of its own for Undo, whatever was being dragged before or comes after.
    fn one_step(&mut self, action: Action) {
        self.dispatch(Action::EndGesture);
        self.dispatch(action);
        self.dispatch(Action::EndGesture);
    }

    pub fn view(&self) -> &SessionView {
        self.session.view()
    }

    pub fn status(&self) -> &EngineStatus {
        &self.status
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// The next message for the user, already in plain words. Each is returned once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notices.pop_front()
    }

    pub(crate) fn notify(&mut self, notice: impl Into<String>) {
        self.notices.push_back(notice.into());
        self.ctx.request_repaint();
    }

    fn pick_up_notice(&mut self) {
        let notice = &self.session.view().notice;
        if *notice != self.session_notice {
            self.session_notice = notice.clone();
            if let Some(text) = notice.clone() {
                self.notify(text);
            }
        }
    }

    // ------------------------------------------------------------ sound

    pub(crate) fn isolate_practice(&mut self, active: bool) {
        self.bridge
            .practice
            .isolated
            .store(active, std::sync::atomic::Ordering::Release);
        if active {
            // An already-held pedal or string can no longer send its release to the engine.
            self.bridge.send([EngineCmd::Panic, EngineCmd::StopGroove]);
        }
    }

    pub(crate) fn practice_dialog(&self) -> rfd::FileDialog {
        self.disk.dialog.clone()
    }

    pub(crate) fn practice_rate(&self) -> Option<u32> {
        if matches!(self.audio, AudioState::Failed { .. }) {
            return None;
        }
        self.bridge.engine().map(|engine| engine.sample_rate as u32)
    }

    pub(crate) fn practice_player(&mut self) -> &mut crate::host::practice::Player {
        &mut self.bridge.practice
    }

    pub(crate) fn practice_ear(&self, input: Option<String>) -> crate::host::ear::Ear {
        crate::host::ear::Ear::open(input, self._wake.waker())
    }

    pub(crate) fn practice_edits(&self, id: &str) -> Option<&crate::files::Corrections> {
        self.disk.settings.corrections.iter().find(|c| c.id == id)
    }

    pub(crate) fn save_practice_edits(
        &mut self,
        id: &str,
        edits: Option<crate::files::Corrections>,
    ) {
        let saved = &mut self.disk.settings.corrections;
        saved.retain(|c| c.id != id);
        if let Some(edits) = edits {
            saved.insert(0, edits);
        }
        saved.truncate(16);
    }

    pub(crate) fn practice_best(&mut self, id: &str, accuracy: u8, streak: u32) -> (u8, u32) {
        let scores = &mut self.disk.settings.practice;
        let previous = scores
            .iter()
            .find(|s| s.0 == id)
            .map(|s| (s.1.min(100), s.2))
            .unwrap_or_default();
        scores.retain(|s| s.0 != id);
        scores.insert(
            0,
            (
                id.to_owned(),
                previous.0.max(accuracy),
                previous.1.max(streak),
            ),
        );
        scores.truncate(256);
        previous
    }

    pub fn audio(&self) -> &AudioState {
        &self.audio
    }

    /// Technical details of the running stream.
    pub fn stream(&self) -> Option<&StreamInfo> {
        self.stream.as_ref()
    }

    /// Look for a sound device again.
    pub fn retry_audio(&mut self) {
        if let Some(host) = &self.audio_host {
            self.audio = AudioState::Starting;
            host.retry();
        }
    }

    /// Whether fast response is switched on. It is remembered, and off at first.
    ///
    /// On Windows it shortens the delay by having the sound device to ourselves, so other programs are silent
    /// meanwhile; see [`Studio::fast_response_silences_others`]. The device is shared again while the window is
    /// minimised, or silent in the background for a while. Elsewhere it takes nothing from anybody and stays on.
    /// [`StreamInfo::exclusive`] tells whether it is in effect right now.
    pub fn fast_response(&self) -> bool {
        self.disk.settings.fast_response
    }

    /// Switch fast response on or off. The song carries on, after a gap of a moment. When the
    /// device refuses, or turns out to be no faster, it goes off again and a notice says why.
    pub fn set_fast_response(&mut self, on: bool) {
        self.disk.settings.fast_response = on;
        self.presence = Presence::default();
        self.hold_device();
        self.ctx.request_repaint();
    }

    /// Whether the current device could do fast response at all. When false, show the switch as
    /// unavailable.
    pub fn fast_response_available(&self) -> bool {
        self.can_be_fast
    }

    /// Whether other programs make no sound while fast response is in effect, as on Windows. Say so next to the
    /// switch then, and only then.
    pub fn fast_response_silences_others(&self) -> bool {
        FAST_SILENCES_OTHERS
    }

    fn hold_device(&mut self) {
        let Some(host) = &self.audio_host else {
            return;
        };
        if !self.disk.settings.fast_response || !FAST_SILENCES_OTHERS {
            return host.set_fast(self.disk.settings.fast_response);
        }
        // These two are kept up to date even while the window is hidden.
        let (minimized, focused) = self.ctx.input(|i| {
            let v = i.viewport();
            (v.minimized.unwrap_or(false), v.focused.unwrap_or(true))
        });
        let sounding = is_moving(&self.status);
        let (here, again) = self
            .presence
            .update(Instant::now(), minimized, focused, sounding);
        host.set_fast(here);
        if let Some(wait) = again {
            self.ctx.request_repaint_after(wait);
        }
    }

    /// Bring a new engine up to date and use it from now on.
    pub fn attach(&mut self, engine: EngineId) {
        self.bridge.attach(engine);
        self.touches.clear();
        self.phrase.forget();
        self.bridge.send(self.session.full_sync());
    }

    fn hear_from_audio(&mut self) {
        while let Some(report) = self.audio_host.as_mut().and_then(AudioHost::next_report) {
            match report {
                Report::NewEngine(id) => self.attach(id),
                Report::Opened(info) => {
                    self.audio = AudioState::Running {
                        device: info.device.clone(),
                        latency_ms: 0.0,
                        underruns: 0,
                    };
                    self.can_be_fast = info.can_be_exclusive;
                    self.stream = Some(info);
                }
                Report::Failed { message } => {
                    self.audio = AudioState::Failed { message };
                    self.stream = None;
                }
                Report::EngineRestarted => {
                    self.notify("The sound engine hit a problem and was restarted.")
                }
                Report::FastRefused(refusal) => {
                    self.notify(refusal.explain());
                    // Another device may still be able to, so then the wish stands.
                    if refusal != Refusal::Unsupported {
                        self.disk.settings.fast_response = false;
                    }
                }
            }
        }
        if let (
            Some(host),
            AudioState::Running {
                latency_ms,
                underruns,
                ..
            },
        ) = (&self.audio_host, &mut self.audio)
        {
            (*latency_ms, *underruns) = (host.latency_ms(), host.underruns());
        }
        self.bridge.free_garbage();
        self.bridge.practice.collect();
        while let Some(event) = self.bridge.next_event() {
            self.tell_guests_event(&event);
            let cmds = self.session.on_event(event);
            if !cmds.is_empty() {
                self.tell_guests(jam::cause_of(&event), &cmds);
            }
            self.bridge.send(cmds);
        }
        if let Some(sight) = self.bridge.latest_status() {
            self.session.on_status(&sight.status);
            self.status = sight.status;
            self.song_is_made_up_to(sight);
        }
        self.pick_up_notice();
    }

    // ------------------------------------------------------------ playing on the screen

    /// Start a note under a finger. `id` comes from `ui::touch::Finger`; `string` is 1 to 6, or 0
    /// for a keyboard.
    pub fn touch_on(&mut self, id: u32, key: u8, vel: u8, string: u8) {
        self.touches.push(id);
        self.bridge.send([EngineCmd::TouchOn {
            id,
            key,
            vel,
            string,
        }]);
    }

    pub fn touch_bend(&mut self, id: u32, semis: f32) {
        if self.touches.contains(&id) {
            self.bridge.send([EngineCmd::TouchBend { id, semis }]);
        }
    }

    pub fn touch_off(&mut self, id: u32) {
        if let Some(i) = self.touches.iter().position(|t| *t == id) {
            self.touches.swap_remove(i);
            self.bridge.send([EngineCmd::TouchOff { id }]);
        }
    }

    /// A safety net against hanging notes, called once per frame. When no finger, mouse button or
    /// key has been down for [`LOST_AFTER`], every on-screen note ends, whatever a view forgot to do
    /// before it disappeared. Short notes on a timer, such as previews, are not affected.
    pub fn release_lost_touches(&mut self, now: Instant) {
        let idle = self
            .ctx
            .input(|i| !i.any_touches() && !i.pointer.any_down() && i.keys_down.is_empty());
        if self.touches.is_empty() || !idle {
            self.untouched_since = None;
        } else if now - *self.untouched_since.get_or_insert(now) >= LOST_AFTER {
            for id in std::mem::take(&mut self.touches) {
                self.bridge.send([EngineCmd::TouchOff { id }]);
            }
        }
    }

    // ------------------------------------------------------------ guitar

    pub fn link(&self) -> &GuitarLink {
        &self.midi.link
    }

    /// Every MIDI input, as the system names them.
    pub fn ports(&self) -> &[String] {
        &self.midi.ports
    }

    /// The port the user picked, or `None` while the choice is automatic.
    pub fn chosen_port(&self) -> Option<&str> {
        self.disk.settings.midi_port.as_deref()
    }

    /// Use this port from now on; `None` goes back to choosing automatically.
    pub fn choose_port(&mut self, port: Option<String>) {
        self.disk.settings.midi_port = port.clone();
        if let Some(host) = &self.midi_host {
            host.choose_port(port);
        }
    }

    // ------------------------------------------------------------ songs

    /// During a recording no other song can take the place of this one, and then a notice says so. The core refuses
    /// as well, in the same words, but only when the other song is there. So ask this before anything else is asked.
    pub fn must_finish_recording(&mut self) -> bool {
        let is_recording = self.session.view().recording.is_some();
        if is_recording {
            self.notify(FINISH_RECORDING);
        }
        is_recording
    }

    /// Where the song is saved, if it has been.
    pub fn song_path(&self) -> Option<&Path> {
        self.disk.song.path.as_deref()
    }

    /// True when the song has changes that are not in its file. They are safe in the recovery file,
    /// but starting or opening another song discards them, so ask first.
    pub fn has_unsaved_changes(&self) -> bool {
        self.disk.clean != Some(self.session.view().revision)
    }

    /// Counts the songs that were opened or started. Whatever somebody remembers about the song by its ids means
    /// nothing once this has changed.
    pub fn songs_opened(&self) -> u32 {
        self.songs_opened
    }

    /// Start a new song.
    pub fn new_song(&mut self, template: Template) {
        self.dispatch(Action::NewProject { template });
    }

    /// Save to the song's file. A new song goes into the songs folder under its own name, without
    /// asking; after renaming a song its file is renamed too. When the file was changed by somebody else, for
    /// example on another computer with the same folder, the song gets a file of its own and a notice says so.
    pub fn save(&mut self) {
        self.save_to(None);
    }

    /// Ask for a name and place, then save there.
    pub fn save_as(&mut self) {
        if self.disk.dialog_free() {
            let stem = files::file_stem(&self.session.view().project.name);
            let folder = self.disk.song_folder();
            self.disk
                .clerk
                .ask_save(self.disk.dialog.clone(), &folder, &stem);
        }
    }

    /// Ask which song to open.
    pub fn open(&mut self) {
        if self.disk.dialog_free() {
            self.disk.given_up = Some(self.session.view().revision);
            let folder = self.disk.song_folder();
            self.disk.clerk.ask_open(self.disk.dialog.clone(), &folder);
        }
    }

    /// Open a song without asking, for example from [`Studio::recent_songs`].
    pub fn open_path(&mut self, path: &Path) {
        self.disk.given_up = Some(self.session.view().revision);
        self.disk.clerk.read_song(path.into());
    }

    /// The song that did not open because the player went on with this one while it was being read. Ask about the
    /// changes, and then for that song once more. Returned once.
    pub fn take_late_song(&mut self) -> Option<PathBuf> {
        self.disk.late_song.take()
    }

    /// Songs worth offering, latest first. Kept up to date after saving and opening; call
    /// [`Studio::refresh_recent_songs`] when showing the list.
    pub fn recent_songs(&self) -> &[RecentSong] {
        &self.disk.recent
    }

    pub fn refresh_recent_songs(&mut self) {
        self.disk
            .clerk
            .list_songs(&self.disk.places, &self.disk.settings);
    }

    /// Write a standard MIDI file into the songs folder, in the background.
    pub fn export_midi(&mut self) {
        self.export(ExportKind::Midi);
    }

    /// Render the song to a 24-bit WAV file in the songs folder, in the background.
    pub fn export_wav(&mut self) {
        self.export(ExportKind::Wav);
    }

    /// Render every track that can be heard to a WAV file of its own, all in a new folder in the songs folder,
    /// in the background.
    pub fn export_tracks(&mut self) {
        self.export(ExportKind::Tracks);
    }

    /// Give up the export of tracks. A notice says when it has cleared up.
    pub fn cancel_export(&mut self) {
        self.disk.clerk.stop_export();
        if let Some(exporting) = &mut self.disk.exporting {
            exporting.stopping = true;
        }
    }

    /// The export under way, if any.
    pub fn exporting(&self) -> Option<&Exporting> {
        self.disk.exporting.as_ref()
    }

    /// The file made by the latest export, or the folder with the tracks.
    pub fn exported_file(&self) -> Option<&Path> {
        self.disk.exported.as_deref()
    }

    /// How many tracks are in that folder, which were left out, and whether they had to be turned down.
    pub fn about_exported(&self) -> Option<&str> {
        self.disk.about_exported.as_deref()
    }

    /// Write own sounds to a file in the songs folder, to give to someone else; all of them when `ids` is
    /// empty. A notice says when it is done, and [`Studio::exported_file`] where it is.
    pub fn share_sounds(&mut self, ids: &[String]) {
        let mine = &self.session.view().my_sounds;
        let stem = match ids {
            [id] => mine.iter().find(|p| p.id == *id).map(|p| p.name.as_str()),
            _ => Some("My sounds"),
        };
        let Some(stem) = stem.filter(|_| !mine.is_empty()) else {
            return self.notify("There is no sound of your own to share yet.");
        };
        self.disk.clerk.write_sounds(
            self.disk.places.songs.clone(),
            files::file_stem(stem),
            self.session.sounds_json(ids),
        );
    }

    /// Ask for a file with sounds and add them to My sounds.
    pub fn import_sounds(&mut self) {
        if self.disk.dialog_free() {
            let folder = &self.disk.places.songs;
            self.disk.clerk.ask_sounds(self.disk.dialog.clone(), folder);
        }
    }

    /// Show a file in the system's file manager.
    pub fn show_in_folder(&mut self, path: &Path) {
        if system::show_in_folder(path).is_err() {
            self.notify(format!("The file is here: {}", path.display()));
        }
    }

    fn export(&mut self, kind: ExportKind) {
        if self.disk.exporting.is_some() {
            return self.notify("One export at a time. The current one is not finished yet.");
        }
        self.disk.exporting = Some(Exporting {
            kind,
            since: Instant::now(),
            track: None,
            stopping: false,
        });
        let stem = files::file_stem(&self.session.view().project.name);
        let (song, settings) = (self.session.to_json(), self.session.settings_json());
        let (folder, clerk) = (self.disk.places.songs.clone(), &mut self.disk.clerk);
        match kind {
            ExportKind::Midi => clerk.export_midi(song, settings, folder, stem),
            ExportKind::Wav => clerk.export_wav(song, settings, folder, stem),
            ExportKind::Tracks => clerk.export_tracks(song, settings, folder),
        }
    }

    /// The clerk knows best which file that is, because it has just been there. It tells once the song is safe.
    fn save_to(&mut self, chosen: Option<PathBuf>) {
        let view = self.session.view();
        self.disk.saving += 1;
        self.disk.clerk.save_song(Save {
            song: self.songs_opened,
            file: self.disk.song.clone(),
            chosen,
            folder: self.disk.places.songs.clone(),
            name: view.project.name.clone(),
            text: self.session.to_json(),
            revision: view.revision,
        });
    }

    /// Closing right after saving: the recovery file has to know what became of that. Otherwise the next start
    /// takes the song's own file for somebody else's. Nobody sees a notice any more, so what is news waits for the
    /// next start as well.
    fn finish_saving(&mut self) {
        while self.disk.saving > 0 {
            match self.disk.clerk.wait_for_reply() {
                Some(reply @ (Reply::Saved { .. } | Reply::NotSaved { .. })) => {
                    let news = match &reply {
                        Reply::Saved {
                            words,
                            is_news: true,
                            ..
                        }
                        | Reply::NotSaved { words, .. } => Some(words.clone()),
                        _ => None,
                    };
                    self.disk.unsaid.extend(news);
                    self.hear_from_clerk(reply);
                }
                // It is too late for everything else, such as another song.
                Some(_) => {}
                None => return,
            }
        }
    }

    fn hear_from_clerk(&mut self, reply: Reply) {
        match reply {
            Reply::Opened { path, text, seen } => {
                self.disk.dialog_open = false;
                let view = self.session.view();
                // During a recording the core refuses, and says why.
                let may_go = view.recording.is_some()
                    || self.disk.given_up == Some(view.revision)
                    || !self.has_unsaved_changes();
                if may_go {
                    self.load(path, text, seen);
                } else {
                    self.disk.late_song = Some(path);
                    self.ctx.request_repaint();
                }
            }
            Reply::SaveTo(path) => {
                self.disk.dialog_open = false;
                let title = files::song_title(&path);
                if title != files::file_stem(&self.session.view().project.name) {
                    self.dispatch(Action::RenameProject { name: title });
                    self.dispatch(Action::EndGesture);
                }
                self.save_to(Some(path));
            }
            Reply::Cancelled => self.disk.dialog_open = false,
            Reply::Saved {
                song,
                file,
                revision,
                words,
                ..
            } => {
                self.disk.saving -= 1;
                self.notify(words);
                if let Some(path) = &file.path {
                    self.disk.settings.remember_song(path, &self.disk.places);
                }
                // Another one may be open by now.
                if song == self.songs_opened {
                    self.disk.song = file;
                    self.disk.clean = Some(revision);
                    self.disk.autosave.touch(Instant::now());
                }
                self.refresh_recent_songs();
            }
            Reply::NotSaved { song, file, words } => {
                self.disk.saving -= 1;
                self.notify(words);
                if song == self.songs_opened {
                    if file.path.is_none() {
                        self.disk.clean = None;
                    }
                    self.disk.song = file;
                    self.disk.autosave.touch(Instant::now());
                }
            }
            Reply::Exporting(track) => {
                if let Some(exporting) = &mut self.disk.exporting {
                    exporting.track = Some(track);
                }
            }
            Reply::ExportStopped(message) => {
                self.disk.exporting = None;
                self.notify(message);
            }
            Reply::Exported { path, about } => {
                self.disk.exporting = None;
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let more = about
                    .as_ref()
                    .map_or(String::new(), |about| format!(" {about}"));
                self.notify(format!("Exported \"{name}\" to your Roadie folder.{more}"));
                self.disk.exported = Some(path);
                self.disk.about_exported = about;
            }
            Reply::SoundsWritten(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.notify(format!("Saved \"{name}\" in your Roadie folder."));
                self.disk.exported = Some(path);
                self.disk.about_exported = None;
            }
            Reply::Sounds(json) => {
                self.disk.dialog_open = false;
                self.dispatch(Action::ImportSounds { json });
            }
            Reply::ExportFailed(message) => {
                self.disk.exporting = None;
                self.disk.dialog_open = false;
                self.notify(message);
            }
            Reply::Failed(message) => {
                self.disk.dialog_open = false;
                self.notify(message);
            }
            Reply::Recent(songs) => self.disk.recent = songs,
        }
    }

    fn load(&mut self, path: PathBuf, text: String, seen: Seen) {
        let before = self.session.view().revision;
        let notices = self.notices.len();
        self.dispatch(Action::LoadProject { json: text });
        let view = self.session.view();
        if view.revision == before {
            if self.notices.len() == notices {
                self.notify(format!(
                    "\"{}\" is not a Roadie song.",
                    files::song_title(&path)
                ));
            }
            return;
        }
        self.disk.settings.remember_song(&path, &self.disk.places);
        self.disk.clean = Some(view.revision);
        self.disk.song = SongFile {
            name: view.project.name.clone(),
            path: Some(path),
            seen: Some(seen),
        };
        self.refresh_recent_songs();
    }

    // ------------------------------------------------------------ settings and recovery

    /// Whether the record button waits for the first note instead of counting in. Remembered.
    pub fn record_on_first_note(&self) -> bool {
        self.disk.settings.record_on_first_note
    }

    pub fn set_record_on_first_note(&mut self, on: bool) {
        self.disk.settings.record_on_first_note = on;
    }

    pub(crate) fn workspace(&self) -> files::Workspace {
        self.disk.settings.workspace
    }

    pub(crate) fn place_workspace(&mut self, layout: files::Workspace) {
        self.disk.settings.workspace = layout.checked();
        self.ctx.request_repaint();
    }

    /// Whether the open song comes back after closing without being saved. Not so while the last song is in the way.
    pub fn keeps_unsaved_song(&self) -> bool {
        self.disk.recovery_writable
    }

    /// Settings kept by the window rather than the session.
    pub fn window_size(&self) -> Option<[f32; 2]> {
        self.disk.settings.window
    }

    pub fn remember_window_size(&mut self, size: [f32; 2]) {
        self.disk.settings.window = Some(size);
    }

    /// Bring back settings and the last song. The engine learns about them with its full sync.
    fn restore(&mut self) {
        if !self.disk.settings_writable {
            self.notify(
                "Your settings could not be read, so changes to settings will not be saved during this session.",
            );
        } else if !self.disk.settings.session.is_empty() {
            let raw = self.disk.settings.session.clone();
            if Session::settings_readable(&raw) {
                self.session.load_settings(&raw);
            } else if let Some(kept) =
                files::keep_damaged_settings(&self.disk.places, raw.as_bytes())
            {
                self.notify(format!(
                    "Your settings could not be read. What is left of them is here: {}",
                    kept.display()
                ));
            } else {
                // Refuse to overwrite settings if the damaged inner text could not be backed up.
                self.disk.settings_writable = false;
                self.notify(
                    "Your settings could not be read and could not be backed up, so changes will not be saved.",
                );
            }
        }
        self.disk.clean = Some(self.session.view().revision);
        self.look_for_held_back();
        if self.disk.places.recovery.exists() {
            self.begin_trial(false);
        }
        let said = self.notices.len();
        let recovered = match Recovery::load(&self.disk.places) {
            Ok(None) => true,
            Ok(Some(recovery)) => self.recover(recovery),
            Err(_) => false,
        };
        if !recovered {
            self.end_trial();
            // Why it did not open comes last, because that notice is not hurried by another one. Only the advice to
            // save matters more.
            let mut why = self.notices.split_off(said);
            if self.set_last_song_aside() {
                if !self.disk.recovery_writable {
                    why.append(&mut self.notices.split_off(said));
                }
                self.notices.append(&mut why);
            }
        }
        let view = self.session.view();
        (self.disk.input, self.disk.mappings) = (view.input, view.mappings.clone());
        self.disk.my_sounds = view.my_sounds.clone();
        self.refresh_recent_songs();
    }

    /// The last song did not open. Put it where the next recovery file does not replace it, and say where. False if
    /// it is damaged, which is then all there is to say about it.
    fn set_last_song_aside(&mut self) -> bool {
        let was_writable = std::mem::replace(&mut self.disk.recovery_writable, true);
        match Recovery::set_aside(&self.disk.places) {
            Ok(SetAside::Song(kept)) => {
                if let Some(kept) = kept {
                    self.disk.settings.remember_song(&kept, &self.disk.places);
                    self.say_where(&kept);
                }
                true
            }
            Ok(SetAside::Damaged(kept)) => {
                self.notify(format!(
                    "The last song could not be brought back. What is left of it is here: {}",
                    kept.display()
                ));
                false
            }
            Err(_) => {
                self.disk.recovery_writable = false;
                if was_writable {
                    self.notify(
                        "The last song could not be opened or moved, so changes are not kept by themselves for now. Save your song to be safe.",
                    );
                }
                true
            }
        }
    }

    fn recover(&mut self, recovery: Recovery) -> bool {
        let Recovery {
            path,
            unsaved,
            seen,
            unsaid,
            song,
        } = recovery;
        let own = Seen::of(song.as_bytes());
        let before = self.session.view().revision;
        self.dispatch(Action::LoadProject { json: song });
        if self.session.view().revision == before {
            return false;
        }
        unsaid.into_iter().for_each(|words| self.notify(words));
        let is_safe = match path {
            Some(path) => self.tie_to_file(path, seen, own, unsaved),
            None => !unsaved,
        };
        self.disk.clean = is_safe.then_some(self.session.view().revision);
        true
    }

    /// Give the song that was just restored its file back, if that still holds what the app last saw there. The
    /// songs folder may have brought another version from another computer. Then the song goes on without a file,
    /// so that both are kept, and a notice says so. Returns whether the song is safe in its file.
    ///
    /// `seen` comes from the recovery file, and `own` is the song in there.
    fn tie_to_file(&mut self, path: PathBuf, seen: Option<Seen>, own: Seen, unsaved: bool) -> bool {
        let title = files::song_title(&path);
        let (seen, is_safe) = match Look::at(&path) {
            Look::Holds(_, now) if now == own => (Some(now), true),
            Look::Holds(_, now) if seen == Some(now) => (Some(now), !unsaved),
            // From a version that did not write down what it saw. A song that was only opened is written in
            // other words in its file, and with unsaved changes there is nothing to compare with.
            Look::Holds(text, now) if seen.is_none() && (unsaved || self.is_open_song(&text)) => {
                (Some(now), !unsaved)
            }
            // Saving looks again. Until then this may be the only place that has the song.
            Look::Unknown => (seen.or((!unsaved).then_some(own)), false),
            Look::Gone => {
                self.notify(format!(
                    "The file of \"{title}\" is no longer there. The version you see is not saved yet."
                ));
                return false;
            }
            Look::Holds(..) | Look::TooLarge => {
                self.disk.settings.remember_song(&path, &self.disk.places);
                self.notify(format!(
                    "The file of \"{title}\" has changed in the meantime. The version you see is not saved yet. \
                     You can open the other one under Songs."
                ));
                return false;
            }
        };
        self.disk.song = SongFile {
            path: Some(path),
            name: self.session.view().project.name.clone(),
            seen,
        };
        is_safe
    }

    /// Whether this text is the song that is open, however it is written.
    fn is_open_song(&self, text: &[u8]) -> bool {
        let read = std::str::from_utf8(text).map(rh_session::read_project);
        matches!(read, Ok(Ok((song, _))) if song == self.session.view().project)
    }

    /// End a recording and wait for its last notes, but not for long: the program is closing.
    fn finish_take(&mut self) {
        if self.session.view().recording.is_none() {
            return;
        }
        self.dispatch(Action::PlayStop);
        let start = Instant::now();
        while self.session.view().recording.is_some() && start.elapsed() < FAREWELL {
            std::thread::sleep(Duration::from_millis(5));
            self.hear_from_audio();
            self.bridge.flush();
        }
    }

    /// Write the recovery file and the settings when they are due.
    fn keep_safe(&mut self) {
        let now = Instant::now();
        self.disk.autosave.saw(self.session.view().revision, now);
        self.note_settings();
        if self.disk.settings != self.disk.settings_on_disk && self.disk.autosave.last.is_none() {
            self.disk.autosave.touch(now);
        }
        match self.disk.autosave.due(now) {
            (true, _) => self.write_everything(),
            (false, Some(wait)) => self.ctx.request_repaint_after(wait),
            (false, None) => {}
        }
    }

    fn note_settings(&mut self) {
        let view = self.session.view();
        if view.input != self.disk.input
            || view.mappings != self.disk.mappings
            || view.my_sounds != self.disk.my_sounds
        {
            (self.disk.input, self.disk.mappings) = (view.input, view.mappings.clone());
            self.disk.my_sounds = view.my_sounds.clone();
            self.disk.settings.session = self.session.settings_json();
        }
    }

    fn write_everything(&mut self) {
        if !self.disk.recovery_writable {
            // Another program may have let go of it by now.
            self.set_last_song_aside();
        }
        if self.disk.recovery_writable {
            self.write_recovery();
        }
        if self.disk.settings_writable && self.disk.settings != self.disk.settings_on_disk {
            if let Some(bytes) = self.disk.settings.to_bytes() {
                self.disk.settings_encode_warned = false;
                self.disk.clerk.keep(&self.disk.places.settings, bytes);
                self.disk.settings_on_disk = self.disk.settings.clone();
            } else if !self.disk.settings_encode_warned {
                self.disk.settings_encode_warned = true;
                self.notify("Could not prepare your settings for saving.");
            }
        }
    }

    fn write_recovery(&mut self) {
        let recovery = Recovery {
            path: self.disk.song.path.clone().filter(|p| p.to_str().is_some()),
            unsaved: self.has_unsaved_changes(),
            seen: self.disk.song.seen,
            unsaid: self.disk.unsaid.clone(),
            song: self.session.to_json(),
        };
        if let Some(bytes) = recovery.to_bytes() {
            self.disk.recovery_encode_warned = false;
            self.disk.clerk.keep(&self.disk.places.recovery, bytes);
        } else if !self.disk.recovery_encode_warned {
            self.disk.recovery_encode_warned = true;
            self.notify("Could not prepare the recovery file for saving.");
        }
    }
}

impl Drop for Studio {
    /// Nothing gets lost by closing the window: a running take is kept, and the clerk finishes
    /// writing before the program ends.
    fn drop(&mut self) {
        self.finish_take();
        self.send_guests_home();
        self.finish_saving();
        self.note_settings();
        self.write_everything();
        // When it is a crash that ends it, the song may be the reason.
        if !std::thread::panicking() {
            self.end_trial();
        }
    }
}

impl Disk {
    fn new(places: Places, waker: crate::host::wake::Waker) -> Self {
        let (settings, settings_writable) = Settings::load_checked(&places);
        let clerk = Clerk::start(move || waker.wake());
        clerk.clear_up(&places.songs);
        Self {
            places,
            clerk,
            song: SongFile::default(),
            clean: None,
            saving: 0,
            unsaid: Vec::new(),
            given_up: None,
            late_song: None,
            recent: Vec::new(),
            settings_on_disk: settings.clone(),
            settings_writable,
            recovery_writable: true,
            settings_encode_warned: false,
            recovery_encode_warned: false,
            settings,
            input: InputConfig::default(),
            mappings: Vec::new(),
            my_sounds: Vec::new(),
            autosave: Autosave::default(),
            dialog: rfd::FileDialog::new(),
            dialog_open: false,
            exporting: None,
            exported: None,
            about_exported: None,
        }
    }

    /// True, once, when no dialog is open yet.
    fn dialog_free(&mut self) -> bool {
        !std::mem::replace(&mut self.dialog_open, true)
    }

    fn song_folder(&self) -> PathBuf {
        let folder = self
            .song
            .path
            .as_deref()
            .and_then(Path::parent)
            .filter(|f| f.is_dir());
        folder.unwrap_or(&self.places.songs).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::bridge::Rig;

    /// A studio with its own folder and an engine that runs whenever the test asks.
    pub(super) struct Bench {
        studio: Option<Studio>,
        end: Option<AudioEnd>,
        rig: Rig,
        pub(super) folder: PathBuf,
    }

    impl Bench {
        pub(super) fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("roadie-studio-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            let rig = Rig::new(EngineId {
                epoch: 1,
                sample_rate: 48_000.0,
            });
            let mut bench = Self {
                studio: None,
                end: None,
                rig,
                folder,
            };
            bench.restart();
            bench
        }

        /// Close the program properly and start it again.
        pub(super) fn restart(&mut self) {
            self.studio = None;
            let (mut studio, end) =
                Studio::detached(egui::Context::default(), Places::under(&self.folder));
            self.rig = Rig::new(self.rig.id);
            studio.attach(self.rig.id);
            (self.studio, self.end) = (Some(studio), Some(end));
        }

        pub(super) fn studio(&mut self) -> &mut Studio {
            self.studio.as_mut().unwrap()
        }

        /// Close the program properly and leave it closed.
        pub(super) fn close(&mut self) {
            self.studio = None;
        }

        pub(super) fn take_studio(&mut self) -> Studio {
            self.studio.take().unwrap()
        }

        pub(super) fn run(&mut self, blocks: usize) {
            for _ in 0..blocks {
                self.render(128);
                self.studio().tick();
            }
        }

        /// What the speakers would get, on the left. The interface notices nothing of it.
        pub(super) fn render(&mut self, frames: usize) -> Vec<f32> {
            let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
            let end = self.end.as_mut().unwrap();
            end.render(&mut self.rig, &mut l, &mut r);
            l
        }

        pub(super) fn until(&mut self, what: &str, done: impl Fn(&Studio) -> bool) {
            let start = Instant::now();
            while !done(self.studio()) {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "waited too long for {what}"
                );
                self.run(1);
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        /// What the player hears next. All tests share the one place for keys, so what it has to say can belong to
        /// another test that runs at the same time.
        fn hears(&mut self) -> String {
            loop {
                let notice = self.studio().take_notice().expect("a notice");
                if !notice.starts_with("This computer has no safe place for keys") {
                    return notice;
                }
            }
        }

        fn rename(&mut self, name: &str) {
            self.studio()
                .dispatch(Action::RenameProject { name: name.into() });
        }

        fn song(&self, title: &str) -> PathBuf {
            let songs = self.folder.join("songs");
            songs.join(format!("{title}.{}", files::SONG_EXTENSION))
        }

        fn text(&self, title: &str) -> String {
            std::fs::read_to_string(self.song(title)).unwrap()
        }

        fn songs(&self) -> Vec<String> {
            let files = std::fs::read_dir(self.folder.join("songs"))
                .into_iter()
                .flatten()
                .flatten();
            let mut names: Vec<String> = files
                .map(|f| f.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            self.studio = None;
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn unsaved_work_survives_a_restart() {
        let mut b = Bench::new("restart");
        assert!(
            !b.studio().has_unsaved_changes(),
            "a fresh start has nothing to lose"
        );
        b.rename("Rainy Sunday");
        b.studio().choose_port(Some("Jamstik MIDI 1".into()));
        b.studio().remember_window_size([1300.0, 800.0]);
        b.restart();
        assert_eq!(b.studio().view().project.name, "Rainy Sunday");
        assert!(b.studio().has_unsaved_changes());
        assert_eq!(b.studio().chosen_port(), Some("Jamstik MIDI 1"));
        assert_eq!(b.studio().window_size(), Some([1300.0, 800.0]));
        assert!(b.songs().is_empty(), "nothing is saved without being asked");
    }

    #[test]
    fn saving_uses_the_songs_name_and_follows_it() {
        let mut b = Bench::new("save");
        b.rename("First: idea");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs(), ["First idea.roadie.json"]);

        b.rename("Better idea");
        assert!(b.studio().has_unsaved_changes());
        b.studio().save();
        b.until("the second save", |s| !s.has_unsaved_changes());
        assert_eq!(
            b.songs(),
            ["Better idea.roadie.json"],
            "renamed, not duplicated"
        );

        b.restart();
        assert!(!b.studio().has_unsaved_changes());
        assert!(b
            .studio()
            .song_path()
            .is_some_and(|p| p.ends_with("Better idea.roadie.json")));
        b.until("the list of songs", |s| !s.recent_songs().is_empty());
        assert_eq!(b.studio().recent_songs()[0].title, "Better idea");
    }

    #[test]
    fn a_new_song_never_overwrites_the_last_one() {
        let mut b = Bench::new("new");
        b.rename("Same name");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        b.studio().new_song(Template::Empty);
        assert_eq!(b.studio().song_path(), None);
        assert!(!b.studio().has_unsaved_changes());
        b.rename("Same name");
        b.studio().save();
        b.until("the other save", |s| !s.has_unsaved_changes());
        assert_eq!(
            b.songs(),
            ["Same name 2.roadie.json", "Same name.roadie.json"]
        );
    }

    /// Save "Mine" and give the text back that is in its file now.
    fn save_mine(b: &mut Bench) -> String {
        b.rename("Mine");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        all_notices(b.studio());
        b.text("Mine")
    }

    /// What another computer brings into the songs folder under the same name.
    fn change_elsewhere(b: &Bench) -> String {
        let mut theirs = Session::new();
        theirs.dispatch(Action::RenameProject {
            name: "Theirs".into(),
        });
        std::fs::write(b.song("Mine"), theirs.to_json()).unwrap();
        theirs.to_json()
    }

    #[test]
    fn saving_keeps_a_version_that_came_from_elsewhere() {
        let mut b = Bench::new("elsewhere");
        save_mine(&mut b);
        let theirs = change_elsewhere(&b);
        // Twice in a row, before anybody knows where the first one went.
        for bpm in [91.0, 92.0] {
            b.studio().dispatch(Action::SetTempo { bpm });
            b.studio().save();
        }
        b.until("both", |s| !s.has_unsaved_changes());
        let both = ["Mine 2.roadie.json", "Mine.roadie.json"];
        assert_eq!(b.songs(), both);
        assert_eq!(b.text("Mine"), theirs);
        assert!(b.text("Mine 2").contains("\"tempo\":92"));
        let said = all_notices(b.studio());
        assert!(
            said[0].contains("\"Mine 2\"") && said[0].contains("Both versions are kept"),
            "{said:?}"
        );
        assert_eq!(said[1..], ["Saved \"Mine 2\"."]);
        let mine = b.song("Mine 2");
        assert_eq!(b.studio().song_path(), Some(&*mine));

        // From now on this is the song's file.
        b.studio().dispatch(Action::SetTempo { bpm: 93.0 });
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs(), both);
        b.restart();
        assert_eq!(all_notices(b.studio()), [""; 0]);
        assert_eq!(b.studio().song_path(), Some(&*mine));
        assert!(!b.studio().has_unsaved_changes());
    }

    #[test]
    fn a_renamed_song_does_not_take_a_version_from_elsewhere_with_it() {
        let mut b = Bench::new("elsewhere-renamed");
        save_mine(&mut b);
        let theirs = change_elsewhere(&b);
        b.rename("Better");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs(), ["Better.roadie.json", "Mine.roadie.json"]);
        assert_eq!(b.text("Mine"), theirs);
        let better = b.song("Better");
        assert_eq!(b.studio().song_path(), Some(&*better));
    }

    #[test]
    fn save_as_replaces_what_the_player_has_agreed_to_replace() {
        let mut b = Bench::new("elsewhere-chosen");
        save_mine(&mut b);
        change_elsewhere(&b);
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        let chosen = b.song("Mine");
        b.studio().hear_from_clerk(Reply::SaveTo(chosen));
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs(), ["Mine.roadie.json"]);
        assert!(b.text("Mine").contains("\"tempo\":91"));
        assert_eq!(all_notices(b.studio()), ["Saved \"Mine\"."]);
    }

    /// A place where nothing can be saved, as on a full disk: there is a file where its folder should be.
    fn blocked(b: &Bench) -> PathBuf {
        let in_the_way = b.folder.join("full");
        std::fs::write(&in_the_way, "").unwrap();
        in_the_way.join("Live.roadie.json")
    }

    /// With "Save as" the player wants to keep the version from before as well.
    #[test]
    fn a_failed_save_as_does_not_cost_the_version_from_before() {
        for next in ["save", "save at once", "restart and save"] {
            let mut b = Bench::new(&format!("save-as-fails-{next}"));
            let before = save_mine(&mut b);
            b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
            let chosen = blocked(&b);
            b.studio().hear_from_clerk(Reply::SaveTo(chosen));
            if next != "save at once" {
                b.until("a notice", |s| !s.notices.is_empty());
                let said = all_notices(b.studio());
                assert!(said[0].starts_with("Could not save \"Live"), "{said:?}");
                assert!(b.studio().has_unsaved_changes());
            }
            if next == "restart and save" {
                b.restart();
            }
            b.studio().save();
            b.until("the save", |s| !s.has_unsaved_changes());
            let both = ["Live.roadie.json", "Mine.roadie.json"];
            assert_eq!(b.songs(), both, "{next}");
            assert_eq!(b.text("Mine"), before, "{next}");
            assert!(b.text("Live").contains("\"tempo\":91"));
        }
    }

    /// Then there is no other version to keep, and the song needs no second file.
    #[test]
    fn a_failed_save_as_into_its_own_file_leaves_the_song_there() {
        let mut b = Bench::new("save-as-own-fails");
        save_mine(&mut b);
        let own = b.song("Mine");
        std::fs::remove_file(&own).unwrap();
        std::fs::create_dir(&own).unwrap();
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        b.studio().hear_from_clerk(Reply::SaveTo(own.clone()));
        b.until("a notice", |s| !s.notices.is_empty());
        assert!(all_notices(b.studio())[0].starts_with("Could not save"));
        std::fs::remove_dir(&own).unwrap();
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs(), ["Mine.roadie.json"]);
    }

    /// The window is gone before the clerk has answered. When that is news, the next start tells it, once.
    #[test]
    fn what_became_of_a_save_on_the_way_out_is_said_at_the_next_start() {
        let mut b = Bench::new("said-later");
        save_mine(&mut b);
        change_elsewhere(&b);
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        b.studio().save();
        b.restart();
        let mine = b.song("Mine 2");
        assert_eq!(b.studio().song_path(), Some(&*mine));
        let said = all_notices(b.studio());
        assert!(
            said.len() == 1 && said[0].contains("saved as \"Mine 2\""),
            "{said:?}"
        );
        b.restart();
        assert_eq!(all_notices(b.studio()), [""; 0]);

        let chosen = blocked(&b);
        b.studio().hear_from_clerk(Reply::SaveTo(chosen));
        b.restart();
        let said = all_notices(b.studio());
        assert!(
            said.len() == 1 && said[0].starts_with("Could not save \"Live"),
            "{said:?}"
        );
        assert!(b.studio().has_unsaved_changes());
    }

    /// The save is not done yet when the window closes, and the recovery file still has to be right.
    #[test]
    fn a_song_that_was_saved_on_the_way_out_is_still_in_its_file() {
        let mut b = Bench::new("save-and-close");
        save_mine(&mut b);
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        b.studio().save();
        b.restart();
        assert_eq!(all_notices(b.studio()), [""; 0]);
        assert!(!b.studio().has_unsaved_changes());
        let mine = b.song("Mine");
        assert_eq!(b.studio().song_path(), Some(&*mine));
        assert!(b.text("Mine").contains("\"tempo\":91"));
    }

    #[test]
    fn a_last_song_whose_file_was_changed_elsewhere_goes_on_without_it() {
        for unsaved in [false, true] {
            let mut b = Bench::new(&format!("elsewhere-at-start-{unsaved}"));
            save_mine(&mut b);
            if unsaved {
                b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
            }
            b.close();
            let theirs = change_elsewhere(&b);
            b.restart();
            assert_eq!(b.studio().view().project.name, "Mine");
            assert_eq!(b.studio().song_path(), None);
            assert!(b.studio().has_unsaved_changes(), "it is nowhere else");
            let said = all_notices(b.studio());
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].contains("\"Mine\" has changed in the meantime"));
            // The next start has nothing new to say.
            b.restart();
            assert_eq!(all_notices(b.studio()), [""; 0]);
            assert!(b.studio().has_unsaved_changes());
            b.studio().save();
            b.until("the save", |s| !s.has_unsaved_changes());
            assert_eq!(b.songs(), ["Mine 2.roadie.json", "Mine.roadie.json"]);
            assert_eq!(b.text("Mine"), theirs);
            // Theirs is in the list like any other song.
            let theirs = b.song("Mine");
            b.studio().open_path(&theirs);
            b.until("theirs", |s| s.view().project.name == "Theirs");
        }
    }

    /// Opening another song must not throw it away without a question.
    #[test]
    fn a_last_song_whose_file_is_gone_is_not_saved_any_more() {
        let mut b = Bench::new("gone-at-start");
        save_mine(&mut b);
        b.close();
        std::fs::remove_file(b.song("Mine")).unwrap();
        b.restart();
        assert_eq!(b.studio().song_path(), None);
        assert!(b.studio().has_unsaved_changes());
        let said = all_notices(b.studio());
        assert!(
            said.len() == 1 && said[0].contains("\"Mine\" is no longer there"),
            "{said:?}"
        );
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs(), ["Mine.roadie.json"]);
    }

    /// A stick, say, is not always there. The song must not end up in two places because of that.
    #[test]
    fn a_last_song_on_a_drive_that_is_away_goes_back_to_its_file() {
        let mut b = Bench::new("stick");
        b.rename("Mine");
        let (stick, away) = (b.folder.join("stick"), b.folder.join("stick away"));
        let file = stick.join("Mine.roadie.json");
        b.studio().hear_from_clerk(Reply::SaveTo(file.clone()));
        b.until("the save", |s| !s.has_unsaved_changes());
        all_notices(b.studio());
        b.close();
        std::fs::rename(&stick, &away).unwrap();
        b.restart();
        assert_eq!(b.studio().song_path(), Some(&*file));
        assert!(b.studio().has_unsaved_changes());
        b.studio().save();
        b.until("a notice", |s| !s.notices.is_empty());
        let said = all_notices(b.studio());
        assert!(
            said[0].contains("Its folder is not there right now"),
            "{said:?}"
        );
        assert!(!stick.exists(), "a folder there would hide under the stick");
        b.close();
        std::fs::rename(&away, &stick).unwrap();
        b.restart();
        assert!(!b.studio().has_unsaved_changes(), "it is all there");
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"tempo\":91"));
        assert_eq!(b.songs(), [""; 0]);
    }

    /// Another computer may have changed it, and then this version is nowhere else.
    #[cfg(unix)]
    #[test]
    fn a_last_song_whose_file_cannot_be_read_counts_as_unsaved() {
        let mut b = Bench::new("unreadable-at-start");
        let mine = save_mine(&mut b);
        b.close();
        let file = b.song("Mine");
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&file, &file).unwrap();
        b.restart();
        assert_eq!(b.studio().song_path(), Some(&*file));
        assert!(b.studio().has_unsaved_changes());
        // As soon as it can be read, everybody can see that it is in there.
        b.close();
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, mine).unwrap();
        b.restart();
        assert_eq!(b.studio().song_path(), Some(&*file));
        assert!(!b.studio().has_unsaved_changes());
    }

    /// A song's file as a drive that is asleep or a cloud service has it: a pipe that gives nothing away for a while.
    #[cfg(unix)]
    pub(super) fn make_slow(file: &Path) {
        let text = std::fs::read(file).unwrap();
        std::fs::remove_file(file).unwrap();
        let made = std::process::Command::new("mkfifo").arg(file).status();
        assert!(made.unwrap().success());
        let file = file.to_path_buf();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            let pipe = std::fs::OpenOptions::new().write(true).open(file);
            let _ = pipe.and_then(|mut pipe| std::io::Write::write_all(&mut pipe, &text));
        });
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_drive_does_not_hold_up_the_start() {
        let mut b = Bench::new("slow-start");
        save_mine(&mut b);
        b.close();
        let file = b.song("Mine");
        make_slow(&file);
        let since = Instant::now();
        b.restart();
        let took = since.elapsed();
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert_eq!(b.studio().view().project.name, "Mine");
        assert_eq!(b.studio().song_path(), Some(&*file));
        assert!(b.studio().has_unsaved_changes(), "nobody can tell yet");
    }

    /// It does not say what was in the song's file.
    #[test]
    fn a_recovery_file_from_before_is_compared_as_far_as_it_goes() {
        let mut b = Bench::new("before-seen");
        let places = Places::under(&b.folder);
        let mine = save_mine(&mut b);
        // Written by hand, or by a version that puts things in another order. It was only opened.
        let song: serde_json::Value = serde_json::from_str(&mine).unwrap();
        let in_other_words = serde_json::to_string_pretty(&song).unwrap();
        assert_ne!(in_other_words, mine);
        let theirs = change_elsewhere(&b);
        for (in_file, unsaved, is_ours) in [
            (&mine, false, true),
            (&in_other_words, false, true),
            (&theirs, false, false),
            (&theirs, true, true),
        ] {
            b.close();
            std::fs::write(b.song("Mine"), in_file).unwrap();
            let before = serde_json::json!({
                "path": b.song("Mine"), "unsaved": unsaved, "song": mine,
            });
            std::fs::write(&places.recovery, before.to_string()).unwrap();
            b.restart();
            let what = format!("{is_ours}, {in_file}");
            assert_eq!(b.studio().song_path().is_some(), is_ours, "{what}");
            let is_safe = is_ours && !unsaved;
            assert_eq!(b.studio().has_unsaved_changes(), !is_safe, "{what}");
            assert_eq!(all_notices(b.studio()).len(), usize::from(!is_ours));
        }
        // What was trusted at the start is guarded from then on.
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!((b.songs().len(), b.text("Mine")), (1, mine));
        change_elsewhere(&b);
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs().len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_song_whose_file_cannot_be_read_stays_unsaved_and_says_so() {
        let mut b = Bench::new("unreadable");
        let mine = save_mine(&mut b);
        let file = b.song("Mine");
        let unreadable = || {
            let _ = std::fs::remove_file(&file);
            std::os::unix::fs::symlink(&file, &file).unwrap();
        };
        unreadable();
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        b.studio().save();
        b.until("a notice", |s| !s.notices.is_empty());
        let said = all_notices(b.studio());
        assert!(said[0].starts_with("Could not read \"Mine"), "{said:?}");
        assert!(b.studio().has_unsaved_changes());
        // The next start cannot tell either, so it leaves the question to the next save.
        b.restart();
        assert_eq!(b.studio().song_path(), Some(&*file));
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, mine).unwrap();
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.songs(), ["Mine.roadie.json"]);
        assert!(b.text("Mine").contains("\"tempo\":91"));
    }

    #[test]
    fn a_file_that_is_no_song_changes_nothing_and_says_so() {
        let mut b = Bench::new("junk");
        b.rename("Keep me");
        let junk = b.folder.join("junk.roadie.json");
        files::write_atomic(&junk, b"{\"hello\": 1}").unwrap();
        while b.studio().take_notice().is_some() {}
        b.studio().open_path(&junk);
        b.until("a notice", |s| !s.notices.is_empty());
        assert_eq!(b.studio().view().project.name, "Keep me");
        assert_eq!(b.studio().song_path(), None);
        assert!(b.studio().take_notice().is_some());
        b.run(20);
        assert_eq!(b.studio().take_notice(), None, "said once");
    }

    #[test]
    fn own_sounds_survive_a_restart() {
        let mut b = Bench::new("own-sounds");
        let mut patch = b.studio().view().project.tracks[0].patch.clone();
        (patch.id, patch.name) = (String::new(), "My cellar".into());
        b.studio().dispatch(Action::SaveSound { patch });
        assert_eq!(b.studio().view().my_sounds.len(), 1);
        b.run(2);
        b.restart();
        assert_eq!(b.studio().view().my_sounds[0].name, "My cellar");
    }

    #[test]
    fn a_shared_sound_can_be_added_again() {
        let mut b = Bench::new("share");
        b.studio().share_sounds(&[]);
        assert!(b.studio().take_notice().is_some(), "nothing to share yet");
        let mut patch = b.studio().view().project.tracks[0].patch.clone();
        (patch.id, patch.name) = (String::new(), "My cellar".into());
        b.studio().dispatch(Action::SaveSound { patch });
        let id = b.studio().view().my_sounds[0].id.clone();
        b.studio().share_sounds(std::slice::from_ref(&id));
        b.until("the file", |s| s.exported_file().is_some());
        assert_eq!(b.songs(), ["My cellar.rhsound.json"]);
        let path = b.studio().exported_file().unwrap().to_path_buf();
        b.studio().dispatch(Action::DeleteSound { id });
        let json = std::fs::read_to_string(path).unwrap();
        b.studio().hear_from_clerk(Reply::Sounds(json));
        assert_eq!(b.studio().view().my_sounds[0].name, "My cellar");
    }

    #[test]
    fn exports_run_in_the_background_and_do_not_replace_each_other() {
        let mut b = Bench::new("export");
        b.studio().new_song(Template::SlowSoul);
        b.rename("Slow");
        for _ in 0..2 {
            b.studio().export_midi();
            assert!(b.studio().exporting().is_some());
            b.until("the MIDI export", |s| s.exporting().is_none());
        }
        assert_eq!(b.songs(), ["Slow 2.mid", "Slow.mid"]);
        let first = b.studio().exported_file().unwrap().to_path_buf();
        assert!(std::fs::read(first).unwrap().starts_with(b"MThd"));
    }

    #[test]
    fn an_empty_song_says_that_there_is_nothing_to_export() {
        let mut b = Bench::new("export-nothing");
        b.studio().new_song(Template::Empty);
        for export in [Studio::export_wav, Studio::export_tracks] {
            while b.studio().take_notice().is_some() {}
            export(b.studio());
            b.until("an answer", |s| s.exporting().is_none());
            let notice = b.studio().take_notice();
            assert_eq!(
                notice.as_deref(),
                Some("There is nothing in this song to export yet.")
            );
        }
        assert!(b.songs().is_empty(), "{:?}", b.songs());
        assert_eq!(b.studio().exported_file(), None);
    }

    #[test]
    fn separate_tracks_can_be_cancelled_and_then_made() {
        let mut b = Bench::new("export-tracks");
        b.studio().new_song(Template::SlowSoul);
        b.studio().export_tracks();
        b.until("the first track", |s| {
            s.exporting().is_some_and(|e| e.track.is_some())
        });
        let track = b.studio().exporting().unwrap().track.clone().unwrap();
        assert!(track.words.starts_with("Track 1 of "), "{}", track.words);
        while b.studio().take_notice().is_some() {}
        b.studio().export_wav();
        let notice = b.hears();
        assert!(notice.starts_with("One export at a time."), "{notice}");
        b.studio().cancel_export();
        b.until("the end", |s| s.exporting().is_none());
        let notice = b.hears();
        assert!(notice.contains("cancelled"), "{notice}");
        assert!(b.songs().is_empty(), "{:?}", b.songs());

        // Whoever closes the program does not wait for it, and nothing is left behind either.
        b.studio().export_tracks();
        b.until("the first track", |s| {
            s.exporting().is_some_and(|e| e.track.is_some())
        });
        b.close();
        assert!(b.songs().is_empty(), "{:?}", b.songs());

        b.restart();
        b.studio().new_song(Template::SlowSoul);
        let regions: Vec<_> = {
            let tracks = &b.studio().view().project.tracks;
            tracks
                .iter()
                .flat_map(|t| &t.regions)
                .map(|r| r.id)
                .collect()
        };
        for region in regions {
            let len = PPQ;
            b.studio().dispatch(Action::ResizeRegion { region, len });
        }
        b.studio().export_tracks();
        b.until("the tracks", |s| s.exported_file().is_some());
        assert_eq!(b.songs(), ["Slow soul tracks"]);
        let about = b.studio().about_exported().unwrap().to_owned();
        assert!(about.starts_with("Made "), "{about}");
        let notice = b.hears();
        assert!(notice.contains("Exported \"Slow soul tracks\" to your Roadie folder. Made "));
    }

    #[test]
    fn a_new_start_clears_up_after_an_export_that_was_killed() {
        let mut b = Bench::new("killed-export");
        b.close();
        let songs = b.folder.join("songs");
        std::fs::create_dir_all(songs.join(".tracks-1-0.tmp")).unwrap();
        std::fs::write(songs.join(".tracks-1-0.tmp/01 Drums.wav"), "music").unwrap();
        std::fs::write(songs.join(".tracks-1-0.lock"), "").unwrap();
        b.restart();
        // Closing waits for the disk.
        b.close();
        assert!(b.songs().is_empty(), "{:?}", b.songs());
    }

    #[test]
    fn how_recording_starts_is_remembered() {
        let mut b = Bench::new("record-how");
        assert!(!b.studio().record_on_first_note());
        b.studio().set_record_on_first_note(true);
        b.run(2);
        b.restart();
        assert!(b.studio().record_on_first_note());
    }

    #[test]
    fn fast_response_is_off_at_first_and_remembered() {
        let mut b = Bench::new("fast");
        assert!(!b.studio().fast_response());
        assert!(
            !b.studio().fast_response_available(),
            "no device, no promise"
        );
        b.studio().set_fast_response(true);
        b.run(2);
        b.restart();
        assert!(b.studio().fast_response());
    }

    #[test]
    fn the_sound_device_is_only_held_while_somebody_is_here() {
        let start = Instant::now();
        let at = |secs: f32| start + Duration::from_secs_f32(secs);
        let mut p = Presence::default();
        let mut ask =
            |t: f32, minimized, focused, sounding| p.update(at(t), minimized, focused, sounding);
        assert_eq!(ask(0.0, false, true, false), (true, None));
        // Another window comes to the front while a song plays, which then ends.
        assert_eq!(ask(100.0, false, false, true), (true, None));
        let (held, again) = ask(200.0, false, false, false);
        assert_eq!((held, again), (true, Some(Presence::PATIENCE)));
        assert!(ask(214.0, false, false, false).0);
        assert_eq!(ask(215.0, false, false, false), (false, None));
        // A note from the guitar does not silence whatever the user is watching now.
        assert_eq!(ask(300.0, false, false, true), (false, None));
        assert_eq!(ask(301.0, false, true, false), (true, None));
        assert_eq!(ask(302.0, true, false, true), (false, None), "minimised");
        assert_eq!(ask(303.0, true, true, true), (false, None));
        assert_eq!(ask(304.0, false, true, true), (true, None));
    }

    #[test]
    fn touches_sound_and_a_lost_finger_is_released() {
        let mut b = Bench::new("touch");
        b.studio().touch_on(7, 60, 100, 0);
        b.run(20);
        assert_ne!(b.studio().status().keys, [0; 4]);
        // The view that held the finger is gone, and egui knows of no finger or button.
        let now = Instant::now();
        b.studio().release_lost_touches(now);
        b.run(20);
        assert_ne!(
            b.studio().status().keys,
            [0; 4],
            "a preview may ring for a moment"
        );
        b.studio().release_lost_touches(now + LOST_AFTER);
        b.run(20);
        assert_eq!(b.studio().status().keys, [0; 4]);
    }

    /// The window does not wait for the screen, so whoever asks for the next picture at once keeps a processor
    /// busy with pictures nobody sees.
    #[test]
    fn nothing_asks_for_pictures_without_a_pause() {
        let mut b = Bench::new("pace");
        let pause = |b: &mut Bench, what: &str| {
            let ctx = b.studio().ctx.clone();
            let mut shortest = Duration::MAX;
            for i in 0..30 {
                b.render(480);
                let mut output = ctx.run_ui(egui::RawInput::default(), |_| b.studio().tick());
                output.textures_delta.clear();
                let delay = output.viewport_output.values().map(|v| v.repaint_delay);
                // Beginning something may be shown at once.
                if i > 15 {
                    shortest = shortest.min(delay.min().unwrap());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(shortest > Duration::from_millis(5), "{what}: {shortest:?}");
            shortest
        };
        assert!(pause(&mut b, "at rest") > Duration::from_millis(100));
        b.studio().dispatch(Action::PlayStop);
        let playing = pause(&mut b, "playing");
        assert!(playing < Duration::from_millis(20), "it moves: {playing:?}");
        b.studio().dispatch(Action::PlayStop);
        b.studio().open_tuner();
        let tuning = pause(&mut b, "tuning");
        assert!(tuning < Duration::from_millis(20), "it moves: {tuning:?}");
    }

    /// The core refuses. The song that stays open still belongs to its file.
    #[test]
    fn another_song_does_not_open_during_a_recording() {
        let mut b = Bench::new("still-recording");
        b.rename("Mine");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        let path = b.studio().song_path().map(Path::to_path_buf);
        let opened = b.studio().songs_opened();
        b.studio().dispatch(Action::RecordOnFirstNote);
        b.run(4);
        b.studio().touch_on(1, 60, 100, 0);
        b.until("the recording", |s| s.view().recording.is_some());
        all_notices(b.studio());
        b.studio().new_song(Template::Empty);
        assert!(all_notices(b.studio())[0].starts_with("Finish recording first."));
        b.studio().open_path(path.as_ref().unwrap());
        b.until("a notice", |s| !s.notices.is_empty());
        assert!(all_notices(b.studio())[0].starts_with("Finish recording first."));
        let studio = b.studio();
        assert_eq!(studio.view().project.name, "Mine");
        assert_eq!(studio.song_path().map(Path::to_path_buf), path);
        assert_eq!(studio.songs_opened(), opened);
        assert!(studio.view().recording.is_some());
        // The interface says it earlier, in the words of the core.
        studio.new_song(Template::Empty);
        assert!(studio.must_finish_recording());
        let said = all_notices(studio);
        assert!(said.len() == 2 && said[0] == said[1], "{said:?}");
    }

    #[test]
    fn closing_during_a_recording_keeps_the_take() {
        let mut b = Bench::new("closing");
        b.studio().dispatch(Action::RecordOnFirstNote);
        b.run(4);
        b.studio().touch_on(1, 60, 100, 0);
        b.until("the recording", |s| s.view().recording.is_some());
        b.run(200);
        // The audio thread keeps running while the window closes.
        let mut end = b.end.take().unwrap();
        let next = Rig::new(b.rig.id);
        let mut rig = std::mem::replace(&mut b.rig, next);
        let audio = std::thread::spawn(move || {
            for _ in 0..400 {
                end.render(&mut rig, &mut [0.0; 128], &mut [0.0; 128]);
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        b.restart();
        audio.join().unwrap();
        let notes: usize = b
            .studio()
            .view()
            .project
            .tracks
            .iter()
            .flat_map(|t| &t.regions)
            .map(|r| r.notes.len())
            .sum();
        assert_eq!(notes, 1);
    }

    #[test]
    fn a_damaged_recovery_file_is_kept_and_mentioned() {
        for damage in [
            "{ half a so",
            "{\"path\":null,\"unsaved\":true,\"song\":\"nonsense\"}",
        ] {
            let mut b = Bench::new("damaged");
            b.studio = None;
            let places = Places::under(&b.folder);
            files::write_atomic(&places.recovery, damage.as_bytes()).unwrap();
            b.restart();
            let kept = b.folder.join("damaged recovery.roadie.json");
            assert_eq!(std::fs::read_to_string(kept).unwrap(), damage);
            assert!(b
                .studio()
                .take_notice()
                .is_some_and(|n| n.contains("damaged recovery")));
            assert!(
                !b.studio().view().project.tracks.is_empty(),
                "ready to play anyway"
            );
        }
    }

    /// The last song as a newer version of the app leaves it behind.
    fn newer_song() -> Recovery {
        let mut session = Session::new();
        let name = "Rainy day".into();
        session.dispatch(Action::RenameProject { name });
        let song = session.to_json().replace("\"version\":1", "\"version\":2");
        assert!(song.contains("\"version\":2"));
        Recovery {
            path: None,
            unsaved: true,
            seen: None,
            unsaid: Vec::new(),
            song,
        }
    }

    fn all_notices(studio: &mut Studio) -> Vec<String> {
        std::iter::from_fn(|| studio.take_notice()).collect()
    }

    #[test]
    fn a_last_song_from_a_newer_version_is_kept_as_a_song_and_the_player_hears_why() {
        let mut b = Bench::new("newer");
        b.close();
        let places = Places::under(&b.folder);
        let newer = newer_song();
        files::write_atomic(&places.recovery, &newer.to_bytes().unwrap()).unwrap();
        b.restart();
        assert_eq!(b.studio().view().project.name, "Untitled");
        let kept = b.folder.join("song left behind.roadie.json");
        let said = all_notices(b.studio());
        assert!(said[0].contains("song left behind"), "{said:?}");
        assert!(said[1].contains("newer version"), "{said:?}");
        b.until("the list of songs", |s| !s.recent_songs().is_empty());
        assert_eq!(b.studio().recent_songs()[0].path, kept);

        // What is played now is another song.
        b.rename("Mine");
        b.restart();
        assert_eq!(b.studio().view().project.name, "Mine");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), newer.song);
        // It is a song like any other for the version that can read it.
        all_notices(b.studio());
        b.studio().open_path(&kept);
        b.until("a notice", |s| !s.notices.is_empty());
        assert!(all_notices(b.studio())[0].contains("newer version"));
    }

    #[test]
    fn a_last_song_that_does_not_open_stays_in_the_file_it_was_saved_in() {
        let mut b = Bench::new("newer-saved");
        b.close();
        let places = Places::under(&b.folder);
        let path = places.songs.join("Rainy day.roadie.json");
        let newer = Recovery {
            path: Some(path.clone()),
            unsaved: false,
            ..newer_song()
        };
        files::write_atomic(&path, newer.song.as_bytes()).unwrap();
        files::write_atomic(&places.recovery, &newer.to_bytes().unwrap()).unwrap();
        b.restart();
        let said = all_notices(b.studio());
        assert!(
            said.len() == 1 && said[0].contains("newer version"),
            "{said:?}"
        );
        assert_eq!(b.studio().song_path(), None, "saving goes elsewhere");
        b.rename("Rainy day");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        b.restart();
        assert_eq!(
            b.songs(),
            ["Rainy day 2.roadie.json", "Rainy day.roadie.json"]
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), newer.song);
    }

    /// A folder deep down, with room for the names of the files the app has, but not for the longer ones of those it
    /// sets aside.
    #[cfg(target_os = "linux")]
    fn cramped(folder: &Path) -> Places {
        /// The longest path there is, without the zero at its end.
        const LONGEST: usize = 4095;
        let length = LONGEST - "/damaged recovery.roadie.json".len() + 1;
        let mut folder = folder.to_path_buf();
        while folder.as_os_str().len() < length {
            let left = length - folder.as_os_str().len() - 1;
            // No name may be longer than 255, and none may be empty.
            folder.push("d".repeat(if left > 201 { 200 } else { left }));
        }
        Places::under(&folder)
    }

    /// Closing the window writes the recovery file even when nothing was changed.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_last_song_that_cannot_be_moved_aside_is_not_overwritten() {
        let b = Bench::new("stuck");
        let places = cramped(&b.folder);
        for (stuck, why) in [
            (newer_song().to_bytes().unwrap(), Some("newer version")),
            (b"{ half a so".to_vec(), None),
        ] {
            files::write_atomic(&places.recovery, &stuck).unwrap();
            let (mut studio, _end) = Studio::detached(egui::Context::default(), places.clone());
            let said = all_notices(&mut studio);
            let name = "Mine".into();
            studio.dispatch(Action::RenameProject { name });
            studio.write_everything();
            let later = all_notices(&mut studio);
            assert!(!studio.keeps_unsaved_song());
            drop(studio);
            assert_eq!(
                String::from_utf8(std::fs::read(&places.recovery).unwrap()).unwrap(),
                String::from_utf8(stuck).unwrap()
            );
            // The advice to save comes last, because only the last notice gets its full time.
            assert!(said.last().unwrap().contains("Save your song"), "{said:?}");
            assert_eq!(said.len(), 1 + usize::from(why.is_some()), "{said:?}");
            assert!(why.is_none_or(|why| said[0].contains(why)), "{said:?}");
            assert_eq!(later, [""; 0], "said once");
        }
    }

    /// Usually its file is thrown away once the recovery file has it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_song_that_was_held_back_stays_while_the_recovery_file_cannot_be_written() {
        let b = Bench::new("stuck-held");
        let places = cramped(&b.folder);
        files::write_atomic(&places.recovery, &newer_song().to_bytes().unwrap()).unwrap();
        let held = Recovery {
            song: Session::new().to_json(),
            ..newer_song()
        };
        let file = Recovery::held_back_file(&places);
        files::write_atomic(&file, &held.to_bytes().unwrap()).unwrap();
        let (mut studio, _end) = Studio::detached(egui::Context::default(), places.clone());
        studio.open_held_back();
        assert_eq!(studio.held_back(), None);
        drop(studio);
        assert_eq!(Recovery::held_back(&places).unwrap(), Some(held));
    }

    #[test]
    fn a_last_song_that_was_stuck_is_moved_aside_as_soon_as_that_works() {
        let mut b = Bench::new("unstuck");
        b.rename("Mine");
        // As if another program had held the file at the start, and has just let go of it.
        let places = Places::under(&b.folder);
        let newer = newer_song();
        files::write_atomic(&places.recovery, &newer.to_bytes().unwrap()).unwrap();
        b.studio().disk.recovery_writable = false;
        b.studio().write_everything();
        assert!(all_notices(b.studio())[0].contains("song left behind"));
        assert!(b.studio().keeps_unsaved_song());
        b.restart();
        assert_eq!(b.studio().view().project.name, "Mine");
        let kept = b.folder.join("song left behind.roadie.json");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), newer.song);
    }

    #[test]
    fn autosave_waits_for_a_pause_but_not_forever() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut a = Autosave::default();
        a.saw(1, at(0));
        assert_eq!(
            a.due(at(0)),
            (false, None),
            "the first look is not a change"
        );
        a.saw(2, at(100));
        assert!(!a.due(at(1000)).0);
        a.saw(3, at(1500));
        assert!(!a.due(at(2000)).0, "still being changed");
        assert!(a.due(at(3000)).0);
        assert_eq!(a.due(at(3001)), (false, None), "only once");
        let saves = (0..200u32).filter(|i| {
            let now = at(10_000 + *i as u64 * 100);
            a.saw(10 + i, now);
            a.due(now).0
        });
        assert_eq!(saves.count(), 1, "a 20 second drag is saved on the way");
    }

    #[test]
    fn unreadable_inner_settings_are_kept_aside() {
        let mut b = Bench::new("inner-damaged");
        b.studio = None;
        let places = Places::under(&b.folder);
        let raw = r#"{"session":"{not json"}"#;
        files::write_atomic(&places.settings, raw.as_bytes()).unwrap();
        b.restart();
        let kept = b.folder.join("damaged settings.json");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "{not json");
        assert!(b
            .studio()
            .take_notice()
            .is_some_and(|n| n.contains("damaged settings")));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_song_path_still_writes_recovery_without_path() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let mut b = Bench::new("non-utf8-recovery");
        b.studio().disk.song.path = Some(PathBuf::from(OsStr::from_bytes(
            b"/tmp/\xff/song.roadie.json",
        )));
        b.studio().write_everything();
        drop(b.studio.take());
        let recovery = Recovery::load(&Places::under(&b.folder)).unwrap().unwrap();
        assert!(recovery.path.is_none());
        assert!(!recovery.song.is_empty());
    }
}
