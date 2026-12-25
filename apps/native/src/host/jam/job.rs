//! Child processes that cannot outlive the app, however it ends.
//!
//! A Windows job object ends everything in it when its last handle is closed, and Windows closes the app's
//! handles even when the app crashes or is ended from the Task Manager.

use std::{io, process::Stdio};
use tokio::process::{Child, Command};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        Threading::{
            OpenThread, ResumeThread, CREATE_NO_WINDOW, CREATE_SUSPENDED, THREAD_SUSPEND_RESUME,
        },
    },
};

struct Owned(HANDLE);

// SAFETY: a handle is a number that any thread of the process may use and close.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: opened by this file and closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Closing it ends the processes in it.
pub struct Job(Owned);

impl Job {
    fn new() -> io::Result<Self> {
        // SAFETY: plain calls. The structure is what this kind of information wants, with its true size.
        unsafe {
            let job = Self(Owned(CreateJobObjectW(None, None)?));
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0 .0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )?;
            Ok(job)
        }
    }
}

/// Start a program without a window. It is in the job before it runs its first instruction. Dropping either
/// of the two ends it.
pub fn start(command: &mut Command) -> io::Result<(Child, Job)> {
    let job = Job::new()?;
    let child = command
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .creation_flags(CREATE_NO_WINDOW.0 | CREATE_SUSPENDED.0)
        .spawn()?;
    let (Some(process), Some(id)) = (child.raw_handle(), child.id()) else {
        return Err(io::Error::other("the program ended at once"));
    };
    // SAFETY: the handle belongs to `child`, which is still there.
    unsafe { AssignProcessToJobObject(job.0 .0, HANDLE(process))? };
    resume(id)?;
    Ok((child, job))
}

/// Let a process run that was started suspended. It has a single thread then.
fn resume(process: u32) -> io::Result<()> {
    // SAFETY: plain calls on handles opened here; the entry says its own size, as Windows asks for.
    unsafe {
        let threads = Owned(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?);
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(threads.0, &mut entry);
        while more.is_ok() {
            if entry.th32OwnerProcessID == process {
                let thread = Owned(OpenThread(
                    THREAD_SUSPEND_RESUME,
                    false,
                    entry.th32ThreadID,
                )?);
                return match ResumeThread(thread.0) {
                    u32::MAX => Err(io::Error::last_os_error()),
                    _ => Ok(()),
                };
            }
            more = Thread32Next(threads.0, &mut entry);
        }
    }
    Err(io::Error::other("the program could not be continued"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time;

    fn runtime() -> tokio::runtime::Runtime {
        let mut builder = tokio::runtime::Builder::new_current_thread();
        builder.enable_all().build().unwrap()
    }

    fn waiting_program() -> Command {
        // Waits for half a minute without a window or input.
        let mut command = Command::new("ping.exe");
        command
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null());
        command
    }

    #[test]
    fn a_program_ends_with_its_job() {
        runtime().block_on(async {
            let (mut child, job) = start(&mut waiting_program()).unwrap();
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
        let held = std::env::temp_dir().join(format!("roadie-held-{}.txt", std::process::id()));
        let line = format!("/c ping -n 30 127.0.0.1 > \"{}\"", held.display());
        runtime().block_on(async {
            let (_child, job) = start(Command::new("cmd.exe").raw_arg(line)).unwrap();
            time::sleep(Duration::from_millis(500)).await;
            assert!(std::fs::remove_file(&held).is_err(), "ping holds it open");
            drop(job);
            let start = time::Instant::now();
            while std::fs::remove_file(&held).is_err() {
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "ping is still there"
                );
                time::sleep(Duration::from_millis(20)).await;
            }
        });
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error() {
        runtime().block_on(async {
            assert!(start(&mut Command::new("no-such-program-here.exe")).is_err());
        });
    }
}
