//! Brings songs, sounds, settings and keys over from the time when Roadie was called Claude MIDI.
//!
//! The old names in this file are there on purpose.
//!
//! Songs, sounds and settings are only read. Nothing there is moved, changed or deleted, so the version from before
//! still finds them. Only the keys for AI services move: a copy that nobody knows of would still be there after
//! "Forget". It happens once, before the first window opens, and [`DONE`] remembers that. When something could
//! not be copied, the next start tries again; what is there already is never written over.
//!
//! Left where it is, on purpose: exported `.wav` files, which are large and finished; Cloudflare's program, which is
//! fetched again after the usual question; and the link for AI apps, which has a new name and has to be set up again.

use crate::{
    app::TITLE,
    files::{self, Places, Settings},
    host::{
        keys::{Key, KeyRing},
        llm::key_name,
    },
};
use rh_ai::provider::catalogue;
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// What songs were called before. They can still be opened.
pub const OLD_SONG_EXTENSION: &str = "cmidi.json";
const OLD_SOUND_EXTENSION: &str = "cmsound.json";
/// Beside the recovery file, once everything is over here.
const DONE: &str = "came from Claude MIDI.json";
/// The player's own folders inside the songs folder are followed this far down.
const DEEPEST: usize = 4;

/// Where things were.
#[derive(Clone, Debug)]
pub struct Before {
    songs: PathBuf,
    settings: PathBuf,
    recovery: PathBuf,
}

/// Folders, and the group of keys in the system's store, were called this.
const OLD_NAME: &str = "Claude MIDI";

impl Before {
    /// `None` where the old name has never been used, or the system does not say where things are.
    pub fn standard() -> Option<Self> {
        // The old name only ever ran on Windows, and with these folders.
        if !cfg!(windows) {
            return None;
        }
        let folder = OLD_NAME;
        Some(Self {
            songs: dirs::document_dir()?.join(folder),
            settings: dirs::config_dir()?.join(folder).join("settings.json"),
            recovery: dirs::data_local_dir()?
                .join(folder)
                .join(format!("recovery.{OLD_SONG_EXTENSION}")),
        })
    }

    #[cfg(test)]
    fn under(folder: &Path) -> Self {
        Self {
            songs: folder.join("Documents"),
            settings: folder.join("roaming").join("settings.json"),
            recovery: folder
                .join("local")
                .join(format!("recovery.{OLD_SONG_EXTENSION}")),
        }
    }

    fn is_there(&self) -> bool {
        self.songs.is_dir() || self.settings.is_file() || self.recovery.is_file()
    }
}

/// What came over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brought {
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
        let mut words = String::new();
        if !self.failed.is_empty() {
            let few: Vec<&str> = self.failed.iter().take(3).map(String::as_str).collect();
            words = format!(
                "Not everything came over from Claude MIDI: {}{}. It is still in the old folder, and Roadie tries again next time.",
                few.join(", "),
                if self.failed.len() > few.len() { " and more" } else { "" }
            );
        } else if self.songs + self.others + self.keys > 0 || self.settings || self.open_song {
            let songs = match self.songs {
                0 => "Your settings".into(),
                1 => "Your song and settings".to_owned(),
                n => format!("Your {n} songs and your settings"),
            };
            words = format!(
                "{songs} came over from Claude MIDI. Its folder is still there, as it was."
            );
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
}
impl Ring for KeyRing {
    fn has(&self, service: &str) -> bool {
        self.has(service)
    }
    fn load(&self, service: &str) -> Option<Key> {
        self.load(service)
    }
    fn save(&self, service: &str, key: &Key) -> Result<(), String> {
        self.save(service, key)
    }
    fn forget(&self, service: &str) -> Result<(), String> {
        self.forget(service)
    }
}

/// Copies everything that is not here yet. `None` when it has been done before or there is nothing to bring.
pub fn bring_over(before: &Before, now: &Places) -> Option<Brought> {
    bring_with_keys(before, now, &KeyRing::named(OLD_NAME), &now.keys)
}

