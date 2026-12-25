//! The link between AI apps and Roadie.
//!
//! Claude, Antigravity and others start this program and speak the Model Context Protocol with it: one JSON
//! message per line in, one per line out. It passes tool calls to the running Roadie through a named
//! pipe or a socket, and starts the app when it is not running. It never touches sounds or files itself.
//!
//! Which tools exist is answered from here, so opening an AI app does not open Roadie. Only messages of
//! the protocol go to the standard output; anything else goes to the error output.
//!
//! For tests, `ROADIE_LINK` names another line and `ROADIE_APP` another program to start; when that
//! is empty, nothing is started.

use roadie::host::{
    agent::{
        self, pipe,
        rpc::{Call, Reaction, Rpc},
        wire::{self, Answer, Greeting, Hello, Numbered, Request},
    },
    system,
};
use serde_json::Value;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::{
    env, fs, io,
    io::{BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};
use tokio::{
    io::BufReader,
    sync::{mpsc, oneshot, watch},
    task::JoinSet,
    time,
};

/// How long the app may take to start.
const START_TIME: Duration = Duration::from_secs(25);
/// How long a tool call may take. The longest ones measure two sounds.
const CALL_TIME: Duration = Duration::from_secs(50);
/// How often to look whether the app has been opened, so that it can show who is connected.
const LOOK_AGAIN: Duration = Duration::from_secs(3);
/// AI apps end this program about 300 ms after they close its input.
const FAREWELL: Duration = Duration::from_millis(250);

const NOT_THERE: &str =
    "Roadie is not open and could not be started. Ask the user to open it, then try \
    again.";
const OUTDATED: &str =
    "Roadie has been updated since this app was opened. Ask the user to close and \
    reopen this app, then try again.";
const CLOSED: &str = "Roadie was closed before it answered. Ask the user to open it again.";
const TOO_MUCH: &str =
    "That is too much for one call, so nothing was changed. Send it in smaller parts.";
const TOO_SLOW: &str =
    "Roadie did not answer in time. It may still be working. Check with get_studio \
    before trying again.";

fn switched_off() -> String {
    format!(
        "Roadie is open, but its link to AI apps is switched off. Ask the user to switch it on: in  \
         Roadie, open \"{}\" and turn on \"{}\". Then try again.",
        agent::PAGE,
        agent::SWITCH
    )
}

fn main() -> ExitCode {
    if let Err(danger) = system::trust_only_the_system() {
        eprintln!("{danger}");
        return ExitCode::FAILURE;
    }
    if io::stdin().is_terminal() {
        // Somebody has tapped its icon.
        eprintln!(
            "This program is for AI apps such as Claude and Antigravity, which start it by themselves.\n\
             How to connect them is shown in Roadie, under \"{}\".\n\nPress Enter to close this window.",
            agent::PAGE
        );
        let _ = io::stdin().lock().read_until(b'\n', &mut Vec::new());
        return ExitCode::SUCCESS;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let served = runtime.and_then(|runtime| {
        let served = runtime.block_on(serve());
        runtime.shutdown_background();
        served
    });
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("roadie-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> io::Result<()> {
    let mut lines = lines_from_input();
    let mut rpc = Rpc::new();
    let (introduce, client) = watch::channel(None);
    let (errands, inbox) = mpsc::channel(32);
    tokio::spawn(keep_link(link_name()?, client, inbox));
    let mut calls = JoinSet::new();
    loop {
        tokio::select! {
            line = lines.recv() => {
                let Some(line) = line else { break };
                let reaction = rpc.hear(&line);
                let known = rpc.client();
                introduce.send_if_modified(|name: &mut Option<String>| {
                    let new = known.is_some() && name.as_deref() != known;
                    if new {
                        *name = known.map(str::to_owned);
                    }
                    new
                });
                match reaction {
                    Reaction::Nothing => {}
                    Reaction::Say(message) => say(&message)?,
                    Reaction::Run(call) => {
                        calls.spawn(run(call, errands.clone()));
                    }
                    // The answer still comes. The protocol lets an app ignore it.
                    Reaction::Forget(_) => {}
                }
            }
            Some(Ok(message)) = calls.join_next() => say(&message)?,
        }
    }
    let last_words = async {
        while let Some(Ok(message)) = calls.join_next().await {
            say(&message)?;
        }
        io::Result::Ok(())
    };
    time::timeout(FAREWELL, last_words).await.unwrap_or(Ok(()))
}

/// Reading the standard input blocks, so it has a thread of its own. The channel closes with the input.
fn lines_from_input() -> mpsc::Receiver<String> {
    let (out, lines) = mpsc::channel(32);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        let mut line = Vec::new();
        while input.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            // Damaged text is answered as a damaged message rather than ending the conversation.
            let text = String::from_utf8_lossy(&line).into_owned();
            line.clear();
            if out.blocking_send(text).is_err() {
                return;
            }
        }
    });
    lines
}

