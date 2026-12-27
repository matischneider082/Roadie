//! Brings songs, sounds, settings and keys over from the time when Roadie had another name.
//!
//! At first it was called Claude MIDI, then Rhoadie. The old names in this file are there on purpose.
//!
//! Everything comes from the latest name that was used on this computer, in one step, so nobody has to have
//! been through all of them. Rhoadie took over what it found of Claude MIDI. So where there was a Rhoadie,
//! nothing older is looked at.
//!
//! Songs, sounds and settings are only read. Nothing there is moved, changed or deleted, so the version from
//! before still finds them. Only the keys for AI services move: a copy that nobody knows of would still be
//! there after "Forget". It happens once, before the first window opens, and a [`Note`] remembers that. When
//! something could not be copied, the next start tries that again; what is there already is never lost to it.
//!
//! Left where it is, on purpose: exported `.wav` files, which are large and finished; and the link for AI
//! apps, which has a new name, `roadie-mcp`, and has to be set up again.

use crate::{
    app::TITLE,
    files::{self, Folders, Places, Settings},
    host::{
        jam::program,
        keys::{Key, KeyRing},
        llm::key_name,
        system::OnlyOne,
    },
};
use rh_ai::provider::catalogue;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

/// A name the app had before.
struct OldName {
    /// What people know it by. Its folders, and its group of keys in the system's store, are called this.
    name: &'static str,
    /// What its songs end in.
    song: &'static str,
    /// Its place as the only one running, see [`OnlyOne`].
    place: &'static str,
}

const RHOADIE: OldName = OldName {
    name: "Rhoadie",
    song: "rhoadie.json",
    place: if cfg!(windows) {
        "RhoadieStudio"
    } else {
        "Rhoadie"
    },
};
const CLAUDE_MIDI: OldName = OldName {
    name: "Claude MIDI",
    song: "cmidi.json",
    place: "ClaudeMidiStudio",
};
/// The latest first. Claude MIDI only ever ran on Windows.
const OLD_NAMES: &[OldName] = if cfg!(windows) {
    &[RHOADIE, CLAUDE_MIDI]
} else {
    &[RHOADIE]
};

/// What songs were called before. They can still be opened.
pub const OLD_SONG_EXTENSIONS: [&str; 2] = [RHOADIE.song, CLAUDE_MIDI.song];
/// Only Claude MIDI had another ending for sounds.
const OLD_SOUND_EXTENSION: &str = "cmsound.json";
/// The player's own folders inside the songs folder are followed this far down. Further down is nobody's
/// songs, but it is said rather than left out in silence.
const DEEPEST: usize = 30;
/// What the old versions put out of the way and told the player about, beside the recovery file and the
/// settings. The player's songs and sounds may be in there and nowhere else.
const KEPT_ASIDE: [&str; 4] = [
    "song left behind",
    "earlier recovery",
    "damaged recovery",
    "damaged settings",
];
/// Settings that were made while the old ones could not be read are kept under this name.
const SETTINGS_BETWEEN: &str = "settings from the first start";

/// Where things were under an old name.
struct Before<K = KeyRing> {
    name: &'static str,
    songs: PathBuf,
    settings: PathBuf,
    recovery: PathBuf,
    /// The song the app did not survive opening, see [`files::Marker`].
    held_back: PathBuf,
    tools: PathBuf,
    keys: K,
}

impl Before {
    /// In the folders the version of that name used.
    fn of(old: &OldName) -> Self {
        let Folders {
            songs,
            config,
            local,
            state,
        } = Folders::of(old.name);
        Self {
            name: old.name,
            songs,
            settings: config.join("settings.json"),
            recovery: state.join(format!("recovery.{}", old.song)),
            held_back: state.join(format!("held back.{}", old.song)),
            tools: local.join("Tools"),
            keys: KeyRing::named(old.name),
        }
    }
}

impl<K> Before<K> {
    /// Whether the name was ever used on this computer. Its folders say so, even when somebody has emptied
    /// them.
    fn was_used(&self) -> bool {
        let folders = [
            Some(self.songs.as_path()),
            self.settings.parent(),
            self.recovery.parent(),
        ];
        folders.into_iter().flatten().any(is_there)
    }
}

/// What came over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brought {
    /// What the app was called then.
    pub from: &'static str,
    pub songs: usize,
    /// Own sounds and MIDI files the player had written.
    pub others: usize,
    pub settings: bool,
    pub open_song: bool,
    pub keys: usize,
    /// AI apps were connected, and have to be connected again.
    pub had_link: bool,
    /// Names of files that could not be copied.
    pub failed: Vec<String>,
}

impl Brought {
    /// A sentence or two for the player, or `None` when there is nothing to tell.
    pub fn notice(&self) -> Option<String> {
        let from = self.from;
        let mut words = String::new();
        if !self.failed.is_empty() {
            let few: Vec<&str> = self.failed.iter().take(3).map(String::as_str).collect();
            words = format!(
                "Not everything came over from {from}: {}{}. It is still in the old place, and Roadie tries \
                 again next time.",
                few.join(", "),
                if self.failed.len() > few.len() { " and more" } else { "" }
            );
        } else if self.songs + self.others + self.keys > 0 || self.settings || self.open_song {
            let what = match (self.songs, self.settings) {
                (0, true) => "Your settings".into(),
                (0, false) => "What was still missing".into(),
                (1, true) => "Your song and settings".into(),
                (1, false) => "Your song".into(),
                (n, true) => format!("Your {n} songs and your settings"),
                (n, false) => format!("Your {n} songs"),
            };
            words = format!("{what} came over from {from}. Its folder is still there, as it was.");
        }
        if self.had_link && !words.is_empty() {
            words.push_str(" Please connect your AI apps again.");
        }
        (!words.is_empty()).then_some(words)
    }
}

/// A place for keys, so that the tests need not touch the system's.
trait Ring {
    fn has(&self, service: &str) -> bool;
    fn load(&self, service: &str) -> Option<Key>;
    fn save(&self, service: &str, key: &Key) -> Result<(), String>;
    fn forget(&self, service: &str) -> Result<(), String>;
    /// Whether the last answer was one. Otherwise there may be a key all the same.
    fn answers(&self) -> bool;
}
impl Ring for KeyRing {
    fn has(&self, service: &str) -> bool {
        self.has(service)
    }
    fn load(&self, service: &str) -> Option<Key> {
        self.load(service)
    }
    fn save(&self, service: &str, key: &Key) -> Result<(), String> {
        self.save(service, key)?;
        // Kept only until the app is closed. Then the old copy must not go.
        Self::take_notice().map_or(Ok(()), |only_for_now| Err(only_for_now.into()))
    }
    fn forget(&self, service: &str) -> Result<(), String> {
        self.forget(service)
    }
    fn answers(&self) -> bool {
        Self::answers()
    }
}

/// How far this has got, in a file beside the recovery file. Without it everything is looked at again, and a
/// song that was changed since is there twice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    /// The old name things come from. Once this is said, no other name is looked at.
    from: String,
    /// Songs, sounds and settings are all here.
    files: bool,
    /// The keys are, too.
    keys: bool,
    copies: Copies,
}

impl Note {
    fn place(now: &Places) -> PathBuf {
        now.recovery.with_file_name("came over.json")
    }