fn bring_with_keys(
    before: &Before,
    now: &Places,
    old_keys: &impl Ring,
    new_keys: &impl Ring,
) -> Option<Brought> {
    let done = now.recovery.with_file_name(DONE);
    if done.exists() || !before.is_there() {
        return None;
    }
    let mut brought = Brought::default();
    let mut moved = Vec::new();
    copy_folder(&before.songs, &now.songs, DEEPEST, &mut moved, &mut brought);
    // Where a song is now, for everything that names it by its file.
    let new_place = |old: &str| {
        let found = moved.iter().find(|(from, _)| same(from, Path::new(old)));
        found.map(|(_, to)| to.to_string_lossy().into_owned())
    };

    // Whatever is here already is newer.
    if before.settings.is_file() && !now.settings.exists() {
        match bring_settings(&before.settings, &now.settings, new_place) {
            Ok(had_link) => {
                brought.settings = true;
                brought.had_link = had_link;
            }
            Err(_) => brought.failed.push("the settings".into()),
        }
    }
    if before.recovery.is_file() && !now.recovery.exists() {
        match bring_open_song(&before.recovery, &now.recovery, &before.songs, new_place) {
            Ok(()) => brought.open_song = true,
            Err(_) => brought.failed.push("the open song".into()),
        }
    }
    for service in catalogue().iter().map(|info| key_name(info.id)) {
        let Some(key) = old_keys.load(service) else {
            continue;
        };
        if !new_keys.has(service) {
            match new_keys.save(service, &key) {
                Ok(()) => brought.keys += 1,
                Err(_) => {
                    brought.failed.push(format!("the key for {service}"));
                    continue;
                }
            }
        }
        // Another key than the one here is not ours to throw away.
        if new_keys.load(service).as_ref() == Some(&key) && old_keys.forget(service).is_err() {
            brought.failed.push(format!("the key for {service}"));
        }
    }

    if brought.failed.is_empty() {
        let note =
            json!({ "songs": brought.songs, "others": brought.others, "keys": brought.keys });
        // Without it everything is looked at again next time, which does no harm.
        let _ = files::write_atomic(&done, note.to_string().as_bytes());
    }
    Some(brought)
}

/// Windows does not care about capital letters in names, so neither does this.
fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// The new name of a file, or `None` for what stays where it is.
fn new_name(name: &str) -> Option<String> {
    // Only the plain letters, so that both are equally long.
    let lower = name.to_ascii_lowercase();
    let without = |ending: &str| {
        let stem = lower.strip_suffix(ending)?.strip_suffix('.')?;
        name.get(..stem.len())
    };
    if let Some(stem) = without(OLD_SONG_EXTENSION) {
        return Some(format!("{stem}.{}", files::SONG_EXTENSION));
    }
    if let Some(stem) = without(OLD_SOUND_EXTENSION) {
        return Some(format!("{stem}.{}", files::SOUND_EXTENSION));
    }
    lower.ends_with(".mid").then(|| name.to_owned())
}

fn copy_folder(
    from: &Path,
    to: &Path,
    deeper: usize,
    moved: &mut Vec<(PathBuf, PathBuf)>,
    brought: &mut Brought,
) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // Links are not followed: they may lead anywhere, also back up.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() && deeper > 0 {
            copy_folder(&path, &to.join(&name), deeper - 1, moved, brought);
            continue;
        }
        let Some(new) = new_name(&name).filter(|_| kind.is_file()) else {
            continue;
        };
        match copy_file(&path, &to.join(new)) {
            Ok(place) => {
                if name.to_lowercase().ends_with(OLD_SONG_EXTENSION) {
                    brought.songs += 1;
                } else {
                    brought.others += 1;
                }
                moved.push((path, place));
            }
            Err(_) => brought.failed.push(format!("\"{name}\"")),
        }
    }
}

/// Copies a file with the time of its last change. When there is another one of that name, both are kept.
fn copy_file(from: &Path, to: &Path) -> io::Result<PathBuf> {
    let bytes = fs::read(from)?;
    let changed = fs::metadata(from).and_then(|info| info.modified());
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
    if let Ok(time) = changed {
        // Songs are listed by it. If it cannot be set, the song is still there.
        let _ = fs::File::options()
            .write(true)
            .open(&place)
            .and_then(|file| file.set_modified(time));
    }
    Ok(place)
}

