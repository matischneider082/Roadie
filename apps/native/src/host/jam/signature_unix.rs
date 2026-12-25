//! Whether a program may run, on macOS and Linux. `signature.rs` asks Windows who has signed it.
//!
//! Here Roadie never fetches a program. It only starts one the player has installed, for example with Homebrew or
//! the system's packages, which have checked where it comes from. What is left to look at is whether somebody
//! else on this computer could have changed it since.

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

/// Only means something on Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care {
    File,
    #[allow(dead_code)]
    FileAndIssuer,
}

/// The sentence is for the log.
pub fn is_installed(program: &Path, _: Care) -> Result<(), String> {
    // Follows links, which is how Homebrew puts programs in their place.
    let file = fs::canonicalize(program).map_err(|e| e.to_string())?;
    let found = fs::metadata(&file).map_err(|e| e.to_string())?;
    let mode = found.permissions().mode();
    if !found.is_file() || mode & 0o111 == 0 {
        return Err("it is not a program".into());
    }
    if mode & 0o002 != 0 {
        return Err("anybody could have changed it".into());
    }
    // SAFETY: a plain call that cannot fail.
    let me = unsafe { libc::geteuid() };
    if found.uid() != 0 && found.uid() != me {
        return Err("it belongs to somebody else".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_nobody_else_can_change_may_run() {
        let file = std::env::temp_dir().join(format!("roadie-installed-{}", std::process::id()));
        fs::write(&file, "#!/bin/sh\n").unwrap();
        let with = |mode| {
            fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
            is_installed(&file, Care::File)
        };
        let results = [with(0o755), with(0o700), with(0o644), with(0o757)];
        fs::remove_file(&file).unwrap();
        assert!(results[0].is_ok() && results[1].is_ok());
        assert!(results[2].is_err() && results[3].is_err());
        assert!(is_installed(&file, Care::File).is_err(), "it is gone");
    }
}
