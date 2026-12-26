//! The network side of a live session (`docs/develop/live-session-protocol.md`), on a thread of its own.
//!
//! ```text
//! browser --http--> server.rs --> pages.rs   the page and the instrument packs
//!         --ws----> line.rs   --> room.rs    rh_jam::Host behind a lock: checks, rights, clocks
//!                                   |  ^  \
//!                              News v  |   GuestLine: notes, straight to the engine
//!                               studio/jam.rs
//! ```
//!
//! A [`JamHost`] is one session. It listens only while a link is open: for "Same Wi-Fi" on this computer's
//! address in the home network ([`network`]), for "Anywhere" on this computer alone, where Cloudflare's
//! program ([`program`], [`tunnel`], [`reach`], [`job`]) connects to. When the session ends its thread does too.

#[cfg_attr(not(windows), path = "firewall_unix.rs")]
pub mod firewall;
#[cfg_attr(not(windows), path = "job_unix.rs")]
pub mod job;
pub mod line;
#[cfg_attr(not(windows), path = "network_unix.rs")]
pub mod network;
pub mod pages;
pub mod program;
pub mod reach;
pub mod room;
pub mod server;
#[cfg_attr(not(windows), path = "signature_unix.rs")]
pub mod signature;
pub mod tunnel;

use super::{bridge::GuestLine, wake::Waker};
use pages::Pages;
use program::{FetchError, Source};
use rh_jam::{Host, Ms};
use rh_model::Project;
use room::Room;
use server::{Door, Limits, Place};
use std::{
    io,
    net::{Ipv4Addr, SocketAddrV4},
    path::PathBuf,
    sync::{mpsc, Arc, RwLock},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{mpsc as orders, watch},
    task::{self, JoinSet},
    time,
};
use tunnel::{End, Tunnel, TunnelNews};

/// Used for "Same Wi-Fi" when it is free, so that links keep their address over a short break.
const PORT: u16 = 7625;
/// What the player reads meanwhile, see [`reach`].
pub const UNTIL_IT_WORKS: &str =
    "Waiting until the new address works everywhere. This takes about 15 seconds.";
/// How often to look whether this computer is still in the same network.
const LOOK_AROUND: Duration = Duration::from_secs(3);
/// The rules want to know the time about this often.
const TICK: Duration = Duration::from_millis(50);

/// Where an invitation works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    /// For people in the room. Not encrypted.
    SameWifi,
    /// For people elsewhere, through Cloudflare.
    Anywhere,
}

/// Something went wrong, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    /// What happened, in one sentence.
    pub text: String,
    /// What the player can do about it.
    pub advice: String,
    /// The button that helps, if one does.
    pub help: Option<Help>,
}

/// Buttons for a [`Trouble`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Help {
    TryAgain,
    /// Opens the page of Windows' settings where the app can be let through.
    OpenFirewall,
}

impl Trouble {
    fn new(text: impl Into<String>, advice: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            advice: advice.into(),
            help: Some(Help::TryAgain),
        }
    }
}

/// What the interface should know.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// Something for the song or the panel. Never [`rh_jam::Event::Engine`], which has gone to the engine.
    Jam(rh_jam::Event),
    Link(LinkKind, LinkNews),
    /// Everybody is gone, and nothing listens any more.
    Over,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkNews {
    /// Being set up. `share` is how much has arrived of what has to be fetched first.
    Starting {
        doing: &'static str,
        share: Option<f32>,
    },
    /// People can come in at `origin`, for example `http://192.168.1.20:7625`.
    On { origin: String },
    /// The firewall keeps others out of an open link, or no longer does.
    Blocked(bool),
    /// It is closed. "Same Wi-Fi" opens again by itself once there is a network.
    Failed(Trouble),
}

/// What a session needs from this computer. Tests bring their own.
#[derive(Clone)]
pub struct Setup {
    pub pages: fn() -> Option<Pages>,
    pub source: Source,
    /// This computer's address in the home network.
    pub home_address: fn() -> Option<Ipv4Addr>,
    /// Whether the firewall lets others through to this port, if that can be told.
    pub lets_through: fn(u16) -> Option<bool>,
    /// 0 takes any free port.
    pub port: u16,
    pub limits: Limits,
    pub tunnel: tunnel::Patience,
    /// Whether an address from Cloudflare works for others by now.
    pub works: fn(String) -> reach::Answer,
    /// For guests to get the last message when the session ends.
    pub farewell: Duration,
}

