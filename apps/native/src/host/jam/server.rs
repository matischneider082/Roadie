//! The web server behind one link: hands out [`Pages`], and turns requests for [`SOCKET_PATH`] into lines.
//!
//! Before anything is looked up, a request has to name the address the link has. Pages of other sites that
//! trick a browser into calling here (by a name that leads to this computer, or a socket opened from
//! elsewhere) are turned away at that point.

use super::{
    line::{self, Patience},
    pages::{note, Body, Pages},
    room::Room,
};
use hyper::{
    body::Incoming,
    header::{self, HeaderMap, HeaderName, HeaderValue},
    server::conn::http1,
    service::service_fn,
    upgrade::OnUpgrade,
    Method, Request, Response, StatusCode,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::{
    collections::HashMap,
    convert::Infallible,
    future::Future,
    io,
    net::IpAddr,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError, RwLock},
    task::{ready, Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
    time::{self, Instant, Sleep},
};
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;

/// Where guests' pages open their WebSocket.
pub const SOCKET_PATH: &str = "/jam";

/// Limits of one listener.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub connections: usize,
    /// From one address. Through the tunnel everybody has the same one, so there this is no limit.
    pub per_address: usize,
    /// For a request to arrive in full, and between requests.
    pub request: Duration,
    /// For the other side to take in anything at all of what we send.
    pub stall: Duration,
    /// For one connection altogether, unless it became a line.
    pub longest: Duration,
    pub patience: Patience,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: 128,
            per_address: 32,
            request: Duration::from_secs(10),
            stall: Duration::from_secs(30),
            longest: Duration::from_secs(20 * 60),
            patience: Patience::default(),
        }
    }
}

/// An address people reach the server by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Name or number with the port, as it is in the `Host` header.
    authority: String,
    encrypted: bool,
}

impl Place {
    pub fn plain(authority: impl Into<String>) -> Self {
        Self {
            authority: authority.into(),
            encrypted: false,
        }
    }

    /// From `https://name`.
    pub fn from_https(address: &str) -> Option<Self> {
        Some(Self {
            authority: address.strip_prefix("https://")?.to_owned(),
            encrypted: true,
        })
    }

    /// `https://name`, which is also what browsers send as the origin of a page from here.
    pub fn origin(&self) -> String {
        let scheme = if self.encrypted { "https" } else { "http" };
        format!("{scheme}://{}", self.authority)
    }

    fn socket_origin(&self) -> String {
        let scheme = if self.encrypted { "wss" } else { "ws" };
        format!("{scheme}://{}", self.authority)
    }
}

/// Everything a request needs.
pub struct Door {
    pub room: Arc<Room>,
    pub pages: Arc<Pages>,
    /// Empty while the address is not known yet; then nobody gets in.
    pub place: RwLock<Option<Place>>,
    pub limits: Limits,
}

impl Door {
    pub fn set_place(&self, place: Option<Place>) {
        *self.place.write().unwrap_or_else(PoisonError::into_inner) = place;
    }

    fn place(&self) -> Option<Place> {
        let place = self.place.read().unwrap_or_else(PoisonError::into_inner);
        place.clone()
    }
}

/// Serve until `closing` turns true. Then listening stops at once, and lines get `farewell` to say goodbye.
/// Dropping the future ends everything immediately.
pub async fn serve(
    listener: TcpListener,
    door: Arc<Door>,
    mut closing: watch::Receiver<bool>,
    farewell: Duration,
) {
    let mut crowd = JoinSet::new();
    let queue = Arc::new(Queue::default());
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, from)) => {
                    let ticket = queue.take(from.ip(), &door.limits);
                    if let Some(ticket) = ticket.filter(|_| crowd.len() < door.limits.connections) {
                        crowd.spawn(attend(stream, door.clone(), ticket));
                    }
                }
                // Too many open files, say. Trying again at once would keep a processor busy.
                Err(_) => time::sleep(Duration::from_millis(100)).await,
            },
            Some(_) = crowd.join_next() => {}
            () = closed(&mut closing) => break,
        }
    }
    drop(listener);
    let everybody = async { while crowd.join_next().await.is_some() {} };
    let _ = time::timeout(farewell, everybody).await;
    crowd.shutdown().await;
}

