//! Start the desktop app, or one of its checks.
//!
//! ```text
//! roadie [song.roadie.json]
//! roadie --offline-check
//! roadie --signin-bridge [--port <port>]
//! roadie --set-key <claude|openai|gemini|openrouter> [--verify]
//! roadie --check-setup
//! roadie --connect-mcp [all|claude-desktop|antigravity|cursor|vscode]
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
    SetKey { provider: String, verify: bool },
    CheckSetup,
    ConnectMcp { target: String },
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
            "--check-setup" => return Command::CheckSetup,
            "--set-key" => {
                let Some(provider) = args.next() else {
                    return Command::Help(
                        "--set-key needs a provider (claude, openai, gemini, or openrouter)".into(),
                    );
                };
                let mut verify = false;
                if let Some(flag) = args.next() {
                    if flag == "--verify" {
                        verify = true;
                    } else {
                        return Command::Help(format!("unknown option {flag}"));
                    }
                }
                return Command::SetKey { provider, verify };
            }
            "--connect-mcp" => {
                let target = args
                    .next_if(|a| !a.starts_with("--"))
                    .unwrap_or_else(|| "all".into());
                return Command::ConnectMcp { target };
            }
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
        Command::SetKey { provider, verify } => {
            attach_console();
            run_set_key(&provider, verify)
        }
        Command::CheckSetup => {
            attach_console();
            run_check_setup()
        }
        Command::ConnectMcp { target } => {
            attach_console();
            run_connect_mcp(&target)
        }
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
            eprintln!("{problem}\n\nroadie [song] | --offline-check | --signin-bridge [--port <port>] | --set-key <provider> [--verify] | --check-setup | --connect-mcp [all|app] | --smoke <seconds> [--shot <file.png>] | --shot <file.png> --view <name>");
            ExitCode::from(2)
        }
    }
}

/// Read an API key strictly from stdin, save it into the OS keychain, and optionally verify live auth.
fn run_set_key(raw_provider: &str, verify: bool) -> ExitCode {
    use rh_ai::{Provider, Service};
    use roadie::host::{
        keys::{Key, KeyRing},
        llm::{self, key_name, Line},
        system::KEEPS_KEYS,
    };
    use std::io::Read;
    let provider = match raw_provider.trim().to_ascii_lowercase().as_str() {
        "claude" | "anthropic" => Provider::Claude,
        "openai" | "gpt" => Provider::OpenAi,
        "gemini" | "google" => Provider::Gemini,
        "openrouter" => Provider::OpenRouter,
        _ => {
            println!(
                "{}",
                serde_json::json!({ "ok": false, "error": "Unknown provider. Use claude, openai, gemini, or openrouter." })
            );
            return ExitCode::from(2);
        }
    };
    let mut raw = String::new();
    if std::io::stdin().read_to_string(&mut raw).is_err() {
        println!(
            "{}",
            serde_json::json!({ "ok": false, "error": "Could not read key from stdin." })
        );
        return ExitCode::FAILURE;
    }
    let key = match Key::from_pasted(&raw) {
        Ok(key) => key,
        Err(err) => {
            println!(
                "{}",
                serde_json::json!({ "ok": false, "provider": raw_provider, "error": err })
            );
            return ExitCode::FAILURE;
        }
    };
    drop(raw);
    let ring = KeyRing::standard();
    let name = key_name(provider);
    if let Err(err) = ring.save(name, &key) {
        println!(
            "{}",
            serde_json::json!({ "ok": false, "provider": raw_provider, "error": err })
        );
        return ExitCode::FAILURE;
    }
    let (verified, say) = if verify {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(err) => {
                println!(
                    "{}",
                    serde_json::json!({ "ok": false, "provider": raw_provider, "stored": true, "error": err.to_string() })
                );
                return ExitCode::FAILURE;
            }
        };
        let line = Line {
            service: Service::of(provider),
            keys: ring,
            sign_in: false,
        };
        match rt.block_on(llm::test_line(&line)) {
            Ok(msg) => (Some(true), msg),
            Err(prob) => (Some(false), prob.say),
        }
    } else {
        (None, format!("Saved {name} key in {KEEPS_KEYS}."))
    };
    let ok = verified.unwrap_or(true);
    println!(
        "{}",
        serde_json::json!({
            "ok": ok,
            "provider": raw_provider,
            "stored": true,
            "store": KEEPS_KEYS,
            "verified": verified,
            "say": say,
        })
    );
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Report secret-free setup status across OS keychain entries, subscription CLIs, MCP configs, and local bridge.
fn run_check_setup() -> ExitCode {
    use rh_ai::Provider;
    use roadie::{
        files::Places,
        host::{keys::KeyRing, llm::key_name, signin, signin_server, system::KEEPS_KEYS},
    };
    let places = Places::standard();
    let ring = KeyRing::standard();
    let keychain: serde_json::Map<String, serde_json::Value> = [
        ("claude", Provider::Claude),
        ("openai", Provider::OpenAi),
        ("gemini", Provider::Gemini),
        ("openrouter", Provider::OpenRouter),
    ]
    .into_iter()
    .map(|(slug, provider)| {
        (
            slug.to_owned(),
            serde_json::json!(ring.has(key_name(provider))),
        )
    })
    .collect();
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Could not start async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let subscriptions: Vec<serde_json::Value> = rt
        .block_on(signin::check_all_statuses(Some(&places.tools), None))
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "provider": s.provider.id(),
                "installed": s.installed,
                "signedIn": s.signed_in,
                "defaultModel": s.default_model,
            })
        })
        .collect();
    let bridge_listening = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], signin_server::DEFAULT_PORT)),
        std::time::Duration::from_millis(200),
    )
    .is_ok();
    let mcp_path = places.link.join(if cfg!(windows) {
        "roadie-mcp.exe"
    } else {
        "roadie-mcp"
    });
    println!(
        "{}",
        serde_json::json!({
            "store": KEEPS_KEYS,
            "keychain": keychain,
            "subscriptions": subscriptions,
            "mcpBinaryPresent": mcp_path.is_file(),
            "bridgeListening": bridge_listening,
            "bridgePort": signin_server::DEFAULT_PORT,
        })
    );
    ExitCode::SUCCESS
}