impl Setup {
    /// `tools` is the app's own folder for programs it fetches.
    pub fn standard(tools: PathBuf) -> Self {
        Self {
            pages: Pages::find,
            source: Source::official(tools),
            home_address: network::home_address,
            lets_through: firewall::lets_through,
            port: PORT,
            limits: Limits::default(),
            tunnel: tunnel::Patience::default(),
            works: reach::from_outside,
            farewell: Duration::from_millis(1500),
        }
    }
}

enum Order {
    Open(LinkKind),
    Close(LinkKind),
    End,
}

/// One live session. Dropping it cuts every connection at once; [`JamHost::end`] says goodbye first.
pub struct JamHost {
    room: Arc<Room>,
    /// `None` only while being dropped.
    orders: Option<orders::UnboundedSender<Order>>,
    news: mpsc::Receiver<News>,
    thread: Option<JoinHandle<()>>,
}

impl JamHost {
    /// Nothing listens yet; see [`JamHost::open`]. What guests play goes to `engine`.
    pub fn start(
        setup: Setup,
        host: Host,
        project: Arc<Project>,
        engine: GuestLine,
        waker: Waker,
    ) -> io::Result<Self> {
        let (news_out, news) = mpsc::sync_channel(room::MOST_EVENTS);
        let (orders, orders_in) = orders::unbounded_channel();
        let now = Instant::now();
        let room = Arc::new(Room::new(host, project, news_out, engine, waker, now));
        let theirs = room.clone();
        let thread = thread::Builder::new()
            .name("live session".into())
            .spawn(move || run(setup, theirs, orders_in))?;
        Ok(Self {
            room,
            orders: Some(orders),
            news,
            thread: Some(thread),
        })
    }

    /// Do something with the session's rules. The time is the one they count in.
    pub fn with<T>(&self, what: impl FnOnce(&mut Host, Ms) -> T) -> T {
        self.room.with(what)
    }

    /// The song has changed: check rights against this one from now on.
    pub fn set_project(&self, project: Arc<Project>) {
        self.room.set_project(project);
    }

    /// Open a link, or open it afresh. For [`LinkKind::Anywhere`] this may fetch Cloudflare's program, so
    /// only after the player said yes to that.
    pub fn open(&self, kind: LinkKind) {
        self.order(Order::Open(kind));
    }

    pub fn close(&self, kind: LinkKind) {
        self.order(Order::Close(kind));
    }

    /// Stop listening, say goodbye to everybody and finish. [`News::Over`] follows within seconds.
    pub fn end(&self) {
        self.order(Order::End);
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }

    pub fn next_news(&self) -> Option<News> {
        self.news.try_recv().ok()
    }
}

