//! Windows.

use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{w, BOOL, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE},
        System::{
            Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE},
            LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32},
            SystemInformation::GetSystemWindowsDirectoryW,
            Threading::CreateMutexW,
        },
        UI::WindowsAndMessaging::{
            FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SystemParametersInfoW,
            SPI_GETCLIENTAREAANIMATION, SW_RESTORE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        },
    },
};

pub const NAME: &str = "Windows";
/// Fits into "choose it in ...".
pub const SOUND_SETTINGS: &str = "the Windows sound settings";
/// Where a key is kept, for the player.
pub const KEEPS_KEYS: &str = "Windows keeps it for you.";

pub fn wants_motion() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Windows writes one BOOL to the address given, which outlives the call.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_err() || on.as_bool()
}

pub fn trust_only_the_system() -> Result<(), String> {
    // SAFETY: a plain call. Every Windows this runs on knows it.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let program = std::env::current_exe().ok();
    match program.as_deref().and_then(Path::parent) {
        Some(folder) => nothing_planted_in(folder),
        None => Ok(()),
    }
}

/// When the graphics driver fails, the library for the window tries these, and it looks beside the program for
/// them whatever Windows has been told. Nothing of ours has such a name.
const LOOKED_FOR_BESIDE_US: [&str; 3] = ["libEGL.dll", "libGLESv2.dll", "atioglxx.dll"];

fn nothing_planted_in(folder: &Path) -> Result<(), String> {
    let mut files = LOOKED_FOR_BESIDE_US.iter().map(|name| folder.join(name));
    match files.find(|file| file.exists()) {
        Some(file) => Err(format!(
            "A file in the app's folder does not belong to it and could be harmful:\n\n{}\n\nDelete that file, or \
             unpack the app again into a new, empty folder.",
            file.display()
        )),
        None => Ok(()),
    }
}

/// Explorer opens addresses and programs.
pub fn open(what: &OsStr) -> io::Result<()> {
    explorer().arg(what).spawn().map(drop)
}

/// The one that came with Windows. By its name alone, a program beside ours that is called the same would be started.
fn explorer() -> Command {
    let mut name = [0; 512];
    // SAFETY: Windows writes at most as many characters as there is room for.
    let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut name)) } as usize;
    let windows = match name.get(..length) {
        Some(found) if length > 0 => PathBuf::from(OsString::from_wide(found)),
        _ => PathBuf::from(r"C:\Windows"),
    };
    Command::new(windows.join("explorer.exe"))
}

pub fn show_in_folder(path: &Path) -> io::Result<()> {
    // Explorer wants the comma and the quotes exactly like this.
    use std::os::windows::process::CommandExt;
    explorer()
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(drop)
}

/// A release build has no console of its own; borrow the one it was started from. When the output
/// is already redirected to a file or pipe, Windows keeps using that.
pub fn attach_console() {
    // SAFETY: plain calls without pointers; failing only means there is no console to use.
    unsafe {
        let redirected =
            GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| !h.is_invalid() && !h.0.is_null());
        if !redirected {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// A named mutex.
pub struct Claim(HANDLE);

impl Claim {
    pub fn new() -> Option<Self> {
        Self::named(w!("Local\\RoadieStudio"))
    }

    /// `name` is one that `w!` has made.
    pub fn named(name: PCWSTR) -> Option<Self> {
        // SAFETY: a plain call; the name is a static string.
        let claim = unsafe { CreateMutexW(None, false, name) };
        // SAFETY: reads the result of the call just made.
        let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        match claim {
            Err(_) => Some(Self(HANDLE::default())),
            Ok(handle) => {
                let claim = Self(handle);
                (!taken).then_some(claim)
            }
        }
    }

    /// The second one brings our window to the front by itself, see [`show_other`].
    pub fn answer(&mut self, _: Box<dyn Fn() + Send>) {}
}

impl Drop for Claim {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: created by `new` and closed only here.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn show_other(title: &str) {
    // SAFETY: plain calls; a window that closes in between makes them fail harmlessly.
    unsafe {
        if let Ok(window) = FindWindowW(None, &HSTRING::from(title)) {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_is_the_one_that_came_with_windows() {
        let explorer = explorer();
        let program = Path::new(explorer.get_program());
        assert!(program.is_absolute() && program.is_file(), "{program:?}");
    }

    #[test]
    fn a_planted_library_is_noticed() {
        let folder = std::env::temp_dir().join(format!("planted-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(nothing_planted_in(&folder), Ok(()));
        // Windows does not care about capitals.
        std::fs::write(folder.join("LIBEGL.DLL"), "nothing").unwrap();
        let told = nothing_planted_in(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(told.is_err_and(|told| told.contains("libEGL.dll")));
    }
}