/// Returns whether AI apps were connected.
fn bring_settings(
    from: &Path,
    to: &Path,
    new_place: impl Fn(&str) -> Option<String>,
) -> io::Result<bool> {
    let mut all: Value = serde_json::from_slice(&fs::read(from)?)?;
    if let Some(list) = all.get_mut("elsewhere").and_then(Value::as_array_mut) {
        for path in list {
            if let Some(new) = path.as_str().and_then(&new_place) {
                *path = new.into();
            }
        }
    }
    // What Roadie would throw away as damaged is not brought over as a success.
    let settings: Settings = serde_json::from_value(all.clone())?;
    files::write_atomic(to, &serde_json::to_vec_pretty(&all)?)?;
    Ok(settings.ai.link)
}

fn bring_open_song(
    from: &Path,
    to: &Path,
    old_songs: &Path,
    new_place: impl Fn(&str) -> Option<String>,
) -> io::Result<()> {
    let mut all: Value = serde_json::from_slice(&fs::read(from)?)?;
    if let Some(old) = all["path"].as_str().map(str::to_owned) {
        if let Some(new) = new_place(&old) {
            all["path"] = new.into();
        } else if Path::new(&old)
            .ancestors()
            .any(|above| same(above, old_songs))
        {
            // Saving must not write into the old folder. Without a file, the song asks for a name.
            all["path"] = Value::Null;
            all["unsaved"] = true.into();
        }
    }
    let _: files::Recovery = serde_json::from_value(all.clone())?;
    files::write_atomic(to, &serde_json::to_vec(&all)?)
}

/// The old name's place as the only one running, held for as long as Roadie runs. Both would want the guitar, and
/// the old one goes away by itself when it sees that its place is taken.
pub struct OldPlace {
    #[cfg(windows)]
    _claim: crate::host::system::OnlyOne,
}

impl OldPlace {
    /// `None` while the old one is open.
    pub fn take() -> Option<Self> {
        Some(Self {
            #[cfg(windows)]
            _claim: crate::host::system::OnlyOne::claim_named(windows::core::w!(
                "Local\\ClaudeMidiStudio"
            ))?,
        })
    }

    /// Shown instead of opening when the old one still runs.
    pub fn say_that_it_is_open() {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Info)
            .set_title(TITLE)
            .set_description(
                "Claude MIDI, the version from before, is still open. Close it, then open Roadie again. Your \
                 songs and settings will come over by themselves.",
            )
            .show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Recovery;
    use std::{
        cell::RefCell,
        collections::BTreeMap,
        time::{Duration, SystemTime},
    };

    /// Keys in memory.
    #[derive(Default)]
    struct Pocket(RefCell<BTreeMap<String, Key>>);
    impl Ring for Pocket {
        fn has(&self, service: &str) -> bool {
            self.0.borrow().contains_key(service)
        }
        fn load(&self, service: &str) -> Option<Key> {
            self.0.borrow().get(service).cloned()
        }
        fn save(&self, service: &str, key: &Key) -> Result<(), String> {
            self.0.borrow_mut().insert(service.into(), key.clone());
            Ok(())
        }
        fn forget(&self, service: &str) -> Result<(), String> {
            self.0.borrow_mut().remove(service);
            Ok(())
        }
    }

