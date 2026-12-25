//! What macOS and Linux have in common: a private folder for sockets, and running only once.

use super::{app_folder, APP};
use std::{
    fs::{self, DirBuilder, File, TryLockError},
    io,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
};

/// A socket's whole path has to fit into this many bytes, with a zero at the end. Linux allows four more.
const LONGEST_SOCKET: usize = 103;

pub fn attach_console() {}

/// The user this program runs as.
pub fn me() -> u32 {
    // SAFETY: a plain call that cannot fail.
    unsafe { libc::geteuid() }
}

/// Where a socket or lock of this name goes: in a folder that belongs to this user and that nobody else can
/// open. Makes the folder when it is not there yet, and refuses one that is not private.
pub fn private_path(name: &str) -> io::Result<PathBuf> {
    private_path_of(APP, name)
}

/// The same for an app with another name, such as this one had before.
fn private_path_of(app: &str, name: &str) -> io::Result<PathBuf> {
    let usual = super::imp::run_folder(app);
    let path = usual.join(name);
    let path = if path.as_os_str().len() <= LONGEST_SOCKET {
        path
    } else {
        // A very long user name. Anybody can make folders in /tmp, which is why ownership is checked below.
        Path::new("/tmp")
            .join(format!("{}-{}", app.to_lowercase(), me()))
            .join(name)
    };
    make_private(path.parent().unwrap_or(&usual))?;
    Ok(path)
}

/// Make sure that this folder exists, is really a folder, and is closed to everybody else.
fn make_private(folder: &Path) -> io::Result<()> {
    if let Some(above) = folder.parent() {
        fs::create_dir_all(above)?;
    }
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    // Not following a link: somebody else may have put one there.
    let found = fs::symlink_metadata(folder)?;
    if !found.is_dir() || found.uid() != me() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} belongs to somebody else", folder.display()),
        ));
    }
    if found.mode() & 0o077 != 0 {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// A locked file, and a socket through which a second one can ask for the window.
pub struct Claim {
    /// The lock goes with the file, also when the program crashes.
    _lock: Option<File>,
    socket: Option<PathBuf>,
}

const LOCK: &str = "only-one.lock";
const FRONT: &str = "front.sock";

impl Claim {
    pub fn new(app: &str) -> Option<Self> {
        let free = |lock| Self {
            _lock: lock,
            socket: None,
        };
        let open = |path| {
            let mut how = File::options();
            how.create(true).truncate(false).write(true).mode(0o600);
            how.open(path)
        };
        let Ok(file) = private_path_of(app, LOCK).and_then(open) else {
            return Some(free(None));
        };
        match file.try_lock() {
            Ok(()) => Some(free(Some(file))),
            Err(TryLockError::WouldBlock) => None,
            Err(TryLockError::Error(_)) => Some(free(None)),
        }
    }

    pub fn answer(&mut self, to_front: Box<dyn Fn() + Send>) {
        if self._lock.is_none() {
            return;
        }
        let Ok(path) = private_path(FRONT) else {
            return;
        };
        // Left behind by a crash. It is ours to remove, because we have the lock.
        let _ = fs::remove_file(&path);
        let Ok(door) = UnixListener::bind(&path) else {
            return;
        };
        self.socket = Some(path);
        // Waits for as long as the program runs, and ends with it.
        let _ = std::thread::Builder::new()
            .name("one window".into())
            .spawn(move || door.incoming().flatten().for_each(|_| to_front()));
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(path) = &self.socket {
            let _ = fs::remove_file(path);
        }
    }
}

/// Knocking is enough; there is nothing to say.
pub fn show_other(_title: &str) {
    if let Ok(path) = private_path(FRONT) {
        let _ = UnixStream::connect(path);
    }
}

/// The folder under the user's own data, for when the system has no better place for sockets.
pub fn run_folder_in_data(app: &str) -> PathBuf {
    let data = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    data.join(app_folder(app)).join("run")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_for_sockets_is_private() {
        let folder = std::env::temp_dir().join(format!("roadie-private-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        make_private(&folder).unwrap();
        let mode = || fs::metadata(&folder).unwrap().mode() & 0o777;
        assert_eq!(mode(), 0o700);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        make_private(&folder).unwrap();
        assert_eq!(mode(), 0o700, "opened up by accident, closed again");
        fs::remove_dir_all(&folder).unwrap();

        // A link is not a folder, even when it leads to one of ours.
        let real = folder.with_extension("real");
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &folder).unwrap();
        assert!(make_private(&folder).is_err());
        fs::remove_file(&folder).unwrap();
        fs::remove_dir_all(&real).unwrap();
    }

    #[test]
    fn socket_paths_are_short_enough() {
        let path = private_path("roadie-test-something-rather-long-1234567.v1.sock").unwrap();
        assert!(path.as_os_str().len() <= LONGEST_SOCKET);
    }
}
