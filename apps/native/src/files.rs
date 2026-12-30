//! Songs, settings and the recovery file on disk.
//!
//! * Songs live in `Documents/Roadie/*.roadie.json`.
//! * Settings, with the player's own sounds, live where the system keeps settings: the roaming application data
//!   folder on Windows, Application Support on macOS, `~/.config` on Linux.
//! * The recovery file, in the local data folder, always holds the latest state of the open song. It is
//!   written a moment after each change and on exit, and restored at the next start.
//! * Beside it, for the first moments with a restored song, stands a [`Marker`]. If the app does not survive those,
//!   the marker is still there at the next start, and the song is held back until the player decides.
//!
//! Every file is replaced in one step, so a crash or a full disk never leaves half a song. Slow work
//! happens on a [`Clerk`] thread; neither the UI nor the sound ever waits for the disk.

use crate::{
    host::{
        keys::KeyRing,
        system::{app_folder, APP, NAME},
    },
    moving::OLD_SONG_EXTENSIONS,
};
use rh_ai::{provider::SchemaMode, Provider, Service};
use rh_model::Action;
use rh_session::{Session, MAX_FILE_BYTES};
use serde::{de::IgnoredAny, Deserialize, Deserializer, Serialize};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};

pub const SONG_EXTENSION: &str = "roadie.json";
/// One or more of the player's own sounds, to give to someone else.
pub const SOUND_EXTENSION: &str = "rhsound.json";
/// What a dialog lets the player choose. macOS only looks at what follows the last full stop.
const SONG_FILTER: &[&str] = if cfg!(target_os = "macos") {
    &["json"]
} else {
    &[
        SONG_EXTENSION,
        OLD_SONG_EXTENSIONS[0],
        OLD_SONG_EXTENSIONS[1],
    ]
};
const RECENT_SONGS: usize = 30;
/// Sample rate of exported WAV files.
const WAV_RATE: u32 = 48_000;

// ---------------------------------------------------------------- places

/// The folders an app of some name has, by the customs of the system, see [`dirs`]. The versions with other names
/// used the same ones, and `moving.rs` finds them by this. So when ours change, theirs have to stay.
pub struct Folders {
    /// In the player's documents, so it is called what the app is called.
    pub songs: PathBuf,
    pub config: PathBuf,
    pub local: PathBuf,
    /// Linux has a place of its own for what is neither settings nor worth a backup.
    pub state: PathBuf,
}

impl Folders {
    pub fn of(name: &str) -> Self {
        let app = app_folder(name);
        let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
        let or_home = |found: Option<PathBuf>| found.unwrap_or_else(|| home.clone());
        let local = or_home(dirs::data_local_dir()).join(&app);
        Self {
            songs: or_home(dirs::document_dir()).join(name),
            config: or_home(dirs::config_dir()).join(&app),
            state: dirs::state_dir().map_or_else(|| local.clone(), |f| f.join(&app)),
            local,
        }
    }
}

/// Where things are kept.
#[derive(Clone, Debug)]
pub struct Places {
    pub songs: PathBuf,
    pub settings: PathBuf,
    pub recovery: PathBuf,
    /// Keys for language-model services are in the system's own store, in a group of this name.
    pub keys: KeyRing,
    /// Where AI apps find `roadie-mcp`. A copy, so that they do not stand in the way of updates.
    pub link: PathBuf,
    /// First part of the name of the pipe or socket that program connects to.
    pub link_name: String,
    /// Programs of others that the app fetched after asking, such as Cloudflare's for live sessions.
    pub tools: PathBuf,
}

impl Places {
    /// In the usual folders of the system.
    pub fn standard() -> Self {
        let folders = Folders::of(APP);
        Self {
            songs: folders.songs,
            settings: folders.config.join("settings.json"),
            recovery: folders.state.join(format!("recovery.{SONG_EXTENSION}")),
            keys: KeyRing::standard(),
            link: folders.local.join("AI apps"),
            link_name: "roadie".into(),
            tools: folders.local.join("Tools"),
        }
    }

    /// Everything in one folder, for tests and automated checks.
    pub fn under(folder: &Path) -> Self {
        let mut hasher = DefaultHasher::new();
        folder.hash(&mut hasher);
        let own = format!("{:016x}", hasher.finish());
        Self {
            songs: folder.join("songs"),
            settings: folder.join("settings.json"),
            recovery: folder.join(format!("recovery.{SONG_EXTENSION}")),
            keys: KeyRing::named(format!("Roadie test {own}")),
            link: folder.join("AI apps"),
            link_name: format!("roadie-test-{own}"),
            tools: folder.join("Tools"),
        }
    }
}

// ---------------------------------------------------------------- names

/// Turn a song name into a file name every system accepts, without the extension.
pub fn file_stem(name: &str) -> String {
    const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let short: String = cleaned.chars().take(80).collect();
    let stem = short.trim_matches(|c| c == ' ' || c == '.');
    let device = stem
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let numbered = device.len() == 4
        && (device.starts_with("COM") || device.starts_with("LPT"))
        && device.ends_with(|c: char| c.is_ascii_digit());
    if stem.is_empty() {
        "Untitled".into()
    } else if numbered || RESERVED.contains(&device.as_str()) {
        format!("{stem} song")
    } else {
        stem.into()
    }
}

/// The part of a song's file name before `.roadie.json`.
pub fn song_title(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    strip_extension(&name).to_string()
}

fn strip_extension(name: &str) -> &str {
    let ends_with = |ending: &str| {
        let at = name.len().checked_sub(ending.len())?;
        name.is_char_boundary(at)
            .then(|| name[at..].eq_ignore_ascii_case(ending))
            .filter(|m| *m)
            .map(|_| &name[..at])
    };
    let from_before = || {
        let mut endings = OLD_SONG_EXTENSIONS.iter();
        endings.find_map(|ending| ends_with(&format!(".{ending}")))
    };
    ends_with(".roadie.json")
        .or_else(from_before)
        .or_else(|| ends_with(".json"))
        .or_else(|| ends_with(".roadie"))
        .unwrap_or(name)
}

