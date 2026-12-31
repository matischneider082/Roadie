//! The server from outside, over real sockets on this computer only.

use super::*;
use crate::{
    files::write_atomic,
    host::{
        bridge::{bridge, Ends},
        wake::WakeThread,
    },
};
use reach::Found;
use rh_jam::{JamSettings, Secret};
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::Path,
    sync::OnceLock,
};

const PRIVATE: &str = "nobody may read this";

/// A folder with a small page, packs, and things that are nobody's business around it.
pub fn site() -> &'static Path {
    static SITE: OnceLock<PathBuf> = OnceLock::new();
    SITE.get_or_init(|| {
        // The same for every run, so that they do not pile up.
        let folder = std::env::temp_dir().join("roadie-test-site");
        for (name, text) in [
            ("web/index.html", "<!doctype html><title>Roadie</title>"),
            ("web/sw.js", "// worker"),
            ("web/core.wasm", "\0asm"),
            ("web/assets/app-1234.js", "0123456789"),
            ("web/assets/app-1234.js.map", PRIVATE),
            ("web/.env", PRIVATE),
            ("web/notes.txt", PRIVATE),
            ("packs/grand-piano.rhpack", "pack"),
            ("packs/Bad Name.rhpack", PRIVATE),
            ("packs/readme.md", PRIVATE),
            ("private.html", PRIVATE),
        ] {
            let file = folder.join(name);
            if fs::read_to_string(&file).ok().as_deref() != Some(text) {
                write_atomic(&file, text.as_bytes()).unwrap();
            }
        }
        folder
    })
}

pub fn pages() -> Option<Pages> {
    Pages::from_folders(&site().join("web"), Some(&site().join("packs"))).ok()
}

/// A stand-in for Cloudflare's program: a script that prints what the real one prints.
pub fn stand_in(name: &str, script: &str) -> Source {
    let tools = std::env::temp_dir().join(format!("roadie-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tools);
    if !script.is_empty() {
        fs::create_dir_all(&tools).unwrap();
        fs::write(tools.join(STAND_IN), script.replace('\n', "\r\n")).unwrap();
    }
    Source {
        file_name: STAND_IN,
        tools,
        elsewhere: Vec::new,
        address: "http://127.0.0.1:9/".parse().unwrap(),
        may_fetch: |address| address.host_str() == Some("127.0.0.1"),
        may_run: |_, _| Ok(()),
        fewest_bytes: 1,
        most_bytes: 4096,
        renew_after: Duration::from_secs(30 * 24 * 60 * 60),
    }
}

const STAND_IN: &str = "stand-in.cmd";

/// Listens on 127.0.0.1 and nowhere else, asks no firewall and fetches nothing.
pub fn setup(name: &str) -> Setup {
    let quick = Duration::from_millis(400);
    Setup {
        pages,
        source: stand_in(name, ""),
        home_address: || Some(Ipv4Addr::LOCALHOST),
        lets_through: |_| None,
        port: 0,
        limits: Limits {
            connections: 64,
            per_address: 24,
            request: quick,
            stall: Duration::from_secs(2),
            longest: Duration::from_secs(10),
            patience: line::Patience {
                hello: quick,
                ..line::Patience::default()
            },
        },
        tunnel: tunnel::Patience {
            address: Duration::from_secs(10),
            settling: Duration::from_millis(300),
            spreading: Duration::from_millis(100),
            asking: Duration::from_millis(50),
            working: Duration::from_secs(5),
            pause: Duration::from_millis(50),
            tries: 2,
        },
        works: |_| Box::pin(async { Found::Works }),
        farewell: Duration::from_millis(800),
    }
}

struct Stage {
    /// `None` only while being dropped.
    host: Option<JamHost>,
    tools: PathBuf,
    _ends: Ends,
    _wake: WakeThread,
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.host = None;
        // The stand-in takes a moment to let go of its folder.
        let start = Instant::now();
        while self.tools.exists() && start.elapsed() < Duration::from_secs(2) {
            let _ = fs::remove_dir_all(&self.tools);
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Stage {
    fn new(setup: Setup) -> Self {
        let wake = WakeThread::start(|| {});
        let rules = Host::new(Secret::new([7; 16]), "Sam", JamSettings::default());
        let project = rh_session::Session::new().view().project.clone();
        let tools = setup.source.tools.clone();
        let (project, ends) = (Arc::new(project), bridge(wake.waker()));
        let engine = ends.guests.clone();
        let host = JamHost::start(setup, rules, project, engine, wake.waker()).unwrap();
        Self {
            host: Some(host),
            tools,
            _ends: ends,
            _wake: wake,
        }
    }

    fn host(&self) -> &JamHost {
        self.host.as_ref().unwrap()
    }

    fn link(&self, wanted: impl Fn(&LinkNews) -> bool) -> LinkNews {
        self.news(|news| match news {
            News::Link(_, news) if wanted(&news) => Some(news),
            _ => None,
        })
    }

    fn news<T>(&self, wanted: impl Fn(News) -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            match self.host().next_news() {
                Some(news) => {
                    if let Some(found) = wanted(news) {
                        return found;
                    }
                }
                None => thread::sleep(Duration::from_millis(2)),
            }
            assert!(start.elapsed() < Duration::from_secs(20), "waited too long");
        }
    }

    /// Open "Same Wi-Fi", which is this computer alone in tests, and return where it listens.
    fn at_home(&self) -> SocketAddr {
        self.host().open(LinkKind::SameWifi);
        let LinkNews::On { origin } = self.link(|n| matches!(n, LinkNews::On { .. })) else {
            unreachable!()
        };
        let address: SocketAddr = origin.strip_prefix("http://").unwrap().parse().unwrap();
        assert!(address.ip().is_loopback());
        address
    }
}

/// Send raw bytes and read whatever comes back until the server closes the connection.
fn raw(address: SocketAddr, request: &[u8]) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    // A server that has had enough closes before everything is sent.
    let _ = stream.write_all(request);
    let mut answer = vec![];
    let _ = stream.read_to_end(&mut answer);
    String::from_utf8_lossy(&answer).into_owned()
}

fn get(address: SocketAddr, path: &str, more: &str) -> String {
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{more}\r\n");
    raw(address, request.as_bytes())
}

fn status(answer: &str) -> u16 {
    let code = answer.split(' ').nth(1).and_then(|code| code.parse().ok());
    code.unwrap_or(0)
}

fn header<'a>(answer: &'a str, name: &str) -> Option<&'a str> {
    let head = answer.split("\r\n\r\n").next()?;
    let mut lines = head.lines().filter_map(|line| line.split_once(": "));
    lines
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v)
}