impl Drop for JamHost {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(setup: Setup, room: Arc<Room>, orders: orders::UnboundedReceiver<Order>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(8)
        .build();
    match runtime {
        Ok(runtime) => {
            runtime.block_on(host(setup, room.clone(), orders));
            // Whatever is still looking at a file or a signature is not worth waiting for.
            runtime.shutdown_background();
        }
        Err(e) => {
            for kind in [LinkKind::SameWifi, LinkKind::Anywhere] {
                let trouble = Trouble::new(
                    format!(
                        "{} did not let the session start: {e}.",
                        super::system::NAME
                    ),
                    "Close some other programs, then try again.",
                );
                room.tell(News::Link(kind, LinkNews::Failed(trouble)));
            }
        }
    }
    room.tell(News::Over);
}

/// A link that is open or being opened. Dropping it cuts everybody off who came through it.
struct Link {
    closing: watch::Sender<bool>,
    tasks: JoinSet<()>,
}

async fn host(setup: Setup, room: Arc<Room>, mut orders: orders::UnboundedReceiver<Order>) {
    let mut links: [Option<Link>; 2] = [None, None];
    let mut pages = None;
    let mut tick = time::interval(TICK);
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            order = orders.recv() => match order {
                Some(Order::Open(kind)) => {
                    // The old one first, so that its port is free again.
                    if let Some(mut link) = links[kind as usize].take() {
                        link.tasks.shutdown().await;
                    }
                    if pages.is_none() {
                        let find = setup.pages;
                        pages = task::spawn_blocking(find).await.ok().flatten().map(Arc::new);
                    }
                    match &pages {
                        Some(pages) => links[kind as usize] = Some(open(kind, &setup, &room, pages)),
                        None => room.tell(News::Link(kind, LinkNews::Failed(no_pages()))),
                    }
                }
                Some(Order::Close(kind)) => links[kind as usize] = None,
                Some(Order::End) => break,
                None => return,
            },
            _ = tick.tick() => room.tick(),
        }
    }
    room.with(|host, now| host.end(now));
    let mut leaving = JoinSet::new();
    for mut link in links.into_iter().flatten() {
        link.closing.send_replace(true);
        leaving.spawn(async move { while link.tasks.join_next().await.is_some() {} });
    }
    let limit = time::sleep(setup.farewell + Duration::from_secs(1));
    tokio::pin!(limit);
    loop {
        tokio::select! {
            left = leaving.join_next() => if left.is_none() { return },
            // Goodbyes may be held back for a slow connection.
            _ = tick.tick() => room.tick(),
            // Dropped in the middle of it: the app is closing.
            order = orders.recv() => if order.is_none() { return },
            () = &mut limit => return,
        }
    }
}

fn open(kind: LinkKind, setup: &Setup, room: &Arc<Room>, pages: &Arc<Pages>) -> Link {
    let (closing, is_closing) = watch::channel(false);
    let desk = Desk {
        kind,
        setup: setup.clone(),
        room: room.clone(),
        pages: pages.clone(),
        closing: is_closing,
    };
    let mut tasks = JoinSet::new();
    match kind {
        LinkKind::SameWifi => tasks.spawn(desk.same_wifi()),
        LinkKind::Anywhere => tasks.spawn(desk.anywhere()),
    };
    Link { closing, tasks }
}

/// Runs one link.
struct Desk {
    kind: LinkKind,
    setup: Setup,
    room: Arc<Room>,
    pages: Arc<Pages>,
    closing: watch::Receiver<bool>,
}

impl Desk {
    fn tell(&self, news: LinkNews) {
        self.room.tell(News::Link(self.kind, news));
    }

    fn starting(&self, doing: &'static str) {
        self.tell(LinkNews::Starting { doing, share: None });
    }

    fn door(&self, place: Option<Place>, limits: Limits) -> Arc<Door> {
        Arc::new(Door {
            room: self.room.clone(),
            pages: self.pages.clone(),
            place: RwLock::new(place),
            limits,
        })
    }

    async fn is_closing(&self) {
        // An error means that the link is being dropped, which is closing as well.
        let _ = self.closing.clone().wait_for(|closing| *closing).await;
    }

    // -------------------------------------------------------- same Wi-Fi

    /// Listen on this computer's address in the home network, and move along when that changes.
    async fn same_wifi(self) {
        self.starting("Opening the link.");
        let mut said = None;
        let mut port = self.setup.port;
        loop {
            let trouble = match self.listen_at_home(port).await {
                Ok((address, listener)) => {
                    (port, said) = (address.port(), None);
                    let place = Place::plain(address.to_string());
                    let origin = place.origin();
                    let door = self.door(Some(place), self.setup.limits);
                    self.tell(LinkNews::On { origin });
                    let serving =
                        server::serve(listener, door, self.closing.clone(), self.setup.farewell);
                    tokio::select! {
                        () = serving => return,
                        () = self.has_moved(*address.ip()) => continue,
                        never = self.watch_firewall(port) => match never {},
                    }
                }
                Err(trouble) => trouble,
            };
            if said.as_ref() != Some(&trouble) {
                self.tell(LinkNews::Failed(trouble.clone()));
                said = Some(trouble);
            }
            tokio::select! {
                () = self.is_closing() => return,
                () = time::sleep(LOOK_AROUND) => {}
            }
        }
    }