/// Whether a file is a song, by its name. One with an ending from before may lie in the songs folder as well.
fn is_song(path: &Path) -> bool {
    let name = path.to_string_lossy().to_lowercase();
    let mut endings = OLD_SONG_EXTENSIONS.into_iter().chain([SONG_EXTENSION]);
    endings.any(|ending| name.ends_with(ending))
}

/// Make sure a path chosen in a dialog ends in `.roadie.json`.
pub fn with_song_extension(path: &Path) -> PathBuf {
    path.with_file_name(format!("{}.{SONG_EXTENSION}", song_title(path)))
}

/// `folder/stem.ext`, or `folder/stem 2.ext` and so on when that is taken.
pub fn free_path(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => folder.join(format!("{stem}.{extension}")),
            n => folder.join(format!("{stem} {n}.{extension}")),
        })
        .find(|p| !p.exists())
        .expect("there is always a free number")
}

// ---------------------------------------------------------------- reading and writing

/// Read a file, but no more than `most` bytes. A larger one is an error of the kind
/// [`io::ErrorKind::FileTooLarge`], found out before it is in memory.
pub(crate) fn read_up_to(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let too_large = || io::Error::from(io::ErrorKind::FileTooLarge);
    let file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    if size > most as u64 {
        return Err(too_large());
    }
    // It may be growing, or be no real file at all.
    let mut bytes = Vec::with_capacity(size as usize + 1);
    file.take(most as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > most {
        return Err(too_large());
    }
    Ok(bytes)
}

/// The text of a song or a file with sounds.
fn read_text(path: &Path) -> io::Result<String> {
    let bytes = read_up_to(path, MAX_FILE_BYTES)?;
    String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// Replace a file in one step: write beside it, flush to disk, then rename over it.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let folder = folder_of(path);
    fs::create_dir_all(folder)?;
    let unique = format!(
        ".saving-{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let temporary = folder.join(unique);
    let result =
        write_and_flush(&temporary, contents).and_then(|_| rename_patiently(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn folder_of(file: &Path) -> &Path {
    file.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn write_and_flush(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create_new(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

/// Virus scanners, backups and cloud sync hold a file for a moment. That must not cost anybody their
/// settings.
fn read_patiently(path: &Path) -> io::Result<Vec<u8>> {
    /// Windows says that another program uses the file, or a part of it.
    const HELD: [Option<i32>; 2] = [Some(32), Some(33)];
    let mut pause = Duration::from_millis(50);
    loop {
        match fs::read(path) {
            Err(e)
                if cfg!(windows)
                    && HELD.contains(&e.raw_os_error())
                    && pause < Duration::from_secs(1) =>
            {
                thread::sleep(pause);
                pause *= 2;
            }
            result => return result,
        }
    }
}

/// Cloud sync and virus scanners hold files open for a moment, so try a few times.
fn rename_patiently(from: &Path, to: &Path) -> io::Result<()> {
    let mut pause = Duration::from_millis(20);
    loop {
        match fs::rename(from, to) {
            Err(e)
                if e.kind() == io::ErrorKind::PermissionDenied
                    && pause < Duration::from_millis(400) =>
            {
                thread::sleep(pause);
                pause *= 2;
            }
            result => return result,
        }
    }
}

/// A sentence for the user when a file could not be written or read.
fn explain(doing: &str, path: &Path, e: &io::Error) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let why = match e.kind() {
        io::ErrorKind::PermissionDenied => {
            &format!("{NAME} did not allow it. It may be open in another program.")
        }
        io::ErrorKind::StorageFull => "The disk is full.",
        io::ErrorKind::FileTooLarge => &format!(
            "It is larger than {} MB, which is too much for a song or for sounds.",
            MAX_FILE_BYTES >> 20
        ),
        io::ErrorKind::InvalidData => "It is not a file of this app.",
        io::ErrorKind::NotFound => "The file or folder is no longer there.",
        _ => return format!("Could not {doing} \"{name}\": {e}."),
    };
    format!("Could not {doing} \"{name}\". {why}")
}

// ---------------------------------------------------------------- settings and recovery

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corrections {
    pub id: String,
    pub bpm: f32,
    pub offset: f64,
    pub notes: Vec<(usize, f64, Option<u8>)>,
}

/// Remembered between runs, for this computer rather than for a song.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `Session::settings_json`: guitar set-up, learned controls and own sounds.
    pub session: String,
    /// Recent practice records, scoped to the song, part, difficulty, speed and bars.
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Vec::is_empty")]
    pub practice: Vec<(String, u8, u32)>,
    /// Only the differences from local analysis. No audio, song names or paths.
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<Corrections>,
    #[serde(
        deserialize_with = "or_default",
        skip_serializing_if = "Workspace::is_default"
    )]
    pub workspace: Workspace,
    /// The MIDI port the user picked; `None` chooses automatically.
    pub midi_port: Option<String>,
    /// Size of the window when it is not maximised, in points.
    pub window: Option<[f32; 2]>,
    /// Songs opened from outside the songs folder, newest first.
    pub elsewhere: Vec<PathBuf>,
    /// Have the sound device to ourselves for a shorter delay.
    pub fast_response: bool,
    /// The record button waits for the first note instead of counting in.
    pub record_on_first_note: bool,
    /// The audio input a guitar is plugged into, by the name the system gives it inside; `None` for the usual
    /// one. Whether it is switched on is not kept: nothing should start listening by itself.
    pub guitar_input: Option<String>,
    #[serde(deserialize_with = "or_default")]
    pub ai: AiSettings,
    #[serde(deserialize_with = "or_default")]
    pub tuner: TunerSettings,
    #[serde(deserialize_with = "or_default")]
    pub jam: JamChoices,
    /// Unknown top-level fields from a newer version, preserved when saving.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
    /// Raw `ai` object when this version could not parse it, kept aside so saving does not drop it.
    #[serde(skip)]
    kept_ai: Option<serde_json::Value>,
}

/// Placement mode for the Roadie agent panel in the desktop app.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentMode {
    #[default]
    Docked,
    Floating,
    Window,
}

/// Saved placement and size for the floating or popped-out Roadie agent panel (rounded points keep `Workspace: Eq`).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentPlacement {
    pub mode: AgentMode,
    pub pos: Option<[i32; 2]>,
    pub size: Option<[i32; 2]>,
}

impl AgentPlacement {
    /// Return true when at the default docked placement so old saved workspaces stay byte-identical.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Physical placement only. The order of the controls never changes their MIDI destinations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Workspace {
    pub transport_bottom: bool,
    pub views_bottom: bool,
    pub panel_left: bool,
    pub instrument_top: bool,
    pub controls_left: bool,
    pub patch_bottom: bool,
    pub controls: [usize; rh_model::MACRO_COUNT],
    pub midi: [usize; 25],
    pub folded: Folded,
    #[serde(default, skip_serializing_if = "AgentPlacement::is_default")]
    pub agent: AgentPlacement,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Folded {
    #[default]
    None,
    Sounds,
    Instrument,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            transport_bottom: false,
            views_bottom: false,
            panel_left: false,
            instrument_top: false,
            controls_left: false,
            patch_bottom: false,
            controls: std::array::from_fn(|i| i),
            midi: std::array::from_fn(|i| i),
            folded: Folded::None,
            agent: AgentPlacement::default(),
        }
    }
}

impl Workspace {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn checked(mut self) -> Self {
        let mut midi = self.midi;
        midi.sort_unstable();
        if midi != Self::default().midi {
            self.midi = Self::default().midi;
        }
        let mut sorted = self.controls;
        sorted.sort_unstable();
        if sorted != Self::default().controls {
            self.controls = Self::default().controls;
        }
        self
    }
}

/// Live sessions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JamChoices {
    /// The player has read how links for people elsewhere work, and said yes.
    pub agreed_to_anywhere: bool,
    /// What guests see the host as; empty until they choose one.
    pub name: String,
}

