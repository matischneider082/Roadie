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

/// Matches `rh_jam::host::MOST_EVENTS` so the UI news queue applies backpressure to guest wishes.
pub const MOST_EVENTS: usize = 20_000;
const TOO_FAST: &str = "You are sending changes too fast. Wait a moment and try again.";

pub struct Room {
    inside: Mutex<Inside>,
    /// Changes whenever there may be something new to send.
    stir: watch::Sender<()>,
    news: mpsc::SyncSender<News>,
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
        news: mpsc::SyncSender<News>,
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
        // Non-blocking so shutdown can never deadlock waiting for the UI thread to drain a full queue.
        let _ = self.news.try_send(news);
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
                event => match self.news.try_send(News::Jam(event)) {
                    Ok(()) => any = true,
                    Err(mpsc::TrySendError::Full(News::Jam(Event::Wish {
                        player, id, ..
                    }))) => {
                        inside.host.answer(player, id, Err(TOO_FAST.into()));
                    }
                    Err(_) => {}
                },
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{bridge::bridge, wake::WakeThread};
    use rh_jam::{Entry, GuestMsg, HostMsg, JamSettings, Secret};
    use rh_model::Action;
    use rh_session::Session;
    use std::net::Ipv4Addr;

    #[test]
    fn full_news_channel_refuses_wishes_and_never_blocks_tell() {
        let wake = WakeThread::start(|| {});
        let (news_tx, news_rx) = mpsc::sync_channel(1);
        let ends = bridge(wake.waker());
        let session = Session::new();
        let project = Arc::new(session.view().project.clone());
        let secret = Secret::new([3; 16]);
        let hello = serde_json::json!({
            "type": "hello",
            "protocol": rh_jam::PROTOCOL,
            "secret": secret.to_text(),
            "name": "Guest",
            "sound": null,
            "app": "test",
            "makesSound": true,
            "ticket": null,
        })
        .to_string();
        let mut host = Host::new(
            secret,
            "Host",
            JamSettings {
                rights: rh_jam::Rights::Change,
                ..JamSettings::default()
            },
        );
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        assert!(host.connect(0.0, 1, ip));
        host.receive(1.0, 1, &hello, &project);
        while host.next_event().is_some() {}
        let track = project.tracks[0].id;
        host.let_in(
            2.0,
            1,
            Entry {
                ticket: [9; 16],
                track: Some(track),
                view: session.view(),
            },
        )
        .unwrap();
        while host.next_message(2.0, 1).is_some() {}
        let room = Room::new(
            host,
            project,
            news_tx,
            ends.guests.clone(),
            wake.waker(),
            Instant::now(),
        );
        // Occupy the sole channel slot so the next Event::Wish hits TrySendError::Full.
        room.tell(News::Over);
        let wish = serde_json::to_string(&GuestMsg::Wish {
            id: 42,
            action: Action::SetTempo { bpm: 140.0 },
        })
        .unwrap();
        assert!(room.receive(1, &wish));
        let reply = room.next_message(1).expect("guest must receive refusal");
        let Outgoing::Text(text) = reply else {
            panic!("expected text answer, got {reply:?}");
        };
        let msg: HostMsg = serde_json::from_str(&text).unwrap();
        assert!(
            matches!(msg, HostMsg::Answer { id: 42, refused: Some(ref r) } if r.text == TOO_FAST),
            "{msg:?}"
        );
        // A second tell on a full channel must return immediately without deadlocking.
        room.tell(News::Over);
        assert!(matches!(news_rx.try_recv(), Ok(News::Over)));
        assert!(news_rx.try_recv().is_err());
    }
}
