//! What guests' browsers may fetch: the built browser app and the instrument packs, read-only.
//!
//! The folders are listed once, when a session starts, and a request is looked up in that list. An address
//! never becomes a path, so there is no way to ask for anything else, however it is spelled.

use flate2::{write::GzEncoder, Compression};
use futures_util::stream;
use http_body_util::{combinators::UnsyncBoxBody, BodyExt, Empty, Full, StreamBody};
use hyper::{
    body::{Bytes, Frame},
    header::{self, HeaderMap, HeaderValue},
    Method, Response, StatusCode,
};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
    sync::Mutex,
    task,
};

pub type Body = UnsyncBoxBody<Bytes, io::Error>;

/// More files than this and it is not the browser app.
const MOST_FILES: usize = 2000;
const DEEPEST: usize = 4;
const CHUNK: u64 = 64 * 1024;
/// Larger files are sent as they are, rather than held in memory.
const MOST_PACKED: u64 = 16 << 20;
/// Would have every guest's browser fetch the whole page a second time, to keep it for an address that is gone
/// tomorrow.
const NOT_FOR_GUESTS: &str = "/sw.js";
const WEB_FOLDERS: [&str; 2] = ["web", "apps/web/dist"];

/// Everything there is to fetch, by the path in the address.
pub struct Pages {
    files: HashMap<String, Page>,
}

struct Page {
    path: PathBuf,
    kind: &'static str,
    /// Named after its contents, so a browser never has to ask again.
    lasting: bool,
    /// The file as it was last sent in a smaller form, with its tag.
    packed: Mutex<Option<(String, Bytes)>>,
}

impl Pages {
    /// The browser app beside the program, or further up the folder tree during development. `None` when
    /// it is not there.
    pub fn find() -> Option<Self> {
        let near = WEB_FOLDERS
            .into_iter()
            .filter_map(crate::host::system::own_folder);
        let web = near.into_iter().find(|folder| is_built(folder))?;
        Self::from_folders(&web, crate::host::instruments::folder().as_deref()).ok()
    }

    pub fn from_folders(web: &Path, packs: Option<&Path>) -> io::Result<Self> {
        let mut files = HashMap::new();
        list_web(web, "", 0, &mut files)?;
        let Some(start) = files.get("/index.html") else {
            return Err(io::ErrorKind::NotFound.into());
        };
        let start = Page::new(start.path.clone(), start.kind);
        files.insert("/".into(), start);
        if let Some(packs) = packs {
            list_packs(packs, &mut files)?;
        }
        Ok(Self { files })
    }

    /// Answer a GET or HEAD for this path. `path` is as it came, without the part after `?`.
    pub async fn answer(&self, method: &Method, path: &str, asked: &HeaderMap) -> Response<Body> {
        let Some(page) = self.files.get(path) else {
            return note(StatusCode::NOT_FOUND, "There is nothing here.");
        };
        match page.answer(method, asked).await {
            Ok(response) => response,
            Err(_) => note(
                StatusCode::INTERNAL_SERVER_ERROR,
                "This file cannot be read at the moment.",
            ),
        }
    }
}

/// The source has a start page as well, but not this folder.
fn is_built(folder: &Path) -> bool {
    folder.join("index.html").is_file() && folder.join("assets").is_dir()
}

fn list_web(
    folder: &Path,
    above: &str,
    depth: usize,
    files: &mut HashMap<String, Page>,
) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|n| is_plain(n)) else {
            continue;
        };
        // Does not follow links, so a link leads nowhere.
        let about = entry.file_type()?;
        let address = format!("{above}/{name}");
        if address == NOT_FOR_GUESTS {
            continue;
        }
        if about.is_dir() && depth < DEEPEST {
            list_web(&entry.path(), &address, depth + 1, files)?;
        } else if let Some(kind) = kind_of(name).filter(|_| about.is_file()) {
            if files.len() >= MOST_FILES {
                return Err(io::Error::other("too many files"));
            }
            let page = Page {
                lasting: address.starts_with("/assets/"),
                ..Page::new(entry.path(), kind)
            };
            files.insert(address, page);
        }
    }
    Ok(())
}

fn list_packs(folder: &Path, files: &mut HashMap<String, Page>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let id = name.to_str().and_then(|n| n.strip_suffix(".rhpack"));
        let is_pack = id.is_some_and(is_pack_id) && entry.file_type()?.is_file();
        if let (true, Some(id)) = (is_pack, id) {
            let page = Page::new(entry.path(), "application/octet-stream");
            files.insert(format!("/instruments/{id}.rhpack"), page);
        }
    }
    Ok(())
}

/// The same ids the page asks for.
fn is_pack_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    (1..=64).contains(&id.len()) && id.chars().all(plain)
}

/// Letters, digits and `-_.`, not beginning with a dot.
fn is_plain(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    !name.starts_with('.') && name.chars().all(plain)
}