/// Install the sibling `roadie-mcp` binary and atomically merge `mcpServers.roadie` into desktop AI app configs.
fn run_connect_mcp(target: &str) -> ExitCode {
    use roadie::{files::Places, studio::agents};
    let places = Places::standard();
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({ "ok": false, "error": e.to_string() })
            );
            return ExitCode::FAILURE;
        }
    };
    let sibling = exe.with_file_name(if cfg!(windows) {
        "roadie-mcp.exe"
    } else {
        "roadie-mcp"
    });
    let setups = match agents::install_and_list_setups(&places, Some(&sibling), &exe) {
        Ok(list) => list,
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({ "ok": false, "error": e.to_string() })
            );
            return ExitCode::FAILURE;
        }
    };
    let wanted = target.trim().to_ascii_lowercase();
    let mut results = Vec::new();
    for setup in setups {
        let Some(file) = setup.file else {
            continue;
        };
        let slug = setup.app.to_ascii_lowercase().replace(' ', "-");
        if wanted != "all" && wanted != slug {
            continue;
        }
        if wanted == "all" && !file.parent().is_some_and(std::path::Path::is_dir) {
            results.push(serde_json::json!({ "app": setup.app, "skipped": true, "reason": "config folder not found" }));
            continue;
        }
        match agents::connect_mcp_json(&file, &setup.copy) {
            Ok(msg) => results
                .push(serde_json::json!({ "app": setup.app, "connected": true, "message": msg })),
            Err(err) => results
                .push(serde_json::json!({ "app": setup.app, "connected": false, "error": err })),
        }
    }
    println!("{}", serde_json::json!({ "ok": true, "results": results }));
    ExitCode::SUCCESS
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
            parsed("--set-key claude --verify"),
            Command::SetKey { ref provider, verify: true } if provider == "claude"
        ));
        assert!(matches!(
            parsed("--set-key openai"),
            Command::SetKey { ref provider, verify: false } if provider == "openai"
        ));
        assert!(matches!(parsed("--check-setup"), Command::CheckSetup));
        assert!(matches!(
            parsed("--connect-mcp"),
            Command::ConnectMcp { ref target } if target == "all"
        ));
        assert!(matches!(
            parsed("--connect-mcp antigravity"),
            Command::ConnectMcp { ref target } if target == "antigravity"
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