fn say(message: &Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{message}")?;
    out.flush()
}

async fn run(call: Call, errands: mpsc::Sender<Errand>) -> Value {
    // The app hangs up on whoever sends more than it reads.
    if call.args.to_string().len() > wire::LONGEST_REQUEST - 1_000 {
        return call.answered(&Answer::problem(TOO_MUCH));
    }
    let (reply, answer) = oneshot::channel();
    let errand = Errand {
        tool: call.tool.clone(),
        args: call.args.clone(),
        reply,
    };
    let answer = match errands.send(errand).await {
        Ok(()) => answer.await.unwrap_or_else(|_| Answer::problem(CLOSED)),
        Err(_) => Answer::problem(CLOSED),
    };
    call.answered(&answer)
}

// ---------------------------------------------------------------- the link to the app

/// A tool call on its way to the app.
struct Errand {
    tool: String,
    args: Value,
    reply: oneshot::Sender<Answer>,
}

struct Link {
    pipe: BufReader<pipe::Line>,
    last_id: u64,
}

/// Why there is no link.
enum NoLink {
    NobodyThere,
    SwitchedOff,
    Outdated,
}

fn link_name() -> io::Result<String> {
    pipe::name(&env::var("ROADIE_LINK").unwrap_or_else(|_| "roadie".into()))
}

/// Holds the connection to the app: opens it as soon as the app is there and carries tool calls one after
/// the other.
async fn keep_link(
    name: String,
    mut client: watch::Receiver<Option<String>>,
    mut errands: mpsc::Receiver<Errand>,
) {
    let mut link: Option<Link> = None;
    loop {
        let errand = tokio::select! {
            errand = errands.recv() => match errand {
                Some(errand) => Some(errand),
                None => return,
            },
            // Also notices when the app hangs up.
            () = quiet(&mut link) => None,
        };
        let who = client.borrow_and_update().clone();
        if link.is_none() && (errand.is_some() || who.is_some()) {
            let who = who.as_deref().unwrap_or("An AI app");
            let found = match &errand {
                Some(_) => connect_or_start(&name, who).await,
                None => connect(&name, who).await,
            };
            match (found, errand) {
                (Ok(found), None) => link = Some(found),
                (Ok(mut found), Some(errand)) => link = found.carry(errand).await.then_some(found),
                (Err(_), None) => {}
                (Err(why), Some(errand)) => {
                    let _ = errand.reply.send(Answer::problem(match why {
                        NoLink::NobodyThere => NOT_THERE.into(),
                        NoLink::SwitchedOff => switched_off(),
                        NoLink::Outdated => OUTDATED.into(),
                    }));
                }
            }
        } else if let (Some(open), Some(errand)) = (&mut link, errand) {
            if !open.carry(errand).await {
                link = None;
            }
        }
    }
}

/// Returns when it is time to look for the app again, or when it has hung up.
async fn quiet(link: &mut Option<Link>) {
    match link {
        None => time::sleep(LOOK_AGAIN).await,
        Some(open) => {
            // The app never speaks unasked, so anything that arrives here is the end of the connection.
            let _ = wire::hear::<Value>(&mut open.pipe, wire::LONGEST_ANSWER).await;
            *link = None;
        }
    }
}

