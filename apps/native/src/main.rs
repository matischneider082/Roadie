//! Start the desktop app, or one of its checks.
//!
//! ```text
//! roadie [song.roadie.json]
//! roadie --offline-check
//! roadie --signin-bridge [--port <port>]
//! roadie --smoke <seconds> [--shot <picture.png>]
//! roadie --shot <picture.png> --view mix --size 1180x720 --template busy
//! ```
//!
//! The words that say what to picture are explained in [`roadie::checks`].
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use roadie::host::system::{attach_console, trust_only_the_system};
use std::{path::PathBuf, process::ExitCode};

/// Flags that say what `--shot` pictures. Each has a value, and `checks` reads them by itself.
const PICTURE: [&str; 8] = [
    "--view",
    "--state",
    "--size",
    "--scale",
    "--template",
    "--show",
    "--hold",
    "--window",
];

enum Command {
    Open(Option<PathBuf>),
    OfflineCheck,
    SigninBridge { port: u16 },
    Smoke { seconds: f32, shot: Option<PathBuf> },
    Help(String),
}

fn parse(args: impl Iterator<Item = String>) -> Command {
    let mut args = args.peekable();
    let (mut song, mut smoke, mut shot) = (None, None, None);
    let mut picture = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--offline-check" => return Command::OfflineCheck,
            "--signin-bridge" => {
                let mut port = roadie::host::signin_server::DEFAULT_PORT;
                if let Some(next) = args.next() {
                    if next == "--port" {
                        match args.next().and_then(|p| p.parse::<u16>().ok()) {
                            Some(p) if p > 0 => port = p,
                            _ => {
                                return Command::Help("--port needs a port number (1-65535)".into())
                            }
                        }
                    } else {
                        return Command::Help(format!("unknown option {next}"));
                    }
                }
                return Command::SigninBridge { port };
            }
            "--smoke" => {
                let seconds = args
                    .next_if(|a| !a.starts_with("--"))
                    .map(|a| a.parse::<f32>());
                match seconds {
                    None => smoke = Some(3.0),
                    Some(Ok(s)) if s.is_finite() => smoke = Some(s),
                    Some(_) => return Command::Help("--smoke needs a number of seconds".into()),
                }
            }
            "--shot" => match args.next() {
                Some(path) => shot = Some(PathBuf::from(path)),
                None => return Command::Help("--shot needs a file name".into()),
            },
            flag if PICTURE.contains(&flag) => {
                picture = true;
                if args.next_if(|a| !a.starts_with("--")).is_none() {
                    return Command::Help(format!("{flag} needs a value"));
                }
            }
            flag if flag.starts_with('-') => {
                return Command::Help(format!("unknown option {flag}"))
            }
            path => song = Some(PathBuf::from(path)),
        }
    }
    match smoke {
        Some(seconds) => Command::Smoke { seconds, shot },
        None if picture && shot.is_some() => Command::Smoke { seconds: 1.0, shot },
        None if picture || shot.is_some() => {
            Command::Help("--shot goes with --smoke, or with --view and the like".into())
        }
        None => Command::Open(song),
    }
}

fn main() -> ExitCode {
    if let Err(danger) = trust_only_the_system() {
        attach_console();
        eprintln!("{danger}");
        tell(&danger);
        return ExitCode::FAILURE;
    }
    match parse(std::env::args().skip(1)) {
        Command::Open(song) => match roadie::app::run(song) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                tell(&format!("Roadie could not open its window.\n\n{e}\n\nUpdating the graphics driver usually helps."));
                ExitCode::FAILURE
            }
        },
        Command::OfflineCheck => finish(roadie::checks::offline_check),
        Command::SigninBridge { port } => {
            attach_console();
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!("Could not start async runtime: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match runtime.block_on(roadie::host::signin_server::run_standalone(port)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Smoke { seconds, shot } => finish(|| roadie::checks::smoke(seconds, shot)),
        Command::Help(problem) => {
            attach_console();
            eprintln!("{problem}\n\nroadie [song] | --offline-check | --signin-bridge [--port <port>] | --smoke <seconds> [--shot <file.png>] | --shot <file.png> --view <name>");
            ExitCode::from(2)
        }
    }
}

fn finish(check: impl FnOnce() -> (serde_json::Value, bool)) -> ExitCode {
    attach_console();
    let (report, ok) = check();
    println!("{report}");
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Without a window of our own, a message box is all there is.
fn tell(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Roadie")
        .set_description(message)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Command {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn the_command_line_is_understood() {
        assert!(matches!(parsed(""), Command::Open(None)));
        assert!(matches!(parsed("a.roadie.json"), Command::Open(Some(_))));
        assert!(matches!(parsed("--offline-check"), Command::OfflineCheck));
        assert!(matches!(
            parsed("--signin-bridge"),
            Command::SigninBridge { port: 47621 }
        ));
        assert!(matches!(
            parsed("--signin-bridge --port 48000"),
            Command::SigninBridge { port: 48000 }
        ));
        assert!(matches!(
            parsed("--signin-bridge --port 0"),
            Command::Help(_)
        ));
        assert!(matches!(
            parsed("--smoke 3"),
            Command::Smoke {
                seconds: 3.0,
                shot: None
            }
        ));
        assert!(matches!(
            parsed("--smoke --shot a.png"),
            Command::Smoke {
                seconds: 3.0,
                shot: Some(_)
            }
        ));
        assert!(matches!(
            parsed("--shot a.png --view mix --size 1180x720"),
            Command::Smoke {
                seconds: 1.0,
                shot: Some(_)
            }
        ));
        for wrong in [
            "--smoke soon",
            "--shot",
            "--shot a.png",
            "--loud",
            "--view mix",
            "--shot a.png --view",
        ] {
            assert!(matches!(parsed(wrong), Command::Help(_)), "{wrong}");
        }
    }
}
