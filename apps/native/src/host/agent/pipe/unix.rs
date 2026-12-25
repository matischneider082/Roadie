//! A socket in a private folder.

use crate::host::system::unix::{me, private_path};
use std::{
    fs, io,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener as StdListener, UnixStream as StdStream},
    },
    path::PathBuf,
    time::Duration,
};
use tokio::{
    net::{UnixListener, UnixStream},
    time,
};

pub type Visitor = UnixStream;
pub type Line = UnixStream;

/// The socket's path. `group` is "roadie" except in tests.
pub fn name(group: &str) -> io::Result<String> {
    let path = private_path(&format!("{group}.v1.sock"))?;
    let path = path.into_os_string().into_string();
    path.map_err(|_| io::Error::other("the home folder has an unusual name"))
}

/// Waits for AI apps. The socket goes when this does.
pub struct Door {
    listener: UnixListener,
    path: PathBuf,
}

impl Door {
    /// Fails when another app is listening there already.
    pub fn open(name: &str) -> io::Result<Self> {
        let path = PathBuf::from(name);
        if path.exists() {
            if StdStream::connect(&path).is_ok() {
                return Err(io::ErrorKind::AddrInUse.into());
            }
            // Left behind by a crash.
            fs::remove_file(&path)?;
        }
        let listener = StdListener::bind(&path)?;
        // The folder keeps everybody else out already. This says the same about the socket itself.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener: UnixListener::from_std(listener)?,
            path,
        })
    }

    pub async fn next(&mut self) -> io::Result<Visitor> {
        loop {
            match self.listener.accept().await {
                Ok((visitor, _)) if is_mine(&visitor) => return Ok(visitor),
                Ok(_) => {}
                // Too many open files, for example. That passes.
                Err(_) => time::sleep(Duration::from_millis(200)).await,
            }
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Connect to the running app. Fails when it is not there, or when it belongs to someone else.
pub fn connect(name: &str) -> io::Result<Line> {
    let line = StdStream::connect(name)?;
    line.set_nonblocking(true)?;
    let line = UnixStream::from_std(line)?;
    if is_mine(&line) {
        Ok(line)
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

/// Whether the program at the other end runs as the same user as this one.
fn is_mine(line: &UnixStream) -> bool {
    line.peer_cred().is_ok_and(|other| other.uid() == me())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn nobody_else_can_take_or_open_the_socket() {
        let name = name(&format!("roadie-test-lock-{}", std::process::id())).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        runtime.unwrap().block_on(async {
            let mut door = Door::open(&name).unwrap();
            assert!(Door::open(&name).is_err(), "the name is taken");
            let socket = fs::metadata(&name).unwrap();
            assert_eq!((socket.mode() & 0o777, socket.uid()), (0o600, me()));
            let folder = fs::metadata(PathBuf::from(&name).parent().unwrap()).unwrap();
            assert_eq!((folder.mode() & 0o777, folder.uid()), (0o700, me()));
            // The first visitor was the attempt to take the name.
            let _line = connect(&name).unwrap();
            assert!(is_mine(&door.next().await.unwrap()));
        });
        assert!(!PathBuf::from(&name).exists(), "tidied up");
        // What a crash leaves behind is no obstacle.
        drop(StdListener::bind(&name).unwrap());
        assert!(PathBuf::from(&name).exists());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        runtime
            .unwrap()
            .block_on(async { drop(Door::open(&name).unwrap()) });
    }
}