fn body(answer: &str) -> &str {
    answer.split_once("\r\n\r\n").map_or("", |(_, body)| body)
}

#[test]
fn the_page_arrives_with_the_right_labels() {
    let stage = Stage::new(setup("labels"));
    let at = stage.at_home();
    let page = get(at, "/", "");
    assert_eq!(status(&page), 200);
    assert!(body(&page).contains("Roadie"));
    assert_eq!(
        header(&page, "content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(header(&page, "cache-control"), Some("no-cache"));
    assert_eq!(header(&page, "referrer-policy"), Some("no-referrer"));
    assert_eq!(header(&page, "x-content-type-options"), Some("nosniff"));
    assert_eq!(header(&page, "x-frame-options"), Some("DENY"));
    let policy = header(&page, "content-security-policy").unwrap();
    for part in [
        "default-src 'none'",
        "'wasm-unsafe-eval'",
        "worker-src 'self'",
        "frame-ancestors 'none'",
        &format!("connect-src 'self' ws://{at};"),
    ] {
        assert!(policy.contains(part), "{part} in {policy}");
    }
    for (path, kind) in [
        ("/index.html", "text/html; charset=utf-8"),
        ("/core.wasm?v=12", "application/wasm"),
        ("/assets/app-1234.js", "text/javascript; charset=utf-8"),
        (
            "/instruments/grand-piano.rhpack",
            "application/octet-stream",
        ),
    ] {
        let answer = get(at, path, "");
        assert_eq!(status(&answer), 200, "{path}");
        assert_eq!(header(&answer, "content-type"), Some(kind));
        assert!(
            header(&answer, "last-modified").is_some(),
            "packs are compared by it"
        );
    }
    let script = get(at, "/assets/app-1234.js", "");
    let forever = "public, max-age=31536000, immutable";
    assert_eq!(header(&script, "cache-control"), Some(forever));
    // The page asks for a pack's size and date first.
    let request = format!(
        "HEAD /instruments/grand-piano.rhpack HTTP/1.1\r\nHost: {at}\r\nConnection: close\r\n\r\n"
    );
    let head = raw(at, request.as_bytes());
    assert_eq!(
        (status(&head), header(&head, "content-length")),
        (200, Some("4"))
    );
    assert_eq!(body(&head), "");
}

#[test]
fn text_travels_packed_to_browsers_that_take_it() {
    let stage = Stage::new(setup("packed"));
    let at = stage.at_home();
    let path = "/assets/app-1234.js";
    for _ in 0..2 {
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {at}\r\nConnection: close\r\nAccept-Encoding: gzip, deflate, br\r\n\r\n"
        );
        let mut stream = TcpStream::connect(at).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = vec![];
        stream.read_to_end(&mut answer).unwrap();
        let split = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&answer[..split]).into_owned();
        assert_eq!(header(&head, "content-encoding"), Some("gzip"));
        assert_eq!(header(&head, "vary"), Some("Accept-Encoding"));
        let mut text = String::new();
        let mut unpacker = flate2::read::GzDecoder::new(&answer[split + 4..]);
        unpacker.read_to_string(&mut text).unwrap();
        assert_eq!(text, "0123456789");
    }
    let plain = get(at, path, "Accept-Encoding: br\r\n");
    assert_eq!(
        (header(&plain, "content-encoding"), body(&plain)),
        (None, "0123456789")
    );
    // Their size is what the page goes by.
    let pack = get(
        at,
        "/instruments/grand-piano.rhpack",
        "Accept-Encoding: gzip\r\n",
    );
    assert_eq!(
        (header(&pack, "content-encoding"), body(&pack)),
        (None, "pack")
    );
}

