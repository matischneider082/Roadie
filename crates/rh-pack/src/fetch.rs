//! Downloading the sources of a recipe into `<cache>/<id>/`.
//!
//! One file at a time, with a short pause in between, continuing where an earlier attempt stopped.
//! A file only gets its real name once its size and checksum are right, so whatever is in the cache
//! can be trusted. `curl`, which comes with Windows, does the talking.

use crate::{
    recipe::{File, Recipe, Source},
    zip, Result,
};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

const PAUSE: Duration = Duration::from_millis(150);

/// Where GitHub is. Tests put a small server here.
#[derive(Clone, Debug)]
pub struct Hosts {
    pub api: String,
    pub raw: String,
    /// Large files that a repository only points to.
    pub media: String,
}

impl Default for Hosts {
    fn default() -> Self {
        Self {
            api: "https://api.github.com".into(),
            raw: "https://raw.githubusercontent.com".into(),
            media: "https://media.githubusercontent.com/media".into(),
        }
    }
}

/// A file to download and how to know that it arrived whole.
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    url: String,
    path: String,
    size: Option<u64>,
    sum: Option<Sum>,
    /// Where to go if the file turns out to be a pointer to a large one.
    media: Option<String>,
    /// The address is that of an archive with the file in it.
    packed: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Sum {
    Sha256(String),
    /// Git's own: SHA-1 over a small header and the contents.
    Blob(String),
}

/// Folder that holds a recipe's files.
pub fn folder(cache: &Path, recipe: &Recipe) -> PathBuf {
    cache.join(&recipe.id)
}

/// Get everything that is not there yet. `say` hears about progress. Returns how many files the
/// recipe has.
pub fn fetch(recipe: &Recipe, cache: &Path, hosts: &Hosts, say: &dyn Fn(&str)) -> Result<usize> {
    let folder = folder(cache, recipe);
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut wanted = vec![];
    for source in &recipe.sources {
        wanted.extend(list(source, &folder, hosts)?);
    }
    if wanted.is_empty() {
        return Err(format!("{}: no file matches the sources", recipe.id));
    }
    let missing: Vec<&Wanted> = wanted
        .iter()
        .filter(|w| !present(&folder.join(&w.path), w))
        .collect();
    let bytes: u64 = missing.iter().filter_map(|w| w.size).sum();
    say(&format!(
        "{}: {} files, {} to download (about {} MB)",
        recipe.id,
        wanted.len(),
        missing.len(),
        bytes.div_ceil(1_000_000),
    ));
    let (packed, single): (Vec<&Wanted>, Vec<&Wanted>) = missing.iter().partition(|w| w.packed);
    unpack(&packed, &folder, say)?;
    for (i, file) in single.iter().enumerate() {
        say(&format!("  {}/{} {}", i + 1, single.len(), file.path));
        get(file, &folder)?;
        thread::sleep(PAUSE);
    }
    Ok(wanted.len())
}

fn present(path: &Path, wanted: &Wanted) -> bool {
    let size = fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len());
    // A large file is not as long as the pointer to it that GitHub lists.
    size.is_some_and(|s| wanted.media.is_some() || wanted.size.is_none_or(|w| w == s))
}

// ------------------------------------------------------------------------------------- what to get

#[derive(Deserialize)]
struct Tree {
    tree: Vec<Blob>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct Blob {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
    #[serde(default)]
    size: u64,
}

fn list(source: &Source, folder: &Path, hosts: &Hosts) -> Result<Vec<Wanted>> {
    match source {
        Source::List { base, files } => {
            let one = |f: &File| listed(f, format!("{base}{}", escape(&f.path)), false);
            files.iter().map(one).collect()
        }
        Source::Zip { zip, files } => files.iter().map(|f| listed(f, zip.clone(), true)).collect(),
        Source::Github {
            github,
            commit,
            files,
        } => {
            if commit.len() < 7 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("{github}: {commit} is not a commit"));
            }
            let tree = tree(github, commit, folder, hosts)?;
            tree.into_iter()
                .filter(|b| b.kind == "blob" && files.all().iter().any(|f| fits(f, &b.path)))
                .map(|b| {
                    let place = format!("{github}/{commit}/{}", escape(&b.path));
                    Ok(Wanted {
                        url: format!("{}/{place}", hosts.raw),
                        path: safe(&b.path)?,
                        size: Some(b.size),
                        sum: Some(Sum::Blob(b.sha)),
                        media: Some(format!("{}/{place}", hosts.media)),
                        packed: false,
                    })
                })
                .collect()
        }
    }
}

/// A file the recipe names itself.
fn listed(file: &File, url: String, packed: bool) -> Result<Wanted> {
    if file.size.is_none() && file.sha256.is_none() {
        return Err(format!("{}: give its size or sha256", file.path));
    }
    Ok(Wanted {
        url,
        path: safe(&file.path)?,
        size: file.size,
        sum: file.sha256.clone().map(|s| Sum::Sha256(s.to_lowercase())),
        media: None,
        packed,
    })
}