    fn read(now: &Places) -> Self {
        let bytes = fs::read(Self::place(now)).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    fn write(&self, now: &Places) -> io::Result<()> {
        files::write_atomic(&Self::place(now), &serde_json::to_vec_pretty(self)?)
    }
}

/// Every file that has a copy here: where it was, and where that is. What has come over once does not come
/// again, because the player may have changed, moved or deleted it since.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Copies(BTreeMap<String, String>);

impl Copies {
    fn add(&mut self, old: &Path, new: &Path) {
        let new = new.to_string_lossy().into_owned();
        self.0.insert(plain(old), new);
    }
    fn of(&self, old: &Path) -> Option<&str> {
        self.0.get(&plain(old)).map(String::as_str)
    }
}

/// Windows and macOS do not care about capital letters in names, so there this does not either. Windows also
/// takes both kinds of slashes, and some programs put `\\?\` in front.
fn plain(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(target_os = "linux") {
        path.into_owned()
    } else if cfg!(windows) {
        let path = path.to_lowercase().replace('/', "\\");
        match path.strip_prefix(r"\\?\unc\") {
            Some(share) => format!(r"\\{share}"),
            None => path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned(),
        }
    } else {
        path.to_lowercase()
    }
}

fn is_inside(path: &Path, folder: &Path) -> bool {
    let folder = plain(folder);
    path.ancestors().any(|above| plain(above) == folder)
}

/// Only what is certainly missing is not there. What cannot be looked at right now is tried again later.
fn is_there(path: &Path) -> bool {
    !fs::metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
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

/// Copies everything that is not here yet. `None` when it has been done before or there is nothing to bring.
pub fn bring_over(now: &Places) -> Option<Brought> {
    let before: Vec<Before> = OLD_NAMES.iter().map(Before::of).collect();
    bring_from(&before, now, &now.keys)
}

/// `before` has the latest name first.
fn bring_from<K: Ring>(
    before: &[Before<K>],
    now: &Places,
    new_keys: &impl Ring,
) -> Option<Brought> {
    let noted = Note::read(now);
    if noted.files && noted.keys {
        return None;
    }
    let before = before.iter().find(|before| match noted.from.as_str() {
        "" => before.was_used(),
        name => before.name == name,
    })?;
    let mut note = noted.clone();
    note.from = before.name.into();
    let mut brought = Brought {
        from: before.name,
        ..Brought::default()
    };
    if !note.files {
        let again = !noted.from.is_empty();
        bring_files(before, now, again, &mut note.copies, &mut brought);
        // When even the folder above is missing, the documents are on a drive that is not connected right
        // now.
        let documents = before.songs.parent();
        note.files = brought.failed.is_empty() && documents.is_none_or(is_there);
    }
    if !note.keys {
        note.keys = bring_keys(&before.keys, new_keys, &mut brought);
    }
    if note != noted {
        let _ = note.write(now);
    }
    Some(brought)
}

/// `again` when a start before this one has tried. What is still missing then could not be read, and Roadie
/// has written settings and a recovery file of its own since.
fn bring_files<K>(
    before: &Before<K>,
    now: &Places,
    again: bool,
    copies: &mut Copies,
    brought: &mut Brought,
) {
    copy_folder(&before.songs, &now.songs, DEEPEST, copies, brought);
    for (old, new) in [
        (&before.recovery, &now.recovery),
        (&before.settings, &now.settings),
    ] {
        copy_kept_aside(old, new, copies, brought);
    }

    let is_waiting = |old: &Path, copies: &Copies| is_there(old) && copies.of(old).is_none();
    if is_waiting(&before.settings, copies) {
        let (old, new) = (&before.settings, &now.settings);
        let is_here = is_there(new);
        if is_here && !again {
            // Whatever is here already is newer.
            copies.add(old, new);
        } else {
            match bring_settings(old, new, &before.songs, copies) {
                Ok(had_link) => {
                    brought.settings = true;
                    brought.had_link = had_link;
                    copies.add(old, new);
                }
                // The player was told, and time does not mend it.
                Err(e) if is_here && is_damaged(&e) => copies.add(old, new),
                Err(_) => brought.failed.push("the settings".into()),
            }
        }
    }
    let held_back = files::Recovery::held_back_file(now);
    for (old, new, name) in [
        (&before.recovery, &now.recovery, "the open song"),
        (&before.held_back, &held_back, "the song that was held back"),
    ] {
        if is_waiting(old, copies) {
            match bring_open_song(old, new, before, now, copies) {
                Ok(place) => {
                    brought.open_song = true;
                    copies.add(old, &place);
                }
                Err(_) => brought.failed.push(name.into()),
            }
        }
    }

    let tool = |folder: &Path| folder.join(program::FILE_NAME);
    let (old, new) = (tool(&before.tools), tool(&now.tools));
    if old.is_file() && !new.exists() {
        // When this does not work, it is fetched again after the usual question. So nobody has to hear of it.
        let _ = bring_program(&old, &new);
    }
}

/// Returns whether that is done with, or has to be tried again.
fn bring_keys(old: &impl Ring, new: &impl Ring, brought: &mut Brought) -> bool {
    let mut done = true;
    for service in catalogue().iter().map(|info| key_name(info.id)) {
        let Some(key) = old.load(service) else {
            if old.answers() {
                continue;
            }
            // The store is locked, or there is none. Asking for every single key could take minutes, so the
            // next start asks again. There is nothing to tell: without a store there never was a key to
            // bring.
            return false;
        };
        if !new.has(service) {
            match new.save(service, &key) {
                Ok(()) => brought.keys += 1,
                Err(_) => {
                    brought.failed.push(format!("the key for {service}"));
                    done = false;
                    continue;
                }
            }
        }
        // Another key than the one here is not ours to throw away.
        if new.load(service).as_ref() == Some(&key) && old.forget(service).is_err() {
            brought.failed.push(format!("the key for {service}"));
            done = false;
        }
    }
    done
}

/// The new name of a file, or `None` for what stays where it is.
fn new_name(name: &str) -> Option<String> {
    // Only the plain letters, so that both are equally long.
    let lower = name.to_ascii_lowercase();
    let without = |ending: &str| {
        let stem = lower.strip_suffix(ending)?.strip_suffix('.')?;
        name.get(..stem.len())
    };
    // Somebody may have put a file there that has its new name already.
    let mut songs = [files::SONG_EXTENSION]
        .into_iter()
        .chain(OLD_SONG_EXTENSIONS);
    if let Some(stem) = songs.find_map(without) {
        return Some(format!("{stem}.{}", files::SONG_EXTENSION));
    }
    let mut sounds = [files::SOUND_EXTENSION, OLD_SOUND_EXTENSION].into_iter();
    if let Some(stem) = sounds.find_map(without) {
        return Some(format!("{stem}.{}", files::SOUND_EXTENSION));
    }
    // Both dialogs also open songs and sounds that have lost the first half of their ending. A copy that
    // OneDrive makes when two computers changed a song is called `Blue.rhoadie-PC.json`.
    let kept = [".mid", ".json"].iter().any(|kind| lower.ends_with(kind));
    kept.then(|| name.to_owned())
}

fn copy_folder(from: &Path, to: &Path, deeper: usize, copies: &mut Copies, brought: &mut Brought) {
    let failed = || {
        let name = from.file_name().unwrap_or_default().to_string_lossy();
        format!("the folder \"{name}\"")
    };
    let entries = match fs::read_dir(from) {
        Ok(entries) if deeper > 0 => entries,
        // Nobody has saved a song yet.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        _ => return brought.failed.push(failed()),
    };
    for entry in entries {
        let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|kind| (e, kind))) else {
            brought.failed.push(failed());
            continue;
        };
        let path = entry.path();
        let name = entry.file_name();
        if kind.is_dir() {
            copy_folder(&path, &to.join(&name), deeper - 1, copies, brought);
            continue;
        }
        // A link to a song is as good as the song. Links to folders are not followed: they may lead anywhere,
        // also back up.
        let is_file = kind.is_file() || (kind.is_symlink() && path.is_file());
        let name = name.to_string_lossy().into_owned();
        let Some(new) = new_name(&name).filter(|_| is_file) else {
            continue;
        };
        if copies.of(&path).is_some() {
            continue;
        }
        let is_song = new.ends_with(files::SONG_EXTENSION);
        match copy_file(&path, &to.join(new)) {
            Ok(place) => {
                if is_song {
                    brought.songs += 1;
                } else {
                    brought.others += 1;
                }
                copies.add(&path, &place);
            }
            Err(_) => brought.failed.push(format!("\"{name}\"")),
        }
    }
}

/// What lies beside this file of the old version because it was put out of the way, see [`KEPT_ASIDE`].
fn copy_kept_aside(old: &Path, new: &Path, copies: &mut Copies, brought: &mut Brought) {
    let (Some(from), Some(to)) = (old.parent(), new.parent()) else {
        return;
    };
    for entry in fs::read_dir(from).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        let is_one = KEPT_ASIDE.iter().any(|kept| name.starts_with(kept)) && path.is_file();
        let Some(new) = new_name(&name).filter(|_| is_one && copies.of(&path).is_none()) else {
            continue;
        };
        match copy_file(&path, &to.join(new)) {
            Ok(place) => copies.add(&path, &place),
            Err(_) => brought.failed.push(format!("\"{name}\"")),
        }
    }
}

