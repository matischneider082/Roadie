//! Child processes that end with the app, on macOS and Linux. `job.rs` does the same on Windows.
//!
//! The program gets a process group of its own, and the whole group is ended when the [`Job`] is dropped. Unlike
//! on Windows nobody does that when the app itself crashes. Cloudflare's program then goes on without anything
//! to lead to, until the player signs out.

use std::{io, process::Stdio};
use tokio::process::{Child, Command};

/// Dropping it ends the processes in it.
pub struct Job {
    group: libc::pid_t,
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: a plain call. A group that has ended already makes it fail.
        unsafe { libc::killpg(self.group, libc::SIGKILL) };
    }
}

/// Start a program in a job of its own. Dropping either of the two ends it.
pub fn start(command: &mut Command) -> io::Result<(Child, Job)> {
    let child = command
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .process_group(0)
        .spawn()?;
    let group = child.id().and_then(|id| libc::pid_t::try_from(id).ok());
    // Group 0 would be our own.
    let group = group.filter(|group| *group > 1);
    let group = group.ok_or_else(|| io::Error::other("the program ended at once"))?;
    Ok((child, Job { group }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::{io::AsyncReadExt, time};

    fn runtime() -> tokio::runtime::Runtime {
        let mut builder = tokio::runtime::Builder::new_current_thread();
        builder.enable_all().build().unwrap()
    }

    #[test]
    fn a_program_ends_with_its_job() {
        runtime().block_on(async {
            let (mut child, job) = start(Command::new("sleep").arg("30")).unwrap();
            let early = time::timeout(Duration::from_millis(300), child.wait()).await;
            assert!(early.is_err(), "it runs");
            drop(job);
            let ended = time::timeout(Duration::from_secs(5), child.wait()).await;
            assert!(ended.is_ok(), "gone with the job");
        });
    }

    /// A script starts further programs, and those must not stay behind either.
    #[test]
    fn whatever_a_program_started_ends_as_well() {
        runtime().block_on(async {
            let mut script = Command::new("sh");
            script
                .args(["-c", "sleep 30 & wait"])
                .stdout(Stdio::piped());
            let (mut child, job) = start(&mut script).unwrap();
            let mut output = child.stdout.take().unwrap();
            time::sleep(Duration::from_millis(300)).await;
            drop(job);
            // The output ends when the last one that could write to it is gone.
            let end = output.read_u8();
            let end = time::timeout(Duration::from_secs(5), end).await;
            assert!(end.is_ok_and(|byte| byte.is_err()), "sleep is still there");
        });
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error() {
        runtime().block_on(async {
            assert!(start(&mut Command::new("no-such-program-here")).is_err());
        });
    }
}