    async fn listen_at_home(&self, port: u16) -> Result<(SocketAddrV4, TcpListener), Trouble> {
        let ip = (self.setup.home_address)().ok_or_else(no_network)?;
        let mut listener = TcpListener::bind((ip, port)).await;
        if listener.is_err() && port != 0 {
            listener = TcpListener::bind((ip, 0)).await;
        }
        let bound = listener.and_then(|l| l.local_addr().map(|a| (l, a.port())));
        let (listener, port) = bound.map_err(cannot_listen)?;
        Ok((SocketAddrV4::new(ip, port), listener))
    }

    /// Returns once the computer has another address, or none.
    async fn has_moved(&self, from: Ipv4Addr) {
        loop {
            time::sleep(LOOK_AROUND).await;
            if (self.setup.home_address)() != Some(from) {
                return;
            }
        }
    }

    async fn watch_firewall(&self, port: u16) -> std::convert::Infallible {
        let mut blocked = false;
        loop {
            let ask = self.setup.lets_through;
            let answer = task::spawn_blocking(move || ask(port)).await;
            let now = matches!(answer, Ok(Some(false)));
            if now != blocked {
                blocked = now;
                self.tell(LinkNews::Blocked(blocked));
            }
            time::sleep(LOOK_AROUND).await;
        }
    }

    // -------------------------------------------------------- anywhere

    /// Listen on this computer only, and have Cloudflare's program lead an address there.
    async fn anywhere(self) {
        self.starting("Getting ready.");
        let result = tokio::select! {
            () = self.is_closing() => return,
            result = self.program() => result,
        };
        let opened = match result {
            Ok(found) => self.listen_here().await.map(|(port, l)| (found, port, l)),
            Err(trouble) => Err(trouble),
        };
        let (Found { program, outdated }, port, listener) = match opened {
            Ok(opened) => opened,
            Err(trouble) => return self.tell(LinkNews::Failed(trouble)),
        };
        self.starting("Asking Cloudflare for an address.");
        // Everybody comes through the one program, so counting by address would count them as one. It keeps
        // connections for a minute and a half in case it needs them again; it should be the one to close them.
        let limits = Limits {
            per_address: usize::MAX,
            request: Duration::from_secs(100),
            ..self.setup.limits
        };
        let door = self.door(None, limits);
        let tunnel = Tunnel {
            program,
            home: tunnel::home(&self.setup.source.tools),
            port,
            patience: self.setup.tunnel,
            works: self.setup.works,
        };
        let serving = server::serve(
            listener,
            door.clone(),
            self.closing.clone(),
            self.setup.farewell,
        );
        tokio::select! {
            () = serving => {}
            end = tunnel.keep_up(|news| self.tunnel_says(&door, news)) => {
                let trouble = match end {
                    // The most likely reason, and one that can be helped.
                    End::NoStart | End::Ended if outdated => cannot_renew(),
                    end => tunnel::explain(end),
                };
                self.tell(LinkNews::Failed(trouble));
            }
        }
    }

    fn tunnel_says(&self, door: &Door, news: TunnelNews) {
        match news {
            TunnelNews::Given(origin) => {
                door.set_place(Place::from_https(&origin));
                self.starting(UNTIL_IT_WORKS);
            }
            TunnelNews::Address(origin) => self.tell(LinkNews::On { origin }),
            TunnelNews::Lost => {
                door.set_place(None);
                self.starting("The connection to Cloudflare broke off. Getting a new address.");
            }
        }
    }

