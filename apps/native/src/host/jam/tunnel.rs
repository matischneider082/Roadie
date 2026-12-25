//! Runs `cloudflared`, which connects this computer to Cloudflare and gets an address that leads here.
//!
//! The address is new every time the program starts, and lasts as long as it runs. When it ends, or has lost
//! its place at Cloudflare for good (a laptop that slept for an hour), it is started again.
//!
//! It is shown to nobody before it works for others as well, see [`super::reach`].

use super::{
    job,
    reach::{self, Found},
    Trouble,
};
use std::{
    future::{pending, Future},
    path::{Path, PathBuf},
    pin::Pin,
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader},
    process::Command,
    time::{self, Instant},
};

const ENDING: &str = ".trycloudflare.com";
/// Longer lines are cut in two; none of those that matter are.
const LONGEST_LINE: u64 = 8 * 1024;
/// When the question whether an address works does not get through so often in a row, it never will from here.
const UNANSWERED: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// For Cloudflare to give out an address.
    pub address: Duration,
    /// For the connection to stand after that. It nearly always does by then, so carry on regardless.
    pub settling: Duration,
    /// Before anybody asks for the new address, ourselves included. Asked too early, Cloudflare says no for up
    /// to another minute.
    pub spreading: Duration,
    /// Between asking whether it works by now.
    pub asking: Duration,
    /// For it to work. If the connection stands, guests may get through later, so carry on regardless.
    pub working: Duration,
    /// Before the second try; doubles each time.
    pub pause: Duration,
    /// Tries without an address that worked before giving up.
    pub tries: u32,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            address: Duration::from_secs(45),
            settling: Duration::from_secs(8),
            spreading: Duration::from_secs(15),
            asking: Duration::from_secs(4),
            working: Duration::from_secs(90),
            pause: Duration::from_secs(1),
            tries: 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TunnelNews {
    /// `https://some-words.trycloudflare.com` will lead here. Answer to that name, but show it to nobody yet.
    Given(String),
    /// It works.
    Address(String),
    /// The address is gone; a new one is on its way.
    Lost,
}

/// What to run, and for which port of this computer.
pub struct Tunnel {
    pub program: PathBuf,
    /// An empty folder it takes for the player's own, so that it neither uses nor changes a set-up they may
    /// have for `cloudflared`.
    pub home: PathBuf,
    pub port: u16,
    pub patience: Patience,
    /// Whether an address works for others.
    pub works: fn(String) -> reach::Answer,
}

/// Why the program is not running any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// It could not even be started.
    NoStart,
    NoConnection,
    /// Cloudflare gives out a limited number of addresses.
    TooMany,
    /// By itself, without a reason we know.
    Ended,
}

impl Tunnel {
    /// Keep an address open for as long as this runs. Returns only after giving up. Dropping it ends the
    /// program.
    pub async fn keep_up(&self, mut tell: impl FnMut(TunnelNews)) -> End {
        let mut failures = 0;
        let mut pause = self.patience.pause;
        loop {
            let (mut given, mut worked) = (false, false);
            let end = self
                .run(|news| {
                    given = true;
                    worked |= matches!(news, TunnelNews::Address(_));
                    tell(news);
                })
                .await;
            if given {
                tell(TunnelNews::Lost);
            }
            if worked {
                (failures, pause) = (0, self.patience.pause);
            } else {
                failures += 1;
            }
            // Asking again at once would only make Cloudflare refuse for longer, and a network that lets no tunnel
            // through has taken a minute and a half to say so.
            let hopeless = matches!(end, End::NoStart | End::TooMany)
                || (given && !worked && end == End::NoConnection);
            if failures >= self.patience.tries || hopeless {
                return end;
            }
            time::sleep(pause).await;
            pause *= 2;
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args(["tunnel", "--url"])
            .arg(format!("http://127.0.0.1:{}", self.port))
            .arg("--no-autoupdate")
            .current_dir(&self.home)
            .env_clear()
            .env("USERPROFILE", &self.home)
            .env("HOME", &self.home)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // What a Windows program needs to run, and the way out of a company's network.
        const KEPT: [&str; 13] = [
            "SystemRoot",
            "SystemDrive",
            "windir",
            "ComSpec",
            "TEMP",
            "TMP",
            "PATH",
            "HTTPS_PROXY",
            "HTTP_PROXY",
            "NO_PROXY",
            "https_proxy",
            "http_proxy",
            "no_proxy",
        ];
        for name in KEPT {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
    }

    /// Run the program once, until it ends or is of no use any more.
    async fn run(&self, mut tell: impl FnMut(TunnelNews)) -> End {
        let _ = std::fs::create_dir_all(&self.home);
        // Leaving this function by any way ends the program.
        let Ok((mut child, _job)) = job::start(&mut self.command()) else {
            return End::NoStart;
        };
        let Some(output) = child.stderr.take() else {
            return End::NoStart;
        };
        let mut lines = Lines::new(output);
        let mut address: Option<String> = None;
        let mut why = End::Ended;
        let mut by = Some(Instant::now() + self.patience.address);
        // Whether Cloudflare has ever confirmed a connection.
        let mut standing = false;
        let mut working: Pin<Box<dyn Future<Output = (String, bool)> + Send>> = Box::pin(pending());
        loop {
            let line = tokio::select! {
                line = lines.next() => line,
                () = until(by) => match address.take() {
                    Some(address) => {
                        tell(TunnelNews::Given(address.clone()));
                        working = Box::pin(self.until_it_works(address));
                        by = None;
                        continue;
                    }
                    None => return End::NoConnection,
                },
                (address, works) = &mut working => {
                    if !works && !standing {
                        return End::NoConnection;
                    }
                    tell(TunnelNews::Address(address));
                    working = Box::pin(pending());
                    continue;
                }
            };
            let Some(line) = line else {
                let _ = time::timeout(Duration::from_secs(2), child.wait()).await;
                return why;
            };
            if line.contains("Tunnel not found") {
                return End::Ended;
            }
            why = reason(&line).unwrap_or(why);
            // Known addresses are only told once, whatever the program repeats.
            if by.is_some() && address.is_none() {
                if let Some(found) = address_in(&line) {
                    address = Some(found);
                    by = Some(Instant::now() + self.patience.settling);
                }
            }
            if line.contains("Registered tunnel connection") {
                standing = true;
                // There are several connections, and one is enough.
                if address.is_some() {
                    by = Some(Instant::now());
                }
            }
        }
    }

    /// Returns the address and true when others can use it, or false when that has not come true for a long time or
    /// cannot be found out.
    fn until_it_works(&self, address: String) -> impl Future<Output = (String, bool)> + Send {
        let (works, patience) = (self.works, self.patience);
        async move {
            let asking = async {
                time::sleep(patience.spreading).await;
                let mut unanswered = 0;
                loop {
                    match works(address.clone()).await {
                        Found::Works => return true,
                        Found::NotYet => unanswered = 0,
                        Found::CannotAsk => unanswered += 1,
                    }
                    if unanswered == UNANSWERED {
                        return false;
                    }
                    time::sleep(patience.asking).await;
                }
            };
            let works = time::timeout(patience.working, asking).await;
            (address, works.unwrap_or(false))
        }
    }
}

async fn until(by: Option<Instant>) {
    match by {
        Some(by) => time::sleep_until(by).await,
        None => std::future::pending().await,
    }
}

/// The program's output, line by line, with a limit on how long one may be.
struct Lines<R> {
    from: BufReader<R>,
    line: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    fn new(from: R) -> Self {
        Self {
            from: BufReader::new(from),
            line: vec![],
        }
    }

    /// Safe to be interrupted: what has been read of a line is kept for the next call.
    async fn next(&mut self) -> Option<String> {
        let room = LONGEST_LINE.saturating_sub(self.line.len() as u64);
        let mut limited = (&mut self.from).take(room);
        let read = limited.read_until(b'\n', &mut self.line).await;
        if self.line.is_empty() || read.is_err() {
            return None;
        }
        let line = String::from_utf8_lossy(&self.line).into_owned();
        self.line.clear();
        Some(line)
    }
}

/// The address Cloudflare has given out, if this line of the program's output names it.
fn address_in(line: &str) -> Option<String> {
    let (_, rest) = line.split_once("https://")?;
    let end =
        rest.find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || "-.".contains(c)));
    let name = &rest[..end.unwrap_or(rest.len())];
    let label = name.strip_suffix(ENDING)?;
    // Where addresses are given out, named in error messages.
    let plain = !label.is_empty() && label.len() <= 63 && !label.contains('.') && label != "api";
    plain.then(|| format!("https://{name}"))
}

