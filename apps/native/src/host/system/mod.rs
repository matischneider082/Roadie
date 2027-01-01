//! What differs from one operating system to the next and has no better place: its name in texts, its file
//! manager, whether it wants things to move, where our own files are, and running only once.
//!
//! Everything here has the same form on Windows, macOS and Linux. Whatever only one of them needs stays in
//! `windows.rs`, `macos.rs`, `linux.rs`, or in `unix.rs` for the last two.

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
#[cfg(unix)]
pub(crate) mod unix;

use std::{
    borrow::Cow,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

#[cfg(target_os = "linux")]
pub(crate) use imp::hurry;
pub use imp::{KEEPS_KEYS, NAME, SOUND_SETTINGS};

/// Whether things may move on their own. False when the player has switched animations off in the system.
pub fn wants_motion() -> bool {
    imp::wants_motion()
}

/// Open the file manager with this file selected.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    imp::show_in_folder(path)
}

/// Take libraries only from the system, never from the app's own folder, where a careless download may have put
/// one. This has to come before anything else. The error is for the player, and the app must not go on then.
pub fn trust_only_the_system() -> Result<(), String> {
    #[cfg(windows)]
    imp::trust_only_the_system()?;
    Ok(())
}

/// Open an address or a program as if the player had tapped it. Its exit code says nothing. Linux has no one way.
pub fn open(what: impl AsRef<OsStr>) -> io::Result<()> {
    imp::open(what.as_ref())
}

/// Let the output of a check reach the terminal the app was started from.
pub fn attach_console() {
    imp::attach_console();
}

/// What this app calls itself.
pub const APP: &str = "Roadie";

/// What the folders with the settings, data and sockets of an app are called, by the customs of the system. This
/// app had other names before, and folders under each of them.
pub fn app_folder(name: &str) -> String {
    if cfg!(target_os = "linux") {
        name.to_lowercase()
    } else {
        name.into()
    }
}

/// Keys the way they are written on this system's keyboards. `keys` is like "Ctrl + Shift + Z".
pub fn shortcut(keys: &str) -> Cow<'_, str> {
    keys_for(cfg!(target_os = "macos"), keys)
}

fn keys_for(mac: bool, keys: &str) -> Cow<'_, str> {
    if mac {
        keys.replace("Ctrl", "Cmd").into()
    } else {
        keys.into()
    }
}

/// A folder that came with the app, such as "assets/instruments" or "web".
///
/// It is next to the program, or in one of the folders above it, which is how it is found while the app is being
/// developed. On macOS it is inside the app, and a Linux package may put it in `share`.
pub fn own_folder(name: &str) -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let mut places = places_beside(&program, name);
    let found = places.find(|folder| folder.is_dir());
    drop(places);
    found
}

fn places_beside<'a>(program: &'a Path, name: &'a str) -> impl Iterator<Item = PathBuf> + 'a {
    const INSIDE: &[&str] = if cfg!(target_os = "macos") {
        &["", "Resources"]
    } else if cfg!(target_os = "linux") {
        &["", "share/roadie"]
    } else {
        &[""]
    };
    let above = program.ancestors().skip(1);
    above.flat_map(move |folder| INSIDE.iter().map(move |i| folder.join(i).join(name)))
}

/// Held while the program runs, so that opening it twice does not give two studios that fight over the guitar
/// and the recovery file.
pub struct OnlyOne(imp::Claim);

/// Windows knows a running app by a name of its own. Elsewhere a lock lies in the app's folder for sockets.
const OUR_PLACE: &str = if cfg!(windows) { "RoadieStudio" } else { APP };

impl OnlyOne {
    /// `None` when another one is running already. If the system cannot tell, better two studios than none.
    pub fn claim() -> Option<Self> {
        Self::claim_named(OUR_PLACE)
    }

    /// The same for a name the app had before.
    pub fn claim_named(place: &str) -> Option<Self> {
        imp::Claim::new(place).map(Self)
    }

    /// From now on, come to the front when somebody tries to open a second one.
    pub fn answer(&mut self, to_front: impl Fn() + Send + 'static) {
        self.0.answer(Box::new(to_front));
    }

    /// Bring the running one to the front.
    pub fn show_other(title: &str) {
        imp::show_other(title);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_studio_at_a_time() {
        // A running Roadie would hold the claim; then there is nothing to test.
        let Some(first) = OnlyOne::claim() else {
            return;
        };
        assert!(OnlyOne::claim().is_none());
        drop(first);
        // A program that another test starts in this moment has a copy of the lock until it runs.
        let again = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            OnlyOne::claim()
        });
        assert!(again.is_some());
    }

    #[test]
    fn shortcuts_are_written_as_on_the_keyboard() {
        assert_eq!(keys_for(false, "Ctrl + Shift + Z"), "Ctrl + Shift + Z");
        assert_eq!(keys_for(true, "Ctrl + Shift + Z"), "Cmd + Shift + Z");
        assert_eq!(keys_for(true, "Space"), "Space");
    }

    #[test]
    fn our_own_folders_are_beside_the_program_or_above_it() {
        let program: PathBuf = ["top", "target", "release", "app"].iter().collect();
        let places: Vec<PathBuf> = places_beside(&program, "web").collect();
        let expected = |parts: &[&str]| parts.iter().collect::<PathBuf>();
        assert_eq!(places[0], expected(&["top", "target", "release", "web"]));
        assert!(places.contains(&expected(&["top", "web"])));
    }

    #[test]
    fn asking_about_motion_is_quick() {
        let start = std::time::Instant::now();
        wants_motion();
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }
}