    async fn listen_here(&self) -> Result<(u16, TcpListener), Trouble> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let bound = listener.and_then(|l| l.local_addr().map(|a| (a.port(), l)));
        bound.map_err(cannot_listen)
    }

    /// Cloudflare's program: the one that is here, unless that is a copy of ours that has grown old, or else a
    /// fresh one. The player said yes to fetching it before the link was opened, and that covers both.
    async fn program(&self) -> Result<Found, Trouble> {
        const FIRST: &str = "Fetching Cloudflare's program, about 60 MB.";
        const AGAIN: &str = "Fetching a newer copy of Cloudflare's program, about 60 MB.";
        let source = self.setup.source.clone();
        let look = move || source.find().map(|p| (source.wants_renewal(&p), p));
        let found = task::spawn_blocking(look).await.ok().flatten();
        match found {
            Some((false, program)) => Ok(Found {
                program,
                outdated: false,
            }),
            None if !program::CAN_FETCH => Err(not_installed()),
            None => {
                let fetched = program::fetch(&self.setup.source, self.fetching(FIRST)).await;
                let outdated = false;
                fetched
                    .map(|program| Found { program, outdated })
                    .map_err(no_program)
            }
            Some((true, old)) => {
                let renewed = program::renew(&self.setup.source, self.fetching(AGAIN)).await;
                Ok(match renewed {
                    Ok(program) => Found {
                        program,
                        outdated: false,
                    },
                    // The old one nearly always still does.
                    Err(why) => {
                        eprintln!("cloudflared could not be renewed: {why:?}");
                        Found {
                            program: old,
                            outdated: true,
                        }
                    }
                })
            }
        }
    }

    /// Tells the interface how far it has got.
    fn fetching<'a>(&'a self, doing: &'static str) -> impl FnMut(Option<f32>) + 'a {
        self.starting(doing);
        let mut last = 0;
        move |share| {
            // A hundred steps are enough to draw.
            let percent = share.map_or(0, |s| (s.clamp(0.0, 1.0) * 100.0) as u32);
            if std::mem::replace(&mut last, percent) != percent {
                self.tell(LinkNews::Starting { doing, share });
            }
        }
    }
}

/// Cloudflare's program, ready to run.
struct Found {
    program: PathBuf,
    /// It should have been replaced by a newer one, which could not be had.
    outdated: bool,
}

// ---------------------------------------------------------------- in plain words

fn no_pages() -> Trouble {
    Trouble {
        text: "The page for guests is missing from this copy of Roadie.".into(),
        advice: "Install Roadie again. When running it from its source, build the web app first."
            .into(),
        help: Some(Help::TryAgain),
    }
}

fn no_network() -> Trouble {
    Trouble::new(
        "This computer is not in a home network at the moment.",
        "Connect it to the Wi-Fi your guests use. The link opens by itself then.",
    )
}

fn cannot_listen(e: io::Error) -> Trouble {
    Trouble::new(
        format!(
            "{} did not let Roadie open the link: {e}.",
            super::system::NAME
        ),
        "Try again in a moment.",
    )
}

/// For a link that is open while the firewall keeps others out.
pub fn firewall_blocks() -> Trouble {
    Trouble {
        text: "Windows is keeping other devices out.".into(),
        advice: "If Windows is asking about Roadie, choose Allow. Otherwise open the firewall settings, choose \
            \"Allow an app through firewall\", and tick Roadie for the network you are in."
            .into(),
        help: Some(Help::OpenFirewall),
    }
}

fn not_installed() -> Trouble {
    let how = if cfg!(target_os = "macos") {
        "Install it with Homebrew, \"brew install cloudflared\", then try again."
    } else {
        "Install cloudflared the way your system installs programs, then try again."
    };
    Trouble::new("Cloudflare's program is not on this computer.", how)
}

/// The program does not work, and is one that we have not been able to renew.
fn cannot_renew() -> Trouble {
    Trouble::new(
        "Cloudflare's program on this computer is too old, and a newer one could not be fetched.",
        "Check the internet connection, then try again. The Same Wi-Fi link works without it.",
    )
}

fn no_program(e: FetchError) -> Trouble {
    match e {
        FetchError::NoConnection => Trouble::new(
            "Cloudflare's program could not be fetched.",
            "Check the internet connection, then try again.",
        ),
        FetchError::NotThere | FetchError::TooLarge => Trouble::new(
            "GitHub did not have Cloudflare's program where it should be.",
            "Try again later, or install cloudflared yourself; Roadie will find it.",
        ),
        FetchError::NotCloudflares(why) => {
            eprintln!("the fetched cloudflared was deleted: {why}");
            Trouble::new(
                "What arrived was not signed by Cloudflare, so it was deleted.",
                "Try again on another network, or use the Same Wi-Fi link.",
            )
        }
        FetchError::Disk(why) => Trouble::new(
            format!("Cloudflare's program could not be saved: {why}."),
            "Make some room on the disk, then try again.",
        ),
    }
}

#[cfg(test)]
pub(crate) mod tests;