/// Copies a file with the time of its last change. When there is another one of that name, both are kept.
fn copy_file(from: &Path, to: &Path) -> io::Result<PathBuf> {
    let bytes = read_patiently(from)?;
    let place = if to.exists() {
        if fs::read(to)? == bytes {
            return Ok(to.into());
        }
        let folder = to.parent().unwrap_or(Path::new("."));
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        let kinds = [files::SONG_EXTENSION, files::SOUND_EXTENSION];
        let kind = kinds.into_iter().find(|kind| name.ends_with(kind));
        let kind = kind.unwrap_or(name.rsplit('.').next().unwrap_or_default());
        let stem = name.strip_suffix(kind).unwrap_or(&name);
        files::free_path(folder, stem.trim_end_matches('.'), kind)
    } else {
        to.into()
    };
    files::write_atomic(&place, &bytes)?;
    keep_time(from, &place);
    Ok(place)
}

/// Songs are listed by the time of their last change. If it cannot be set, the file is still there.
fn keep_time(from: &Path, to: &Path) {
    let changed = fs::metadata(from).and_then(|info| info.modified());
    let _ = changed.and_then(|time| {
        let file = fs::File::options().write(true).open(to)?;
        file.set_modified(time)
    });
}

/// Cloudflare's program, which was fetched after asking, so that nobody has to fetch 60 MB again. Its
/// signature is checked each time before it runs, and its age says when it is time for a newer one.
fn bring_program(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to.parent().unwrap_or(Path::new(".")))?;
    // Half a program must not have its name. What is left behind under this one is cleared away by `program`.
    let part = to.with_file_name(format!(
        "{}.{}.part",
        program::FILE_NAME,
        std::process::id()
    ));
    let copied = fs::copy(from, &part).and_then(|_| {
        keep_time(from, &part);
        fs::rename(&part, to)
    });
    if copied.is_err() {
        let _ = fs::remove_file(&part);
    }
    copied
}

/// Whether a file was read and makes no sense.
fn is_damaged(e: &io::Error) -> bool {
    use io::ErrorKind::{InvalidData, UnexpectedEof};
    matches!(e.kind(), InvalidData | UnexpectedEof)
}

/// Returns whether AI apps were connected. When there are settings here already, they are from starts that
/// could not read the old ones. Then the old ones come back, with the sounds and songs that were added since.
fn bring_settings(from: &Path, to: &Path, old_songs: &Path, copies: &Copies) -> io::Result<bool> {
    let mut all: Value = serde_json::from_slice(&read_patiently(from)?)?;
    if let Some(list) = all.get_mut("elsewhere").and_then(Value::as_array_mut) {
        // The songs opened last. One in the old folder that has no copy is not offered, because saving it
        // would write there.
        list.retain_mut(|path| {
            let Some(old) = path.as_str().map(PathBuf::from) else {
                return true;
            };
            if let Some(new) = copies.of(&old) {
                *path = new.into();
                return true;
            }
            !is_inside(&old, old_songs)
        });
    }
    // What Roadie would throw away as damaged is not brought over as a success.
    let settings: Settings = serde_json::from_value(all.clone())?;
    if is_there(to) {
        let between = read_patiently(to)?;
        if let Ok(between) = serde_json::from_slice::<Settings>(&between) {
            all["session"] = with_sounds_of(&settings.session, &between.session).into();
            let mut elsewhere = between.elsewhere;
            let mut older = settings.elsewhere;
            older.retain(|path| !elsewhere.contains(path));
            elsewhere.append(&mut older);
            all["elsewhere"] = serde_json::to_value(elsewhere)?;
        }
        let folder = to.parent().unwrap_or(Path::new("."));
        let kept = files::free_path(folder, SETTINGS_BETWEEN, "json");
        files::write_atomic(&kept, &between)?;
    }
    files::write_atomic(to, &serde_json::to_vec_pretty(&all)?)?;
    Ok(settings.ai.link)
}

/// `old` and `new` are texts from [`rh_session::Session::settings_json`]. Returns the old one with the own
/// sounds of both. Reading it gives a new name to a sound whose name is taken.
fn with_sounds_of(old: &str, new: &str) -> String {
    let sounds = |settings: &Value| settings["mySounds"].as_array().cloned().unwrap_or_default();
    let new_settings: Value = serde_json::from_str(new).unwrap_or_default();
    let Ok(mut settings) = serde_json::from_str::<Value>(old) else {
        // Nothing was ever set up under the old name.
        return new.into();
    };
    let mut all = sounds(&settings);
    for sound in sounds(&new_settings) {
        if !all.contains(&sound) {
            all.push(sound);
        }
    }
    if settings.is_object() {
        settings["mySounds"] = all.into();
    }
    settings.to_string()
}

/// Returns where the song is now. When Roadie has an open song of its own already, that is the songs folder:
/// the old one must not take its place, and must not be missing either.
fn bring_open_song<K>(
    from: &Path,
    to: &Path,
    before: &Before<K>,
    now: &Places,
    copies: &Copies,
) -> io::Result<PathBuf> {
    let bytes = read_patiently(from)?;
    let is_taken = is_there(to);
    let read = serde_json::from_slice::<files::Recovery>(&bytes);
    let (Ok(mut recovery), Ok(mut all)) = (read, serde_json::from_slice::<Value>(&bytes)) else {
        // Roadie knows how to say that a song is damaged, and where the rest of it is.
        let folder = to.parent().unwrap_or(Path::new("."));
        let place = if is_taken {
            files::free_path(folder, "damaged recovery", files::SONG_EXTENSION)
        } else {
            to.into()
        };
        files::write_atomic(&place, &bytes)?;
        return Ok(place);
    };
    if let Some(old) = recovery.path.clone() {
        if let Some(new) = copies.of(&old) {
            recovery.path = Some(new.into());
        } else if is_inside(&old, &before.songs) {
            // Saving must not write into the old folder. Without a file, the song asks for a name.
            recovery.path = None;
            recovery.unsaved = true;
        }
    }
    if is_taken {
        if let Some(file) = recovery
            .path
            .clone()
            .filter(|p| !recovery.unsaved && p.exists())
        {
            return Ok(file);
        }
        let stem = files::file_stem(&recovery.title());
        let place = files::free_path(&now.songs, &stem, files::SONG_EXTENSION);
        files::write_atomic(&place, recovery.song.as_bytes())?;
        keep_time(from, &place);
        return Ok(place);
    }
    // Only these two change, so that nothing is lost which this version does not know.
    all["path"] = serde_json::to_value(&recovery.path)?;
    all["unsaved"] = recovery.unsaved.into();
    files::write_atomic(to, &serde_json::to_vec(&all)?)?;
    Ok(to.into())
}

/// The places of the old names as the only one running, held for as long as Roadie runs. All of them want the
/// guitar, and an old one goes away by itself when it sees that its place is taken.
pub struct OldPlaces {
    _claims: Vec<OnlyOne>,
}

impl OldPlaces {
    /// The error is the name of one that is open.
    pub fn take() -> Result<Self, &'static str> {
        // Except on Windows, taking a place makes a folder. Whoever never had the old app shall not get one.
        let old = OLD_NAMES.iter();
        let old = old.filter(|old| cfg!(windows) || Before::of(old).was_used());
        Self::take_all(old.map(|old| (old.name, old.place)))
    }

    /// The latest name comes first. Rhoadie holds the place of Claude MIDI as well, and then it is Rhoadie
    /// that has to be closed.
    fn take_all<'a>(old: impl Iterator<Item = (&'a str, &'a str)>) -> Result<Self, &'a str> {
        let claims = old.map(|(name, place)| OnlyOne::claim_named(place).ok_or(name));
        claims
            .collect::<Result<_, _>>()
            .map(|_claims| Self { _claims })
    }
}