#[test]
fn parts_of_a_file_and_files_the_browser_has_already() {
    let stage = Stage::new(setup("parts"));
    let at = stage.at_home();
    let path = "/assets/app-1234.js";
    let whole = get(at, path, "");
    let tag = header(&whole, "etag").unwrap();
    assert_eq!(body(&whole), "0123456789");

    let part = get(at, path, "Range: bytes=2-4\r\n");
    assert_eq!((status(&part), body(&part)), (206, "234"));
    assert_eq!(header(&part, "content-range"), Some("bytes 2-4/10"));
    let end = get(at, path, "Range: bytes=-3\r\n");
    assert_eq!((status(&end), body(&end)), (206, "789"));
    let beyond = get(at, path, "Range: bytes=10-\r\n");
    assert_eq!((status(&beyond), body(&beyond)), (416, ""));
    let many = get(at, path, "Range: bytes=0-1,3-4,0-9,0-9\r\n");
    assert_eq!((status(&many), body(&many)), (200, "0123456789"));
    let of_another = get(at, path, "Range: bytes=2-4\r\nIf-Range: \"old\"\r\n");
    assert_eq!(
        (status(&of_another), body(&of_another)),
        (200, "0123456789")
    );

    let known = get(at, path, &format!("If-None-Match: {tag}\r\n"));
    assert_eq!((status(&known), body(&known)), (304, ""));
}

#[test]
fn nothing_else_can_be_fetched_however_it_is_spelled() {
    let stage = Stage::new(setup("tricks"));
    let at = stage.at_home();
    for path in [
        "/../private.html",
        "/..%2fprivate.html",
        "/%2e%2e/private.html",
        "/..\\private.html",
        "/%5c..%5cprivate.html",
        "/assets/../../private.html",
        "/assets/..%2f..%2fprivate.html",
        "/web/../private.html",
        "/index.html/../../private.html",
        "/index.html::$DATA",
        "/index.html%00.js",
        "/.env",
        "/%2eenv",
        "/notes.txt",
        "/sw.js",
        "/assets/app-1234.js.map",
        "/assets/",
        "/assets",
        "//index.html",
        "/instruments/",
        "/instruments/readme.md",
        "/instruments/Bad%20Name.rhpack",
        "/instruments/../web/.env",
        "/instruments/..%5c..%5cprivate.html",
        "/C:/Windows/win.ini",
        "/file:///C:/Windows/win.ini",
        "/INDEX.HTML",
    ] {
        let answer = get(at, path, "");
        assert_eq!(status(&answer), 404, "{path}: {answer}");
        assert!(!answer.contains(PRIVATE), "{path}");
        assert!(header(&answer, "content-security-policy").is_some());
    }
    for odd in ["private.html", "/a b", "/\u{0}", "*", ""] {
        let answer = get(at, odd, "");
        assert!(
            matches!(status(&answer), 0 | 400..=499),
            "{odd:?}: {answer}"
        );
        assert!(!answer.contains(PRIVATE));
    }
    // An address in full, as proxies get it.
    let elsewhere = get(at, "http://example.org/notes.txt", "");
    assert_ne!(status(&elsewhere), 200);
}

