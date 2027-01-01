//! Lets AI apps on this computer reach the running app.
//!
//! ```text
//! Claude, Antigravity, ... --MCP--> roadie-mcp --pipe or socket--> AgentHost --> studio/agents.rs
//!                                   rpc.rs          pipe, wire.rs
//! ```
//!
//! An AI app starts `roadie-mcp` and speaks the Model Context Protocol with it ([`rpc`]). That
//! program passes every tool call through a line that only this user can open ([`pipe`]), and
//! [`AgentHost`] has a [`Handler`] carry it out. While the link is switched off, every visitor is told so and
//! turned away.

pub mod pipe;
pub mod rpc;
pub mod wire;

use super::{system::NAME, wake::Waker};
use std::{
    io,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::{
    io::BufReader,
    sync::{watch, Semaphore},
    task, time,
};
use wire::{Answer, Greeting, Hello, Numbered, Request};

/// Beside `roadie-mcp` when that is a copy: a text file that says where the app is.
pub const APP_NOTE: &str = "app.txt";

/// What the interface calls the page about AI apps and the switch on it. AI apps are told these words, so
/// that they can tell the player what to do.
pub const PAGE: &str = "Connect an AI app";
pub const SWITCH: &str = "Let AI apps change my sounds and notes";

/// Carries out a tool call for the AI app of that name. Runs on a thread of its own and may take its time.
pub type Handler = Arc<dyn Fn(&str, Request) -> Answer + Send + Sync>;

/// What the interface should know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// AI apps can connect from now on.
    Listening,
    /// They cannot. The sentence says why.
    Failed(String),
    Came {
        visitor: u64,
        name: String,
    },
    Left {
        visitor: u64,
    },
    /// An AI app was turned away because the link is off.
    TurnedAway {
        name: String,
    },
}

/// Listens for `roadie-mcp`. Dropping it hangs up.
pub struct AgentHost {
    open: watch::Sender<bool>,
    quit: watch::Sender<bool>,
    news: mpsc::Receiver<News>,
    thread: Option<JoinHandle<()>>,
}

impl AgentHost {
    /// `group` is the first part of the line's name, see [`pipe::name`].
    pub fn start(group: &str, open: bool, handler: Handler, waker: Waker) -> Self {
        let (open, is_open) = watch::channel(open);
        let (quit, quitting) = watch::channel(false);
        let (out, news) = mpsc::channel();
        let hall = Hall {
            open: is_open,
            handler,
            out,
            waker,
            visitors: Arc::default(),
        };
        let group = group.to_owned();
        let thread = thread::Builder::new()
            .name("AI apps".into())
            .spawn(move || run(&group, hall, quitting))
            .ok();
        Self {
            open,
            quit,
            news,
            thread,
        }
    }

    /// Switch the link on or off. Switching off hangs up on everybody.
    pub fn set_open(&self, open: bool) {
        self.open.send_replace(open);
    }

    pub fn next_news(&self) -> Option<News> {
        self.news.try_recv().ok()
    }
}