/// Kinds of files the browser app consists of. Others are not handed out, source maps for example.
fn kind_of(name: &str) -> Option<&'static str> {
    let (_, ending) = name.rsplit_once('.')?;
    Some(match ending {
        "css" => "text/css; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "ico" => "image/x-icon",
        "js" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "woff2" => "font/woff2",
        // Whoever passes the app on has to pass these on too.
        "txt" if name == "licences.txt" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

impl Page {
    fn new(path: PathBuf, kind: &'static str) -> Self {
        Self {
            path,
            kind,
            lasting: false,
            packed: Mutex::new(None),
        }
    }

    /// Text and the like. Pictures and packs are as small as they get.
    fn packs_well(&self) -> bool {
        const TIGHT: [&str; 4] = [
            "application/octet-stream",
            "font/woff2",
            "image/png",
            "image/x-icon",
        ];
        !TIGHT.contains(&self.kind)
    }

    /// The page has to go up a home connection, which is the slow direction, once for every guest.
    async fn packed(&self, tag: &str) -> io::Result<Bytes> {
        let mut kept = self.packed.lock().await;
        if let Some((_, bytes)) = kept.as_ref().filter(|(known, _)| known == tag) {
            return Ok(bytes.clone());
        }
        let path = self.path.clone();
        let pack = move || -> io::Result<Vec<u8>> {
            let mut packer = GzEncoder::new(vec![], Compression::default());
            packer.write_all(&fs::read(path)?)?;
            packer.finish()
        };
        let bytes = Bytes::from(task::spawn_blocking(pack).await??);
        *kept = Some((tag.to_owned(), bytes.clone()));
        Ok(bytes)
    }

    async fn answer(&self, method: &Method, asked: &HeaderMap) -> io::Result<Response<Body>> {
        let file = File::open(&self.path).await?;
        // Asked anew every time, so that a file replaced meanwhile is not cut short.
        let about = file.metadata().await?;
        let (len, modified) = (about.len(), about.modified()?);
        let pack = self.packs_well()
            && (1..=MOST_PACKED).contains(&len)
            && !asked.contains_key(header::RANGE)
            && takes_gzip(asked);
        let tag = tag_of(len, modified, pack);
        let mut response = Response::builder()
            .header(header::ETAG, &tag)
            .header(header::CACHE_CONTROL, self.keep_for());
        if self.packs_well() {
            response = response.header(header::VARY, "Accept-Encoding");
        }
        if is_known(asked, &tag) {
            let nothing = empty();
            return respond(response.status(StatusCode::NOT_MODIFIED), nothing);
        }
        response = response
            .header(header::CONTENT_TYPE, self.kind)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::LAST_MODIFIED, http_date(modified));
        if pack {
            let bytes = self.packed(&tag).await?;
            response = response
                .header(header::CONTENT_ENCODING, "gzip")
                .header(header::CONTENT_LENGTH, bytes.len());
            let body = match *method == Method::HEAD {
                true => empty(),
                false => whole(bytes),
            };
            return respond(response, body);
        }
        let part = match asked_range(asked, &tag, len) {
            Wanted::Everything => (0, len),
            Wanted::Part(from, to) => {
                let what = format!("bytes {from}-{}/{len}", to - 1);
                response = response
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_RANGE, what);
                (from, to)
            }
            Wanted::Impossible => {
                let what = format!("bytes */{len}");
                return respond(
                    response
                        .status(StatusCode::RANGE_NOT_SATISFIABLE)
                        .header(header::CONTENT_RANGE, what),
                    empty(),
                );
            }
        };
        let size = part.1 - part.0;
        let body = match *method == Method::HEAD || size == 0 {
            true => empty(),
            false => read(file, part.0, size).await?,
        };
        respond(response.header(header::CONTENT_LENGTH, size), body)
    }

    fn keep_for(&self) -> &'static str {
        match self.lasting {
            true => "public, max-age=31536000, immutable",
            false => "no-cache",
        }
    }
}

fn respond(builder: hyper::http::response::Builder, body: Body) -> io::Result<Response<Body>> {
    builder.body(body).map_err(io::Error::other)
}

/// Read a little at a time, and only as fast as the browser takes it.
async fn read(mut file: File, from: u64, size: u64) -> io::Result<Body> {
    if from > 0 {
        file.seek(io::SeekFrom::Start(from)).await?;
    }
    let chunks = stream::try_unfold((file, size), |(mut file, left)| async move {
        if left == 0 {
            return Ok(None);
        }
        let mut chunk = vec![0; left.min(CHUNK) as usize];
        file.read_exact(&mut chunk).await?;
        let left = left - chunk.len() as u64;
        Ok(Some((Frame::data(Bytes::from(chunk)), (file, left))))
    });
    Ok(StreamBody::new(chunks).boxed_unsync())
}

fn empty() -> Body {
    Empty::new().map_err(|never| match never {}).boxed_unsync()
}