/// The sound designer. Holds no keys; those are in the [`KeyRing`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    /// The service in use; `None` until the player has chosen one.
    pub provider: Option<Provider>,
    /// Those with a model or address of the player's choice.
    pub services: Vec<Service>,
    /// Ask Claude with the sign-in of Anthropic's own tools instead of a key.
    pub sign_in: bool,
    /// Optional subscription-backed CLI selection (Antigravity, Claude, ChatGPT).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription: Option<crate::host::signin::SubscriptionChoice>,
    /// Expose the origin-bound PKCE/SAS sign-in & AG-UI bridge on `127.0.0.1:47621`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub signin_bridge: bool,
    /// Web origins the player chose to remember for the localhost sign-in bridge.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trusted_origins: Vec<String>,
    /// How each service was last asked for its answer, because some do not understand the usual way.
    pub formats: Vec<(Service, SchemaMode)>,
    /// Let AI apps on this computer change sounds.
    pub link: bool,
    /// How many sounds to ask for; 0 until the player has chosen.
    pub ideas: u8,
    /// Unknown fields from a newer version, preserved when saving.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

impl AiSettings {
    const FORMATS: usize = 20;
    const IDEAS: u8 = 3;

    /// How many sounds to ask for at once, 1 to 3.
    pub fn ideas(&self) -> u8 {
        match self.ideas {
            0 => Self::IDEAS,
            ideas => ideas.min(Self::IDEAS),
        }
    }

    pub fn format_of(&self, service: &Service) -> Option<SchemaMode> {
        let found = self.formats.iter().find(|(s, _)| s == service);
        found.map(|(_, mode)| *mode)
    }

    pub fn remember_format(&mut self, service: &Service, mode: SchemaMode) {
        if self.format_of(service) == Some(mode) {
            return;
        }
        self.formats.retain(|(s, _)| s != service);
        self.formats.insert(0, (service.clone(), mode));
        self.formats.truncate(Self::FORMATS);
    }
}

/// How the tuner listens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TunerSettings {
    /// Listen to a microphone or audio input instead of the guitar's own messages.
    pub microphone: bool,
    /// Which one, by the name the system gives it inside; `None` for the usual one.
    pub input: Option<String>,
    /// What A4 is tuned to, in hertz.
    pub reference: f32,
    /// Tune some strings a touch low, for smoother open chords.
    pub sweetened: bool,
}
impl Default for TunerSettings {
    fn default() -> Self {
        Self {
            microphone: false,
            input: None,
            reference: rh_tuner::TunerConfig::default().reference,
            sweetened: false,
        }
    }
}

/// A part from a newer version of the app, or a damaged one, must not cost the player everything else.
fn or_default<'de, D, T>(from: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Save unreadable settings text beside `settings.json` so it is not lost when saving new settings.
pub fn keep_damaged_settings(places: &Places, bytes: &[u8]) -> Option<PathBuf> {
    let folder = places.settings.parent()?;
    let target = free_path(folder, "damaged settings", "json");
    write_atomic(&target, bytes).ok().map(|()| target)
}

impl Settings {
    /// Missing settings are replaced by the defaults. Damaged ones too, but the file is kept beside the new
    /// one, because it holds the player's own sounds.
    pub fn load(places: &Places) -> Self {
        Self::load_checked(places).0
    }

    /// Like [`Settings::load`], also returning whether it is safe to overwrite `settings.json` during this run.
    pub fn load_checked(places: &Places) -> (Self, bool) {
        let bytes = match read_patiently(&places.settings) {
            Ok(bytes) => bytes,
            // Only a truly missing file may be replaced with defaults.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Self::default(), true),
            Err(_) => return (Self::default(), false),
        };
        let parsed = serde_json::from_slice::<serde_json::Value>(&bytes).and_then(|value| {
            let kept_ai = value.get("ai").and_then(|ai| {
                serde_json::from_value::<AiSettings>(ai.clone())
                    .is_err()
                    .then(|| ai.clone())
            });
            let mut settings: Self = serde_json::from_value(value)?;
            settings.kept_ai = kept_ai;
            Ok(settings)
        });
        match parsed {
            Ok(settings) => (settings, true),
            Err(_) => {
                // Only allow future writes once the damaged file has actually been moved aside.
                let moved = places.settings.parent().is_some_and(|folder| {
                    let target = free_path(folder, "damaged settings", "json");
                    rename_patiently(&places.settings, &target).is_ok()
                });
                (Self::default(), moved)
            }
        }
    }