/// Every file of a repository. Kept in the cache: a commit never changes.
fn tree(repository: &str, commit: &str, folder: &Path, hosts: &Hosts) -> Result<Vec<Blob>> {
    let kept = folder.join(format!(
        ".tree-{}-{commit}.json",
        repository.replace('/', "-")
    ));
    if !kept.exists() {
        let url = format!(
            "{}/repos/{repository}/git/trees/{commit}?recursive=1",
            hosts.api
        );
        curl(&url, &kept)?;
    }
    let text = fs::read_to_string(&kept).map_err(|e| e.to_string())?;
    let tree: Tree = serde_json::from_str(&text).map_err(|e| {
        let _ = fs::remove_file(&kept);
        format!("{repository}: GitHub's answer makes no sense: {e}")
    })?;
    if tree.truncated {
        return Err(format!(
            "{repository} is too large to list; name its files one by one"
        ));
    }
    Ok(tree.tree)
}

/// Does `path` match a pattern in which `*` stands for anything?
fn fits(pattern: &str, path: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = path.strip_prefix(parts.next().unwrap_or("")) else {
        return false;
    };
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return rest.is_empty();
    }
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

/// A path that stays inside the cache folder.
fn safe(path: &str) -> Result<String> {
    let bad =
        |part: &str| part.is_empty() || part.starts_with('.') || part.contains([':', '\\', '\0']);
    if path.split('/').any(bad) {
        return Err(format!("{path}: this is not a plain file path"));
    }
    Ok(path.into())
}

fn escape(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ----------------------------------------------------------------------------------------- getting

/// Fallback upper bound when a recipe gives only a checksum and no expected byte count.
const MAX_UNZIPPED_BYTES: usize = 256 << 20;

/// Write extracted bytes to a `.part` sibling, verify them, and only then move into place.
fn extract_verified(archive: &[u8], file: &Wanted, folder: &Path) -> Result<()> {
    let to = folder.join(&file.path);
    let parent = to.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let mut part = to.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let limit = file.size.map_or(MAX_UNZIPPED_BYTES, |s| {
        usize::try_from(s).unwrap_or(MAX_UNZIPPED_BYTES)
    });
    let bytes = zip::extract(archive, &file.path, limit)?;
    fs::write(&part, bytes).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("{}: {e}", part.display())
    })?;
    verify(&part, file)?;
    fs::rename(&part, &to).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("{}: {e}", to.display())
    })
}

