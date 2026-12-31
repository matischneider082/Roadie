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
//!
//! The songs folder is often shared between computers, so a song's file can change without this app. A [`Seen`]
//! remembers what the app last read or wrote there, and saving never replaces anything else: then both versions
//! are kept.

use crate::{
    host::{
        keys::KeyRing,
        system::{app_folder, APP, NAME},
    },
    moving::OLD_SONG_EXTENSIONS,
};
use rh_ai::{provider::SchemaMode, Provider, Service};
use rh_model::Action;
use rh_session::{Made, Session, TrackFiles, TrackNow, MAX_FILE_BYTES, NOTHING_TO_EXPORT};
use serde::{de::IgnoredAny, Deserialize, Deserializer, Serialize};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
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
/// Windows renames no folder while something looks into one of its files. A virus scanner that finds a gigabyte
/// of new audio takes its time, and all that audio took minutes to make.
const FOLDER_PATIENCE: Duration = Duration::from_secs(30);
/// For a single file. Whoever looks into one of ours is soon done with it.
const FILE_PATIENCE: Duration = Duration::from_millis(600);
/// For how long the window may stand still while the disk is asked about a song's file. A disk in this computer
/// answers at once. A drive in the network may be asleep, and a cloud service may have to fetch the file first.
const LOOK_PATIENCE: Duration = Duration::from_millis(800);
/// Files nobody wants any more can also be deleted at the next start.
const CLEARING_PATIENCE: Duration = Duration::from_secs(3);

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

pub use rh_session::file_stem;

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
    free(folder, stem, &format!(".{extension}"))
}

/// The same for a folder.
fn free_folder(folder: &Path, name: &str) -> PathBuf {
    free(folder, name, "")
}

fn free(folder: &Path, stem: &str, ending: &str) -> PathBuf {
    let mut free = free_names(folder, stem, ending);
    free.next().expect("there is always a free number")
}

fn free_names<'a>(
    folder: &'a Path,
    stem: &'a str,
    ending: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    let names = (1..).map(move |n| match n {
        1 => folder.join(format!("{stem}{ending}")),
        n => folder.join(format!("{stem} {n}{ending}")),
    });
    names.filter(|p| !p.exists())
}

// ---------------------------------------------------------------- a song's file

/// What a file held, short enough to remember: its length and a hash of its bytes.
///
/// It is kept on disk, so it has to come out the same in every version. Rust's own hashers promise that to nobody.
/// This one is FNV-1a with 64 bits. It tells versions of a song apart; it is no protection against forgery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    length: u64,
    hash: u64,
}

impl Default for Seen {
    /// Of nothing.
    fn default() -> Self {
        Self {
            length: 0,
            hash: 0xcbf2_9ce4_8422_2325,
        }
    }
}

impl Seen {
    pub fn of(bytes: &[u8]) -> Self {
        let mut seen = Self::default();
        seen.add(bytes);
        seen
    }