/// Resolves when it is time to close, which it also is when nobody is left to say so.
async fn closed(closing: &mut watch::Receiver<bool>) {
    let _ = closing.wait_for(|closing| *closing).await;
}

/// Counts connections by address.
#[derive(Default)]
struct Queue(Mutex<HashMap<IpAddr, usize>>);

struct Ticket {
    queue: Arc<Queue>,
    from: IpAddr,
}

impl Queue {
    fn take(self: &Arc<Self>, from: IpAddr, limits: &Limits) -> Option<Ticket> {
        let mut counts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let count = counts.entry(from).or_default();
        if *count >= limits.per_address {
            return None;
        }
        *count += 1;
        Some(Ticket {
            queue: self.clone(),
            from,
        })
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut counts = self.queue.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = counts.get_mut(&self.from) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&self.from);
            }
        }
    }
}

/// One connection from beginning to end.
async fn attend(stream: TcpStream, door: Arc<Door>, ticket: Ticket) {
    // Notes are tiny and must not wait for company.
    let _ = stream.set_nodelay(true);
    let limits = door.limits;
    let upgrade = Mutex::new(None);
    let service = service_fn(|request| async {
        let (response, line) = answer(&door, request).await;
        if line.is_some() {
            *upgrade.lock().unwrap_or_else(PoisonError::into_inner) = line;
        }
        Ok::<_, Infallible>(response)
    });
    let serving = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(limits.request)
        .max_buf_size(16 * 1024)
        .serve_connection(TokioIo::new(Watched::new(stream, limits.stall)), service)
        .with_upgrades();
    if !matches!(time::timeout(limits.longest, serving).await, Ok(Ok(()))) {
        return;
    }
    let line = upgrade
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(Ok(socket)) = optional(line).await {
        let (socket, room) = (TokioIo::new(socket), door.room.clone());
        line::carry(socket, room, ticket.from, limits.patience).await;
    }
}

async fn optional<F: Future>(future: Option<F>) -> Option<F::Output> {
    match future {
        Some(future) => Some(future.await),
        None => None,
    }
}

async fn answer(door: &Door, request: Request<Incoming>) -> (Response<Body>, Option<OnUpgrade>) {
    let Some(place) = door.place().filter(|p| is_for(p, request.headers())) else {
        let lost = "This is not the address of a session.";
        return (
            guarded(note(StatusCode::MISDIRECTED_REQUEST, lost), None),
            None,
        );
    };
    let (response, line) = sort_out(door, &place, request).await;
    (guarded(response, Some(&place)), line)
}

async fn sort_out(
    door: &Door,
    place: &Place,
    mut request: Request<Incoming>,
) -> (Response<Body>, Option<OnUpgrade>) {
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        let mut response = note(
            StatusCode::METHOD_NOT_ALLOWED,
            "There is nothing to change here.",
        );
        let allowed = HeaderValue::from_static("GET, HEAD");
        response.headers_mut().insert(header::ALLOW, allowed);
        return (response, None);
    }
    if !hyper::body::Body::is_end_stream(request.body()) {
        let mut response = note(
            StatusCode::BAD_REQUEST,
            "This request brought something along.",
        );
        let close = HeaderValue::from_static("close");
        response.headers_mut().insert(header::CONNECTION, close);
        return (response, None);
    }
    if request.uri().path() != SOCKET_PATH {
        let page = door
            .pages
            .answer(request.method(), request.uri().path(), request.headers());
        return (page.await, None);
    }
    match socket_key(place, &request) {
        Ok(key) => {
            let line = hyper::upgrade::on(&mut request);
            (welcome(&key), Some(line))
        }
        Err((status, text)) => (note(status, text), None),
    }
}