/// Shown instead of opening while an old one still runs.
pub fn say_that_it_is_open(name: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title(TITLE)
        .set_description(format!(
            "{name}, the version from before, is still open. Close it, then open Roadie again. Your songs \
             and settings will come over by themselves."
        ))
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{files::Recovery, studio::Studio};
    use rh_model::Action;
    use rh_session::Session;
    use serde_json::json;
    use std::{
        cell::{Cell, RefCell},
        time::{Duration, SystemTime},
    };

    /// Keys in memory.
    #[derive(Default)]
    struct Pocket {
        keys: RefCell<BTreeMap<String, Key>>,
        /// Takes nothing new.
        full: Cell<bool>,
        /// Does not say what is in it.
        locked: Cell<bool>,
    }
    impl Ring for Pocket {
        fn has(&self, service: &str) -> bool {
            self.load(service).is_some()
        }
        fn load(&self, service: &str) -> Option<Key> {
            let key = self.keys.borrow().get(service).cloned();
            key.filter(|_| !self.locked.get())
        }
        fn save(&self, service: &str, key: &Key) -> Result<(), String> {
            if self.full.get() {
                return Err("full".into());
            }
            self.keys.borrow_mut().insert(service.into(), key.clone());
            Ok(())
        }
        fn forget(&self, service: &str) -> Result<(), String> {
            self.keys.borrow_mut().remove(service);
            Ok(())
        }
        fn answers(&self) -> bool {
            !self.locked.get()
        }
    }

    /// A made-up key.
    fn key(n: u8) -> Key {
        Key::from_pasted(&format!("not-a-real-key-{n}")).unwrap()
    }

    /// Made-up folders that remove themselves.
    struct Computer {
        folder: PathBuf,
        /// As the app looks for them: Rhoadie, then Claude MIDI.
        before: [Before<Pocket>; 2],
        now: Places,
        new_keys: Pocket,
    }
    impl Computer {
        fn new(name: &str) -> Self {
            let own = format!("{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(format!("roadie-moving-{own}"));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            let before = [RHOADIE, CLAUDE_MIDI].map(|old| {
                let folder = folder.join("old").join(old.name);
                Before {
                    name: old.name,
                    songs: folder.join("Documents"),
                    settings: folder.join("roaming").join("settings.json"),
                    recovery: folder.join("local").join(format!("recovery.{}", old.song)),
                    held_back: folder.join("local").join(format!("held back.{}", old.song)),
                    tools: folder.join("local").join("Tools"),
                    keys: Pocket::default(),
                }
            });
            Self {
                before,
                now: Places::under(&folder.join("new")),
                new_keys: Pocket::default(),
                folder,
            }
        }
        fn rhoadie(&self) -> &Before<Pocket> {
            &self.before[0]
        }
        fn claude_midi(&self) -> &Before<Pocket> {
            &self.before[1]
        }
        fn put(&self, path: &Path, text: &str) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        /// Every file of the old ones, with what is in it and when it was changed.
        fn old(&self) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
            fn look(folder: &Path, all: &mut BTreeMap<PathBuf, (Vec<u8>, SystemTime)>) {
                for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        look(&path, all);
                    } else {
                        let changed = fs::metadata(&path).unwrap().modified().unwrap();
                        all.insert(path.clone(), (fs::read(&path).unwrap(), changed));
                    }
                }
            }
            let mut all = BTreeMap::new();
            look(&self.folder.join("old"), &mut all);
            all
        }
        fn text(&self, song: &str) -> String {
            fs::read_to_string(self.now.songs.join(song)).unwrap()
        }
        /// Names in the new songs folder, sorted.
        fn songs(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.now.songs).into_iter().flatten();
            let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<String> = names.collect();
            names.sort();
            names
        }
        /// A start of the app.
        fn go(&self) -> Option<Brought> {
            bring_from(&self.before, &self.now, &self.new_keys)
        }
    }
    impl Drop for Computer {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    fn set_time(path: &Path, time: SystemTime) {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
    }

    fn has_time(path: &Path, time: SystemTime) -> bool {
        let changed = fs::metadata(path).unwrap().modified().unwrap();
        let off = changed.duration_since(time);
        off.unwrap_or_else(|e| e.duration()) < Duration::from_secs(2)
    }

    /// The first start of somebody who has used the app under one old name only.
    fn everything_comes_over(which: usize, song: &str, sound: &str) {
        let c = Computer::new(&format!("whole-{which}"));
        let before = &c.before[which];
        let songs = &before.songs;
        c.put(&songs.join(format!("Night drive.{song}")), "{\"a\":1}");
        let shouted = format!("v1.2 idea.{}", song.to_uppercase());
        c.put(&songs.join(shouted), "{\"b\":2}");
        let opener = songs.join("Live set").join(format!("Opener.{song}"));
        c.put(&opener, "{}");
        c.put(&songs.join(format!("My sounds.{sound}")), "[]");
        c.put(&songs.join("Night drive.mid"), "MThd");
        c.put(&songs.join("Night drive.wav"), "RIFF");
        c.put(&songs.join("notes.txt"), "mine");
        let long_ago = SystemTime::now() - Duration::from_secs(90 * 24 * 3600);
        set_time(&songs.join(format!("Night drive.{song}")), long_ago);
        let elsewhere = c.folder.join("usb").join(format!("Loop.{song}"));
        let settings = json!({
            "session": "{}", "midiPort": "Jamstik", "fastResponse": true,
            "elsewhere": [elsewhere, opener],
            "ai": { "provider": "claude", "link": true },
            "fromLater": [1, 2],
        });
        c.put(&before.settings, &settings.to_string());
        // Only Linux cares about capital letters in names.
        let night = if cfg!(target_os = "linux") {
            "Night drive"
        } else {
            "night drive"
        };
        let night = songs.join(format!("{night}.{song}"));
        let open = json!({ "path": night, "unsaved": false, "song": "{\"a\":1}" });
        c.put(&before.recovery, &open.to_string());
        let held = json!({ "path": opener, "unsaved": true, "song": "{\"heavy\":1}" });
        c.put(&before.held_back, &held.to_string());
        let tool = before.tools.join(program::FILE_NAME);
        c.put(&tool, "a program");
        set_time(&tool, long_ago);
        c.put(&before.tools.join("cloudflared home").join("x"), "x");
        before.keys.save("Claude", &key(1)).unwrap();
        let old = c.old();

        let brought = c.go().unwrap();
        assert_eq!(
            brought,
            Brought {
                from: before.name,
                songs: 3,
                others: 2,
                settings: true,
                open_song: true,
                keys: 1,
                had_link: true,
                failed: vec![],
            }
        );
        let words = brought.notice().unwrap();
        let start = format!(
            "Your 3 songs and your settings came over from {}.",
            before.name
        );
        assert!(
            words.starts_with(&start) && words.ends_with("AI apps again."),
            "{words}"
        );
        assert_eq!(c.old(), old, "the old folders are exactly as they were");
        assert!(!before.keys.has("Claude"), "a key is only in one place");

        let new = &c.now.songs;
        let song = new.join("Night drive.roadie.json");
        assert_eq!(fs::read(&song).unwrap(), b"{\"a\":1}");
        assert!(
            has_time(&song, long_ago),
            "songs are listed by the time of their last change"
        );
        let there = [
            "Live set",
            "My sounds.rhsound.json",
            "Night drive.mid",
            "Night drive.roadie.json",
            "v1.2 idea.roadie.json",
        ];
        assert_eq!(c.songs(), there, "and no wav, no notes.txt, no old ending");
        assert!(new.join("Live set/Opener.roadie.json").is_file());
        assert_eq!(c.new_keys.load("Claude"), Some(key(1)));

        // Nobody has to fetch it again before it is due.
        let tool = c.now.tools.join(program::FILE_NAME);
        assert_eq!(fs::read(&tool).unwrap(), b"a program");
        assert!(has_time(&tool, long_ago));
        assert_eq!(fs::read_dir(&c.now.tools).unwrap().count(), 1);

        // The app itself understands what it finds.
        let settings = Settings::load(&c.now);
        assert_eq!(settings.midi_port.as_deref(), Some("Jamstik"));
        assert!(settings.fast_response && settings.ai.link);
        let opener = new.join("Live set").join("Opener.roadie.json");
        assert_eq!(settings.elsewhere, [elsewhere, opener.clone()]);
        let all: Value = serde_json::from_slice(&fs::read(&c.now.settings).unwrap()).unwrap();
        assert_eq!(all["fromLater"], json!([1, 2]), "nothing unknown is lost");
        let open = Recovery::load(&c.now).unwrap().unwrap();
        assert_eq!(open.path, Some(song.clone()));
        assert!(!open.unsaved);
        let held = Recovery::held_back(&c.now).unwrap().unwrap();
        assert_eq!((held.path, held.unsaved), (Some(opener), true));
        let recent = files::recent_songs(&c.now, &settings);
        let titles: Vec<&str> = recent.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles.len(), 3, "{titles:?}");
        assert_eq!(titles[2], "Night drive", "the oldest is the last");

        // From now on the new folders belong to the player.
        fs::remove_file(&song).unwrap();
        assert_eq!(c.go(), None);
        assert!(!song.exists(), "a deleted song does not come back");
    }

    #[test]
    fn everything_comes_over_from_rhoadie() {
        everything_comes_over(0, "rhoadie.json", "rhsound.json");
    }

    #[test]
    fn everything_comes_over_from_claude_midi() {
        everything_comes_over(1, "cmidi.json", "cmsound.json");
    }

    #[test]
    fn where_there_was_a_rhoadie_nothing_older_is_looked_at() {
        let c = Computer::new("both-names");
        for (before, whose) in c.before.iter().zip(["Rhoadie's", "older"]) {
            c.put(&before.settings, &format!("{{\"midiPort\":\"{whose}\"}}"));
        }
        // Rhoadie had brought these over. One was changed there since, one deleted, and one is new.
        let (rhoadie, claude_midi) = (&c.rhoadie().songs, &c.claude_midi().songs);
        c.put(&rhoadie.join("Changed.rhoadie.json"), "changed");
        c.put(&rhoadie.join("New.rhoadie.json"), "new");
        c.put(&claude_midi.join("Changed.cmidi.json"), "as it was");
        c.put(&claude_midi.join("Deleted.cmidi.json"), "deleted");
        c.put(&c.claude_midi().recovery, "{\"song\":\"older\"}");
        c.rhoadie().keys.save("Claude", &key(1)).unwrap();
        c.claude_midi().keys.save("Gemini", &key(2)).unwrap();
        let old = c.old();

        let brought = c.go().unwrap();
        assert_eq!((brought.from, brought.songs), ("Rhoadie", 2));
        let both = ["Changed.roadie.json", "New.roadie.json"];
        assert_eq!(c.songs(), both);
        assert_eq!(c.text("Changed.roadie.json"), "changed");
        let port = Settings::load(&c.now).midi_port;
        assert_eq!(port.as_deref(), Some("Rhoadie's"));
        assert!(!c.now.recovery.exists());
        assert!(c.new_keys.has("Claude") && !c.new_keys.has("Gemini"));
        assert!(c.claude_midi().keys.has("Gemini"));
        assert_eq!(c.old(), old);

        // Also not later, when Rhoadie's folders have been cleared away.
        fs::remove_dir_all(c.folder.join("old").join("Rhoadie")).unwrap();
        assert_eq!(c.go(), None);
        assert_eq!(c.songs(), both);
    }

    #[test]
    fn an_emptied_rhoadie_does_not_bring_back_what_is_older() {
        let c = Computer::new("emptied");
        c.put(&c.claude_midi().songs.join("Old.cmidi.json"), "old");
        fs::create_dir_all(c.rhoadie().recovery.parent().unwrap()).unwrap();
        let brought = c.go().unwrap();
        assert_eq!((brought.from, brought.notice()), ("Rhoadie", None));
        assert!(!c.now.songs.exists());
        assert_eq!(c.go(), None);
    }

    #[test]
    fn whatever_is_here_already_stays() {
        let c = Computer::new("both");
        let before = c.rhoadie();
        c.put(&before.songs.join("Same.rhoadie.json"), "same");
        c.put(&before.songs.join("Other.rhoadie.json"), "old");
        c.put(&before.songs.join("No. 5.rhoadie.json"), "old");
        // From the time before, or from a friend who has the new version.
        c.put(&before.songs.join("Older.cmidi.json"), "older");
        c.put(&before.songs.join("Newer.roadie.json"), "newer");
        c.put(&c.now.songs.join("No. 5.roadie.json"), "new");
        c.put(&c.now.songs.join("Same.roadie.json"), "same");
        c.put(&c.now.songs.join("Other.roadie.json"), "new");
        c.put(&before.settings, "{\"midiPort\":\"old\"}");
        c.put(&c.now.settings, "{\"midiPort\":\"new\"}");
        c.put(&before.tools.join(program::FILE_NAME), "old");
        c.put(&c.now.tools.join(program::FILE_NAME), "new");
        before.keys.save("Gemini", &key(1)).unwrap();
        c.new_keys.save("Gemini", &key(2)).unwrap();
        before.keys.save("Claude", &key(3)).unwrap();
        c.new_keys.save("Claude", &key(3)).unwrap();
        let open = json!({ "path": before.songs.join("Other.rhoadie.json"), "unsaved": true, "song": "old" });
        c.put(&before.recovery, &open.to_string());

        let brought = c.go().unwrap();
        assert_eq!(
            (brought.songs, brought.settings, brought.keys),
            (5, false, 0)
        );
        assert_eq!(c.text("Other.roadie.json"), "new");
        assert_eq!(c.text("Other 2.roadie.json"), "old", "both are kept");
        assert_eq!(c.text("No. 5 2.roadie.json"), "old");
        assert_eq!(c.text("Older.roadie.json"), "older");
        assert_eq!(c.text("Newer.roadie.json"), "newer");
        assert!(!c.now.songs.join("Same 2.roadie.json").exists());
        assert_eq!(Settings::load(&c.now).midi_port.as_deref(), Some("new"));
        let tool = fs::read(c.now.tools.join(program::FILE_NAME)).unwrap();
        assert_eq!(tool, b"new");
        assert_eq!(c.new_keys.load("Gemini"), Some(key(2)));
        assert_eq!(
            before.keys.load("Gemini"),
            Some(key(1)),
            "it is another one"
        );
        assert_eq!(c.new_keys.load("Claude"), Some(key(3)));
        assert!(!before.keys.has("Claude"));
        let open = Recovery::load(&c.now).unwrap().unwrap();
        assert_eq!(
            open.path,
            Some(c.now.songs.join("Other 2.roadie.json")),
            "the open song is the old one"
        );
    }

    #[test]
    fn what_did_not_work_is_said_and_tried_again() {
        let c = Computer::new("again");
        let before = c.rhoadie();
        let old_place = |name: &str| {
            before
                .songs
                .join("Set")
                .join(format!("{name}.rhoadie.json"))
        };
        let new_place = |name: &str| c.now.songs.join("Set").join(format!("{name}.roadie.json"));
        for name in ["Bad", "Changed", "Deleted"] {
            c.put(&old_place(name), name);
        }
        c.put(&c.claude_midi().songs.join("Old.cmidi.json"), "old");
        // A folder of that name is neither the same song nor one that can be read.
        fs::create_dir_all(new_place("Bad")).unwrap();
        let elsewhere = ["Bad", "Changed", "Gone"].map(old_place);
        let settings = json!({ "elsewhere": elsewhere });
        c.put(&before.settings, &settings.to_string());
        let open = json!({ "path": old_place("Bad"), "unsaved": false, "song": "text" });
        c.put(&before.recovery, &open.to_string());
        before.keys.save("Claude", &key(1)).unwrap();
        c.new_keys.full.set(true);
        let old = c.old();

        let brought = c.go().unwrap();
        assert_eq!(
            brought.failed,
            ["\"Bad.rhoadie.json\"", "the key for Claude"]
        );
        let words = brought.notice().unwrap();
        assert!(
            words.starts_with("Not everything came over from Rhoadie: \"Bad"),
            "{words}"
        );
        assert!(before.keys.has("Claude"), "not lost on the way");
        // Saving never writes into the old folder.
        assert_eq!(
            Settings::load(&c.now).elsewhere,
            [new_place("Changed")],
            "only what has a copy"
        );
        let open = Recovery::load(&c.now).unwrap().unwrap();
        assert_eq!((open.path, open.unsaved), (None, true));

        // The player goes on with what is there.
        c.put(&new_place("Changed"), "changed");
        fs::remove_file(new_place("Deleted")).unwrap();
        for _ in 0..2 {
            let brought = c.go().unwrap();
            assert_eq!(brought.songs, 0, "what came over once does not come again");
            assert_eq!(brought.failed.len(), 2);
        }
        c.new_keys.full.set(false);
        assert_eq!(c.go().unwrap().keys, 1, "each by itself");
        assert_eq!(c.go().unwrap().keys, 0);
        fs::remove_dir(new_place("Bad")).unwrap();
        let brought = c.go().unwrap();
        assert_eq!((brought.songs, brought.keys), (1, 0));
        assert_eq!(
            brought.notice().unwrap(),
            "Your song came over from Rhoadie. Its folder is still there, as it was."
        );
        assert_eq!(c.go(), None);

        assert_eq!(fs::read(new_place("Bad")).unwrap(), b"Bad");
        assert_eq!(fs::read(new_place("Changed")).unwrap(), b"changed");
        let set = fs::read_dir(c.now.songs.join("Set")).unwrap();
        assert_eq!(
            set.count(),
            2,
            "no second copy, and nothing deleted is back"
        );
        assert_eq!(c.songs(), ["Set"], "nothing older either");
        assert_eq!(c.old(), old);
        assert_eq!(c.new_keys.load("Claude"), Some(key(1)));
        assert!(!before.keys.has("Claude"));
    }

    #[test]
    fn a_start_that_was_cut_short_is_finished_by_the_next() {
        let c = Computer::new("cut");
        for name in ["One", "Two"] {
            let song = c.rhoadie().songs.join(format!("{name}.rhoadie.json"));
            c.put(&song, name);
        }
        // The computer went off after the first song, so there is no note.
        c.put(&c.now.songs.join("One.roadie.json"), "One");
        let brought = c.go().unwrap();
        assert_eq!(brought.failed, Vec::<String>::new());
        assert_eq!(c.songs(), ["One.roadie.json", "Two.roadie.json"]);
        assert_eq!(c.go(), None);
    }

    #[test]
    fn damaged_settings_do_not_replace_the_usual_ones() {
        let c = Computer::new("damaged");
        let before = c.claude_midi();
        c.put(&before.settings, "{ not json");
        let brought = c.go().unwrap();
        assert_eq!(
            (brought.from, brought.failed),
            ("Claude MIDI", vec!["the settings".to_owned()])
        );
        assert!(!c.now.settings.exists());
        // Settings that name nothing at all are fine.
        c.put(&before.settings, "{}");
        assert_eq!(c.go().unwrap().failed, Vec::<String>::new());
        assert_eq!(c.go(), None);
    }

    #[test]
    fn a_songs_folder_that_cannot_be_read_is_not_taken_for_an_empty_one() {
        let c = Computer::new("unreadable");
        let before = c.rhoadie();
        c.put(&before.settings, "{}");
        // Reading this as a folder fails in the same way.
        c.put(&before.songs, "not a folder");
        assert_eq!(c.go().unwrap().failed, ["the folder \"Documents\""]);
        fs::remove_file(&before.songs).unwrap();
        c.put(&before.songs.join("Song.rhoadie.json"), "song");
        assert_eq!(c.go().unwrap().songs, 1);
        assert_eq!(c.go(), None);
    }

    #[test]
    fn a_first_start_that_was_not_finished_goes_on_with_the_same_name() {
        let c = Computer::new("same-name");
        let before = c.claude_midi();
        c.put(&before.settings, "{ not json");
        assert_eq!(c.go().unwrap().from, "Claude MIDI");
        // Somebody tries Rhoadie after all.
        c.put(&c.rhoadie().songs.join("New.rhoadie.json"), "new");
        c.put(&before.settings, "{}");
        assert_eq!(c.go().unwrap().from, "Claude MIDI");
        assert_eq!(c.go(), None);
        assert!(!c.now.songs.exists());
    }

    #[test]
    fn keys_wait_until_their_store_answers() {
        let c = Computer::new("locked");
        let before = c.rhoadie();
        c.put(&before.songs.join("Song.rhoadie.json"), "song");
        before.keys.save("Claude", &key(1)).unwrap();
        before.keys.save("Gemini", &key(2)).unwrap();
        before.keys.locked.set(true);
        let brought = c.go().unwrap();
        assert_eq!((brought.songs, brought.failed.len()), (1, 0));
        // It may stay like this for ever, on a Linux computer without a store.
        fs::remove_file(c.now.songs.join("Song.roadie.json")).unwrap();
        assert_eq!(c.go().unwrap().notice(), None);
        assert_eq!(c.songs(), Vec::<String>::new());

        before.keys.locked.set(false);
        let brought = c.go().unwrap();
        assert_eq!(brought.keys, 2);
        assert!(!before.keys.has("Claude") && !before.keys.has("Gemini"));
        assert_eq!(c.new_keys.load("Gemini"), Some(key(2)));
        assert_eq!(c.go(), None);
    }

    #[test]
    fn a_new_player_notices_nothing() {
        let c = Computer::new("none");
        assert_eq!(c.go(), None);
        assert!(!c.folder.join("new").exists(), "nothing is made either");
        assert_eq!(Brought::default().notice(), None);
    }

    #[test]
    fn songs_with_an_old_ending_can_still_be_opened() {
        for old in OLD_SONG_EXTENSIONS {
            let old = format!("from a friend/Blue in green.{old}");
            let old = Path::new(&old);
            assert_eq!(files::song_title(old), "Blue in green");
            let new = Path::new("from a friend/Blue in green.roadie.json");
            assert_eq!(files::with_song_extension(old), new);
        }
        // Somebody has put them into the songs folder.
        let c = Computer::new("endings");
        for name in ["A.rhoadie.json", "B.CMIDI.json", "C.roadie.json", "D.json"] {
            c.put(&c.now.songs.join(name), "{}");
        }
        let recent = files::recent_songs(&c.now, &Settings::default());
        let mut titles: Vec<String> = recent.into_iter().map(|s| s.title).collect();
        titles.sort();
        assert_eq!(titles, ["A", "B", "C"]);
    }

    #[test]
    fn the_kinds_of_files_get_their_new_names() {
        for (old, new) in [
            ("a.rhoadie.json", Some("a.roadie.json")),
            ("a.cmidi.json", Some("a.roadie.json")),
            ("a.roadie.json", Some("a.roadie.json")),
            ("No. 5.rhoadie.json", Some("No. 5.roadie.json")),
            ("é.CmSound.Json", Some("é.rhsound.json")),
            ("é.rhsound.json", Some("é.rhsound.json")),
            ("İ.RHOADIE.json", Some("İ.roadie.json")),
            ("x.MID", Some("x.MID")),
            ("x.wav", None),
            (".saving-1-2.tmp", None),
            (".saving-rhoadie.json.tmp", None),
            ("x.json", Some("x.json")),
            ("Blue.rhoadie-PC.json", Some("Blue.rhoadie-PC.json")),
        ] {
            assert_eq!(new_name(old).as_deref(), new, "{old}");
        }
    }

    /// Only names are made here; nothing is looked at.
    #[test]
    fn the_old_folders_are_the_ones_the_old_versions_used() {
        let before = Before::of(&RHOADIE);
        let own = if cfg!(target_os = "linux") {
            "rhoadie"
        } else {
            "Rhoadie"
        };
        assert!(before.songs.ends_with("Rhoadie"));
        assert!(before.settings.ends_with(format!("{own}/settings.json")));
        let recovery = format!("{own}/recovery.rhoadie.json");
        assert!(before.recovery.ends_with(recovery));
        assert!(before.tools.ends_with(format!("{own}/Tools")));
        assert_eq!(before.keys, KeyRing::named("Rhoadie"));
        if cfg!(windows) {
            let before = Before::of(&CLAUDE_MIDI);
            assert!(before.songs.ends_with("Claude MIDI"));
            assert!(before.settings.ends_with("Claude MIDI/settings.json"));
            let recovery = "Claude MIDI/recovery.cmidi.json";
            assert!(before.recovery.ends_with(recovery));
            assert_eq!(before.keys, KeyRing::named("Claude MIDI"));
        }
    }

    /// A song as the app writes it, with this name.
    fn song(name: &str) -> String {
        let mut session = Session::new();
        session.dispatch(Action::RenameProject { name: name.into() });
        session.to_json()
    }

    /// Settings of the session with one own sound of this name.
    fn own_sound(name: &str) -> String {
        let mut session = Session::new();
        let mut patch = session.view().project.tracks[0].patch.clone();
        (patch.id, patch.name) = (String::new(), name.into());
        session.dispatch(Action::SaveSound { patch });
        session.settings_json()
    }

    /// The app itself, without a window and hardware.
    fn start(c: &Computer) -> Studio {
        Studio::detached(eframe::egui::Context::default(), c.now.clone()).0
    }

    fn sounds_of(studio: &Studio) -> Vec<&str> {
        let mine = &studio.view().my_sounds;
        mine.iter().map(|sound| sound.name.as_str()).collect()
    }

    /// Rhoadie had brought the first three songs over from Claude MIDI, and two were made since. The open one
    /// has changes that are not saved, and there are old programs and notes beside it.
    #[test]
    fn a_computer_that_has_known_both_names_opens_as_it_was_closed() {
        let c = Computer::new("well-used");
        let (before, older) = (c.rhoadie(), c.claude_midi());
        for name in ["Slow one", "Untitled 2", "Untitled"] {
            c.put(&older.songs.join(format!("{name}.cmidi.json")), &song(name));
        }
        c.put(
            &older.recovery,
            "{\"path\":null,\"unsaved\":true,\"song\":\"{}\"}",
        );
        c.put(&older.settings, "{}");
        let names = [
            "Easy Am7 with Strings",
            "Easy Am7",
            "Slow one",
            "Untitled 2",
            "Untitled",
        ];
        for (days, name) in (1..).zip(names) {
            let file = before.songs.join(format!("{name}.rhoadie.json"));
            c.put(&file, &song(name));
            let day = Duration::from_secs(24 * 3600);
            set_time(&file, SystemTime::now() - days * day);
        }
        let last = before.songs.join("Easy Am7.rhoadie.json");
        let elsewhere = c.folder.join("usb").join("Loop.rhoadie.json");
        c.put(&elsewhere, &song("Loop"));
        let settings = json!({
            "session": own_sound("Rainy window"),
            "midiPort": "A guitar", "window": [1500.0, 900.0], "elsewhere": [elsewhere],
            "fastResponse": true, "recordOnFirstNote": true, "guitarInput": "{0.0.1}",
            "ai": { "provider": "gemini", "services": [], "signIn": true, "formats": [], "link": true, "ideas": 2 },
            "tuner": { "microphone": true, "input": "{0.0.2}", "reference": 442.0, "sweetened": true },
            "jam": { "agreedToAnywhere": true, "name": "Somebody" },
        });
        c.put(&before.settings, &settings.to_string());
        let open = json!({ "path": last, "unsaved": true, "song": song("Easy Am7 changed") });
        c.put(&before.recovery, &open.to_string());
        let local = before.recovery.parent().unwrap();
        for (file, text) in [
            (
                "came from Claude MIDI.json",
                "{\"keys\":0,\"others\":0,\"songs\":3}",
            ),
            ("AI apps/app.txt", "C:\\somewhere"),
            ("AI apps/rhoadie-mcp.exe", "MZ"),
            ("AI apps/rhoadie-mcp.old1", "MZ"),
            ("Tools/cloudflared.exe", "MZ"),
        ] {
            c.put(&local.join(file), text);
        }
        fs::create_dir_all(before.tools.join("cloudflared home")).unwrap();
        let old = c.old();

        let brought = c.go().unwrap();
        assert_eq!((brought.songs, brought.failed.len()), (5, 0));
        assert_eq!(c.old(), old);
        // Every setting is exactly what it was.
        let now: Value = serde_json::from_slice(&fs::read(&c.now.settings).unwrap()).unwrap();
        assert_eq!(now, settings);
        let read = serde_json::to_value(Settings::load(&c.now)).unwrap();
        assert_eq!(read, settings, "and Roadie knows all of them");

        let studio = start(&c);
        assert_eq!(sounds_of(&studio), ["Rainy window"]);
        assert_eq!(studio.view().project.name, "Easy Am7 changed");
        let place = c.now.songs.join("Easy Am7.roadie.json");
        assert_eq!(studio.song_path(), Some(&*place));
        assert!(studio.has_unsaved_changes());
        drop(studio);
        let recent = files::recent_songs(&c.now, &Settings::load(&c.now));
        let titles: Vec<&str> = recent.iter().map(|song| song.title.as_str()).collect();
        assert_eq!((titles[0], &titles[1..]), ("Loop", &names[..]));

        // Closing and opening changes nothing, and asks nothing of the old folders.
        assert_eq!(c.go(), None);
        let studio = start(&c);
        assert_eq!(studio.view().project.name, "Easy Am7 changed");
        assert_eq!(sounds_of(&studio), ["Rainy window"]);
        drop(studio);
        assert_eq!(c.old(), old);
    }

    /// The first start has to go on without the settings and the open song. By the next one Roadie has files
    /// of its own in their place.
    #[test]
    fn what_could_not_be_read_at_first_is_not_given_up_for_what_came_since() {
        let c = Computer::new("since");
        let before = c.rhoadie();
        let saved = before.songs.join("Set").join("Saved.rhoadie.json");
        c.put(&saved, &song("Saved"));
        // Folders of these names cannot be read as files.
        fs::create_dir_all(&before.settings).unwrap();
        fs::create_dir_all(&before.recovery).unwrap();
        fs::create_dir_all(&before.held_back).unwrap();
        let brought = c.go().unwrap();
        let missing = [
            "the settings",
            "the open song",
            "the song that was held back",
        ];
        assert_eq!(brought.failed, missing);

        let mut studio = start(&c);
        studio.dispatch(Action::RenameProject {
            name: "Made since".into(),
        });
        let mut patch = studio.view().project.tracks[0].patch.clone();
        (patch.id, patch.name) = (String::new(), "New sound".into());
        studio.dispatch(Action::SaveSound { patch });
        let since = c.folder.join("usb").join("Since.roadie.json");
        c.put(&since, &song("Since"));
        drop(studio);
        let mut settings = Settings::load(&c.now);
        settings.elsewhere = vec![since.clone()];
        files::write_atomic(&c.now.settings, &settings.to_bytes().unwrap()).unwrap();
        let between = fs::read(&c.now.settings).unwrap();

        for folder in [&before.settings, &before.recovery, &before.held_back] {
            fs::remove_dir(folder).unwrap();
        }
        let settings = json!({
            "session": own_sound("Old sound"), "midiPort": "A guitar", "elsewhere": [saved],
            "tuner": { "reference": 432.0 }, "jam": { "agreedToAnywhere": true }, "fromLater": 1,
        });
        c.put(&before.settings, &settings.to_string());
        let open = json!({ "path": null, "unsaved": true, "song": song("Never saved") });
        c.put(&before.recovery, &open.to_string());
        let held = json!({ "path": saved, "unsaved": true, "song": song("Heavy") });
        c.put(&before.held_back, &held.to_string());
        let old = c.old();

        let brought = c.go().unwrap();
        assert!(brought.settings && brought.open_song && brought.failed.is_empty());
        let words = brought.notice().unwrap();
        assert!(words.starts_with("Your settings came over"), "{words}");
        let settings = Settings::load(&c.now);
        assert_eq!(settings.midi_port.as_deref(), Some("A guitar"));
        assert_eq!(settings.tuner.reference, 432.0);
        assert!(settings.jam.agreed_to_anywhere);
        let set = c.now.songs.join("Set").join("Saved.roadie.json");
        assert_eq!(settings.elsewhere, [since, set]);
        let folder = c.now.settings.parent().unwrap();
        let kept = folder.join(format!("{SETTINGS_BETWEEN}.json"));
        assert_eq!(fs::read(kept).unwrap(), between);
        assert_eq!(c.songs(), ["Never saved.roadie.json", "Set"]);
        assert_eq!(c.text("Never saved.roadie.json"), song("Never saved"));
        let held = Recovery::held_back(&c.now).unwrap().unwrap();
        assert_eq!(held.song, song("Heavy"));
        let studio = start(&c);
        assert_eq!(sounds_of(&studio), ["Old sound", "New sound"]);
        assert_eq!(studio.view().project.name, "Made since", "it was open");
        drop(studio);
        assert_eq!(c.go(), None);
        assert_eq!(c.old(), old);
    }

    #[test]
    fn an_open_song_that_is_safe_does_not_come_twice() {
        let c = Computer::new("safe");
        let before = c.rhoadie();
        let file = before.songs.join("Blue.rhoadie.json");
        c.put(&file, &song("Blue"));
        let open = json!({ "path": file, "unsaved": false, "song": song("Blue") });
        c.put(&before.recovery, &open.to_string());
        let ours = json!({ "path": null, "unsaved": true, "song": song("Ours") }).to_string();
        c.put(&c.now.recovery, &ours);
        assert_eq!(c.go().unwrap().failed, Vec::<String>::new());
        assert_eq!(c.songs(), ["Blue.roadie.json"]);
        assert_eq!(fs::read_to_string(&c.now.recovery).unwrap(), ours);
        assert_eq!(c.go(), None);
    }

    #[test]
    fn a_damaged_open_song_is_shown_as_one() {
        let c = Computer::new("damaged-song");
        let before = c.rhoadie();
        c.put(&before.recovery, "{\"path\":null,\"unsa");
        c.put(&before.held_back, "{}");
        assert_eq!(c.go().unwrap().failed, Vec::<String>::new());
        let studio = start(&c);
        assert!(studio.held_back().is_some());
        drop(studio);
        let folder = c.now.recovery.parent().unwrap();
        let kept = folder.join("damaged recovery.roadie.json");
        assert_eq!(fs::read_to_string(kept).unwrap(), "{\"path\":null,\"unsa");
        assert_eq!(c.go(), None, "nobody is told of it at every start");
    }

    #[test]
    fn songs_that_were_put_aside_come_too() {
        let c = Computer::new("aside");
        let before = c.rhoadie();
        c.put(&before.songs.join("Song.rhoadie.json"), "song");
        for (name, text) in [
            ("song left behind.rhoadie.json", "left"),
            ("song left behind 2.rhoadie.json", "another"),
            ("earlier recovery.rhoadie.json", "earlier"),
            ("somebody else's.rhoadie.json", "x"),
        ] {
            c.put(&before.recovery.with_file_name(name), text);
        }
        let damaged = before.settings.with_file_name("damaged settings.json");
        c.put(&damaged, "own sounds");
        assert_eq!(c.go().unwrap().failed, Vec::<String>::new());
        let read = |name: &str| fs::read_to_string(c.now.recovery.with_file_name(name)).ok();
        for (name, text) in [
            ("song left behind.roadie.json", Some("left")),
            ("song left behind 2.roadie.json", Some("another")),
            ("earlier recovery.roadie.json", Some("earlier")),
            ("damaged settings.json", Some("own sounds")),
            ("somebody else's.roadie.json", None),
        ] {
            assert_eq!(read(name).as_deref(), text, "{name}");
        }
    }

    #[test]
    fn songs_come_from_folders_far_down_and_with_half_an_ending() {
        let c = Computer::new("far-down");
        let before = c.rhoadie();
        let deep = "2024/spring/band/tour/first night/encore";
        c.put(&before.songs.join(deep).join("Deep.rhoadie.json"), "deep");
        c.put(&before.songs.join(deep).join("Old.CMIDI.json"), "old");
        c.put(&before.songs.join("From a friend.json"), "friend");
        let settings = json!({ "elsewhere": [
            before.songs.join(deep).join("Deep.rhoadie.json"),
            before.songs.join("From a friend.json"),
        ]});
        c.put(&before.settings, &settings.to_string());
        let brought = c.go().unwrap();
        assert_eq!((brought.songs, brought.others), (2, 1));
        let new = c.now.songs.join(deep);
        assert_eq!(fs::read(new.join("Old.roadie.json")).unwrap(), b"old");
        let friend = c.now.songs.join("From a friend.json");
        assert_eq!(
            Settings::load(&c.now).elsewhere,
            [new.join("Deep.roadie.json"), friend]
        );
    }

    #[test]
    fn a_drive_that_is_not_connected_is_waited_for() {
        let mut c = Computer::new("drive");
        let drive = c.folder.join("old").join("drive");
        c.before[0].songs = drive.join("Rhoadie");
        c.put(&c.rhoadie().settings, "{}");
        assert_eq!(c.go().unwrap().failed, Vec::<String>::new());
        assert_eq!(c.go().unwrap().notice(), None, "there is nothing to tell");
        c.put(&drive.join("Rhoadie").join("Song.rhoadie.json"), "song");
        assert_eq!(c.go().unwrap().songs, 1);
        assert_eq!(c.go(), None);
    }

    /// A song or the settings, held by another program without sharing them.
    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_holds_is_waited_for_and_then_tried_again() {
        use std::os::windows::fs::OpenOptionsExt;
        let c = Computer::new("held");
        let before = c.rhoadie();
        let held = before.songs.join("Held.rhoadie.json");
        c.put(&held, "held");
        c.put(&before.songs.join("Free.rhoadie.json"), "free");
        c.put(&before.settings, "{\"midiPort\":\"A guitar\"}");
        let hold = |path: &Path| {
            let mut how = fs::File::options();
            how.read(true).share_mode(0).open(path).unwrap()
        };
        // The settings only for a moment, the song for as long as this start takes.
        let (settings, song) = (hold(&before.settings), hold(&held));
        let moment = thread::spawn(move || {
            thread::sleep(Duration::from_millis(1800));
            drop(settings);
        });
        let brought = c.go().unwrap();
        moment.join().unwrap();
        assert_eq!(brought.failed, ["\"Held.rhoadie.json\""]);
        assert!(brought.settings);
        assert_eq!(c.songs(), ["Free.roadie.json"]);
        drop(song);
        assert_eq!(c.go().unwrap().songs, 1);
        assert_eq!(c.text("Held.roadie.json"), "held");
        assert_eq!(c.go(), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_path_is_the_same_however_it_is_written() {
        let same = [
            r"C:\Songs\Rhoadie\A.json",
            "c:/songs/rhoadie/a.JSON",
            r"\\?\C:\Songs\Rhoadie\A.json",
        ];
        let folder = Path::new(r"C:\Songs\Rhoadie");
        for path in same.map(Path::new) {
            assert_eq!(plain(path), r"c:\songs\rhoadie\a.json");
            assert!(is_inside(path, folder));
        }
        let share = Path::new(r"\\?\UNC\Box\Home\Songs\A.json");
        assert!(is_inside(share, Path::new(r"\\box\home\songs")));
        assert!(!is_inside(Path::new(r"C:\Songs\Rhoadie 2\A.json"), folder));
    }

    /// With made-up names, because one of the real ones may be open. Except on Windows a folder would stay.
    #[cfg(windows)]
    #[test]
    fn none_of_the_old_ones_runs_beside_this() {
        let place = |name: &str| format!("RoadieTest{name}{}", std::process::id());
        let (rhoadie, claude_midi) = (place("Rhoadie"), place("ClaudeMidi"));
        let old = [("Rhoadie", &*rhoadie), ("Claude MIDI", &*claude_midi)];
        let take = || OldPlaces::take_all(old.into_iter());

        let ours = take().ok().unwrap();
        assert!(OnlyOne::claim_named(&rhoadie).is_none(), "goes away again");
        assert!(OnlyOne::claim_named(&claude_midi).is_none());
        drop(ours);

        let open = OnlyOne::claim_named(&claude_midi).unwrap();
        assert_eq!(take().err(), Some("Claude MIDI"));
        // Rhoadie takes both, and is the one to be closed.
        let too = OnlyOne::claim_named(&rhoadie).unwrap();
        assert_eq!(take().err(), Some("Rhoadie"));
        drop((open, too));
        assert!(take().is_ok());

        let real = OLD_NAMES.iter().map(|old| old.place);
        assert!(real.eq(["RhoadieStudio", "ClaudeMidiStudio"]));
    }
}
