//! Linux with a desktop. Most of what a desktop knows is asked through D-Bus.

pub use super::unix::{attach_console, show_other, Claim};
use std::{
    ffi::OsStr,
    fmt::Write,
    io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::Duration,
};
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::OwnedValue,
};

pub const NAME: &str = "Linux";
/// Fits into "choose it in ...".
pub const SOUND_SETTINGS: &str = "your sound settings";
/// Where a key is kept, for the player.
pub const KEEPS_KEYS: &str = "Your system's key store keeps it for you.";

/// Asks the desktop, which may take a while to answer or not be there at all.
pub fn wants_motion() -> bool {
    const PATIENCE: Duration = Duration::from_millis(400);
    let (tell, told) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("ask about motion".into())
        .spawn(move || tell.send(motion_setting()));
    let answer = told.recv_timeout(PATIENCE).ok().flatten();
    answer.unwrap_or(true)
}

fn motion_setting() -> Option<bool> {
    let bus = Connection::session().ok()?;
    let settings = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .ok()?;
    let read = |group: &str, key: &str| -> Option<OwnedValue> {
        settings.call("ReadOne", &(group, key)).ok()
    };
    // Newer desktops say so in a common way, GNOME in its own.
    let reduced = read("org.freedesktop.appearance", "reduced-motion");
    if reduced.and_then(|v| u32::try_from(v).ok()) == Some(1) {
        return Some(false);
    }
    let gnome = read("org.gnome.desktop.interface", "enable-animations")?;
    bool::try_from(gnome).ok()
}

pub fn open(_: &OsStr) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// File managers that can select a file all answer to the same name. Others at least open the folder.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    let path = path.to_path_buf();
    let work = move || {
        if select(&path).is_none() {
            let _ = Command::new("xdg-open")
                .arg(path.parent().unwrap_or(&path))
                .status();
        }
    };
    thread::Builder::new()
        .name("file manager".into())
        .spawn(work)
        .map(drop)
}

fn select(path: &Path) -> Option<()> {
    let bus = Connection::session().ok()?;
    let name = "org.freedesktop.FileManager1";
    let files = Proxy::new(&bus, name, "/org/freedesktop/FileManager1", name).ok()?;
    let items = [address_of(path)];
    files.call::<_, _, ()>("ShowItems", &(&items[..], "")).ok()
}

/// A path as a web address: `file:///home/ana/Night%20drive.wav`.
fn address_of(path: &Path) -> String {
    let mut address = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                address.push(char::from(*byte));
            }
            _ => {
                let _ = write!(address, "%{byte:02X}");
            }
        }
    }
    address
}

/// `XDG_RUNTIME_DIR` is made for sockets. It is only there while somebody is signed in, and an AI app may have
/// lost the variable, so its usual place is tried as well.
pub fn run_folder(app: &str) -> PathBuf {
    let named = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let usual = PathBuf::from(format!("/run/user/{}", super::unix::me()));
    let found = named.into_iter().chain([usual]);
    let found = found.into_iter().find(|f| f.is_absolute() && f.is_dir());
    match found {
        Some(folder) => folder.join(super::app_folder(app)),
        None => super::unix::run_folder_in_data(app),
    }
}

/// Have a thread that makes sound served before others. The worst that can happen is that nothing changes.
///
/// Whoever may use real-time priorities, as people who make music on Linux often have arranged, gets a low one.
/// Everybody else gets the next best thing from RealtimeKit, which desktops bring along. Its real-time offer
/// comes with a limit that ends the program when one block takes too long, so that one is not taken.
pub fn hurry(thread: libc::pid_t) {
    const LOW: libc::c_int = 10;
    const NICE: i32 = -11;
    let wish = libc::sched_param {
        sched_priority: LOW,
    };
    let policy = libc::SCHED_RR | libc::SCHED_RESET_ON_FORK;
    // SAFETY: the structure outlives the call. A thread that has ended meanwhile makes it fail.
    if unsafe { libc::sched_setscheduler(thread, policy, &wish) } == 0 {
        return;
    }
    let ask = || {
        let bus = Connection::system().ok()?;
        let name = "org.freedesktop.RealtimeKit1";
        let kit = Proxy::new(&bus, name, "/org/freedesktop/RealtimeKit1", name).ok()?;
        let wish = (u64::try_from(thread).ok()?, NICE);
        kit.call::<_, _, ()>("MakeThreadHighPriority", &wish).ok()
    };
    ask();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_addresses() {
        assert_eq!(
            address_of(Path::new("/home/ana/Été #1.wav")),
            "file:///home/ana/%C3%89t%C3%A9%20%231.wav"
        );
    }

    #[test]
    fn asking_for_priority_never_fails_loudly() {
        // SAFETY: a plain call.
        hurry(unsafe { libc::gettid() });
        hurry(-1);
    }
}