    /// Made-up folders that remove themselves.
    struct Computer {
        folder: PathBuf,
        before: Before,
        now: Places,
        old_keys: Pocket,
        new_keys: Pocket,
    }
    impl Computer {
        fn new(name: &str) -> Self {
            let own = format!("{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(format!("roadie-moving-{own}"));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self {
                before: Before::under(&folder.join("old")),
                now: Places::under(&folder.join("new")),
                old_keys: Pocket::default(),
                new_keys: Pocket::default(),
                folder,
            }
        }
        fn put(&self, path: &Path, text: &str) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        /// Every file of the old one, with what is in it and when it was changed.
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
        fn read(&self, path: &Path) -> Value {
            serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
        }
        fn go(&self) -> Option<Brought> {
            bring_with_keys(&self.before, &self.now, &self.old_keys, &self.new_keys)
        }
    }
    impl Drop for Computer {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn everything_comes_over_once_and_nothing_old_is_touched() {
        let c = Computer::new("whole");
        let songs = c.before.songs.clone();
        c.put(&songs.join("Night drive.cmidi.json"), "{\"a\":1}");
        c.put(&songs.join("v1.2 idea.CMIDI.JSON"), "{\"b\":2}");
        c.put(&songs.join("Live set").join("Opener.cmidi.json"), "{}");
        c.put(&songs.join("My sounds.cmsound.json"), "[]");
        c.put(&songs.join("Night drive.mid"), "MThd");
        c.put(&songs.join("Night drive.wav"), "RIFF");
        c.put(&songs.join("notes.txt"), "mine");
        let long_ago = SystemTime::now() - Duration::from_secs(90 * 24 * 3600);
        let file = fs::File::options()
            .write(true)
            .open(songs.join("Night drive.cmidi.json"))
            .unwrap();
        file.set_modified(long_ago).unwrap();
        drop(file);
        let elsewhere = c.folder.join("usb").join("Loop.cmidi.json");
        let settings = json!({
            "session": "{}", "midiPort": "Jamstik", "fastResponse": true,
            "elsewhere": [elsewhere, songs.join("Live set").join("Opener.cmidi.json")],
            "ai": { "provider": "claude", "link": true },
            "fromLater": [1, 2],
        });
        c.put(&c.before.settings, &settings.to_string());
        let open = json!({ "path": songs.join("night drive.cmidi.json"), "unsaved": false, "song": "{\"a\":1}" });
        c.put(&c.before.recovery, &open.to_string());
        let key = Key::from_pasted("not-a-real-key-1").unwrap();
        c.old_keys.save("Claude", &key).unwrap();
        let old = c.old();