#[test]
fn requests_that_are_no_visits_are_turned_away() {
    let stage = Stage::new(setup("requests"));
    let at = stage.at_home();
    let ask = |text: String| raw(at, text.as_bytes());
    // A name that somebody made lead here, to read the page from another site.
    for host in [
        "example.org",
        "localhost",
        "127.0.0.1",
        &format!("{at}.example.org"),
        "",
    ] {
        let answer = ask(format!(
            "GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        ));
        assert_eq!(status(&answer), 421, "{host}: {answer}");
        assert!(!answer.contains("Roadie</title>"));
    }
    let two = ask(format!(
        "GET / HTTP/1.1\r\nHost: {at}\r\nHost: example.org\r\nConnection: close\r\n\r\n"
    ));
    assert!(matches!(status(&two), 400 | 421));
    let none = ask("GET / HTTP/1.1\r\nConnection: close\r\n\r\n".into());
    assert!(matches!(status(&none), 400 | 421));

    for method in [
        "POST", "PUT", "DELETE", "OPTIONS", "TRACE", "CONNECT", "BREW",
    ] {
        let answer = ask(format!(
            "{method} / HTTP/1.1\r\nHost: {at}\r\nConnection: close\r\n\r\n"
        ));
        assert!(matches!(status(&answer), 400 | 405), "{method}: {answer}");
    }
    let loaded = ask(format!(
        "GET / HTTP/1.1\r\nHost: {at}\r\nContent-Length: 5\r\n\r\nhello"
    ));
    assert_eq!(status(&loaded), 400);

    let long = format!(
        "GET /{} HTTP/1.1\r\nHost: {at}\r\n\r\n",
        "a".repeat(100_000)
    );
    assert!(matches!(status(&ask(long)), 0 | 414 | 431));
    let many: String = (0..5000).map(|i| format!("X-{i}: y\r\n")).collect();
    let answer = ask(format!("GET / HTTP/1.1\r\nHost: {at}\r\n{many}\r\n"));
    assert!(matches!(status(&answer), 0 | 431), "{answer}");
}

#[test]
fn sockets_open_only_for_our_own_page() {
    let stage = Stage::new(setup("origins"));
    let at = stage.at_home();
    let key = "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
    let knock = |more: &str| get(at, "/jam", more).replace("Connection: close\r\n", "");
    assert_eq!(status(&knock("")), 426);
    let ask = |origin: &str, version: &str, key: &str| {
        let text = format!(
            "GET /jam HTTP/1.1\r\nHost: {at}\r\nConnection: keep-alive, Upgrade\r\nUpgrade: websocket\r\n\
             {origin}Sec-WebSocket-Version: {version}\r\n{key}\r\n"
        );
        raw(at, text.as_bytes())
    };
    let ours = format!("Origin: http://{at}\r\n");
    for other in [
        "",
        "Origin: null\r\n",
        "Origin: https://example.org\r\n",
        &format!("Origin: https://{at}\r\n"),
        &format!("Origin: http://{at}.example.org\r\n"),
        &format!("{ours}{ours}"),
    ] {
        assert_eq!(status(&ask(other, "13", key)), 403, "{other}");
    }
    assert_eq!(status(&ask(&ours, "8", key)), 400);
    assert_eq!(status(&ask(&ours, "13", "")), 400);
    let answer = ask(&ours, "13", key);
    assert_eq!(status(&answer), 101);
    // The example of RFC 6455.
    let accept = Some("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    assert_eq!(header(&answer, "sec-websocket-accept"), accept);
}

/// Connections that send next to nothing, for ever, to use up all there are.
#[test]
fn slow_connections_are_cut_and_do_not_keep_others_out() {
    let mut patient = setup("loris");
    patient.limits.per_address = 6;
    // Long enough for a busy computer to get to the seventh in time.
    patient.limits.request = Duration::from_millis(1500);
    let stage = Stage::new(patient);
    let at = stage.at_home();
    let mut slow: Vec<TcpStream> = (0..6)
        .map(|i| {
            let mut stream = TcpStream::connect(at).unwrap();
            if i % 2 == 0 {
                stream.write_all(b"GET / HTTP/1.1\r\nHo").unwrap();
            }
            stream
        })
        .collect();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(status(&get(at, "/", "")), 0, "no more from this address");
    let start = Instant::now();
    for stream in &mut slow {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // One more byte now and then does not buy more time.
        let _ = stream.write_all(b"s");
        let mut rest = vec![];
        let _ = stream.read_to_end(&mut rest);
    }
    assert!(
        start.elapsed() < Duration::from_secs(4),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(status(&get(at, "/", "")), 200, "and there is room again");
}

#[test]
fn a_line_without_a_word_is_cut() {
    let stage = Stage::new(setup("silent"));
    let at = stage.at_home();
    let start = Instant::now();
    let answer = raw(
        at,
        format!(
            "GET /jam HTTP/1.1\r\nHost: {at}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Origin: http://{at}\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        )
        .as_bytes(),
    );
    assert_eq!(status(&answer), 101);
    assert!(
        start.elapsed() < Duration::from_secs(4),
        "{:?}",
        start.elapsed()
    );
}

// Probe the loopback listener to check its lifetime independently of the host state.
fn is_listening(at: SocketAddr) -> bool {
    TcpStream::connect_timeout(&at, Duration::from_millis(500)).is_ok()
}

// Check both ways to stop a link so a closed session cannot keep accepting guests.
#[test]
fn nothing_listens_before_a_link_is_opened_or_after_it_is_closed() {
    // Keep a real guest connected to distinguish a dropped visitor from a closed listener.
    let stage = Stage::new(setup("closing"));
    let at = stage.at_home();
    assert!(is_listening(at));
    let mut visitor = TcpStream::connect(at).unwrap();
    stage.host().close(LinkKind::SameWifi);
    visitor
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    // A reset or EOF proves disconnection. A read timeout must still fail the test.
    match visitor.read(&mut [0; 8]) {
        Ok(0) => {}
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
            ) => {}
        other => panic!("expected the visitor to be disconnected, got {other:?}"),
    }
    // Close is queued. The visitor and the listener can be dropped in either order.
    let start = Instant::now();
    while is_listening(at) {
        assert!(
            start.elapsed() < Duration::from_millis(500),
            "link still open"
        );
        thread::sleep(Duration::from_millis(2));
    }

    // End acknowledges shutdown, so the listener must already be gone when Over arrives.
    let at = stage.at_home();
    let _visitor = TcpStream::connect(at).unwrap();
    let start = Instant::now();
    stage.host().end();
    stage.news(|news| (news == News::Over).then_some(()));
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
    assert!(!is_listening(at));
}

#[test]
fn closing_the_program_waits_for_nobody() {
    let stage = Stage::new(setup("drop"));
    let at = stage.at_home();
    let _visitors: Vec<_> = (0..5).map(|_| TcpStream::connect(at).unwrap()).collect();
    let start = Instant::now();
    drop(stage);
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
    assert!(!is_listening(at));
}

#[test]
fn without_a_network_the_link_says_so_and_opens_by_itself_later() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static CONNECTED: AtomicBool = AtomicBool::new(false);
    let stage = Stage::new(Setup {
        home_address: || {
            CONNECTED
                .load(Ordering::SeqCst)
                .then_some(Ipv4Addr::LOCALHOST)
        },
        lets_through: |_| Some(false),
        ..setup("offline")
    });
    stage.host().open(LinkKind::SameWifi);
    let LinkNews::Failed(trouble) = stage.link(|n| matches!(n, LinkNews::Failed(_))) else {
        unreachable!()
    };
    assert!(trouble.text.contains("network"), "{trouble:?}");
    CONNECTED.store(true, Ordering::SeqCst);
    stage.link(|n| matches!(n, LinkNews::On { .. }));
    stage.link(|n| *n == LinkNews::Blocked(true));
}

#[test]
fn a_missing_page_is_explained() {
    let stage = Stage::new(Setup {
        pages: || None,
        ..setup("no-pages")
    });
    stage.host().open(LinkKind::SameWifi);
    let news = stage.link(|n| matches!(n, LinkNews::Failed(_)));
    assert_eq!(news, LinkNews::Failed(no_pages()));
}

// ---------------------------------------------------------------- anywhere

/// Prints an address like the real program, and stays.
const TUNNEL: &str = "@echo off
echo 2026-12-24T01:02:03Z INF Requesting new quick Tunnel on trycloudflare.com... 1>&2
echo 2026-12-24T01:02:04Z INF ^|  https://quiet-river-demo.trycloudflare.com  ^| 1>&2
echo 2026-12-24T01:02:05Z INF Registered tunnel connection connIndex=0 1>&2
echo %* > args.txt
echo %USERPROFILE%> home.txt
ping -n 60 127.0.0.1 > held.txt
";

/// The port the stand-in was given.
fn port_given(home: &Path) -> u16 {
    let start = Instant::now();
    loop {
        let args = fs::read_to_string(home.join("args.txt")).unwrap_or_default();
        let port = args.split("http://127.0.0.1:").nth(1);
        let port = port.and_then(|p| p.split([' ', '"']).next()?.trim().parse().ok());
        if let Some(port) = port {
            assert_eq!(
                args.replace('"', "").trim(),
                format!("tunnel --url http://127.0.0.1:{port} --no-autoupdate")
            );
            return port;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "{args}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn a_tunnel_leads_to_this_computer_and_ends_with_the_session() {
    let stage = Stage::new(Setup {
        source: stand_in("tunnel", TUNNEL),
        ..setup("tunnel-setup")
    });
    stage.host().open(LinkKind::Anywhere);
    let on = stage.link(|n| matches!(n, LinkNews::On { .. }));
    let origin = "https://quiet-river-demo.trycloudflare.com";
    assert_eq!(
        on,
        LinkNews::On {
            origin: origin.into()
        }
    );

    let tools = std::env::temp_dir().join(format!("roadie-tunnel-{}", std::process::id()));
    let home = tunnel::home(&tools);
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port_given(&home)));
    let theirs = fs::read_to_string(home.join("home.txt")).unwrap();
    assert_eq!(
        Path::new(theirs.trim()),
        home,
        "not the player's own set-up"
    );

    let ask = |host: &str| {
        raw(
            at,
            format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes(),
        )
    };
    let page = ask("quiet-river-demo.trycloudflare.com");
    assert_eq!(status(&page), 200);
    let policy = header(&page, "content-security-policy").unwrap();
    assert!(policy.contains("wss://quiet-river-demo.trycloudflare.com;"));
    assert_eq!(status(&ask(&at.to_string())), 421, "only by its own name");

    let held = home.join("held.txt");
    assert!(fs::remove_file(&held).is_err(), "the program is running");
    stage.host().end();
    stage.news(|news| (news == News::Over).then_some(()));
    assert!(!is_listening(at));
    let start = Instant::now();
    while fs::remove_file(&held).is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the program is still there"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let _ = fs::remove_dir_all(&tools);
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn a_link_is_shown_when_it_works_for_others_and_not_before() {
    use std::sync::Mutex;
    static ASKED: Mutex<Vec<(Instant, String)>> = Mutex::new(vec![]);
    let quick = setup("early-setup");
    let stage = Stage::new(Setup {
        source: stand_in("early", TUNNEL),
        tunnel: tunnel::Patience {
            spreading: Duration::from_secs(1),
            ..quick.tunnel
        },
        works: |address| {
            let mut asked = ASKED.lock().unwrap();
            asked.push((Instant::now(), address));
            let found = [Found::NotYet, Found::CannotAsk, Found::Works][asked.len() - 1];
            Box::pin(async move { found })
        },
        ..quick
    });
    stage.host().open(LinkKind::Anywhere);
    let mut given = None;
    loop {
        match stage.link(|_| true) {
            LinkNews::Starting { doing, .. } if doing.contains("works everywhere") => {
                given = Some(Instant::now());
            }
            LinkNews::Starting { .. } => {}
            LinkNews::On { origin } => {
                assert_eq!(origin, "https://quiet-river-demo.trycloudflare.com");
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    let asked = ASKED.lock().unwrap();
    assert_eq!(asked.len(), 3, "it asks until it works, and then no more");
    assert!(asked
        .iter()
        .all(|a| a.1 == "https://quiet-river-demo.trycloudflare.com"));
    // The news takes a moment to arrive here, so a little less than the whole wait.
    let first = asked[0]
        .0
        .duration_since(given.expect("the player is told why it takes so long"));
    assert!(first >= Duration::from_millis(500), "asked after {first:?}");
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn a_link_that_cannot_be_asked_for_from_here_is_shown_in_the_end() {
    let quick = setup("walls-setup");
    let stage = Stage::new(Setup {
        source: stand_in("walls", TUNNEL),
        // Not after the whole time there is for it: it gives up asking when no question gets through.
        works: |_| Box::pin(async { Found::CannotAsk }),
        tunnel: tunnel::Patience {
            working: Duration::from_secs(600),
            ..quick.tunnel
        },
        ..quick
    });
    stage.host().open(LinkKind::Anywhere);
    stage.link(|n| matches!(n, LinkNews::On { .. }));
}

/// Opens a link for which Cloudflare's program does what `script` says, and nobody ever finds a page. Returns what
/// the player is told in the end, and how often the program was started.
fn never_works(name: &str, script: &str) -> (LinkNews, usize) {
    let quick = setup(&format!("{name}-setup"));
    let source = stand_in(name, &format!("@echo off\necho x >> asked.txt\n{script}"));
    let asked = tunnel::home(&source.tools).join("asked.txt");
    let stage = Stage::new(Setup {
        source,
        works: |_| Box::pin(async { Found::NotYet }),
        tunnel: tunnel::Patience {
            working: Duration::from_millis(600),
            ..quick.tunnel
        },
        ..quick
    });
    stage.host().open(LinkKind::Anywhere);
    let news = stage.link(|n| matches!(n, LinkNews::On { .. } | LinkNews::Failed(_)));
    (news, fs::read_to_string(asked).unwrap().lines().count())
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn addresses_that_never_work_are_not_asked_for_without_end() {
    let ends = "echo INF https://a-few-words.trycloudflare.com 1>&2
echo INF Registered tunnel connection 1>&2
ping -n 2 127.0.0.1 > nul
exit /b 1
";
    let ends = ends.replace("ping -n 2 127.0.0.1 > nul\n", "");
    let (news, asked) = never_works("ends", &ends);
    assert_eq!(news, LinkNews::Failed(tunnel::explain(End::Ended)));
    assert_eq!(asked, 2, "as often as there are tries");
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn a_link_that_leads_nowhere_is_not_shown() {
    // It has an address, but Cloudflare never confirms a connection.
    let walled = "echo INF https://a-few-words.trycloudflare.com 1>&2
ping -n 60 127.0.0.1 > nul
";
    let (news, asked) = never_works("walled", walled);
    assert_eq!(news, LinkNews::Failed(tunnel::explain(End::NoConnection)));
    assert_eq!(asked, 1);
    // With a connection, guests may get through later.
    let slow = "echo INF https://a-few-words.trycloudflare.com 1>&2
echo INF Registered tunnel connection 1>&2
ping -n 60 127.0.0.1 > nul
";
    let (news, _) = never_works("slow", slow);
    assert!(matches!(news, LinkNews::On { .. }), "{news:?}");
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn a_tunnel_that_breaks_gets_a_new_address() {
    let script = "@echo off
if exist second.txt goto second
echo x > second.txt
echo INF https://first-words.trycloudflare.com 1>&2
echo INF Registered tunnel connection 1>&2
ping -n 2 127.0.0.1 > nul
echo ERR Register tunnel error from server side error=\"Unauthorized: Tunnel not found\" 1>&2
ping -n 60 127.0.0.1 > nul
:second
echo INF https://second-words.trycloudflare.com 1>&2
ping -n 60 127.0.0.1 > nul
";
    let stage = Stage::new(Setup {
        source: stand_in("breaks", script),
        ..setup("breaks-setup")
    });
    stage.host().open(LinkKind::Anywhere);
    let origins: Vec<String> = (0..2)
        .map(|_| match stage.link(|n| matches!(n, LinkNews::On { .. })) {
            LinkNews::On { origin } => origin,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(
        origins,
        [
            "https://first-words.trycloudflare.com",
            "https://second-words.trycloudflare.com"
        ]
    );
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn when_cloudflare_has_had_enough_it_is_not_asked_again_at_once() {
    let script = "@echo off
echo x >> asked.txt
echo quick tunnel provisioning failed with status 429 1>&2
exit /b 1
";
    let source = stand_in("many", script);
    let asked = tunnel::home(&source.tools).join("asked.txt");
    let stage = Stage::new(Setup {
        source,
        ..setup("many-setup")
    });
    stage.host().open(LinkKind::Anywhere);
    let news = stage.link(|n| matches!(n, LinkNews::Failed(_)));
    assert_eq!(news, LinkNews::Failed(tunnel::explain(End::TooMany)));
    assert_eq!(fs::read_to_string(asked).unwrap().lines().count(), 1);
}

#[test]
#[cfg_attr(not(windows), ignore = "its stand-in is a Windows script")]
fn a_tunnel_that_never_opens_says_why() {
    let script = "@echo off
echo ERR failed to request quick Tunnel: Post \"https://api.trycloudflare.com/tunnel\": dial tcp: no such host 1>&2
exit /b 1
";
    let stage = Stage::new(Setup {
        source: stand_in("never", script),
        ..setup("never-setup")
    });
    stage.host().open(LinkKind::Anywhere);
    let LinkNews::Failed(trouble) = stage.link(|n| matches!(n, LinkNews::Failed(_))) else {
        unreachable!()
    };
    assert!(trouble.text.contains("cannot be reached"), "{trouble:?}");
    assert_eq!(trouble.help, Some(Help::TryAgain));
}

/// A web server on this computer that gives one answer to everybody.
fn answers(answer: Vec<u8>) -> String {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = format!("http://{}/file", listener.local_addr().unwrap());
    thread::spawn(move || {
        // Ends with the test program.
        for stream in listener.incoming().take(4) {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(&answer);
        }
    });
    address
}

fn file(contents: &str) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        contents.len()
    );
    [head.as_bytes(), contents.as_bytes()].concat()
}

fn fetched(source: &Source) -> (Result<PathBuf, FetchError>, Vec<Option<f32>>) {
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = runtime.enable_all().build().unwrap();
    let mut shares = vec![];
    let result = runtime.block_on(program::fetch(source, |share| shares.push(share)));
    (result, shares)
}

/// As if it had been fetched so many days ago.
fn make_old(file: &Path, days: u64) {
    let then = std::time::SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
    let file = fs::File::options().write(true).open(file).unwrap();
    file.set_modified(then).unwrap();
}

const OLD_TUNNEL: &str = "@echo off
echo INF https://old-copy.trycloudflare.com 1>&2
echo INF Registered tunnel connection 1>&2
ping -n 60 127.0.0.1 > nul
";
const BROKEN: &str = "@echo off
echo ERR this version is not supported any more 1>&2
exit /b 1
";

/// What the panel hears until the link is open or has failed.
fn told(stage: &Stage) -> Vec<LinkNews> {
    let mut all = vec![];
    loop {
        let news = stage.link(|_| true);
        all.push(news);
        if !matches!(all.last(), Some(LinkNews::Starting { .. })) {
            return all;
        }
    }
}

#[test]
#[cfg_attr(not(windows), ignore = "nothing is fetched there")]
fn an_old_copy_of_ours_is_fetched_again() {
    let new = OLD_TUNNEL
        .replace("old-copy", "new-copy")
        .replace('\n', "\r\n");
    let source = Source {
        address: answers(file(&new)).parse().unwrap(),
        ..stand_in("renew", OLD_TUNNEL)
    };
    let program = source.tools.join(STAND_IN);
    assert!(!source.wants_renewal(&program), "it is new");
    make_old(&program, 29);
    assert!(!source.wants_renewal(&program));
    make_old(&program, 31);
    assert!(source.wants_renewal(&program));
    // One that the player has installed is left alone.
    let theirs = Source {
        tools: source.tools.join("elsewhere"),
        ..source.clone()
    };
    assert!(!theirs.wants_renewal(&program));

    let stage = Stage::new(Setup {
        source: source.clone(),
        ..setup("renew-setup")
    });
    stage.host().open(LinkKind::Anywhere);
    let told = told(&stage);
    let doing = |news: &LinkNews| match news {
        LinkNews::Starting { doing, .. } => Some(*doing),
        _ => None,
    };
    assert!(told
        .iter()
        .filter_map(doing)
        .any(|d| d.contains("newer copy")));
    let origin = "https://new-copy.trycloudflare.com".into();
    assert_eq!(told.last(), Some(&LinkNews::On { origin }));
    assert!(!source.wants_renewal(&program));
}

#[test]
#[cfg_attr(not(windows), ignore = "nothing is fetched there")]
fn an_old_copy_goes_on_working_when_there_is_no_newer_one() {
    let open = |name: &str, script: &str| {
        // Nobody answers at the address of a stand-in.
        let source = stand_in(name, script);
        let program = source.tools.join(STAND_IN);
        make_old(&program, 400);
        let stage = Stage::new(Setup {
            source: source.clone(),
            ..setup(&format!("{name}-setup"))
        });
        stage.host().open(LinkKind::Anywhere);
        let last = told(&stage).pop().unwrap();
        assert!(program.is_file(), "nothing is thrown away");
        assert!(!source.wants_renewal(&program), "not again today");
        (stage, last)
    };
    let (_stage, news) = open("stale", OLD_TUNNEL);
    assert!(matches!(news, LinkNews::On { .. }), "{news:?}");
    // And when that does not work either, it says what is wrong.
    let (_stage, news) = open("useless", BROKEN);
    assert_eq!(news, LinkNews::Failed(cannot_renew()));
}

#[test]
fn the_program_is_fetched_whole_and_checked_or_not_kept() {
    let source = |name: &str, answer: Vec<u8>| Source {
        address: answers(answer).parse().unwrap(),
        ..stand_in(name, "")
    };
    let left = |source: &Source| fs::read_dir(&source.tools).unwrap().count();

    let good = source("fetch-good", file("@echo off"));
    fs::create_dir_all(&good.tools).unwrap();
    fs::write(good.tools.join(format!("{STAND_IN}.1.part")), "half").unwrap();
    let (result, shares) = fetched(&good);
    assert_eq!(result, Ok(good.tools.join(STAND_IN)));
    assert_eq!(
        fs::read_to_string(good.tools.join(STAND_IN)).unwrap(),
        "@echo off"
    );
    assert_eq!(shares.last(), Some(&Some(1.0)));
    assert_eq!(left(&good), 1, "nor anything unfinished");
    assert_eq!(good.find(), Some(good.tools.join(STAND_IN)));

    let forged = Source {
        may_run: |_, _| Err("it is signed by nobody".into()),
        ..source("fetch-forged", file("@echo off"))
    };
    let why = FetchError::NotCloudflares("it is signed by nobody".into());
    assert_eq!(fetched(&forged).0, Err(why));
    assert_eq!(left(&forged), 0, "deleted");

    let large = source("fetch-large", file(&"x".repeat(5000)));
    assert_eq!(fetched(&large).0, Err(FetchError::TooLarge));
    let endless = [
        b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec(),
        vec![b'x'; 5000],
    ]
    .concat();
    let endless = source("fetch-endless", endless);
    assert_eq!(fetched(&endless).0, Err(FetchError::TooLarge));
    assert_eq!(left(&endless), 0);

    let cut = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nhalf".to_vec();
    let cut = source("fetch-cut", cut);
    assert_eq!(fetched(&cut).0, Err(FetchError::NoConnection));
    assert_eq!(left(&cut), 0);

    let away = b"HTTP/1.1 302 Found\r\nLocation: http://localhost:9/other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let away = source("fetch-away", away.to_vec());
    assert_eq!(fetched(&away).0, Err(FetchError::NotThere));
    let missing = b"HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\nConnection: close\r\n\r\ngone";
    let missing = source("fetch-missing", missing.to_vec());
    assert_eq!(fetched(&missing).0, Err(FetchError::NotThere));
    for source in [good, forged, large, endless, cut, away, missing] {
        let _ = fs::remove_dir_all(source.tools);
    }
}