    /// Serialize settings to JSON, returning `None` if a field (such as a non-UTF-8 path) cannot be encoded.
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        let mut value = serde_json::to_value(self).ok()?;
        if let (Some(raw), Some(obj)) = (&self.kept_ai, value.as_object_mut()) {
            if self.ai == AiSettings::default() {
                obj.insert("ai".into(), raw.clone());
            }
        }
        serde_json::to_vec_pretty(&value).ok()
    }

    /// Remember a song that would not be found by looking in the songs folder.
    pub fn remember_song(&mut self, path: &Path, places: &Places) {
        if path.parent() == Some(&places.songs) || path.to_str().is_none() {
            return;
        }
        self.elsewhere.retain(|p| p != path);
        self.elsewhere.insert(0, path.into());
        self.elsewhere.truncate(RECENT_SONGS);
    }
}

/// Where a recovery file is whose song did not open, see [`Recovery::set_aside`].
#[derive(Debug, PartialEq)]
pub enum SetAside {
    /// The song is whole, and a version of the app that knows it can open it here. `None`: where it was saved.
    Song(Option<PathBuf>),
    /// What is left of a damaged one.
    Damaged(PathBuf),
}

/// The open song as it was last seen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recovery {
    /// Where the song was saved, if ever.
    pub path: Option<PathBuf>,
    /// True when it held changes that were not saved there.
    pub unsaved: bool,
    /// The song's own `.roadie.json` text.
    pub song: String,
}

impl Recovery {
    /// A song in here is written once more as text, which makes it longer, but hardly ever twice as long.
    const MOST_BYTES: usize = 3 * MAX_FILE_BYTES;

    /// `Ok(None)` when there is no such file; an error when it exists but makes no sense.
    pub fn load(places: &Places) -> io::Result<Option<Self>> {
        Self::read(&places.recovery)
    }

    /// The song that is held back, if there is one. See [`Marker`].
    pub fn held_back(places: &Places) -> io::Result<Option<Self>> {
        Self::read(&held_back(places))
    }

    fn read(file: &Path) -> io::Result<Option<Self>> {
        match read_up_to(file, Self::MOST_BYTES) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Move a recovery file whose song did not open out of the way of the next one, instead of losing it. After an
    /// error it is still there, and the only place that has the song.
    pub fn set_aside(places: &Places) -> io::Result<SetAside> {
        // A song from a newer version is JSON as well.
        let is_whole = |r: &Self| serde_json::from_str::<IgnoredAny>(&r.song).is_ok();
        match Self::load(places) {
            Ok(None) => Ok(SetAside::Song(None)),
            Ok(Some(recovery)) if is_whole(&recovery) => {
                recovery.let_go(&places.recovery).map(SetAside::Song)
            }
            _ => Self::move_to(&places.recovery, "damaged recovery").map(SetAside::Damaged),
        }
    }

    /// Give a file of ours another name in the same folder.
    fn move_to(file: &Path, name: &str) -> io::Result<PathBuf> {
        let kept = free_path(folder_of(file), name, SONG_EXTENSION);
        fs::rename(file, &kept).map(|()| kept)
    }

    /// Hold the last song back: it stays on disk, out of the way of the next one, until the player decides.
    pub fn hold_back(places: &Places) {
        let held = held_back(places);
        if held.exists() {
            // From an earlier time. Nothing the player has made is thrown away.
            let _ = Self::move_to(&held, "earlier recovery");
        }
        let _ = fs::rename(&places.recovery, held);
    }

    /// The player does not want the song that is held back. What is saved in the songs folder can go. What is not
    /// is written as a song of its own next to the recovery file, and the place returned.
    pub fn leave_behind(places: &Places) -> Option<PathBuf> {
        let held = held_back(places);
        match Self::held_back(places) {
            Ok(None) => None,
            Ok(Some(recovery)) => recovery.let_go(&held).ok().flatten(),
            Err(_) => Self::move_to(&held, "damaged recovery").ok(),
        }
    }

    /// Delete `file`, which holds this, once the song is safe without it: where it was saved, or else in a file of
    /// its own beside it, whose place is returned.
    fn let_go(&self, file: &Path) -> io::Result<Option<PathBuf>> {
        let is_safe = !self.unsaved && self.path.as_ref().is_some_and(|p| p.exists());
        let kept = if is_safe {
            None
        } else {
            let kept = free_path(folder_of(file), "song left behind", SONG_EXTENSION);
            // While it cannot be written it stays where it is.
            write_atomic(&kept, self.song.as_bytes())?;
            Some(kept)
        };
        let _ = fs::remove_file(file);
        Ok(kept)
    }

    /// Where it waits. To be deleted once the song is open and well.
    pub fn held_back_file(places: &Places) -> PathBuf {
        held_back(places)
    }

    /// What to call the song when talking about it.
    pub fn title(&self) -> String {
        /// Only this much is looked at, because reading the whole song may be what went wrong.
        const NAME_WITHIN: usize = 4096;
        if let Some(path) = &self.path {
            return song_title(path);
        }
        let start: String = self.song.chars().take(NAME_WITHIN).collect();
        let name = start.split_once("\"name\":").and_then(|(_, rest)| {
            let mut values = serde_json::Deserializer::from_str(rest).into_iter::<String>();
            values.next()?.ok()
        });
        name.filter(|n| !n.trim().is_empty())
            .map_or_else(|| "Untitled".into(), |n| n.chars().take(60).collect())
    }

    /// Serialize the recovery snapshot to JSON, returning `None` if encoding fails.
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self).ok()
    }
}

/// Where a song waits that the app did not survive opening.
fn held_back(places: &Places) -> PathBuf {
    places
        .recovery
        .with_file_name(format!("held back.{SONG_EXTENSION}"))
}