fn whole(bytes: Bytes) -> Body {
    Full::new(bytes)
        .map_err(|never| match never {})
        .boxed_unsync()
}

/// A short answer in plain text.
pub fn note(status: StatusCode, text: &'static str) -> Response<Body> {
    let mut response = Response::new(whole(Bytes::from_static(text.as_bytes())));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    let kind = HeaderValue::from_static("text/plain; charset=utf-8");
    headers.insert(header::CONTENT_TYPE, kind);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn tag_of(len: u64, modified: SystemTime, packed: bool) -> String {
    let since = modified.duration_since(SystemTime::UNIX_EPOCH);
    let form = if packed { "-z" } else { "" };
    format!(
        "\"{len:x}-{:x}{form}\"",
        since.unwrap_or_default().as_millis()
    )
}

fn takes_gzip(asked: &HeaderMap) -> bool {
    let forms = asked.get(header::ACCEPT_ENCODING);
    let forms = forms.and_then(|v| v.to_str().ok()).unwrap_or("");
    // Browsers name what they take without further conditions.
    forms.split(',').any(|form| form.trim() == "gzip")
}

/// The browser has this version already.
fn is_known(asked: &HeaderMap, tag: &str) -> bool {
    let known = asked
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok());
    known.is_some_and(|tags| {
        let same = |t: &str| t.trim().trim_start_matches("W/") == tag;
        tags.trim() == "*" || tags.split(',').any(same)
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Wanted {
    Everything,
    /// From the first byte up to, not including, the second.
    Part(u64, u64),
    Impossible,
}

/// Only one part at a time. Asking for several at once gets everything, as the standard allows.
fn asked_range(asked: &HeaderMap, tag: &str, len: u64) -> Wanted {
    let text = |name| asked.get(name).and_then(|v: &HeaderValue| v.to_str().ok());
    // Continuing an older version would glue two files together.
    if text(header::IF_RANGE).is_some_and(|known| known != tag) {
        return Wanted::Everything;
    }
    match text(header::RANGE).and_then(|r| r.strip_prefix("bytes=")) {
        Some(range) if !range.contains(',') => part_of(range.trim(), len),
        _ => Wanted::Everything,
    }
}

fn part_of(range: &str, len: u64) -> Wanted {
    let Some((from, to)) = range.split_once('-') else {
        return Wanted::Everything;
    };
    let number = |text: &str| {
        let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| text.parse::<u64>().unwrap_or(u64::MAX))
    };
    let (from, to) = match (number(from), number(to)) {
        (Some(from), Some(last)) if last < from => return Wanted::Everything,
        (Some(from), Some(last)) => (from, last.saturating_add(1).min(len)),
        (Some(from), None) if to.is_empty() => (from, len),
        // The last so many bytes.
        (None, Some(last)) if from.is_empty() => (len.saturating_sub(last), len),
        _ => return Wanted::Everything,
    };
    match from < to {
        true => Wanted::Part(from, to),
        false => Wanted::Impossible,
    }
}

/// `Thu, 24 Dec 2026 01:02:03 GMT`, as HTTP wants it.
fn http_date(time: SystemTime) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let since = time.duration_since(SystemTime::UNIX_EPOCH);
    let seconds = since.unwrap_or_default().as_secs();
    let (days, left) = (seconds / 86_400, seconds % 86_400);
    // Counted from the first of March of the year 0, so that leap days come last.
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12;
    let year = year_of_era + era * 400 + u64::from(month < 2);
    format!(
        "{}, {day:02} {} {year} {:02}:{:02}:{:02} GMT",
        DAYS[(days % 7) as usize],
        MONTHS[month as usize],
        left / 3600,
        left / 60 % 60,
        left % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dates_are_written_as_http_wants_them() {
        let at = |s: u64| http_date(SystemTime::UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(at(0), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(at(784_111_777), "Sun, 06 Nov 1994 08:49:37 GMT");
        assert_eq!(at(951_782_400), "Tue, 29 Feb 2000 00:00:00 GMT");
        assert_eq!(at(1_798_074_123), "Thu, 24 Dec 2026 01:02:03 GMT");
    }

    #[test]
    fn a_part_is_never_more_than_the_file() {
        use Wanted::*;
        assert_eq!(part_of("0-9", 100), Part(0, 10));
        assert_eq!(part_of("90-", 100), Part(90, 100));
        assert_eq!(part_of("-10", 100), Part(90, 100));
        assert_eq!(part_of("-1000", 100), Part(0, 100));
        assert_eq!(part_of("0-99999999999999999999999", 100), Part(0, 100));
        assert_eq!(part_of("100-", 100), Impossible);
        assert_eq!(part_of("-0", 100), Impossible);
        assert_eq!(part_of("0-", 0), Impossible);
        for nonsense in ["", "-", "5", "9-5", "a-b", "+1-3", "1-2-3", "0x1-", " 1-2"] {
            assert_eq!(part_of(nonsense, 100), Everything, "{nonsense:?}");
        }
    }
}