    fn add(&mut self, bytes: &[u8]) {
        self.length += bytes.len() as u64;
        for byte in bytes {
            self.hash = (self.hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

impl Write for Seen {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.add(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Where a song is saved, as far as this app knows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SongFile {
    pub path: Option<PathBuf>,
    /// The song's name when `path` was chosen; a renamed song moves to a new file name.
    pub name: String,
    /// What this app last read or wrote there. Nothing else may be replaced without asking.
    pub seen: Option<Seen>,
}

/// What there is to see of a song's file, for the thread that draws, which cannot wait long for the answer.
pub enum Look {
    /// The bytes, and what to remember of them.
    Holds(Vec<u8>, Seen),
    /// More than any song has.
    TooLarge,
    /// Moved or deleted.
    Gone,
    /// Nobody can tell right now.
    Unknown,
}

impl Look {
    pub fn at(path: &Path) -> Self {
        let (answer, answers) = mpsc::channel();
        let path = path.to_path_buf();
        // It is over when the disk answers. After a while nobody waits for that, not even the end of the program.
        let look = move || {
            let _ = answer.send(Self::in_peace(&path));
        };
        let _ = thread::Builder::new().name("look".into()).spawn(look);
        let look = answers.recv_timeout(LOOK_PATIENCE);
        look.unwrap_or(Self::Unknown)
    }

    fn in_peace(path: &Path) -> Self {
        use io::ErrorKind::{FileTooLarge, NotFound};
        match read_seen(path) {
            Ok((bytes, seen)) => Self::Holds(bytes, seen),
            Err(e) if e.kind() == FileTooLarge => Self::TooLarge,
            // When its folder is gone too, it is rather a drive that is away.
            Err(e) if e.kind() == NotFound && folder_of(path).is_dir() => Self::Gone,
            Err(_) => Self::Unknown,
        }
    }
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

/// The bytes of a song, and what to remember of them.
pub fn read_seen(path: &Path) -> io::Result<(Vec<u8>, Seen)> {
    let bytes = read_up_to(path, MAX_FILE_BYTES)?;
    let seen = Seen::of(&bytes);
    Ok((bytes, seen))
}

/// The text of a song or a file with sounds.
fn read_text(path: &Path) -> io::Result<String> {
    as_text(read_up_to(path, MAX_FILE_BYTES)?)
}

fn as_text(bytes: Vec<u8>) -> io::Result<String> {
    String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// Replace a file in one step: write beside it, flush to disk, then rename over it.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let temporary = write_temporary(folder_of(path), contents)?;
    or_delete(&temporary, rename_patiently(&temporary, path))
}

/// Everything slow about writing a file. It still has to get its name.
fn write_temporary(folder: &Path, contents: &[u8]) -> io::Result<PathBuf> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    fs::create_dir_all(folder)?;
    let unique = format!(
        ".saving-{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let temporary = folder.join(unique);
    or_delete(&temporary, write_and_flush(&temporary, contents))?;
    Ok(temporary)
}

fn or_delete<T, E>(temporary: &Path, result: Result<T, E>) -> Result<T, E> {
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

/// Write a song under the first name that is free, `folder/stem.roadie.json` or one with a number. Taking the name
/// is one step, so a file that arrives from another computer at the same moment is not replaced.
fn write_new_song(folder: &Path, stem: &str, contents: &[u8]) -> io::Result<PathBuf> {
    let temporary = write_temporary(folder, contents)?;
    let ending = format!(".{SONG_EXTENSION}");
    let taken = free_names(folder, stem, &ending)
        .find_map(|path| match fs::File::create_new(&path) {
            Ok(_) => Some(Ok(path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
            Err(e) => Some(Err(e)),
        })
        .expect("there is always a free number");
    let path = or_delete(&temporary, taken)?;
    let named = or_delete(&temporary, rename_patiently(&temporary, &path));
    if named.is_err() {
        // Give the name back, which so far is an empty file.
        remove_known(&path, Some(Seen::default()));
    }
    named.map(|()| path)
}

/// Why a song's own file was not replaced.
#[derive(Debug)]
enum Spared {
    /// It holds something this app has not seen.
    Changed,
    /// Nobody can tell what it holds.
    Unreadable(io::Error),
    /// The usual reasons.
    Failed(io::Error),
}

/// Replace a song's file, but only while it holds one of `known`. One that is gone is no obstacle.
///
/// No system can replace a file on the condition that it still holds the same. So everything slow is done before
/// the look, and whoever holds the file and makes us wait may be changing it, so each attempt looks again. What is
/// left is the moment between the look and the rename right after it.
fn replace_known(path: &Path, known: &[Seen], contents: &[u8]) -> Result<(), Spared> {
    let temporary = write_temporary(folder_of(path), contents).map_err(Spared::Failed)?;
    let (mut has_looked, mut is_known) = (false, false);
    let attempt = || {
        has_looked = false;
        is_known = holds_known(path, known)?;
        has_looked = true;
        if is_known {
            fs::rename(&temporary, path)
        } else {
            Ok(())
        }
    };
    let result = match patiently(FILE_PATIENCE, || true, attempt) {
        Ok(()) if is_known => Ok(()),
        Ok(()) => Err(Spared::Changed),
        Err(e) if has_looked => Err(Spared::Failed(e)),
        Err(e) => Err(Spared::Unreadable(e)),
    };
    or_delete(&temporary, result)
}

/// Whether nothing unknown is lost with this file: it holds one of `known`, or it is gone.
fn holds_known(path: &Path, known: &[Seen]) -> io::Result<bool> {
    match look_for_known(path, known) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        result => result,
    }
}

fn look_for_known(path: &Path, known: &[Seen]) -> io::Result<bool> {
    let file = fs::File::open(path)?;
    let info = file.metadata()?;
    // So nothing is read that is larger than what was seen.
    if !known.iter().any(|seen| seen.length == info.len()) {
        return Ok(false);
    }
    let mut now = Seen::default();
    io::copy(&mut file.take(info.len() + 1), &mut now)?;
    // Another file may have come in its place while this one was read.
    let after = fs::metadata(path)?;
    let same_file = after.len() == info.len() && after.modified().ok() == info.modified().ok();
    Ok(same_file && known.contains(&now))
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
    let mut pause = Duration::from_millis(50);
    loop {
        match fs::read(path) {
            Err(e) if is_in_use(&e) && pause < Duration::from_secs(1) => {
                thread::sleep(pause);
                pause *= 2;
            }
            result => return result,
        }
    }
}

/// Windows says that another program uses the file, or a part of it.
fn is_in_use(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33))
}

fn rename_patiently(from: &Path, to: &Path) -> io::Result<()> {
    patiently(FILE_PATIENCE, || true, || fs::rename(from, to))
}

/// Cloud sync and virus scanners hold files open for a while. Try again until they let go, `most` is over or
/// `keep_going`, asked after each time that failed, says no.
fn patiently(
    most: Duration,
    mut keep_going: impl FnMut() -> bool,
    mut attempt: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    use io::ErrorKind::{DirectoryNotEmpty, PermissionDenied};
    // A deleted file is still in its folder until the last program closes it.
    let held =
        |e: &io::Error| is_in_use(e) || matches!(e.kind(), PermissionDenied | DirectoryNotEmpty);
    let since = Instant::now();
    let mut pause = Duration::from_millis(20);
    loop {
        match attempt() {
            Err(e) if held(&e) && since.elapsed() < most && keep_going() => {
                thread::sleep(pause);
                pause = (2 * pause).min(Duration::from_millis(250));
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
    /// What the app last saw in that file. Versions before this one did not say, and what a later one says is not
    /// worth losing the song for.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    pub seen: Option<Seen>,
    /// What the player has not heard yet, because the window was closed too soon.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub unsaid: Vec<String>,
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
        let is_safe = !self.unsaved && self.path.as_ref().is_some_and(|p| self.is_in(p));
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

    /// Whether this file still holds what the app last saw there. Another computer may have saved something else.
    /// The song may be one that takes the app down, so nobody tries to understand it here. When nobody can tell
    /// soon, the answer is no, and the song is kept.
    fn is_in(&self, path: &Path) -> bool {
        let known = [self.seen, Some(Seen::of(self.song.as_bytes()))];
        matches!(Look::at(path), Look::Holds(_, now) if known.contains(&Some(now)))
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
    /// A folder with a WAV file for each track.
    Tracks,
}

/// What the [`Clerk`] reports back.
#[derive(Debug)]
pub enum Reply {
    /// A song was read; `text` still has to be understood by the session.
    Opened {
        path: PathBuf,
        text: String,
        seen: Seen,
    },
    /// Where to save, picked in the dialog.
    SaveTo(PathBuf),
    /// The user closed a dialog without choosing.
    Cancelled,
    /// The song is on disk as it was at `revision`.
    Saved {
        /// See [`Save::song`].
        song: u32,
        /// Where it is now. Not always where it was meant to go.
        file: SongFile,
        revision: u32,
        /// For the player.
        words: String,
        /// They say more than that it is saved.
        is_news: bool,
    },
    /// What was in the song's file and in the one that was chosen is still there.
    NotSaved {
        song: u32,
        /// The one that the song still belongs to, if any.
        file: SongFile,
        /// Why.
        words: String,
    },
    /// The export of tracks makes this one now.
    Exporting(TrackNow),
    /// `about` says more than the name of the file or the folder does.
    Exported {
        path: PathBuf,
        about: Option<String>,
    },
    /// By the player. Says whether anything is left of it.
    ExportStopped(String),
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
    SaveSong(Save),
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
    ClearUp {
        folder: PathBuf,
    },
}

/// A song to be saved.
pub struct Save {
    /// A number for the song that is open. Another song has another one.
    pub song: u32,
    /// Where it is saved so far.
    pub file: SongFile,
    /// Picked in the dialog, which has asked about a file that is already there.
    pub chosen: Option<PathBuf>,
    /// For a song that has no file yet.
    pub folder: PathBuf,
    /// Of the song, now.
    pub name: String,
    pub text: String,
    pub revision: u32,
}

/// Does everything slow in the background: one thread for the disk, in order, and a passing one for
/// each dialog and export. `done` runs after every reply, to wake the UI.
pub struct Clerk {
    errands: Option<Sender<Errand>>,
    replies_tx: Sender<Reply>,
    replies: Receiver<Reply>,
    thread: Option<JoinHandle<()>>,
    /// The latest export of tracks, and what stops it.
    tracks: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
    done: Arc<dyn Fn() + Send + Sync>,
}

impl Clerk {
    pub fn start(done: impl Fn() + Send + Sync + 'static) -> Self {
        let done: Arc<dyn Fn() + Send + Sync> = Arc::new(done);
        let (errands, inbox) = mpsc::channel();
        let (replies_tx, replies) = mpsc::channel();
        let (out, wake) = (replies_tx.clone(), done.clone());
        let thread = thread::Builder::new()
            .name("files".into())
            .spawn(move || {
                // Settings and recovery are written again and again; complain once per trouble.
                let mut complained = false;
                let mut last_saved = None;
                for errand in inbox {
                    let quiet = matches!(errand, Errand::Keep { .. });
                    let reply = run(errand, &mut last_saved);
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
            tracks: None,
            done,
        }
    }

    pub fn next_reply(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }

    /// Like [`Clerk::next_reply`], but wait for one. `None` when there will not be any, because the thread is gone.
    pub fn wait_for_reply(&self) -> Option<Reply> {
        loop {
            match self.replies.recv_timeout(Duration::from_millis(20)) {
                Ok(reply) => return Some(reply),
                Err(_) if self.thread.as_ref().is_some_and(|t| !t.is_finished()) => {}
                Err(_) => return self.next_reply(),
            }
        }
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

    /// Save a song: to the file that was chosen, or else its own, or else a new one. A renamed song gets a new
    /// file, and its old one is removed. Answers with [`Reply::Saved`] or [`Reply::NotSaved`].
    ///
    /// What another computer has put in one of these files in the meantime stays, see [`Seen`].
    pub fn save_song(&self, save: Save) {
        self.send(Errand::SaveSong(save));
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

    /// Delete what is left in this folder of exports that never got to their end.
    pub fn clear_up(&self, folder: &Path) {
        self.send(Errand::ClearUp {
            folder: folder.into(),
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

    /// Write the notes of a song to a fresh MIDI file in `folder`. `settings` come from
    /// `Session::settings_json`.
    pub fn export_midi(&self, song: String, settings: String, folder: PathBuf, stem: String) {
        self.aside("export", move || {
            let bytes = reopened(song, &settings).export_midi();
            write_export(&folder, &stem, "mid", &bytes)
        });
    }

    /// The same with a WAV file of the whole song.
    pub fn export_wav(&self, song: String, settings: String, folder: PathBuf, stem: String) {
        self.aside("export", move || {
            let bytes = reopened(song, &settings).export_wav(WAV_RATE);
            if bytes.is_empty() {
                return Reply::ExportFailed(NOTHING_TO_EXPORT.into());
            }
            write_export(&folder, &stem, "wav", &bytes)
        });
    }

    /// Render every track that can be heard to a WAV file of its own, all of them in a fresh folder in
    /// `folder`. [`Reply::Exporting`] tells how far it is.
    pub fn export_tracks(&mut self, song: String, settings: String, folder: PathBuf) {
        let stop = Arc::new(AtomicBool::new(false));
        let (out, wake, stopped) = (self.replies_tx.clone(), self.done.clone(), stop.clone());
        let thread = self.aside("export", move || {
            let report = |now| {
                let _ = out.send(Reply::Exporting(now));
                wake();
            };
            let keep_going = || !stopped.load(Ordering::Relaxed);
            write_tracks(&reopened(song, &settings), &folder, report, keep_going)
        });
        self.tracks = thread.map(|thread| (stop, thread));
    }

    /// End the export of tracks. [`Reply::ExportStopped`] says when it has cleared up, unless it was finished
    /// first.
    pub fn stop_export(&self) {
        if let Some((stop, _)) = &self.tracks {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn send(&self, errand: Errand) {
        if let Some(errands) = &self.errands {
            let _ = errands.send(errand);
        }
    }

    fn aside(
        &self,
        name: &str,
        work: impl FnOnce() -> Reply + Send + 'static,
    ) -> Option<JoinHandle<()>> {
        let (out, wake) = (self.replies_tx.clone(), self.done.clone());
        let work = move || {
            let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .unwrap_or_else(|_| {
                    Reply::ExportFailed("Something went wrong while working on that file.".into())
                });
            let _ = out.send(reply);
            wake();
        };
        let thread = thread::Builder::new().name(name.into()).spawn(work);
        if thread.is_err() {
            let _ = self.replies_tx.send(Reply::Failed(
                "The computer is too busy right now. Try again.".into(),
            ));
        }
        thread.ok()
    }
}

impl Drop for Clerk {
    /// Finishes everything already asked for, but for tracks, which would take minutes. They only get the time
    /// to clear away what there is of them.
    fn drop(&mut self) {
        self.errands = None;
        self.stop_export();
        if let Some((_, thread)) = self.tracks.take() {
            let _ = thread.join();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The song that was saved last, by its number, and where it is now. When the player saves twice in a row, the
/// second time is asked for before the window has heard what became of the first.
type LastSaved = Option<(u32, SongFile)>;

fn run(errand: Errand, last_saved: &mut LastSaved) -> Option<Reply> {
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
        Errand::SaveSong(save) => Some(save.carry_out(last_saved)),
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
        Errand::ClearUp { folder } => {
            Unfinished::sweep(&folder);
            None
        }
    }
}

impl Save {
    fn carry_out(mut self, last: &mut LastSaved) -> Reply {
        if let Some((_, file)) = last.as_ref().filter(|(song, _)| *song == self.song) {
            self.file = file.clone();
        }
        let song = self.song;
        match self.write() {
            Ok((path, news)) => {
                let words = format!("Saved \"{}\".", song_title(&path));
                let file = SongFile {
                    path: Some(path),
                    seen: Some(Seen::of(self.text.as_bytes())),
                    name: self.name,
                };
                *last = Some((song, file.clone()));
                Reply::Saved {
                    song,
                    file,
                    revision: self.revision,
                    is_news: news.is_some(),
                    words: news.unwrap_or(words),
                }
            }
            Err(words) => {
                // The player wanted a second file, so the first one is to stay as it is. From here on the song has
                // none. Otherwise the next save would take it for a renamed song and remove that first one.
                let is_apart = self.chosen.is_some() && self.chosen != self.file.path;
                let file = if is_apart {
                    SongFile::default()
                } else {
                    self.file
                };
                *last = Some((song, file.clone()));
                Reply::NotSaved { song, file, words }
            }
        }
    }

    /// Where the song is now, and what to tell the player when there is more to say than that it is saved.
    fn write(&self) -> Result<(PathBuf, Option<String>), String> {
        let contents = self.text.as_bytes();
        if let Some(path) = &self.chosen {
            return match write_atomic(path, contents) {
                Ok(()) => Ok((path.clone(), None)),
                Err(e) => Err(explain("save", path, &e)),
            };
        }
        let new = |folder: &Path, stem: &str| {
            write_new_song(folder, stem, contents)
                .map_err(|e| explain("save", &folder.join(format!("{stem}.{SONG_EXTENSION}")), &e))
        };
        let Some(old) = &self.file.path else {
            return new(&self.folder, &file_stem(&self.name)).map(|path| (path, None));
        };
        let (folder, title) = (folder_of(old), song_title(old));
        // Its drive may be away. A new folder in that place would hide under the drive once that is back.
        if folder != self.folder && !folder.is_dir() {
            return Err(format!(
                "Could not save \"{title}\". Its folder is not there right now. Try again when it is back, or \
                 choose \"Save as\"."
            ));
        }
        if self.name != self.file.name && title == file_stem(&self.file.name) {
            let path = new(folder, &file_stem(&self.name))?;
            let news = (!remove_known(old, self.file.seen)).then(|| {
                format!(
                    "Saved \"{}\". \"{title}\" was kept too, because it may hold another version.",
                    song_title(&path)
                )
            });
            return Ok((path, news));
        }
        // Nothing is lost either when the file holds just what is about to be written.
        let known = [Some(Seen::of(contents)), self.file.seen];
        let known: Vec<Seen> = known.into_iter().flatten().collect();
        match replace_known(old, &known, contents) {
            Ok(()) => Ok((old.clone(), None)),
            Err(Spared::Changed) => {
                let path = new(folder, &title)?;
                let words = format!(
                    "\"{title}\" was changed somewhere else, so your song was saved as \"{}\". Both versions are kept.",
                    song_title(&path)
                );
                Ok((path, Some(words)))
            }
            Err(Spared::Unreadable(e)) => Err(format!(
                "{} So your song was not saved there. Try again, or choose \"Save as\".",
                explain("read", old, &e)
            )),
            Err(Spared::Failed(e)) => Err(explain("save", old, &e)),
        }
    }
}

/// Remove a file that a song has moved away from. False when it is still there because nobody knows what is in it.
/// As with [`replace_known`], the moment between the look and the removal is left.
fn remove_known(path: &Path, seen: Option<Seen>) -> bool {
    let is_known = holds_known(path, seen.as_slice()).unwrap_or(false);
    if is_known {
        let _ = fs::remove_file(path);
    }
    is_known
}

// ---------------------------------------------------------------- exports

/// The song that is open, in a session of its own.
fn reopened(song: String, settings: &str) -> Session {
    let mut session = Session::new();
    session.load_settings(settings);
    session.dispatch(Action::LoadProject { json: song });
    session
}

fn write_export(folder: &Path, stem: &str, extension: &str, bytes: &[u8]) -> Reply {
    let path = free_path(folder, stem, extension);
    match write_atomic(&path, bytes) {
        Ok(()) => Reply::Exported { path, about: None },
        Err(e) => Reply::ExportFailed(explain("write", &path, &e)),
    }
}

/// The files go into a folder under another name, which gets the right one when all of them are there. So what
/// carries the name of the song is always complete.
fn write_tracks(
    session: &Session,
    folder: &Path,
    report: impl Fn(TrackNow),
    keep_going: impl Fn() -> bool,
) -> Reply {
    let mut files = match session.track_files(WAV_RATE) {
        Ok(files) => files,
        Err(reason) => return Reply::ExportFailed(reason.into()),
    };
    let unfinished = match Unfinished::new(folder) {
        Ok(unfinished) => unfinished,
        Err(e) => {
            let path = folder.join(files.folder());
            return Reply::ExportFailed(explain("write", &path, &e));
        }
    };
    let mut wav = vec![];
    let mut last = None;
    while let Some(now) = files.now() {
        let path = unfinished.folder.join(&now.file);
        report(now.clone());
        last = Some(now);
        let done = match files.make(&mut wav, &keep_going) {
            Made::File => write_and_flush(&path, &wav),
            Made::TooLoud => patiently(FOLDER_PATIENCE, &keep_going, || unfinished.empty()),
            Made::Stopped => return unfinished.stopped(),
        };
        // Writing takes a moment as well.
        if !keep_going() {
            return unfinished.stopped();
        }
        if let Err(e) = done {
            return unfinished.failed(explain("write", &path, &e));
        }
    }
    let mut told = false;
    let wait = || {
        if let Some(last) = last.as_ref().filter(|_| !told) {
            told = true;
            report(TrackNow {
                note: Some(FOLDER_HELD),
                ..last.clone()
            });
        }
        keep_going()
    };
    hand_over(unfinished, &files, FOLDER_PATIENCE, wait, |from, to| {
        fs::rename(from, to)
    })
}

const FOLDER_HELD: &str =
    "All files are made. Another program is still using them, so their folder has no name yet.";

/// Everything is made. `wait` is asked whether to go on each time the folder could not get its name.
fn hand_over(
    unfinished: Unfinished,
    files: &TrackFiles,
    patience: Duration,
    mut wait: impl FnMut() -> bool,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Reply {
    let inside = unfinished.folder.parent().unwrap_or(Path::new("."));
    let mut path = PathBuf::new();
    let mut stopped = false;
    let keep_going = || {
        stopped = !wait();
        !stopped
    };
    let named = patiently(patience, keep_going, || {
        path = free_folder(inside, files.folder());
        rename(&unfinished.folder, &path)
    });
    let mut about = files.summary();
    match named {
        Ok(()) => {
            unfinished.keep();
        }
        Err(_) if stopped => return unfinished.stopped(),
        // Under whatever name, this is what the player has waited for.
        Err(_) if unfinished.folder.is_dir() => {
            about += " Their folder could not be renamed, so it still has the name it was made under. You can \
                      give it another one later.";
            path = unfinished.keep();
        }
        Err(e) => return unfinished.failed(explain("write", &path, &e)),
    }
    Reply::Exported {
        path,
        about: Some(about),
    }
}

/// A folder that is gone with everything in it when this is dropped, unless its files are to be kept. The full
/// stop hides it on macOS and Linux.
struct Unfinished {
    folder: PathBuf,
    /// Beside the folder is a file that is locked for as long as somebody works on it. If the program dies, the
    /// file is still there, but no longer locked. None when all is settled.
    lock: Option<fs::File>,
}

impl Unfinished {
    const START: &str = ".tracks-";
    const FOLDER: &str = "tmp";
    const LOCK: &str = "lock";

    fn new(inside: &Path) -> io::Result<Self> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        fs::create_dir_all(inside)?;
        Self::sweep(inside);
        loop {
            let (id, n) = (std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
            let folder = inside.join(format!("{}{id}-{n}.{}", Self::START, Self::FOLDER));
            match Self::begin(folder) {
                // An earlier program had the same number, and left something behind.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                result => return result,
            }
        }
    }

    fn begin(folder: PathBuf) -> io::Result<Self> {
        let beside = folder.with_extension(Self::LOCK);
        let lock = fs::File::create_new(&beside)?;
        // On a disk that knows no locks nobody can tell the dead from the living, and `sweep` leaves both alone.
        let _ = lock.lock();
        if let Err(e) = fs::create_dir(&folder) {
            drop(lock);
            let _ = fs::remove_file(beside);
            return Err(e);
        }
        if !beside.exists() {
            // `sweep` in another window came between making the file and locking it, and took it for a leftover. Without
            // it nobody could tell later whose folder this is.
            fs::remove_dir(&folder)?;
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let lock = Some(lock);
        Ok(Self { folder, lock })
    }

    /// Delete what is left of exports that were killed. Another window may be at one right now.
    fn sweep(inside: &Path) {
        for entry in fs::read_dir(inside).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with(Self::START) || path.extension().is_none_or(|e| e != Self::LOCK) {
                continue;
            }
            let Ok(lock) = fs::File::options().read(true).write(true).open(&path) else {
                continue;
            };
            if lock.try_lock().is_err() {
                continue;
            }
            // See `keep`.
            let complete = lock.metadata().map_or(true, |m| m.len() > 0);
            let folder = path.with_extension(Self::FOLDER);
            if !complete {
                let _ = fs::remove_dir_all(&folder);
            }
            // Before letting go of it: whoever waits for the lock looks afterwards whether the file is still there.
            if complete || !folder.exists() {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Throw away the files, but keep the folder. If one is held, the others go all the same.
    fn empty(&self) -> io::Result<()> {
        // Somebody could have put a link to another folder in its place.
        if !fs::symlink_metadata(&self.folder)?.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let mut result = Ok(());
        for entry in fs::read_dir(&self.folder)? {
            result = result.and(fs::remove_file(entry?.path()));
        }
        result
    }

    /// From now on this is the player's. Returns where it was made.
    fn keep(mut self) -> PathBuf {
        if let Some(mut lock) = self.lock.take() {
            // Whatever keeps a folder from being renamed may keep this from being deleted, and then `sweep`
            // finds it.
            let _ = lock.write_all(b"complete");
            drop(lock);
            let _ = fs::remove_file(self.folder.with_extension(Self::LOCK));
        }
        std::mem::take(&mut self.folder)
    }

    fn stopped(self) -> Reply {
        let left = self.throw_away();
        let left = left.unwrap_or_else(|| "None of its files were kept.".into());
        Reply::ExportStopped(format!("The export was cancelled. {left}"))
    }

    fn failed(self, why: String) -> Reply {
        Reply::ExportFailed(match self.throw_away() {
            Some(left) => format!("{why} {left}"),
            None => why,
        })
    }

    /// Returns words about what could not be deleted.
    fn throw_away(mut self) -> Option<String> {
        self.clear();
        let name = self.folder.file_name()?.to_string_lossy();
        self.folder.exists().then(|| {
            format!(
                "Some files could not be deleted yet. Another program may still be using them. They are in \
                 \"{name}\" in your Roadie folder, and Roadie deletes them when it next starts."
            )
        })
    }

    fn clear(&mut self) {
        let Some(lock) = self.lock.take() else {
            return;
        };
        let _ = patiently(
            CLEARING_PATIENCE,
            || true,
            || {
                let _ = self.empty();
                fs::remove_dir_all(&self.folder)
            },
        );
        drop(lock);
        // Otherwise it stays as well, for `sweep`.
        if !self.folder.exists() {
            let _ = fs::remove_file(self.folder.with_extension(Self::LOCK));
        }
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        self.clear();
    }
}

fn read_sounds(path: &Path) -> Reply {
    match read_text(path) {
        Ok(text) => Reply::Sounds(text),
        Err(e) => Reply::Failed(explain("open", path, &e)),
    }
}

fn read_song(path: PathBuf) -> Reply {
    let read = read_seen(&path).and_then(|(bytes, seen)| Ok((as_text(bytes)?, seen)));
    match read {
        Ok((text, seen)) => Reply::Opened { path, text, seen },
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
            seen: None,
            unsaid: Vec::new(),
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
        let save = |name: &str, text: &str| Save {
            song: 1,
            file: SongFile::default(),
            chosen: None,
            folder: dir.0.clone(),
            name: name.into(),
            text: text.into(),
            revision: 1,
        };
        clerk.save_song(save("Before", "one"));
        clerk.save_song(save("After", "two"));
        drop(clerk);
        assert_eq!(fs::read(&new).unwrap(), b"two");
        assert!(!old.exists(), "a renamed song moves");
    }

    /// What is on disk already was written with these numbers.
    #[test]
    fn what_was_seen_is_the_same_in_every_version() {
        for (text, hash) in [
            ("", 0xcbf2_9ce4_8422_2325),
            ("a", 0xaf63_dc4c_8601_ec8c),
            ("foobar", 0x8594_4171_f739_67e8),
        ] {
            let length = text.len() as u64;
            assert_eq!(Seen::of(text.as_bytes()), Seen { length, hash });
        }
        let written = "{\"length\":6,\"hash\":9625390261332436968}";
        let seen: Seen = serde_json::from_str(written).unwrap();
        assert_eq!(seen, Seen::of(b"foobar"));
        assert_eq!(serde_json::to_string(&seen).unwrap(), written);
    }

    #[test]
    fn a_recovery_file_is_read_with_or_without_what_was_seen() {
        let read = |seen: &str| -> Recovery {
            let text = format!("{{\"path\":\"a\",\"unsaved\":false,{seen}\"song\":\"{{}}\"}}");
            serde_json::from_str(&text).unwrap()
        };
        assert_eq!(read("").seen, None, "from before");
        assert_eq!(read("\"seen\":\"in another way\",").seen, None);
        assert!(read("\"unsaid\":7,").unsaid.is_empty());
        let with = Recovery {
            seen: Some(Seen::of(b"{}")),
            unsaid: vec!["Saved somewhere else.".into()],
            ..read("")
        };
        let again: Recovery = serde_json::from_slice(&with.to_bytes().unwrap()).unwrap();
        assert_eq!(again, with);
    }

    /// Song number 1, saved in `file` the last time this app saw it, with `seen` in it.
    fn save(file: &Path, seen: &str, name: &str, text: &str) -> Save {
        Save {
            song: 1,
            file: SongFile {
                path: Some(file.into()),
                name: song_title(file),
                seen: Some(Seen::of(seen.as_bytes())),
            },
            chosen: None,
            folder: "nowhere".into(),
            name: name.into(),
            text: text.into(),
            revision: 1,
        }
    }

    fn carry_out(save: Save) -> (PathBuf, String) {
        match save.carry_out(&mut None) {
            Reply::Saved { file, words, .. } => (file.path.unwrap(), words),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_file_is_only_replaced_while_it_holds_what_was_seen() {
        let dir = Scratch::new("seen");
        let file = dir.0.join("Blue.roadie.json");
        let text = |name: &str| fs::read_to_string(dir.0.join(name)).unwrap();
        fs::write(&file, "one").unwrap();
        assert_eq!(carry_out(save(&file, "one", "Blue", "two")).0, file);
        // As long as before, so only the hash tells.
        fs::write(&file, "six").unwrap();
        let (path, words) = carry_out(save(&file, "two", "Blue", "three"));
        assert_eq!(path, dir.0.join("Blue 2.roadie.json"));
        assert!(words.contains("\"Blue 2\"") && words.ends_with("Both versions are kept."));
        assert_eq!(text("Blue.roadie.json"), "six");
        assert_eq!(text("Blue 2.roadie.json"), "three");
        assert_eq!(inside(&dir.0).len(), 2, "no temporary files left");

        // Nobody has changed anything when it already holds the same.
        assert_eq!(carry_out(save(&file, "two", "Blue", "six")).0, file);
        // A file that is gone is no other version.
        fs::remove_file(&file).unwrap();
        assert_eq!(carry_out(save(&file, "two", "Blue", "four")).0, file);
        assert_eq!(text("Blue.roadie.json"), "four");
        // One that nobody has looked into is.
        let mut unknown = save(&file, "", "Blue", "five");
        unknown.file.seen = None;
        assert_eq!(carry_out(unknown).0, dir.0.join("Blue 3.roadie.json"));
        assert_eq!(text("Blue.roadie.json"), "four");
        // The player has just said yes to this one.
        let mut chosen = save(&file, "", "Blue", "six");
        chosen.chosen = Some(file.clone());
        assert_eq!(carry_out(chosen).0, file);
        assert_eq!(text("Blue.roadie.json"), "six");
    }

    /// Nothing has to be read to know that this is not what was seen, and nothing has to fit into memory.
    #[test]
    fn a_huge_file_in_the_place_of_a_song_stays() {
        let dir = Scratch::new("seen-huge");
        let path = dir.0.join("Blue.roadie.json");
        let length = MAX_FILE_BYTES as u64 + 1;
        fs::File::create(&path).unwrap().set_len(length).unwrap();
        let (saved, _) = carry_out(save(&path, "one", "Blue", "two"));
        assert_eq!(saved, dir.0.join("Blue 2.roadie.json"));
        assert_eq!(fs::metadata(&path).unwrap().len(), length);
    }

    #[test]
    fn a_renamed_song_leaves_a_file_behind_that_was_changed_elsewhere() {
        let dir = Scratch::new("seen-renamed");
        let file = dir.0.join("Blue.roadie.json");
        fs::write(&file, "theirs").unwrap();
        let (path, words) = carry_out(save(&file, "mine", "Green", "newer"));
        assert_eq!(path, dir.0.join("Green.roadie.json"));
        assert_eq!(fs::read(&file).unwrap(), b"theirs");
        assert!(words.starts_with("Saved \"Green\". \"Blue\" was kept"));
        // When it is as it was, the song moves.
        let (path, words) = carry_out(save(&path, "newer", "Red", "newest"));
        assert_eq!(words, "Saved \"Red\".");
        assert_eq!(inside(&dir.0), ["Blue.roadie.json", "Red.roadie.json"]);
        assert_eq!(path, dir.0.join("Red.roadie.json"));
    }

    /// The second one was asked for before anybody knew where the first one went.
    #[test]
    fn a_second_save_follows_the_first() {
        let dir = Scratch::new("seen-twice");
        let file = dir.0.join("Blue.roadie.json");
        fs::write(&file, "theirs").unwrap();
        let mut last = None;
        for text in ["mine", "mine again"] {
            save(&file, "before", "Blue", text).carry_out(&mut last);
        }
        assert_eq!(inside(&dir.0), ["Blue 2.roadie.json", "Blue.roadie.json"]);
        let second = dir.0.join("Blue 2.roadie.json");
        assert_eq!(fs::read(&second).unwrap(), b"mine again");
        // Another song has nothing to do with it.
        let mut other = save(&file, "theirs", "Blue", "other");
        other.song = 2;
        other.carry_out(&mut last);
        assert_eq!(fs::read(&second).unwrap(), b"mine again");
        assert_eq!(fs::read(&file).unwrap(), b"other");
    }

    /// It has another name by then, but it has not moved away from its old file.
    #[test]
    fn a_save_after_a_failed_save_as_leaves_the_old_file_alone() {
        let dir = Scratch::new("seen-apart");
        let file = dir.0.join("Blue.roadie.json");
        fs::write(&file, "one").unwrap();
        // Something is in the way of its folder.
        let blocked = dir.0.join("Blue.roadie.json/Green.roadie.json");
        let mut last = None;
        let mut apart = save(&file, "one", "Green", "two");
        apart.chosen = Some(blocked);
        apart.carry_out(&mut last);
        let mut next = save(&file, "one", "Green", "three");
        next.folder = dir.0.clone();
        next.carry_out(&mut last);
        assert_eq!(inside(&dir.0), ["Blue.roadie.json", "Green.roadie.json"]);
        assert_eq!(fs::read(&file).unwrap(), b"one");
    }

    /// It would hide under the drive once that is back.
    #[test]
    fn nothing_is_put_in_the_place_of_a_drive_that_is_away() {
        let dir = Scratch::new("seen-away");
        let stick = dir.0.join("stick");
        for name in ["Blue", "Green"] {
            let save = save(&stick.join("Blue.roadie.json"), "one", name, "two");
            let reply = save.carry_out(&mut None);
            assert!(!stick.exists(), "{name}: {reply:?}");
        }
        // The folder for songs is another matter: whoever has deleted it gets a new one.
        let songs = dir.0.join("songs");
        let mut save = save(&songs.join("Blue.roadie.json"), "one", "Blue", "two");
        save.folder = songs.clone();
        carry_out(save);
        assert_eq!(inside(&songs), ["Blue.roadie.json"]);
    }

    /// A link that leads to itself: there is something, and nobody can read it.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_not_replaced() {
        let dir = Scratch::new("seen-unreadable");
        let file = dir.0.join("Blue.roadie.json");
        std::os::unix::fs::symlink(&file, &file).unwrap();
        let reply = save(&file, "one", "Blue", "two").carry_out(&mut None);
        let Reply::NotSaved { words, .. } = reply else {
            panic!("{reply:?}");
        };
        assert!(words.starts_with("Could not read \"Blue.roadie.json\""));
        assert!(words.contains("not saved") && words.contains("Save as"));
        assert!(fs::symlink_metadata(&file).unwrap().is_symlink());
        assert_eq!(inside(&dir.0).len(), 1);
        // Nor is it removed when the song moves away from it.
        assert!(!remove_known(&file, Some(Seen::of(b"one"))));
        assert!(fs::symlink_metadata(&file).unwrap().is_symlink());
    }

    #[test]
    fn a_song_that_is_left_behind_is_only_let_go_while_its_file_has_it() {
        let dir = Scratch::new("let-go");
        let places = Places::under(&dir.0);
        let file = dir.0.join("Blue.roadie.json");
        let recovery = Recovery {
            path: Some(file.clone()),
            unsaved: false,
            seen: Some(Seen::of(b"as opened")),
            unsaid: Vec::new(),
            song: "as written".into(),
        };
        let held = Recovery::held_back_file(&places);
        let leave = |text: &str| {
            fs::write(&file, text).unwrap();
            write_atomic(&held, &recovery.to_bytes().unwrap()).unwrap();
            let kept = Recovery::leave_behind(&places);
            assert!(!held.exists());
            kept
        };
        assert_eq!(leave("as opened"), None);
        assert_eq!(leave("as written"), None);
        let kept = leave("something else").unwrap();
        assert_eq!(fs::read(kept).unwrap(), b"as written");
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
            run(
                Errand::Keep {
                    path: target,
                    contents: Vec::new(),
                },
                &mut None
            ),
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
            seen: None,
            unsaid: Vec::new(),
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

    /// One bar on two tracks, and two more tracks with nothing in them.
    fn short_song() -> Session {
        let mut session = Session::new();
        let template = rh_model::Template::SlowSoul;
        session.dispatch(Action::NewProject { template });
        let regions = |s: &Session| -> Vec<u32> {
            let tracks = s.view().project.tracks.iter();
            tracks.flat_map(|t| &t.regions).map(|r| r.id).collect()
        };
        for (i, region) in regions(&session).into_iter().enumerate() {
            session.dispatch(match i {
                0 | 1 => Action::ResizeRegion {
                    region,
                    len: 4 * rh_model::PPQ,
                },
                _ => Action::DeleteRegion { region },
            });
        }
        assert_eq!(regions(&session).len(), 2);
        session
    }

    /// Everything in a folder, what is hidden as well.
    fn inside(folder: &Path) -> Vec<String> {
        let found = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut names: Vec<_> = found
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn tracks_go_into_a_fresh_folder_that_is_complete() {
        let dir = Scratch::new("tracks");
        let session = short_song();
        let names: Vec<String> = {
            let files = session.track_files(WAV_RATE).unwrap();
            files.names().map(str::to_owned).collect()
        };
        for folder in ["Slow soul tracks", "Slow soul tracks 2"] {
            let told = std::cell::RefCell::new(vec![]);
            let report = |now: TrackNow| {
                assert!(!dir.0.join(folder).exists(), "not before it is complete");
                told.borrow_mut().push(now.words);
            };
            match write_tracks(&session, &dir.0, report, || true) {
                Reply::Exported { path, about } => {
                    assert_eq!(path, dir.0.join(folder));
                    let about = about.unwrap();
                    assert!(about.starts_with("Made 2 audio files. Left out"), "{about}");
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(inside(&dir.0.join(folder)), names);
            let told = told.into_inner();
            assert_eq!(told.len(), 2);
            assert!(told[1].starts_with("Track 2 of 2: "), "{told:?}");
        }
        assert_eq!(inside(&dir.0), ["Slow soul tracks", "Slow soul tracks 2"]);
        let first = fs::read(dir.0.join("Slow soul tracks").join(&names[0])).unwrap();
        assert!(first.starts_with(b"RIFF"));
    }

    #[test]
    fn a_set_that_is_too_loud_leaves_only_the_second_making_of_it() {
        let dir = Scratch::new("loud tracks");
        let mut session = short_song();
        session.dispatch(Action::SetMaster { volume: 1.0 });
        for track in session.view().project.tracks.clone() {
            // All faders at the top, and a sound that is as loud as they come.
            let mix = rh_model::Mix {
                volume: 1.0,
                ..track.mix
            };
            let mut patch = track.patch;
            patch.gain_db = 24.0;
            session.dispatch(Action::SetSound {
                track: track.id,
                patch,
            });
            session.dispatch(Action::SetMix {
                track: track.id,
                mix,
            });
        }
        let notes = std::cell::Cell::new(0);
        let report = |now: TrackNow| notes.set(notes.get() + usize::from(now.note.is_some()));
        match write_tracks(&session, &dir.0, report, || true) {
            Reply::Exported { path, about } => {
                assert_eq!(inside(&path).len(), 2);
                assert!(about.unwrap().contains("turned down"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(notes.get(), 2, "made again, and said so");
    }

    #[test]
    fn nothing_is_left_of_an_export_that_did_not_get_to_the_end() {
        let dir = Scratch::new("no tracks");
        let session = short_song();
        // Cancelled during the second track.
        let second = std::cell::Cell::new(false);
        let report = |now: TrackNow| second.set(now.number == 2);
        let reply = write_tracks(&session, &dir.0, report, || !second.get());
        let Reply::ExportStopped(words) = reply else {
            panic!("{reply:?}");
        };
        let nothing = "The export was cancelled. None of its files were kept.";
        assert_eq!(words, nothing);
        assert_eq!(inside(&dir.0), [""; 0]);

        // Something is in the way of the second file.
        let in_the_way = |now: TrackNow| {
            if now.number == 2 {
                fs::create_dir(at_work(&dir.0).join(now.file)).unwrap();
            }
        };
        let reply = write_tracks(&session, &dir.0, in_the_way, || true);
        let Reply::ExportFailed(message) = reply else {
            panic!("{reply:?}");
        };
        assert!(message.starts_with("Could not write \"0"), "{message}");
        assert_eq!(inside(&dir.0), [""; 0]);

        // The program itself breaks down.
        let crash = |now: TrackNow| assert_ne!(now.number, 2, "on purpose");
        let work = || write_tracks(&session, &dir.0, crash, || true);
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err());
        assert_eq!(inside(&dir.0), [""; 0]);

        // There is no folder to be had.
        let file = dir.0.join("file");
        fs::write(&file, "x").unwrap();
        let reply = write_tracks(&session, &file, |_| {}, || true);
        assert!(matches!(reply, Reply::ExportFailed(_)), "{reply:?}");
    }

    /// The folder of an export that is not finished.
    fn at_work(folder: &Path) -> PathBuf {
        let names = inside(folder);
        let one = |end| {
            let mut found = names
                .iter()
                .filter(|n| n.starts_with(".tracks-") && n.ends_with(end));
            let name = found.next().expect("an export under way");
            assert!(found.next().is_none(), "{names:?}");
            folder.join(name)
        };
        let (lock, tmp) = (one(".lock"), one(".tmp"));
        assert_eq!(lock.with_extension("tmp"), tmp);
        tmp
    }

    /// Reads a file as a virus scanner does: on Windows nobody can delete it meanwhile, or rename its folder.
    /// Elsewhere the same comes of a folder that nobody may write to, but for somebody who may do anything.
    struct Scanner {
        _file: fs::File,
        #[cfg(unix)]
        closed: PathBuf,
    }
    impl Scanner {
        /// `closed` is the folder in which nothing can be changed on Unix.
        fn read(file: &Path, closed: &Path) -> Self {
            let mut options = fs::File::options();
            options.read(true);
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1);
            let scanner = Self {
                _file: options.open(file).unwrap(),
                #[cfg(unix)]
                closed: closed.into(),
            };
            Self::allow(closed, 0o555);
            scanner
        }
        #[cfg(unix)]
        fn allow(folder: &Path, mode: u32) {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(folder, fs::Permissions::from_mode(mode));
        }
        #[cfg(not(unix))]
        fn allow(_: &Path, _: u32) {}
    }
    #[cfg(unix)]
    impl Drop for Scanner {
        fn drop(&mut self) {
            Self::allow(&self.closed, 0o755);
        }
    }

    #[test]
    fn it_waits_for_whoever_looks_into_the_files() {
        let dir = Scratch::new("held tracks");
        let scanner = std::cell::RefCell::new(None);
        let report = |now: TrackNow| {
            if now.note.is_some() {
                assert_eq!(now.note, Some(FOLDER_HELD));
                scanner.take();
            } else if now.number == 2 {
                let folder = at_work(&dir.0);
                let first = folder.join(&inside(&folder)[0]);
                *scanner.borrow_mut() = Some(Scanner::read(&first, &dir.0));
            }
        };
        let reply = write_tracks(&short_song(), &dir.0, report, || true);
        scanner.take();
        let Reply::Exported { path, about } = reply else {
            panic!("{reply:?}");
        };
        assert_eq!(path, dir.0.join("Slow soul tracks"));
        assert!(!about.unwrap().contains("renamed"));
        assert_eq!(inside(&dir.0), ["Slow soul tracks"]);
        assert_eq!(inside(&path).len(), 2);
    }

    #[test]
    fn what_cannot_be_deleted_is_named_and_goes_later() {
        let dir = Scratch::new("held leftovers");
        let scanner = std::cell::RefCell::new(None);
        let report = |now: TrackNow| {
            if now.number == 2 {
                let folder = at_work(&dir.0);
                let first = folder.join(&inside(&folder)[0]);
                *scanner.borrow_mut() = Some(Scanner::read(&first, &folder));
            }
        };
        let reply = write_tracks(&short_song(), &dir.0, report, || scanner.borrow().is_none());
        let Reply::ExportStopped(words) = reply else {
            panic!("{reply:?}");
        };
        let left = inside(&dir.0);
        if left.is_empty() {
            assert!(words.ends_with("None of its files were kept."), "{words}");
        } else {
            let name = at_work(&dir.0);
            let name = name.file_name().unwrap().to_string_lossy();
            assert!(
                words.contains(&format!("They are in \"{name}\"")),
                "{words}"
            );
        }
        scanner.take();
        Unfinished::sweep(&dir.0);
        assert_eq!(inside(&dir.0), [""; 0]);
    }

    /// A finished set in a folder that has not got its name.
    fn all_made(dir: &Path) -> (Unfinished, TrackFiles) {
        let files = short_song().track_files(WAV_RATE).unwrap();
        let unfinished = Unfinished::new(dir).unwrap();
        for name in files.names() {
            fs::write(unfinished.folder.join(name), "music").unwrap();
        }
        (unfinished, files)
    }

    #[test]
    fn finished_files_are_kept_when_their_folder_cannot_get_its_name() {
        let dir = Scratch::new("nameless tracks");
        let held = |_: &Path, _: &Path| Err(io::ErrorKind::PermissionDenied.into());

        // Whoever holds them lets go in time.
        let (unfinished, files) = all_made(&dir.0);
        let tries = std::cell::Cell::new(0);
        let twice_held = |from: &Path, to: &Path| {
            tries.set(tries.get() + 1);
            if tries.get() <= 2 {
                held(from, to)
            } else {
                fs::rename(from, to)
            }
        };
        let reply = hand_over(unfinished, &files, FOLDER_PATIENCE, || true, twice_held);
        let Reply::Exported { path, about } = reply else {
            panic!("{reply:?}");
        };
        assert_eq!(tries.get(), 3);
        assert!(!about.unwrap().contains("could not be renamed"));
        assert_eq!(inside(&path).len(), 2);
        fs::remove_dir_all(path).unwrap();

        // The time is over. How long that is does not matter here, and a busy computer has no say in it.
        let (unfinished, files) = all_made(&dir.0);
        let reply = hand_over(unfinished, &files, Duration::ZERO, || true, held);
        let Reply::Exported { path, about } = reply else {
            panic!("{reply:?}");
        };
        assert!(about.unwrap().contains("could not be renamed"));
        assert_eq!(inside(&path).len(), 2);
        // Neither the next export nor the next start takes it for rubbish.
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        drop(Unfinished::new(&dir.0).unwrap());
        assert_eq!(inside(&dir.0), [name]);
        assert_eq!(inside(&path).len(), 2);
        fs::remove_dir_all(path).unwrap();

        // Cancel still counts.
        let (unfinished, files) = all_made(&dir.0);
        let reply = hand_over(unfinished, &files, FOLDER_PATIENCE, || false, held);
        assert!(matches!(reply, Reply::ExportStopped(_)), "{reply:?}");
        assert_eq!(inside(&dir.0), [""; 0]);
    }

    #[test]
    fn it_tries_again_only_what_may_get_better() {
        let long = Duration::from_secs(60);
        let tries = std::cell::Cell::new(0);
        let fail = |times: i32, kind: io::ErrorKind| {
            tries.set(0);
            let tries = &tries;
            move || {
                tries.set(tries.get() + 1);
                if tries.get() <= times {
                    Err(kind.into())
                } else {
                    Ok(())
                }
            }
        };
        let held = io::ErrorKind::PermissionDenied;
        assert!(patiently(long, || true, fail(3, held)).is_ok());
        assert_eq!(tries.get(), 4);
        let full = fail(3, io::ErrorKind::StorageFull);
        assert!(patiently(long, || true, full).is_err());
        assert_eq!(tries.get(), 1);
        let going = || tries.get() < 2;
        assert!(patiently(long, going, fail(3, held)).is_err());
        assert_eq!(tries.get(), 2);
        assert!(patiently(Duration::ZERO, || true, fail(3, held)).is_err());
        assert_eq!(tries.get(), 1);
    }

    #[test]
    fn only_what_a_dead_export_left_is_swept_away() {
        let dir = Scratch::new("leftovers");
        let file = |name: &str| dir.0.join(name);
        // Killed, and so was the second, before it had a folder.
        for folder in [".tracks-1-0.tmp", ".tracks-3-0.tmp", ".tracks-4-0.tmp"] {
            fs::create_dir(file(folder)).unwrap();
            fs::write(file(folder).join("01 Drums.wav"), "music").unwrap();
        }
        fs::write(file(".tracks-1-0.lock"), "").unwrap();
        fs::write(file(".tracks-2-0.lock"), "").unwrap();
        // Kept. One of them could not get rid of its lock.
        fs::write(file(".tracks-4-0.lock"), "complete").unwrap();
        // The player's own.
        fs::create_dir(file("My tracks")).unwrap();
        fs::write(file("Song.lock"), "").unwrap();
        // Of another window that is still at it.
        let other = Unfinished::new(&dir.0).unwrap();
        let theirs = inside(&dir.0);
        assert!(theirs.contains(&other.folder.file_name().unwrap().to_string_lossy().into()));

        Unfinished::sweep(&dir.0);
        assert_eq!(
            inside(&dir.0),
            theirs,
            "the same as at the start of an export"
        );
        drop(other);
        let left = [
            ".tracks-3-0.tmp",
            ".tracks-4-0.tmp",
            "My tracks",
            "Song.lock",
        ];
        assert_eq!(inside(&dir.0), left);
        assert_eq!(inside(&file(left[1])), ["01 Drums.wav"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_place_of_the_folder_leads_to_nothing_being_deleted() {
        let dir = Scratch::new("tracks behind a link");
        let elsewhere = dir.0.join("Holiday pictures");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("beach.jpg"), "mine").unwrap();
        let mut unfinished = Unfinished::new(&dir.0).unwrap();
        fs::remove_dir(&unfinished.folder).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &unfinished.folder).unwrap();
        assert!(unfinished.empty().is_err());
        unfinished.clear();
        assert_eq!(inside(&elsewhere), ["beach.jpg"]);
    }

    /// Two windows: one sweeps all the time, the other begins exports.
    #[test]
    fn a_sweep_never_takes_the_lock_of_an_export_that_has_just_begun() {
        let dir = Scratch::new("sweeping");
        let over = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !over.load(Ordering::Relaxed) {
                    Unfinished::sweep(&dir.0);
                }
            });
            let begin = || {
                let unfinished = Unfinished::new(&dir.0).unwrap();
                let lock = unfinished.folder.with_extension(Unfinished::LOCK);
                unfinished.folder.is_dir() && lock.exists()
            };
            let all_well = (0..300).all(|_| begin());
            over.store(true, Ordering::Relaxed);
            assert!(all_well);
        });
    }

    #[test]
    fn a_leftover_with_the_same_number_is_no_obstacle() {
        let dir = Scratch::new("squatters");
        let id = std::process::id();
        let next = {
            let folder = Unfinished::new(&dir.0).unwrap().folder.clone();
            let name = folder.file_stem().unwrap().to_string_lossy().into_owned();
            name.rsplit('-').next().unwrap().parse::<u32>().unwrap() + 1
        };
        // More than one, because other tests count on as well.
        for n in next..next + 100 {
            fs::create_dir(dir.0.join(format!(".tracks-{id}-{n}.tmp"))).unwrap();
        }
        let before = inside(&dir.0);
        drop(Unfinished::new(&dir.0).unwrap());
        assert_eq!(inside(&dir.0), before);
    }
}
