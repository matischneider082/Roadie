//! The one place where the network and the interface meet: the session's rules behind a lock.
//!
//! The network thread hands messages to [`rh_jam::Host`] the moment they arrive, so clocks are compared and
//! guests' notes passed on without waiting for a frame: to the other guests, and through a [`GuestLine`] to the
//! engine on this computer. What concerns the song goes to the interface as [`News`] and is done there. Neither
//! side holds the lock for longer than one message takes.

use super::News;
use crate::host::{bridge::GuestLine, wake::Waker};
use rh_jam::{ConnId, Event, Host, Ms, Outgoing};
use rh_model::Project;
use std::{
    net::IpAddr,
    sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};
use tokio::sync::watch;

pub struct Room {
    inside: Mutex<Inside>,
    /// Changes whenever there may be something new to send.
    stir: watch::Sender<()>,
    news: mpsc::Sender<News>,
    engine: GuestLine,
    waker: Waker,
    started: Instant,
}

struct Inside {
    host: Host,
    /// The song as rights are checked against it.
    project: Arc<Project>,
    connections: ConnId,
}

impl Room {
    pub fn new(
        host: Host,
        project: Arc<Project>,
        news: mpsc::Sender<News>,
        engine: GuestLine,
        waker: Waker,
        started: Instant,
    ) -> Self {
        Self {
            inside: Mutex::new(Inside {
                host,
                project,
                connections: 0,
            }),
            stir: watch::Sender::new(()),
            news,
            engine,
            waker,
            started,
        }
    }

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Read the time only while holding the lock, so that it never seems to go backwards to the host.
    fn now(&self) -> Ms {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    pub fn tell(&self, news: News) {
        let _ = self.news.send(news);
        self.waker.wake();
    }

    /// Do something with the session, then pass on what came of it.
    pub fn with<T>(&self, what: impl FnOnce(&mut Host, Ms) -> T) -> T {
        self.act(|inside, now| what(&mut inside.host, now))
    }

    fn act<T>(&self, what: impl FnOnce(&mut Inside, Ms) -> T) -> T {
        let mut inside = self.inside();
        let result = what(&mut inside, self.now());
        let mut any = false;
        while let Some(event) = inside.host.next_event() {
            // Sent while holding the lock, so that both get everything in order.
            match event {
                Event::Engine(cmd) => self.engine.send(cmd),
                event => any |= self.news.send(News::Jam(event)).is_ok(),
            }
        }
        drop(inside);
        if any {
            self.waker.wake();
        }
        self.stir.send_replace(());
        result
    }

    pub fn set_project(&self, project: Arc<Project>) {
        self.inside().project = project;
    }

    // -------------------------------------------------------- for connections

    pub fn stirred(&self) -> watch::Receiver<()> {
        self.stir.subscribe()
    }

    /// `None` when there are too many.
    pub fn connect(&self, from: IpAddr) -> Option<ConnId> {
        self.act(|inside, now| {
            inside.connections += 1;
            let conn = inside.connections;
            inside.host.connect(now, conn, from).then_some(conn)
        })
    }

    pub fn disconnect(&self, conn: ConnId) {
        self.with(|host, now| host.disconnect(now, conn));
    }

    /// Text arrived. False when it is larger than this connection may send.
    pub fn receive(&self, conn: ConnId, text: &str) -> bool {
        self.act(|inside, now| {
            let fits = text.len() <= inside.host.max_message(conn);
            if fits {
                inside.host.receive(now, conn, text, &inside.project);
            }
            fits
        })
    }

    pub fn next_message(&self, conn: ConnId) -> Option<Outgoing> {
        let mut inside = self.inside();
        let now = self.now();
        inside.host.next_message(now, conn)
    }

    /// Call regularly.
    pub fn tick(&self) {
        self.with(Host::tick);
        self.engine.flush();
    }
}