impl Drop for AgentHost {
    fn drop(&mut self) {
        self.quit.send_replace(true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What every connection shares.
#[derive(Clone)]
struct Hall {
    open: watch::Receiver<bool>,
    handler: Handler,
    out: mpsc::Sender<News>,
    waker: Waker,
    /// Connections so far, to number them.
    visitors: Arc<AtomicU64>,
}

impl Hall {
    fn tell(&self, news: News) {
        let _ = self.out.send(news);
        self.waker.wake();
    }
}

fn run(group: &str, hall: Hall, mut quit: watch::Receiver<bool>) {
    let failed = |e: io::Error| {
        hall.tell(News::Failed(format!(
            "AI apps cannot connect, because {NAME} did not allow it: {e}."
        )));
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => return failed(e),
    };
    runtime.block_on(async {
        tokio::select! {
            _ = quit.wait_for(|quit| *quit) => {}
            Err(e) = listen(group, &hall) => failed(e),
        }
    });
    // A tool call may still be measuring a sound. Nobody waits for the result any more.
    runtime.shutdown_timeout(Duration::from_millis(200));
}

async fn listen(group: &str, hall: &Hall) -> io::Result<()> {
    let mut door = pipe::Door::open(&pipe::name(group)?)?;
    hall.tell(News::Listening);
    let places = Arc::new(Semaphore::new(pipe::MOST));
    loop {
        let visitor = door.next().await?;
        let place = places.clone().acquire_owned().await;
        let hall = hall.clone();
        tokio::spawn(async move {
            let _place = place;
            receive(visitor, hall).await;
        });
    }
}

/// One connection from beginning to end.
async fn receive(visitor: pipe::Visitor, hall: Hall) {
    let (from, mut to) = tokio::io::split(visitor);
    let mut from = BufReader::new(from);
    let hello = time::timeout(
        Duration::from_secs(5),
        wire::hear::<Hello>(&mut from, 10_000),
    );
    let Ok(Ok(Some(hello))) = hello.await else {
        return;
    };
    let name = match wire::short_name(&hello.client) {
        name if name.is_empty() => "An AI app".into(),
        name => name,
    };
    let greeting = if hello.v != wire::VERSION {
        Greeting::Outdated
    } else if !*hall.open.borrow() {
        Greeting::SwitchedOff
    } else {
        Greeting::Welcome
    };
    if greeting == Greeting::SwitchedOff {
        hall.tell(News::TurnedAway { name: name.clone() });
    }
    let greeted = wire::say(&mut to, &greeting).await;
    if greeted.is_err() || greeting != Greeting::Welcome {
        // Closing a pipe throws away what has not been read yet, so let the visitor hang up first.
        let _ = time::timeout(
            Duration::from_secs(2),
            wire::hear::<Request>(&mut from, wire::LONGEST_REQUEST),
        )
        .await;
        return;
    }
    let visitor = hall.visitors.fetch_add(1, Ordering::Relaxed);
    hall.tell(News::Came {
        visitor,
        name: name.clone(),
    });
    let mut open = hall.open.clone();
    let serving = async {
        while let Ok(Some(request)) = wire::hear::<Request>(&mut from, wire::LONGEST_REQUEST).await
        {
            // It may have been switched off while the one before was carried out, or a moment ago.
            if !*hall.open.borrow() {
                break;
            }
            let id = request.id;
            let answer = carry_out(&hall, &name, request).await;
            if wire::say(&mut to, &Numbered { id, answer }).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = open.wait_for(|open| !*open) => {}
        () = serving => {}
    }
    hall.tell(News::Left { visitor });
}

async fn carry_out(hall: &Hall, client: &str, request: Request) -> Answer {
    let (handler, client) = (hall.handler.clone(), client.to_owned());
    task::spawn_blocking(move || handler(&client, request))
        .await
        .unwrap_or_else(|_| {
            Answer::problem("Something went wrong inside Roadie. Nothing was changed.")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::wake::WakeThread;
    use serde_json::json;
    use std::{sync::OnceLock, time::Instant};

    struct Setup {
        host: AgentHost,
        name: String,
        _wake: WakeThread,
    }

    impl Setup {
        fn new(test: &str, open: bool) -> Self {
            Self::with(
                test,
                open,
                Arc::new(|client, request| {
                    Answer::text(format!(
                        "{client} called {} with {}",
                        request.tool, request.args
                    ))
                }),
            )
        }

        fn with(test: &str, open: bool, handler: Handler) -> Self {
            let group = format!("roadie-test-{test}-{}", std::process::id());
            let wake = WakeThread::start(|| {});
            let setup = Self {
                host: AgentHost::start(&group, open, handler, wake.waker()),
                name: pipe::name(&group).unwrap(),
                _wake: wake,
            };
            assert_eq!(setup.news(), News::Listening);
            setup
        }

        fn news(&self) -> News {
            let start = Instant::now();
            loop {
                if let Some(news) = self.host.next_news() {
                    return news;
                }
                assert!(start.elapsed() < Duration::from_secs(10), "no news");
                thread::sleep(Duration::from_millis(5));
            }
        }

        async fn visit(&self, v: u32) -> (BufReader<pipe::Line>, Greeting) {
            let mut pipe = BufReader::new(pipe::connect(&self.name).unwrap());
            let hello = Hello {
                v,
                client: "Claude".into(),
            };
            wire::say(&mut pipe, &hello).await.unwrap();
            let greeting = wire::hear(&mut pipe, 100).await.unwrap().unwrap();
            (pipe, greeting)
        }
    }

    fn run<T>(work: impl std::future::Future<Output = T>) -> T {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        runtime.unwrap().block_on(work)
    }

    async fn call(pipe: &mut BufReader<pipe::Line>, id: u64) -> io::Result<Option<Numbered>> {
        wire::say(pipe, &request(id)).await?;
        hear(pipe).await
    }

    fn request(id: u64) -> Request {
        Request {
            id,
            tool: "listen".into(),
            args: json!({}),
        }
    }

    async fn hear(pipe: &mut BufReader<pipe::Line>) -> io::Result<Option<Numbered>> {
        wire::hear(pipe, wire::LONGEST_ANSWER).await
    }

    #[test]
    fn visitors_are_served_side_by_side_and_noticed() {
        let setup = Setup::new("serve", true);
        run(async {
            let (mut one, greeting) = setup.visit(wire::VERSION).await;
            assert_eq!(greeting, Greeting::Welcome);
            let (mut two, _) = setup.visit(wire::VERSION).await;
            for id in 7..11 {
                let pipe = if id % 2 == 0 { &mut one } else { &mut two };
                let got = call(pipe, id).await.unwrap().unwrap();
                assert_eq!(got.id, id);
                assert_eq!(got.answer.text, "Claude called listen with {}");
            }
        });
        let came = |visitor| News::Came {
            visitor,
            name: "Claude".into(),
        };
        assert_eq!([setup.news(), setup.news()], [came(0), came(1)]);
        assert!(matches!(setup.news(), News::Left { .. }));
        assert!(matches!(setup.news(), News::Left { .. }));
    }

    #[test]
    fn a_link_that_is_off_says_so_and_switching_off_hangs_up() {
        let setup = Setup::new("off", false);
        run(async {
            let (_, greeting) = setup.visit(wire::VERSION).await;
            assert_eq!(greeting, Greeting::SwitchedOff);
            assert_eq!(
                setup.news(),
                News::TurnedAway {
                    name: "Claude".into()
                }
            );
            setup.host.set_open(true);
            let (_, greeting) = setup.visit(wire::VERSION + 1).await;
            assert_eq!(greeting, Greeting::Outdated);
            let (mut pipe, greeting) = setup.visit(wire::VERSION).await;
            assert_eq!(greeting, Greeting::Welcome);
            assert!(call(&mut pipe, 1).await.unwrap().is_some());
            setup.host.set_open(false);
            assert!(!matches!(call(&mut pipe, 2).await, Ok(Some(_))));
        });
    }

    /// An AI app may ask for several things at once. What still waits when the player switches the link off is left
    /// undone. Many times, because both have to come in the same moment.
    #[test]
    fn nothing_more_is_carried_out_once_the_link_is_off() {
        let switch = Arc::new(OnceLock::<watch::Sender<bool>>::new());
        let calls = Arc::new(AtomicU64::new(0));
        let (off, count) = (switch.clone(), calls.clone());
        let setup = Setup::with(
            "late",
            true,
            Arc::new(move |_, _| {
                count.fetch_add(1, Ordering::Relaxed);
                off.get().unwrap().send_replace(false);
                Answer::text("Done")
            }),
        );
        switch.set(setup.host.open.clone()).unwrap();
        run(async {
            for round in 1..=50 {
                setup.host.set_open(true);
                let (mut pipe, _) = setup.visit(wire::VERSION).await;
                wire::say(&mut pipe, &request(1)).await.unwrap();
                // It may have hung up already.
                let _ = wire::say(&mut pipe, &request(2)).await;
                while let Ok(Some(_)) = hear(&mut pipe).await {}
                assert_eq!(calls.load(Ordering::Relaxed), round);
            }
        });
    }
}