fn reason(line: &str) -> Option<End> {
    const NO_CONNECTION: [&str; 5] = [
        "no such host",
        "dial tcp",
        "i/o timeout",
        "network is unreachable",
        "TLS handshake",
    ];
    const TOO_MANY: [&str; 3] = ["429 Too Many Requests", "status 429", "error code: 1015"];
    if TOO_MANY.iter().any(|sign| line.contains(sign)) {
        return Some(End::TooMany);
    }
    let lost = NO_CONNECTION.iter().any(|sign| line.contains(sign));
    lost.then_some(End::NoConnection)
}

/// What to tell the player.
pub fn explain(end: End) -> Trouble {
    match end {
        End::NoStart => Trouble::new(
            "Cloudflare's program could not be started.",
            "A virus scanner may have stopped it. Try again, or use the same Wi-Fi.",
        ),
        End::NoConnection => Trouble::new(
            "Cloudflare cannot be reached.",
            "Check the internet connection, then try again.",
        ),
        End::TooMany => Trouble::new(
            "Cloudflare has given out too many addresses to this network lately.",
            "Wait a few minutes, then try again.",
        ),
        End::Ended => Trouble::new(
            "Cloudflare's program stopped by itself.",
            "Try again. The Same Wi-Fi link works without it.",
        ),
    }
}

/// Where the program is told its home is.
pub fn home(tools: &Path) -> PathBuf {
    tools.join("cloudflared home")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_found_in_what_the_program_prints() {
        let line = "2026-12-24T01:02:03Z INF |  https://quiet-river-demo-words.trycloudflare.com                |";
        let found = address_in(line);
        assert_eq!(
            found.as_deref(),
            Some("https://quiet-river-demo-words.trycloudflare.com")
        );
        for other in [
            "INF Thank you for trying Cloudflare Tunnel. See https://developers.cloudflare.com/x",
            "ERR failed to request quick Tunnel: Post \"https://api.trycloudflare.com/tunnel\": EOF",
            "INF https://trycloudflare.com",
            "INF https://.trycloudflare.com",
            "INF https://a.trycloudflare.com.example.org/",
            "INF https://x.y.trycloudflare.com",
            "INF http://quiet.trycloudflare.com",
            "",
        ] {
            assert_eq!(address_in(other), None, "{other}");
        }
    }

    #[test]
    fn reasons_are_told_apart() {
        let dns = "ERR ... dial tcp: lookup api.trycloudflare.com: no such host";
        assert_eq!(reason(dns), Some(End::NoConnection));
        for many in [
            "status_code=\"429 Too Many Requests\"",
            "quick tunnel provisioning failed with status 429",
        ] {
            assert_eq!(reason(many), Some(End::TooMany), "{many}");
        }
        assert_eq!(reason("INF Starting metrics server"), None);
    }
}
