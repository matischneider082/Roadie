//! macOS.

pub use super::unix::{attach_console, show_other, Claim};
use objc2_app_kit::NSWorkspace;
use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::Command,
};

pub const NAME: &str = "macOS";
/// Fits into "choose it in ...".
pub const SOUND_SETTINGS: &str = "System Settings, under Sound";
/// Where a key is kept, for the player.
pub const KEEPS_KEYS: &str = "Your keychain keeps it for you.";

pub fn wants_motion() -> bool {
    !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub fn open(what: &OsStr) -> io::Result<()> {
    Command::new("/usr/bin/open").arg(what).spawn().map(drop)
}

pub fn show_in_folder(path: &Path) -> io::Result<()> {
    // Finder shows the folder with the file selected.
    Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .spawn()
        .map(drop)
}

/// In Application Support. The folder for temporary files would do as well, but an AI app may have another one.
pub fn run_folder(app: &str) -> PathBuf {
    super::unix::run_folder_in_data(app)
}