        let brought = c.go().unwrap();
        assert_eq!(
            brought,
            Brought {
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
        assert!(
            words.starts_with("Your 3 songs") && words.ends_with("AI apps again."),
            "{words}"
        );
        assert_eq!(c.old(), old, "the old folders are exactly as they were");
        assert!(!c.old_keys.has("Claude"), "a key is only in one place");

        let new = &c.now.songs;
        let song = new.join("Night drive.roadie.json");
        assert_eq!(fs::read(&song).unwrap(), b"{\"a\":1}");
        let changed = fs::metadata(&song).unwrap().modified().unwrap();
        let off = changed
            .duration_since(long_ago)
            .unwrap_or_else(|e| e.duration());
        assert!(
            off < Duration::from_secs(2),
            "songs are listed by the time of their last change"
        );
        for there in [
            "v1.2 idea.roadie.json",
            "Live set/Opener.roadie.json",
            "My sounds.rhsound.json",
            "Night drive.mid",
        ] {
            assert!(new.join(there).is_file(), "{there}");
        }
        for not in ["Night drive.wav", "notes.txt", "Night drive.cmidi.json"] {
            assert!(!new.join(not).exists(), "{not}");
        }
        assert_eq!(c.new_keys.load("Claude"), Some(key));

        // The app itself understands what it finds.
        let settings = Settings::load(&c.now);
        assert_eq!(settings.midi_port.as_deref(), Some("Jamstik"));
        assert!(settings.fast_response && settings.ai.link);
        assert_eq!(
            settings.elsewhere,
            [elsewhere, new.join("Live set").join("Opener.roadie.json")]
        );
        assert_eq!(
            c.read(&c.now.settings)["fromLater"],
            json!([1, 2]),
            "nothing unknown is lost"
        );
        let open = Recovery::load(&c.now).unwrap().unwrap();
        assert_eq!(open.path, Some(song.clone()));
        assert!(!open.unsaved);
        let recent = files::recent_songs(&c.now, &settings);
        assert!(recent.iter().any(|s| s.title == "Night drive"));

        // From now on the new folders belong to the player.
        fs::remove_file(&song).unwrap();
        assert_eq!(c.go(), None);
        assert!(!song.exists(), "a deleted song does not come back");
    }

    #[test]
    fn whatever_is_here_already_stays() {
        let c = Computer::new("both");
        c.put(&c.before.songs.join("Same.cmidi.json"), "same");
        c.put(&c.before.songs.join("Other.cmidi.json"), "old");
        c.put(&c.before.songs.join("No. 5.cmidi.json"), "old");
        c.put(&c.now.songs.join("No. 5.roadie.json"), "new");
        c.put(&c.now.songs.join("Same.roadie.json"), "same");
        c.put(&c.now.songs.join("Other.roadie.json"), "new");
        c.put(&c.before.settings, "{\"midiPort\":\"old\"}");
        c.put(&c.now.settings, "{\"midiPort\":\"new\"}");
        let of = |n: u8| Key::from_pasted(&format!("not-a-real-key-{n}")).unwrap();
        c.old_keys.save("Gemini", &of(1)).unwrap();
        c.new_keys.save("Gemini", &of(2)).unwrap();
        c.old_keys.save("Claude", &of(3)).unwrap();
        c.new_keys.save("Claude", &of(3)).unwrap();
        let open = json!({ "path": c.before.songs.join("Other.cmidi.json"), "unsaved": true, "song": "old" });
        c.put(&c.before.recovery, &open.to_string());

        let brought = c.go().unwrap();
        assert_eq!(
            (brought.songs, brought.settings, brought.keys),
            (3, false, 0)
        );
        let text = |name: &str| fs::read_to_string(c.now.songs.join(name)).unwrap();
        assert_eq!(text("Other.roadie.json"), "new");
        assert_eq!(text("Other 2.roadie.json"), "old", "both are kept");
        assert_eq!(text("No. 5 2.roadie.json"), "old");
        assert!(!c.now.songs.join("Same 2.roadie.json").exists());
        assert_eq!(Settings::load(&c.now).midi_port.as_deref(), Some("new"));
        assert_eq!(c.new_keys.load("Gemini"), Some(of(2)));
        assert_eq!(c.old_keys.load("Gemini"), Some(of(1)), "it is another one");
        assert_eq!(c.new_keys.load("Claude"), Some(of(3)));
        assert!(!c.old_keys.has("Claude"));
        let open = Recovery::load(&c.now).unwrap().unwrap();
        assert_eq!(
            open.path,
            Some(c.now.songs.join("Other 2.roadie.json")),
            "the open song is the old one"
        );
    }

    #[test]
    fn what_does_not_work_is_said_and_tried_again() {
        let c = Computer::new("again");
        c.put(&c.before.songs.join("Good.cmidi.json"), "good");
        c.put(&c.before.settings, "{ not json");
        // The song that was open has gone from the old folder.
        let gone = json!({ "path": c.before.songs.join("Gone.cmidi.json"), "unsaved": false, "song": "text" });
        c.put(&c.before.recovery, &gone.to_string());
        let old = c.old();
        let brought = c.go().unwrap();
        assert_eq!(brought.failed, ["the settings"]);
        assert!(brought
            .notice()
            .unwrap()
            .starts_with("Not everything came over"));
        assert!(
            !c.now.settings.exists(),
            "damaged settings do not replace the usual ones"
        );
        let open = Recovery::load(&c.now).unwrap().unwrap();
        assert_eq!(
            (open.path, open.unsaved),
            (None, true),
            "saving never writes into the old folder"
        );

        assert!(c.go().is_some(), "not done yet");
        assert!(
            !c.now.songs.join("Good 2.roadie.json").exists(),
            "no second copy"
        );
        assert_eq!(c.old(), old);
        // Settings that name nothing at all are fine.
        c.put(&c.before.settings, "{}");
        assert_eq!(c.go().unwrap().failed, Vec::<String>::new());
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
    fn a_song_with_the_old_ending_can_still_be_opened() {
        let old = Path::new("from a friend/Blue in green.cmidi.json");
        assert_eq!(files::song_title(old), "Blue in green");
        let new = Path::new("from a friend/Blue in green.roadie.json");
        assert_eq!(files::with_song_extension(old), new);
    }

    #[test]
    fn the_kinds_of_files_get_their_new_names() {
        for (old, new) in [
            ("a.cmidi.json", Some("a.roadie.json")),
            ("No. 5.cmidi.json", Some("No. 5.roadie.json")),
            ("é.CmSound.Json", Some("é.rhsound.json")),
            ("İ.cmidi.json", Some("İ.roadie.json")),
            ("x.MID", Some("x.MID")),
            ("x.wav", None),
            (".saving-1-2.tmp", None),
            ("cmidi.json", None),
            ("x.roadie.json", None),
        ] {
            assert_eq!(new_name(old).as_deref(), new, "{old}");
        }
    }
}