async fn connect(name: &str, client: &str) -> Result<Link, NoLink> {
    let pipe = pipe::connect(name).map_err(|_| NoLink::NobodyThere)?;
    let mut pipe = BufReader::new(pipe);
    let hello = Hello {
        v: wire::VERSION,
        client: client.into(),
    };
    let greeting = async {
        wire::say(&mut pipe, &hello).await?;
        wire::hear::<Greeting>(&mut pipe, 1_000).await
    };
    match time::timeout(Duration::from_secs(5), greeting).await {
        Ok(Ok(Some(Greeting::Welcome))) => Ok(Link { pipe, last_id: 0 }),
        Ok(Ok(Some(Greeting::SwitchedOff))) => Err(NoLink::SwitchedOff),
        Ok(Ok(Some(Greeting::Outdated))) => Err(NoLink::Outdated),
        _ => Err(NoLink::NobodyThere),
    }
}

async fn connect_or_start(name: &str, client: &str) -> Result<Link, NoLink> {
    let start = Instant::now();
    let mut started = false;
    loop {
        match connect(name, client).await {
            Err(NoLink::NobodyThere) if !started => {
                started = true;
                start_app().map_err(|e| {
                    eprintln!("roadie-mcp: could not start Roadie: {e}");
                    NoLink::NobodyThere
                })?;
            }
            Err(NoLink::NobodyThere) if start.elapsed() < START_TIME => {
                time::sleep(Duration::from_millis(150)).await;
            }
            found => return found,
        }
    }
}

/// Where the app is: beside this program, or where the note beside this program says.
fn find_app() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("ROADIE_APP") {
        return Ok(path.into());
    }
    let here = env::current_exe()?;
    let beside = here.with_file_name(format!("roadie{}", env::consts::EXE_SUFFIX));
    if beside.is_file() {
        return Ok(beside);
    }
    let note = fs::read_to_string(here.with_file_name(agent::APP_NOTE))?;
    Ok(note.trim().into())
}

/// Start the app.
///
/// AI apps end every program they have started, and all that those have started, when they close. So somebody
/// else is asked to start the app, as if its icon had been tapped, and it stays open.
fn start_app() -> io::Result<()> {
    let app = find_app()?;
    if !app.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            app.display().to_string(),
        ));
    }
    open_like_the_user(&app)
}

#[cfg(windows)]
fn open_like_the_user(app: &Path) -> io::Result<()> {
    system::open(app)
}

/// macOS opens what is in an app's folder by the folder. Anything else is started by a shell that ends at once,
/// so that it belongs to nobody.
#[cfg(unix)]
fn open_like_the_user(app: &Path) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    let is_app = |folder: &&Path| folder.extension().is_some_and(|e| e == "app");
    if let Some(folder) = app
        .ancestors()
        .find(is_app)
        .filter(|_| cfg!(target_os = "macos"))
    {
        return Command::new("/usr/bin/open").arg(folder).spawn().map(drop);
    }
    // The path is handed over beside the text, so nothing in it has a meaning for the shell.
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", "\"$0\" </dev/null >/dev/null 2>&1 &"])
        .arg(app);
    shell.stdin(Stdio::null()).stdout(Stdio::null());
    shell.process_group(0).status().map(drop)
}

impl Link {
    /// Have the app run a tool. False when the connection is of no more use.
    async fn carry(&mut self, errand: Errand) -> bool {
        self.last_id += 1;
        let request = Request {
            id: self.last_id,
            tool: errand.tool,
            args: errand.args,
        };
        let exchange = async {
            wire::say(&mut self.pipe, &request).await?;
            wire::hear::<Numbered>(&mut self.pipe, wire::LONGEST_ANSWER).await
        };
        let (answer, usable) = match time::timeout(CALL_TIME, exchange).await {
            Ok(Ok(Some(got))) if got.id == request.id => (got.answer, true),
            // A late answer would be taken for the next one, so start afresh.
            Err(_) => (Answer::problem(TOO_SLOW), false),
            Ok(_) => (Answer::problem(CLOSED), false),
        };
        let _ = errand.reply.send(answer);
        usable
    }
}