/// Stands beside the recovery file while the app opens a song by itself, and for a moment after. Whoever finds
/// one at the start knows that the last start did not get past that, and does not try the same again.
pub struct Marker(PathBuf);

impl Marker {
    /// What is being opened.
    const LAST: &str = "the last song";
    const HELD_BACK: &str = "the song that was held back";

    fn place(places: &Places) -> PathBuf {
        places.recovery.with_file_name("opening")
    }

    /// Whether the app ended while it opened the last song. Asked once at the start.
    pub fn is_left_over(places: &Places) -> bool {
        let file = Self::place(places);
        let left = fs::read_to_string(&file);
        let _ = fs::remove_file(file);
        // A song that was held back already is still there, and the last one had nothing to do with it.
        left.is_ok_and(|what| what != Self::HELD_BACK)
    }

    /// From now on the app has to survive this. `held_back` tells the two songs apart.
    pub fn put(places: &Places, held_back: bool) -> Self {
        let what = if held_back {
            Self::HELD_BACK
        } else {
            Self::LAST
        };
        let file = Self::place(places);
        // Without a marker everything is as it was before there were any.
        let _ = write_atomic(&file, what.as_bytes());
        Self(file)
    }

    /// It has.
    pub fn take_away(self) {
        let _ = fs::remove_file(self.0);
    }
}

/// A song the user might want to open.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentSong {
    pub title: String,
    pub path: PathBuf,
    pub changed: SystemTime,
}

/// Songs in the songs folder and those opened from elsewhere, latest change first.
pub fn recent_songs(places: &Places, settings: &Settings) -> Vec<RecentSong> {
    let here = fs::read_dir(&places.songs)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path());
    let mut songs: Vec<RecentSong> = here
        .filter(|path| is_song(path))
        .chain(settings.elsewhere.iter().cloned())
        .filter_map(|path| {
            let info = fs::metadata(&path).ok().filter(|m| m.is_file())?;
            let changed = info.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            Some(RecentSong {
                title: song_title(&path),
                path,
                changed,
            })
        })
        .collect();
    songs.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.path.cmp(&b.path)));
    songs.truncate(RECENT_SONGS);
    songs
}

// ---------------------------------------------------------------- background work

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Midi,
    Wav,
}

impl ExportKind {
    fn extension(self) -> &'static str {
        match self {
            Self::Midi => "mid",
            Self::Wav => "wav",
        }
    }
}

/// What the [`Clerk`] reports back.
#[derive(Debug)]
pub enum Reply {
    /// A song was read; `text` still has to be understood by the session.
    Opened {
        path: PathBuf,
        text: String,
    },
    /// Where to save, picked in the dialog.
    SaveTo(PathBuf),
    /// The user closed a dialog without choosing.
    Cancelled,
    /// The song is on disk as it was at `revision`.
    Saved {
        path: PathBuf,
        revision: u32,
    },
    Exported {
        kind: ExportKind,
        path: PathBuf,
    },
    ExportFailed(String),
    /// Text of a sound file that was picked in the dialog.
    Sounds(String),
    /// Own sounds were written to this file.
    SoundsWritten(PathBuf),
    Failed(String),
    Recent(Vec<RecentSong>),
}

enum Errand {
    /// Settings and recovery: quiet unless something goes wrong.
    Keep {
        path: PathBuf,
        contents: Vec<u8>,
    },
    ThrowAway {
        path: PathBuf,
    },
    SaveSong {
        path: PathBuf,
        replaces: Option<PathBuf>,
        contents: Vec<u8>,
        revision: u32,
    },
    ReadSong {
        path: PathBuf,
    },
    WriteSounds {
        folder: PathBuf,
        stem: String,
        contents: Vec<u8>,
    },
    ListSongs {
        places: Places,
        settings: Box<Settings>,
    },
}

/// Does everything slow in the background: one thread for the disk, in order, and a passing one for
/// each dialog and export. `done` runs after every reply, to wake the UI.
pub struct Clerk {
    errands: Option<Sender<Errand>>,
    replies_tx: Sender<Reply>,
    replies: Receiver<Reply>,
    thread: Option<JoinHandle<()>>,
    done: std::sync::Arc<dyn Fn() + Send + Sync>,
}

impl Clerk {
    pub fn start(done: impl Fn() + Send + Sync + 'static) -> Self {
        let done: std::sync::Arc<dyn Fn() + Send + Sync> = std::sync::Arc::new(done);
        let (errands, inbox) = mpsc::channel();
        let (replies_tx, replies) = mpsc::channel();
        let (out, wake) = (replies_tx.clone(), done.clone());
        let thread = thread::Builder::new()
            .name("files".into())
            .spawn(move || {
                // Settings and recovery are written again and again; complain once per trouble.
                let mut complained = false;
                for errand in inbox {
                    let quiet = matches!(errand, Errand::Keep { .. });
                    let reply = run(errand);
                    let repeated = quiet && complained;
                    if quiet {
                        complained = reply.is_some();
                    }
                    if let Some(reply) = reply.filter(|_| !repeated) {
                        let _ = out.send(reply);
                        wake();
                    }
                }
            })
            .expect("start the file thread");
        Self {
            errands: Some(errands),
            replies_tx,
            replies,
            thread: Some(thread),
            done,
        }
    }

    pub fn next_reply(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }

    /// Write a settings or recovery file.
    pub fn keep(&self, path: &Path, contents: Vec<u8>) {
        self.send(Errand::Keep {
            path: path.into(),
            contents,
        });
    }

    /// Delete a file of our own, after everything asked for before.
    pub fn throw_away(&self, path: &Path) {
        self.send(Errand::ThrowAway { path: path.into() });
    }

    /// Save a song. `replaces` is the song's previous file, removed once the new one is safe.
    pub fn save_song(&self, path: PathBuf, replaces: Option<PathBuf>, text: String, revision: u32) {
        self.send(Errand::SaveSong {
            path,
            replaces,
            contents: text.into_bytes(),
            revision,
        });
    }

    pub fn read_song(&self, path: PathBuf) {
        self.send(Errand::ReadSong { path });
    }

