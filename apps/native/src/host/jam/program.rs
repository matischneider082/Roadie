//! Cloudflare's own `cloudflared`, which makes the encrypted address for "Anywhere".
//!
//! A copy that is on this computer already is used where it is. Otherwise [`fetch`] brings the official
//! release from GitHub into the app's tools folder, and only after the player said yes. Cloudflare only looks
//! after recent versions, so that copy is fetched again when it is about a month old. If that fails the old one
//! goes on being used. Either way nothing runs that is not signed by Cloudflare.

#[cfg(not(windows))]
use super::signature::is_installed as is_cloudflares;
use super::signature::Care;
#[cfg(windows)]
use super::signature::{self, Verdict};
use reqwest::{header, redirect, Client, Url};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use tokio::{io::AsyncWriteExt, time};

/// Elsewhere there is nobody to ask who has signed a program, so there it has to be installed by the player.
pub const CAN_FETCH: bool = cfg!(windows);
pub const FILE_NAME: &str = if cfg!(windows) {
    "cloudflared.exe"
} else {
    "cloudflared"
};
#[cfg(windows)]
const MAKER: &str = "Cloudflare, Inc.";
/// There is no build of its own for ARM; Windows runs this one there as well.
const OFFICIAL: &str = "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe";
/// It has been between 20 and 70 MB over the years.
const MOST_BYTES: u64 = 150 << 20;
const FEWEST_BYTES: u64 = 1 << 20;
/// Without a single byte.
const STALL: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(20 * 60);
/// A copy of ours older than this is fetched again.
const MONTH: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// When that did not work, the old one has to do for this long before the next try.
const PAUSE: Duration = Duration::from_secs(24 * 60 * 60);
/// Somebody is waiting, and there is a copy that works. So give up sooner than the first time.
const RENEWAL_STALL: Duration = Duration::from_secs(8);
const RENEWAL_LONGEST: Duration = Duration::from_secs(3 * 60);

/// Where the program comes from and what it has to be. Tests bring a stand-in.
#[derive(Clone)]
pub struct Source {
    pub file_name: &'static str,
    /// The app's own tools folder.
    pub tools: PathBuf,
    /// Folders to look in besides that one.
    pub elsewhere: fn() -> Vec<PathBuf>,
    pub address: Url,
    /// Whether an address may be fetched from, redirects included.
    pub may_fetch: fn(&Url) -> bool,
    /// Whether a file may run. The sentence is for the log.
    pub may_run: fn(&Path, Care) -> Result<(), String>,
    pub fewest_bytes: u64,
    pub most_bytes: u64,
    /// When a copy of ours has grown old.
    pub renew_after: Duration,
}

impl Source {
    pub fn official(tools: PathBuf) -> Self {
        Self {
            file_name: FILE_NAME,
            tools,
            elsewhere: usual_folders,
            address: Url::parse(OFFICIAL).expect("a fixed address"),
            may_fetch: is_github,
            may_run: is_cloudflares,
            fewest_bytes: FEWEST_BYTES,
            most_bytes: MOST_BYTES,
            renew_after: MONTH,
        }
    }

    /// The program, if there is one here that may run. Looks at the disk and checks signatures, so not on
    /// the interface's thread.
    pub fn find(&self) -> Option<PathBuf> {
        let folders = std::iter::once(self.tools.clone()).chain((self.elsewhere)());
        folders
            .map(|folder| folder.join(self.file_name))
            .filter(|file| file.is_file())
            .find(|file| (self.may_run)(file, Care::File).is_ok())
    }

    /// Whether this is a copy we have fetched ourselves, and long ago. Those the player has installed are the
    /// player's business.
    pub fn wants_renewal(&self, program: &Path) -> bool {
        let ours = program.parent() == Some(&self.tools);
        // A clock that was wrong once makes a file from the future; that is no reason to fetch anything.
        let age = |file: &Path| {
            let changed = fs::metadata(file).and_then(|m| m.modified()).ok()?;
            SystemTime::now().duration_since(changed).ok()
        };
        let old = age(program).is_some_and(|age| age >= self.renew_after);
        let tried = age(&self.tried()).is_some_and(|age| age < PAUSE.min(self.renew_after));
        CAN_FETCH && ours && old && !tried
    }