/// Download each archive once, take out what is wanted, and throw the rest away.
fn unpack(wanted: &[&Wanted], folder: &Path, say: &dyn Fn(&str)) -> Result<()> {
    let mut left = wanted.to_vec();
    while let Some(first) = left.first() {
        let url = first.url.clone();
        let (here, others) = left.into_iter().partition(|w| w.url == url);
        left = others;
        say(&format!("  the archive {url}"));
        let path = folder.join(".archive.part");
        curl(&url, &path)?;
        let archive = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let here: Vec<&Wanted> = here;
        for file in here {
            extract_verified(&archive, file, folder)?;
        }
        fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

fn get(wanted: &Wanted, folder: &Path) -> Result<()> {
    let path = folder.join(&wanted.path);
    let parent = path.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let mut part = path.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    curl(&wanted.url, &part)?;
    let mut wanted = wanted.clone();
    verify(&part, &wanted)?;
    if let (Some(media), Some((sum, size))) = (wanted.media.take(), pointer(&part)) {
        // What arrived only says where the real file is.
        fs::remove_file(&part).map_err(|e| e.to_string())?;
        wanted = Wanted {
            url: media,
            size: Some(size),
            sum: Some(Sum::Sha256(sum)),
            ..wanted
        };
        curl(&wanted.url, &part)?;
        verify(&part, &wanted)?;
    }
    fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The checksum and size a Git LFS pointer names.
fn pointer(path: &Path) -> Option<(String, u64)> {
    if fs::metadata(path).ok()?.len() > 1_000 {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    text.strip_prefix("version https://git-lfs")?;
    let value = |name: &str| text.lines().find_map(|l| l.strip_prefix(name));
    Some((value("oid sha256:")?.into(), value("size ")?.parse().ok()?))
}

/// Download into `to`, going on from what is there already.
fn curl(url: &str, to: &Path) -> Result<()> {
    let run = |resume: bool| {
        let mut command = Command::new("curl");
        command
            .args(["--fail", "--location", "--silent", "--show-error"])
            .args([
                "--retry",
                "4",
                "--retry-delay",
                "3",
                "--connect-timeout",
                "20",
            ])
            // Give up on a connection that has stalled, not on one that is slow.
            .args(["--speed-limit", "500", "--speed-time", "60"])
            .args([
                "--user-agent",
                concat!("rh-pack/", env!("CARGO_PKG_VERSION")),
            ]);
        if resume {
            command.args(["--continue-at", "-"]);
        }
        command.arg("--output").arg(to).arg("--url").arg(url);
        command
            .output()
            .map_err(|e| format!("curl could not be started: {e}"))
    };
    let partial = fs::metadata(to).is_ok_and(|m| m.len() > 0);
    let mut result = run(partial)?;
    if !result.status.success() && partial {
        // The rest could not be had: the file was complete, or the server only sends whole ones.
        fs::remove_file(to).map_err(|e| e.to_string())?;
        result = run(false)?;
    }
    if result.status.success() {
        return Ok(());
    }
    Err(format!(
        "{url}: {}",
        String::from_utf8_lossy(&result.stderr).trim()
    ))
}

/// A file that is not what it should be is removed.
fn verify(path: &Path, wanted: &Wanted) -> Result<()> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let problem = match (&wanted.size, &wanted.sum) {
        (Some(size), _) if *size != bytes.len() as u64 => {
            Some(format!("{} bytes arrived instead of {size}", bytes.len()))
        }
        (_, Some(Sum::Sha256(sum))) if hex(&Sha256::digest(&bytes)) != *sum => {
            Some("the contents are not the expected ones".into())
        }
        (_, Some(Sum::Blob(sum))) => {
            let mut hash = Sha1::new();
            hash.update(format!("blob {}\0", bytes.len()));
            hash.update(&bytes);
            (hex(&hash.finalize()) != *sum).then(|| "the contents are not the expected ones".into())
        }
        _ => None,
    };
    match problem {
        None => Ok(()),
        Some(problem) => {
            let _ = fs::remove_file(path);
            Err(format!("{}: {problem}", wanted.path))
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Every downloaded file of a recipe, as paths below its folder with forward slashes, sorted.
pub fn files(folder: &Path) -> Result<Vec<String>> {
    fn walk(folder: &Path, before: &str, found: &mut Vec<String>) -> std::io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.ends_with(".part") {
                continue;
            }
            let path = format!("{before}{name}");
            if entry.file_type()?.is_dir() {
                walk(&entry.path(), &format!("{path}/"), found)?;
            } else {
                found.push(path);
            }
        }
        Ok(())
    }
    let mut found = vec![];
    walk(folder, "", &mut found)
        .map_err(|e| format!("{}: {e}. Run fetch first.", folder.display()))?;
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_like_a_shell() {
        assert!(fits("Samples/*.flac", "Samples/a/C4.flac"));
        assert!(fits("*/C4*.wav", "x/C4_rr1.wav"));
        assert!(fits("a.wav", "a.wav"));
        assert!(!fits("Samples/*.flac", "Other/C4.flac"));
        assert!(!fits("Samples/*.flac", "Samples/C4.wav"));
        assert!(!fits("a.wav", "a.wav.txt"));
    }

    #[test]
    fn paths_cannot_leave_the_cache() {
        for path in [
            "../x",
            "a/../../x",
            "/x",
            "C:/x",
            "a\\b",
            "",
            "a//b",
            ".hidden",
        ] {
            assert!(safe(path).is_err(), "{path}");
        }
        assert!(safe("Samples/Close mic/C#4 (1).wav").is_ok());
        assert_eq!(escape("a b/C#4.wav"), "a%20b/C%234.wav");
    }

    #[test]
    fn extract_verified_uses_part_file_and_leaves_no_partial_target() {
        let dir = std::env::temp_dir().join(format!("rh-pack-fetch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let data = b"hello";
        let mut archive = vec![];
        let mut table = vec![];
        let long = |x: usize| (x as u32).to_le_bytes();
        let short = |x: usize| (x as u16).to_le_bytes();
        let name = "a.wav";
        let mut about = vec![20, 0, 0, 0];
        about.extend(short(0));
        about.extend([0; 8]);
        about.extend(long(data.len()));
        about.extend(long(data.len()));
        about.extend(short(name.len()));
        about.extend([0; 2]);
        archive.extend(b"PK\x03\x04");
        archive.extend(&about);
        archive.extend(name.as_bytes());
        archive.extend(data);
        table.extend(b"PK\x01\x02");
        table.extend([20, 0]);
        table.extend(&about);
        table.extend([0; 10]);
        table.extend(long(0));
        table.extend(name.as_bytes());
        let start = archive.len();
        archive.extend(&table);
        archive.extend(b"PK\x05\x06");
        archive.extend([0; 4]);
        archive.extend(short(1));
        archive.extend(short(1));
        archive.extend(long(table.len()));
        archive.extend(long(start));
        archive.extend([0; 2]);

        let bad_sum = Wanted {
            url: "https://example.invalid/a.zip".into(),
            path: "a.wav".into(),
            size: Some(5),
            sum: Some(Sum::Sha256("00".repeat(32))),
            media: None,
            packed: true,
        };
        assert!(extract_verified(&archive, &bad_sum, &dir).is_err());
        assert!(!dir.join("a.wav").exists());
        assert!(!dir.join("a.wav.part").exists());

        let too_small_limit = Wanted {
            size: Some(4),
            sum: None,
            ..bad_sum.clone()
        };
        assert!(extract_verified(&archive, &too_small_limit, &dir).is_err());
        assert!(!dir.join("a.wav").exists());

        let good = Wanted {
            sum: Some(Sum::Sha256(hex(&Sha256::digest(data)))),
            ..bad_sum
        };
        extract_verified(&archive, &good, &dir).unwrap();
        assert_eq!(fs::read(dir.join("a.wav")).unwrap(), data);
        assert!(!dir.join("a.wav.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