    /// Write own sounds, as `Session::sounds_json` gives them, to a fresh file.
    pub fn write_sounds(&self, folder: PathBuf, stem: String, text: String) {
        self.send(Errand::WriteSounds {
            folder,
            stem,
            contents: text.into_bytes(),
        });
    }

    /// Ask for a sound file, on a thread of its own. Answers with [`Reply::Sounds`].
    pub fn ask_sounds(&self, dialog: rfd::FileDialog, folder: &Path) {
        let _ = fs::create_dir_all(folder);
        let dialog = dialog
            .add_filter("Roadie sound", &[SOUND_EXTENSION, "json"])
            .set_directory(folder)
            .set_title("Add sounds from a file");
        self.aside("sound-dialog", move || match dialog.pick_file() {
            None => Reply::Cancelled,
            Some(path) => read_sounds(&path),
        });
    }

    pub fn list_songs(&self, places: &Places, settings: &Settings) {
        self.send(Errand::ListSongs {
            places: places.clone(),
            settings: settings.clone().into(),
        });
    }

    /// Show the open dialog on its own thread.
    pub fn ask_open(&self, dialog: rfd::FileDialog, folder: &Path) {
        let dialog = song_dialog(dialog, folder).set_title("Open a song");
        self.aside("open-dialog", move || match dialog.pick_file() {
            None => Reply::Cancelled,
            Some(path) => read_song(path),
        });
    }

    /// Show the save dialog on its own thread. Answers with [`Reply::SaveTo`].
    pub fn ask_save(&self, dialog: rfd::FileDialog, folder: &Path, stem: &str) {
        let dialog = song_dialog(dialog, folder)
            .set_title("Save the song as")
            .set_file_name(format!("{stem}.{SONG_EXTENSION}"));
        self.aside("save-dialog", move || match dialog.save_file() {
            None => Reply::Cancelled,
            Some(path) => Reply::SaveTo(confirmed_path(&path)),
        });
    }

    /// Render a song and write it to a fresh file in `folder`. `settings` come from
    /// `Session::settings_json`.
    pub fn export(
        &self,
        kind: ExportKind,
        song: String,
        settings: String,
        folder: PathBuf,
        stem: String,
    ) {
        self.aside("export", move || {
            let mut session = Session::new();
            session.load_settings(&settings);
            session.dispatch(Action::LoadProject { json: song });
            let bytes = match kind {
                ExportKind::Midi => session.export_midi(),
                ExportKind::Wav => session.export_wav(WAV_RATE),
            };
            if bytes.is_empty() {
                return Reply::ExportFailed(
                    "There is nothing to export yet. Record or draw some notes first.".into(),
                );
            }
            let path = free_path(&folder, &stem, kind.extension());
            match write_atomic(&path, &bytes) {
                Ok(()) => Reply::Exported { kind, path },
                Err(e) => Reply::ExportFailed(explain("write", &path, &e)),
            }
        });
    }

    fn send(&self, errand: Errand) {
        if let Some(errands) = &self.errands {
            let _ = errands.send(errand);
        }
    }

    fn aside(&self, name: &str, work: impl FnOnce() -> Reply + Send + 'static) {
        let (out, wake) = (self.replies_tx.clone(), self.done.clone());
        let work = move || {
            let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .unwrap_or_else(|_| {
                    Reply::ExportFailed("Something went wrong while working on that file.".into())
                });
            let _ = out.send(reply);
            wake();
        };
        if thread::Builder::new()
            .name(name.into())
            .spawn(work)
            .is_err()
        {
            let _ = self.replies_tx.send(Reply::Failed(
                "The computer is too busy right now. Try again.".into(),
            ));
        }
    }
}