    /// An empty file from the last time a renewal failed.
    fn tried(&self) -> PathBuf {
        self.tools.join(format!("{}.tried", self.file_name))
    }
}

#[cfg(windows)]
fn is_cloudflares(program: &Path, care: Care) -> Result<(), String> {
    match signature::check(program, care) {
        Verdict::SignedBy(maker) if maker == MAKER => Ok(()),
        Verdict::SignedBy(maker) => Err(format!("it is signed by {maker}")),
        Verdict::NotTrusted => Err("it has no valid signature".into()),
    }
}

/// GitHub, and the servers it keeps releases on.
fn is_github(address: &Url) -> bool {
    let known = |host: &str| host == "github.com" || host.ends_with(".githubusercontent.com");
    address.scheme() == "https" && address.port().is_none() && address.host_str().is_some_and(known)
}

/// Every folder programs are found in, and where winget and Cloudflare's installer put this one.
fn usual_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if let Some(winget) = dirs::data_local_dir().map(|d| d.join("Microsoft/WinGet")) {
        folders.push(winget.join("Links"));
        folders.extend(packages(&winget.join("Packages")));
    }
    for programs in ["ProgramFiles", "ProgramFiles(x86)"] {
        folders.extend(std::env::var_os(programs).map(|p| PathBuf::from(p).join("cloudflared")));
    }
    if cfg!(not(windows)) {
        // An app that was opened by its icon is not told about these.
        let usual = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];
        folders.extend(usual.map(PathBuf::from));
    }
    // A folder relative to wherever we happen to be is nobody's program folder.
    folders.retain(|folder| folder.is_absolute());
    folders
}

fn packages(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let ours = |e: &fs::DirEntry| {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        name.starts_with("cloudflare.cloudflared")
    };
    entries.filter(ours).map(|e| e.path()).collect()
}

/// Why the program could not be fetched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    NoConnection,
    /// GitHub answered with something that is not the program.
    NotThere,
    TooLarge,
    /// It arrived, but is not what Cloudflare made. It has been deleted.
    NotCloudflares(String),
    Disk(String),
}

/// Bring the program into the tools folder. Only call this after the player said yes. `progress` gets the
/// share that has arrived, when the size is known.
pub async fn fetch(
    source: &Source,
    progress: impl FnMut(Option<f32>),
) -> Result<PathBuf, FetchError> {
    fetch_within(source, STALL, LONGEST, progress).await
}

/// Like [`fetch`], replacing the copy there is. That one stays when this fails, and is left in peace for a day.
pub async fn renew(
    source: &Source,
    progress: impl FnMut(Option<f32>),
) -> Result<PathBuf, FetchError> {
    let result = fetch_within(source, RENEWAL_STALL, RENEWAL_LONGEST, progress).await;
    let _ = match &result {
        Ok(_) => fs::remove_file(source.tried()),
        Err(_) => fs::write(source.tried(), ""),
    };
    result
}

async fn fetch_within(
    source: &Source,
    stall: Duration,
    longest: Duration,
    progress: impl FnMut(Option<f32>),
) -> Result<PathBuf, FetchError> {
    let disk = |e: io::Error| FetchError::Disk(e.to_string());
    fs::create_dir_all(&source.tools).map_err(disk)?;
    clear_unfinished(source);
    let part = format!("{}.{}.part", source.file_name, std::process::id());
    let unfinished = Unfinished(source.tools.join(part));
    let arriving = receive(source, &unfinished.0, stall, progress);
    match time::timeout(longest, arriving).await {
        Ok(result) => result?,
        Err(_) => return Err(FetchError::NoConnection),
    }
    let (file, may_run) = (unfinished.0.clone(), source.may_run);
    let checked = tokio::task::spawn_blocking(move || may_run(&file, Care::FileAndIssuer)).await;
    let checked = checked.unwrap_or_else(|_| Err("it could not be checked".into()));
    checked.map_err(FetchError::NotCloudflares)?;
    let program = source.tools.join(source.file_name);
    fs::rename(&unfinished.0, &program).map_err(disk)?;
    Ok(program)
}