/// The request names the address the link has.
fn is_for(place: &Place, headers: &HeaderMap) -> bool {
    one(headers, header::HOST).is_some_and(|host| host.eq_ignore_ascii_case(&place.authority))
}

/// A header that is there exactly once.
fn one(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    let mut all = headers.get_all(name).iter();
    let first = all.next()?.to_str().ok()?;
    all.next().is_none().then_some(first)
}

/// The key of a proper WebSocket request that comes from our own page.
fn socket_key(
    place: &Place,
    request: &Request<Incoming>,
) -> Result<String, (StatusCode, &'static str)> {
    let headers = request.headers();
    let says = |name, word: &str| {
        let words = one(headers, name).unwrap_or("").split(',');
        words
            .into_iter()
            .any(|w| w.trim().eq_ignore_ascii_case(word))
    };
    if request.method() != Method::GET
        || !says(header::CONNECTION, "upgrade")
        || !says(header::UPGRADE, "websocket")
    {
        return Err((StatusCode::UPGRADE_REQUIRED, "Open the link in a browser."));
    }
    let from_us =
        one(headers, header::ORIGIN).is_some_and(|o| o.eq_ignore_ascii_case(&place.origin()));
    if !from_us {
        return Err((
            StatusCode::FORBIDDEN,
            "Only the session's own page may connect.",
        ));
    }
    let key = one(headers, header::SEC_WEBSOCKET_KEY).filter(|key| key.len() == 24);
    match (key, one(headers, header::SEC_WEBSOCKET_VERSION)) {
        (Some(key), Some("13")) => Ok(key.to_owned()),
        _ => Err((
            StatusCode::BAD_REQUEST,
            "This browser is too old for a session.",
        )),
    }
}

fn welcome(key: &str) -> Response<Body> {
    let mut response = note(StatusCode::SWITCHING_PROTOCOLS, "");
    let headers = response.headers_mut();
    headers.clear();
    headers.insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
    headers.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
    if let Ok(accept) = HeaderValue::from_str(&derive_accept_key(key.as_bytes())) {
        headers.insert(header::SEC_WEBSOCKET_ACCEPT, accept);
    }
    response
}

/// Tell the browser what the page may do: run its own code and WebAssembly and talk to this server, and
/// nothing else. It may not be shown inside another page, and says nowhere where people came from.
fn guarded(mut response: Response<Body>, place: Option<&Place>) -> Response<Body> {
    let sockets = place.map(Place::socket_origin).unwrap_or_default();
    let policy = format!(
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; \
         connect-src 'self' {sockets}; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
         font-src 'self'; media-src 'self' blob:; manifest-src 'self'; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'"
    );
    let headers = response.headers_mut();
    if let Ok(policy) = HeaderValue::from_str(&policy) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    for (name, value) in [
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
        (
            "permissions-policy",
            "camera=(), geolocation=(), payment=(), usb=(), serial=(), bluetooth=()",
        ),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("x-robots-tag", "noindex, nofollow"),
    ] {
        let name = HeaderName::from_static(name);
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// A connection that gives up when the other side takes in nothing for too long.
struct Watched {
    stream: TcpStream,
    stall: Duration,
    alarm: Pin<Box<Sleep>>,
    stuck: bool,
}

impl Watched {
    fn new(stream: TcpStream, stall: Duration) -> Self {
        Self {
            stream,
            stall,
            alarm: Box::pin(time::sleep(stall)),
            stuck: false,
        }
    }

    fn watch<T>(&mut self, cx: &mut Context, result: Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        if result.is_ready() {
            self.stuck = false;
            return result;
        }
        if !self.stuck {
            self.stuck = true;
            self.alarm.as_mut().reset(Instant::now() + self.stall);
        }
        ready!(self.alarm.as_mut().poll(cx));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}

impl AsyncRead for Watched {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context,
        buf: &mut ReadBuf,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Watched {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.stream).poll_write(cx, bytes);
        self.watch(cx, result)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.stream).poll_flush(cx);
        self.watch(cx, result)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.stream).poll_shutdown(cx);
        self.watch(cx, result)
    }
}