impl Drop for Clerk {
    /// Finishes everything already asked for.
    fn drop(&mut self) {
        self.errands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(errand: Errand) -> Option<Reply> {
    match errand {
        Errand::Keep { path, contents } => {
            if contents.is_empty() {
                return Some(Reply::Failed(format!(
                    "Could not write \"{}\". The contents were empty.",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )));
            }
            write_atomic(&path, &contents)
                .err()
                .map(|e| Reply::Failed(explain("write", &path, &e)))
        }
        Errand::SaveSong {
            path,
            replaces,
            contents,
            revision,
        } => Some(match write_atomic(&path, &contents) {
            Ok(()) => {
                if let Some(old) = replaces.filter(|old| *old != path) {
                    let _ = fs::remove_file(old);
                }
                Reply::Saved { path, revision }
            }
            Err(e) => Reply::Failed(explain("save", &path, &e)),
        }),
        Errand::ThrowAway { path } => {
            let _ = fs::remove_file(path);
            None
        }
        Errand::ReadSong { path } => Some(read_song(path)),
        Errand::WriteSounds {
            folder,
            stem,
            contents,
        } => {
            let path = free_path(&folder, &stem, SOUND_EXTENSION);
            Some(match write_atomic(&path, &contents) {
                Ok(()) => Reply::SoundsWritten(path),
                Err(e) => Reply::Failed(explain("write", &path, &e)),
            })
        }
        Errand::ListSongs { places, settings } => {
            Some(Reply::Recent(recent_songs(&places, &settings)))
        }
    }
}

fn read_sounds(path: &Path) -> Reply {
    match read_text(path) {
        Ok(text) => Reply::Sounds(text),
        Err(e) => Reply::Failed(explain("open", path, &e)),
    }
}

fn read_song(path: PathBuf) -> Reply {
    match read_text(&path) {
        Ok(text) => Reply::Opened { path, text },
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            Reply::Failed(format!("\"{}\" is not a Roadie song.", song_title(&path)))
        }
        Err(e) => Reply::Failed(explain("open", &path, &e)),
    }
}

fn song_dialog(dialog: rfd::FileDialog, folder: &Path) -> rfd::FileDialog {
    let _ = fs::create_dir_all(folder);
    dialog
        .add_filter("Roadie song", SONG_FILTER)
        .set_directory(folder)
}

/// The dialog asked about overwriting the name as typed. If the full extension leads to a different
/// file that exists, pick a free name instead of silently replacing it.
fn confirmed_path(chosen: &Path) -> PathBuf {
    let path = with_song_extension(chosen);
    if path == chosen || !path.exists() {
        return path;
    }
    free_path(
        chosen.parent().unwrap_or(Path::new(".")),
        &song_title(&path),
        SONG_EXTENSION,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that removes itself.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("roadie-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn song_names_become_valid_file_names() {
        for (name, stem) in [
            ("Night drive", "Night drive"),
            ("AC/DC: live?", "AC DC live"),
            ("  spaced   out  ", "spaced out"),
            ("...", "Untitled"),
            ("", "Untitled"),
            ("what...", "what"),
            ("nul", "nul song"),
            ("Con.fire", "Con.fire song"),
            ("COM7", "COM7 song"),
            ("Common", "Common"),
            ("Été à Paris", "Été à Paris"),
        ] {
            assert_eq!(file_stem(name), stem, "for {name:?}");
        }
        assert_eq!(file_stem(&"é".repeat(300)).chars().count(), 80);
    }

    #[test]
    fn dialogs_always_yield_the_full_extension() {
        for (typed, saved) in [
            ("Blue", "Blue.roadie.json"),
            ("Blue.json", "Blue.roadie.json"),
            ("Blue.ROADIE.JSON", "Blue.roadie.json"),
            ("Blue.roadie", "Blue.roadie.json"),
            ("No. 5", "No. 5.roadie.json"),
            ("é", "é.roadie.json"),
        ] {
            assert_eq!(with_song_extension(Path::new(typed)), Path::new(saved));
        }
        assert_eq!(
            song_title(Path::new("a/Blue in green.roadie.json")),
            "Blue in green"
        );
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let dir = Scratch::new("free");
        let first = free_path(&dir.0, "Untitled", SONG_EXTENSION);
        fs::write(&first, "x").unwrap();
        let second = free_path(&dir.0, "Untitled", SONG_EXTENSION);
        assert_eq!(second.file_name().unwrap(), "Untitled 2.roadie.json");
        assert_eq!(
            confirmed_path(&dir.0.join("Untitled")),
            second,
            "never replace what was not confirmed"
        );
        assert_eq!(
            confirmed_path(&first),
            first,
            "the dialog already asked about this one"
        );
    }

    #[test]
    fn saving_replaces_in_one_step_and_leaves_nothing_behind() {
        let dir = Scratch::new("atomic");
        let path = dir.0.join("new folder").join("song.roadie.json");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second, longer").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second, longer");
        assert_eq!(
            fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1,
            "no temporary files left"
        );
    }

    #[test]
    fn a_failed_save_keeps_the_old_file() {
        let dir = Scratch::new("failed");
        // A folder with the song's name cannot be replaced by a file.
        let path = dir.0.join("song.roadie.json");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside"), "precious").unwrap();
        assert!(write_atomic(&path, b"new").is_err());
        assert_eq!(fs::read(path.join("inside")).unwrap(), b"precious");
        assert_eq!(
            fs::read_dir(&dir.0).unwrap().count(),
            1,
            "the temporary file is cleaned up"
        );
    }

    #[test]
    fn damaged_settings_fall_back_to_defaults() {
        let dir = Scratch::new("settings");
        let places = Places::under(&dir.0);
        assert_eq!(Settings::load(&places), Settings::default());
        fs::write(&places.settings, "{ not json").unwrap();
        assert_eq!(Settings::load(&places), Settings::default());
        let kept = dir.0.join("damaged settings.json");
        assert_eq!(
            fs::read(kept).unwrap(),
            b"{ not json",
            "own sounds may be in it"
        );
        let settings = Settings {
            midi_port: Some("Jamstik 1".into()),
            window: Some([1200.0, 800.0]),
            ..Default::default()
        };
        write_atomic(&places.settings, &settings.to_bytes().unwrap()).unwrap();
        assert_eq!(Settings::load(&places), settings);
    }

    #[test]
    fn huge_files_are_refused_before_they_are_read() {
        let dir = Scratch::new("huge");
        let path = dir.0.join("Huge.roadie.json");
        let file = fs::File::create(&path).unwrap();
        // Only claims to be that long; nothing is written.
        file.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
        drop(file);
        for reply in [read_song(path.clone()), read_sounds(&path)] {
            let Reply::Failed(why) = reply else {
                panic!("{reply:?}");
            };
            assert!(
                why.contains("Huge") && why.contains("larger than 50 MB"),
                "{why}"
            );
        }
        let small = dir.0.join("small");
        fs::write(&small, "12345").unwrap();
        assert_eq!(read_up_to(&small, 5).unwrap(), b"12345");
        let too_large = read_up_to(&small, 4).unwrap_err();
        assert_eq!(too_large.kind(), io::ErrorKind::FileTooLarge);
        fs::write(&small, [0xff, 0xfe, 0]).unwrap();
        assert!(matches!(read_sounds(&small), Reply::Failed(why) if why.contains("not a file")));
        assert!(matches!(read_song(small), Reply::Failed(why) if why.contains("not a")));
    }

    #[test]
    fn a_song_is_called_by_its_file_or_its_name() {
        let recovery = |path: Option<&str>, song: &str| Recovery {
            path: path.map(PathBuf::from),
            unsaved: true,
            song: song.into(),
        };
        let title = |path, song: &str| recovery(path, song).title();
        let song = "{\"version\":1,\"name\":\"A \\\"loud\\\" one\",\"tracks\":[]}";
        assert_eq!(title(Some("x/Blue.roadie.json"), song), "Blue");
        assert_eq!(title(None, song), "A \"loud\" one");
        for strange in ["", "{", "{\"name\":", "{\"name\":7}", "{\"name\":\"\"}"] {
            assert_eq!(title(None, strange), "Untitled", "{strange}");
        }
        assert_eq!(title(None, &"é".repeat(9000)), "Untitled");
        let real = Session::new().to_json();
        assert_eq!(title(None, &real), "Untitled");
    }

    #[test]
    fn how_many_ideas_to_ask_for_is_remembered() {
        let mut ai = AiSettings::default();
        assert_eq!(ai.ideas(), 3, "as long as nobody has said otherwise");
        ai.ideas = 1;
        let again: AiSettings = serde_json::from_slice(&serde_json::to_vec(&ai).unwrap()).unwrap();
        assert_eq!(again.ideas(), 1);
        ai.ideas = 200;
        assert_eq!(ai.ideas(), 3, "somebody has been at the file");
    }

    #[test]
    fn a_part_nobody_understands_costs_only_itself() {
        let dir = Scratch::new("newer");
        let places = Places::under(&dir.0);
        let newer = r#"{"session": "mine", "ai": {"provider": "somethingNew", "link": true}}"#;
        fs::write(&places.settings, newer).unwrap();
        let settings = Settings::load(&places);
        assert_eq!(
            (settings.session.as_str(), settings.ai),
            ("mine", AiSettings::default())
        );
    }

    #[test]
    fn the_answer_format_is_remembered_per_model() {
        let mut ai = AiSettings::default();
        let service = |model: &str| Service {
            provider: Provider::Custom,
            model: model.into(),
            address: "http://localhost:1/v1".into(),
        };
        assert_eq!(ai.format_of(&service("a")), None);
        ai.remember_format(&service("a"), SchemaMode::Schema);
        ai.remember_format(&service("a"), SchemaMode::Words);
        ai.remember_format(&service("b"), SchemaMode::Json);
        assert_eq!(ai.format_of(&service("a")), Some(SchemaMode::Words));
        assert_eq!(ai.formats.len(), 2);
        (0..100).for_each(|i| ai.remember_format(&service(&i.to_string()), SchemaMode::Json));
        assert_eq!(ai.formats.len(), AiSettings::FORMATS);
    }

    #[test]
    fn recent_songs_are_newest_first_and_skip_other_files() {
        let dir = Scratch::new("recent");
        let places = Places::under(&dir.0);
        write_atomic(&places.songs.join("Old.roadie.json"), b"{}").unwrap();
        thread::sleep(Duration::from_millis(30));
        write_atomic(&places.songs.join("New.roadie.json"), b"{}").unwrap();
        write_atomic(&places.songs.join("mix.wav"), b"RIFF").unwrap();
        let mut settings = Settings::default();
        settings.remember_song(&places.songs.join("New.roadie.json"), &places);
        settings.remember_song(&dir.0.join("Gone.roadie.json"), &places);
        let titles: Vec<String> = recent_songs(&places, &settings)
            .into_iter()
            .map(|s| s.title)
            .collect();
        assert_eq!(titles, ["New", "Old"]);
    }

    #[test]
    fn the_clerk_saves_in_order_and_finishes_before_it_goes() {
        let dir = Scratch::new("clerk");
        let old = dir.0.join("Before.roadie.json");
        let new = dir.0.join("After.roadie.json");
        let clerk = Clerk::start(|| {});
        clerk.save_song(old.clone(), None, "one".into(), 1);
        clerk.save_song(new.clone(), Some(old.clone()), "two".into(), 2);
        drop(clerk);
        assert_eq!(fs::read(&new).unwrap(), b"two");
        assert!(!old.exists(), "a renamed song moves");
    }

    #[test]
    fn empty_keep_is_refused_without_replacing_existing_file() {
        let dir = Scratch::new("keep-empty");
        let target = dir.0.join("settings.json");
        write_atomic(&target, b"{\"ok\":true}").unwrap();
        let clerk = Clerk::start(|| {});
        clerk.keep(&target, Vec::new());
        drop(clerk);
        assert_eq!(fs::read(&target).unwrap(), b"{\"ok\":true}");
        assert!(matches!(
            run(Errand::Keep {
                path: target,
                contents: Vec::new(),
            }),
            Some(Reply::Failed(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_do_not_produce_empty_settings_or_recovery() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let dir = Scratch::new("non-utf8");
        let places = Places::under(&dir.0);
        let bad = PathBuf::from(OsStr::from_bytes(b"/tmp/\xff/song.roadie.json"));
        let mut settings = Settings::default();
        settings.remember_song(&bad, &places);
        assert!(settings.elsewhere.is_empty());
        settings.elsewhere.push(bad.clone());
        assert!(settings.to_bytes().is_none());
        let recovery = Recovery {
            path: Some(bad),
            unsaved: true,
            song: "{}".into(),
        };
        assert!(recovery.to_bytes().is_none());
    }

    #[test]
    fn unreadable_settings_disable_writes() {
        let dir = Scratch::new("unreadable");
        let places = Places::under(&dir.0);
        fs::create_dir(&places.settings).unwrap();
        let (settings, writable) = Settings::load_checked(&places);
        assert_eq!(settings, Settings::default());
        assert!(!writable);
    }

    #[test]
    fn unknown_settings_fields_round_trip() {
        let dir = Scratch::new("roundtrip-unknown");
        let places = Places::under(&dir.0);
        let newer = r#"{
            "session": "mine",
            "futureTop": {"nested": 42},
            "ai": {"provider": "somethingNew", "link": true, "futureAi": "keep"}
        }"#;
        fs::write(&places.settings, newer).unwrap();
        let mut settings = Settings::load(&places);
        settings.midi_port = Some("Guitar".into());
        let saved: serde_json::Value =
            serde_json::from_slice(&settings.to_bytes().unwrap()).unwrap();
        assert_eq!(saved["futureTop"]["nested"], 42);
        assert_eq!(saved["ai"]["provider"], "somethingNew");
        assert_eq!(saved["ai"]["futureAi"], "keep");
        assert_eq!(saved["midiPort"], "Guitar");

        let with_known_ai = r#"{
            "ai": {"link": true, "futureAi": "keep-valid"}
        }"#;
        fs::write(&places.settings, with_known_ai).unwrap();
        let mut settings = Settings::load(&places);
        settings.ai.ideas = 2;
        let saved: serde_json::Value =
            serde_json::from_slice(&settings.to_bytes().unwrap()).unwrap();
        assert_eq!(saved["ai"]["ideas"], 2);
        assert_eq!(saved["ai"]["futureAi"], "keep-valid");
    }
}