/// What an earlier try left behind when the app was closed in the middle of it.
fn clear_unfinished(source: &Source) {
    let entries = fs::read_dir(&source.tools).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(source.file_name) && name.ends_with(".part") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Deleted unless it was renamed.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

async fn receive(
    source: &Source,
    to: &Path,
    stall: Duration,
    mut progress: impl FnMut(Option<f32>),
) -> Result<(), FetchError> {
    let disk = |e: io::Error| FetchError::Disk(e.to_string());
    let lost = |_| FetchError::NoConnection;
    if !(source.may_fetch)(&source.address) {
        return Err(FetchError::NotThere);
    }
    let mut response = client(source.may_fetch, stall)
        .map_err(lost)?
        .get(source.address.clone())
        .header(header::ACCEPT, "application/octet-stream")
        .send()
        .await
        .map_err(|e| {
            if e.is_redirect() {
                FetchError::NotThere
            } else {
                FetchError::NoConnection
            }
        })?;
    if !response.status().is_success() {
        return Err(FetchError::NotThere);
    }
    let size = response.content_length();
    if size.is_some_and(|size| size > source.most_bytes) {
        return Err(FetchError::TooLarge);
    }
    let mut file = tokio::fs::File::create(to).await.map_err(disk)?;
    let mut done = 0;
    while let Some(chunk) = response.chunk().await.map_err(lost)? {
        done += chunk.len() as u64;
        if done > source.most_bytes {
            return Err(FetchError::TooLarge);
        }
        file.write_all(&chunk).await.map_err(disk)?;
        progress(size.map(|size| done as f32 / size.max(1) as f32));
    }
    file.sync_all().await.map_err(disk)?;
    if done < source.fewest_bytes || size.is_some_and(|size| done < size) {
        return Err(FetchError::NotThere);
    }
    Ok(())
}

fn client(may_fetch: fn(&Url) -> bool, stall: Duration) -> reqwest::Result<Client> {
    let policy = redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() > 5 || !may_fetch(attempt.url()) {
            attempt.error("redirected to somewhere else")
        } else {
            attempt.follow()
        }
    });
    Client::builder()
        .user_agent("roadie")
        .connect_timeout(stall)
        .read_timeout(stall)
        .redirect(policy)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github_is_asked() {
        let ok = |address: &str| is_github(&Url::parse(address).unwrap());
        assert!(ok(OFFICIAL));
        assert!(ok(
            "https://release-assets.githubusercontent.com/github-production-release-asset/1?sig=2"
        ));
        for wrong in [
            "http://github.com/cloudflare/cloudflared",
            "https://github.com.example.org/x",
            "https://github.com:444/x",
            "https://evilgithubusercontent.com/x",
            "https://user@example.org/github.com",
            "file:///C:/github.com",
        ] {
            assert!(!ok(wrong), "{wrong}");
        }
    }

    #[test]
    fn programs_are_only_looked_for_in_real_places() {
        assert!(usual_folders().iter().all(|f| f.is_absolute()));
    }

    #[test]
    fn a_file_with_the_right_name_is_not_enough() {
        let folder = std::env::temp_dir().join(format!("roadie-tools-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(FILE_NAME), b"MZ something else").unwrap();
        let source = Source {
            elsewhere: Vec::new,
            ..Source::official(folder.clone())
        };
        let found = source.find();
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(found, None);
    }
}
