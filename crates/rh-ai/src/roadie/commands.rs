//! A deliberately small command language. Match the entire request before touching the song.
//! Everything else, including questions about the same controls, goes to the guide.
use super::{guide, Step};
use rh_model::{Action, Category, SessionView, Track, MACRO_NAMES, MAX_TRACKS};
use rh_session::Session;

const HELP: &str = "Ask about Capture, looping or MIDI. To change the song, try “Play blues backing at 96 bpm”, “Click on”, “Volume 65”, “Pan left 20”, “More space” or “Mute drums”. Use Stop to end playback.";
type Plan = Result<Vec<Step>, String>;

pub(super) fn plan(session: &Session, input: &str) -> Plan {
    let s = input.trim().trim_end_matches(['.', '!']).to_lowercase();
    let s = s.strip_prefix("please ").unwrap_or(&s);
    let v = session.view();
    let p = &v.project;
    let current = v.armed.and_then(|id| p.tracks.iter().find(|t| t.id == id));
    let playing = session.is_playing();
    let parts: Vec<_> = s.split_whitespace().collect();
    let step = match parts.as_slice() {
        ["help"] | ["commands"] | [] => return Err(HELP.into()),
        ["check", "my", "mix"] | ["check", "mix"] | ["mix", "check"] => return Err(check_mix(v)),
        ["play" | "start" | "resume"] | ["play", "song"] | ["start", "playback"] => {
            if playing {
                return Err("Already playing.".into());
            }
            play()
        }
        ["stop" | "pause"] | ["stop", "playback" | "backing"] => {
            if !playing {
                return Err("Already stopped.".into());
            }
            Step::new("stop_playback", Action::PlayStop, "Stopped playback.")
        }
        ["rewind"] => Step::new("rewind", Action::Rewind, "Back to the start."),
        ["undo"] if v.can_undo => {
            Step::new("undo", Action::Undo, format!("Undid {}.", v.undo_label))
        }
        ["undo"] => return Err("There’s nothing to undo.".into()),
        ["click" | "metronome", on @ ("on" | "off")] => {
            let mut metronome = p.metronome;
            metronome.on = *on == "on";
            Step::new(
                "set_click",
                Action::SetMetronome { metronome },
                format!("Click {on}."),
            )
        }
        ["loop" | "cycle", on @ ("on" | "off")] => {
            let mut cycle = p.cycle;
            cycle.on = *on == "on";
            Step::new(
                "set_cycle",
                Action::SetCycle { cycle },
                format!("Cycle {on}."),
            )
        }
        [n, "bpm"]
        | ["tempo" | "bpm", n]
        | ["set", "tempo", n]
        | ["set", "tempo", n, "bpm"]
        | ["tempo", n, "bpm"]
        | ["set", "tempo", "to", n]
        | ["set", "tempo", "to", n, "bpm"] => tempo(n)?,
        ["main" | "master", n] | ["main", "volume", n] => {
            let volume = percent(n)?;
            Step::new(
                "set_master",
                Action::SetMaster { volume },
                format!("Main at {:.0}%.", volume * 100.0),
            )
        }
        ["play", rest @ ..] | ["add", rest @ ..]
            if rest
                .iter()
                .any(|w| matches!(*w, "backing" | "drums" | "drummer" | "beat")) =>
        {
            return backing(v, playing, parts[0] == "play", rest)
        }
        ["make", "the", "backing" | "drums", how @ ("quieter" | "louder")]
        | ["make", "backing" | "drums", how @ ("quieter" | "louder")]
        | ["backing" | "drums", how @ ("quieter" | "louder")] => {
            let drummer = p
                .tracks
                .iter()
                .find(|t| t.patch.category == Category::Drums)
                .ok_or("There is no drummer yet. Try “Play backing”.")?;
            adjust(drummer, &[how])?.ok_or(HELP)?
        }
        ["mute" | "unmute" | "solo" | "unsolo", ..] if parts.len() <= 3 && !s.contains('?') => {
            let track = match &parts[1..] {
                [] | ["track"] | ["this", "track"] => current,
                ["drums" | "drummer" | "backing"] => p
                    .tracks
                    .iter()
                    .find(|t| t.patch.category == Category::Drums),
                ["track", n] => n
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|i| p.tracks.get(i)),
                _ => None,
            }
            .ok_or("Choose a track, or give its number, like “Mute track 2”.")?;
            let mut mix = track.mix;
            let word = match parts[0] {
                "mute" => {
                    mix.mute = true;
                    "Muted"
                }
                "unmute" => {
                    mix.mute = false;
                    "Unmuted"
                }
                "solo" => {
                    mix.solo = true;
                    "Soloed"
                }
                _ => {
                    mix.solo = false;
                    "Ended solo on"
                }
            };
            Step::new(
                "change_track",
                Action::SetMix {
                    track: track.id,
                    mix,
                },
                format!("{word} {}.", track.name),
            )
        }
        _ => {
            let Some(track) = current else {
                return Err(guide::answer(s).unwrap_or_else(|| HELP.into()));
            };
            match adjust(track, &parts)? {
                Some(step) => step,
                None => {
                    return Err(guide::answer(s)
                        .unwrap_or_else(|| format!("I couldn’t find that in the guide. {HELP}")))
                }
            }
        }
    };
    Ok(vec![step])
}

fn percent(n: &str) -> Result<f32, String> {
    n.trim_end_matches('%')
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= 100)
        .map(|n| n as f32 / 100.0)
        .ok_or_else(|| "Choose a value from 0 to 100.".into())
}

fn tempo(n: &str) -> Result<Step, String> {
    let bpm = n
        .parse::<u16>()
        .ok()
        .filter(|n| (40..=240).contains(n))
        .ok_or("Choose a tempo from 40 to 240 bpm.")?;
    Ok(Step::new(
        "set_tempo",
        Action::SetTempo { bpm: bpm as f32 },
        format!("Tempo set to {bpm} bpm."),
    ))
}

fn play() -> Step {
    Step::new("start_playback", Action::PlayStop, "Started playback.")
}

fn backing(v: &SessionView, playing: bool, start: bool, words: &[&str]) -> Plan {
    let (words, tempo) = match words {
        [rest @ .., "at", n, "bpm"] | [rest @ .., "at", n] => (rest, Some(tempo(n)?)),
        _ => (words, None),
    };
    let words = words
        .strip_prefix(&["a"])
        .or_else(|| words.strip_prefix(&["the"]))
        .unwrap_or(words);
    let style = match words {
        [style @ .., "backing" | "drums" | "drummer" | "beat"]
        | [style @ .., "backing", "track"] => style.join("-"),
        _ => return Err(HELP.into()),
    };
    let groove = match style.as_str() {
        "" | "pop" | "rock" => "straight-pop",
        "blues" => "blues-shuffle",
        "soul" => "slow-soul",
        "jazz" => "brushes-ballad",
        "dance" => "four-on-the-floor",
        id => id,
    };
    let groove = rh_session::groove_info(groove)
        .ok_or("Try pop, blues, jazz, bossa or one of the drummer patterns in Arrange.")?;
    let p = &v.project;
    let drums = p
        .tracks
        .iter()
        .filter(|t| t.patch.category == Category::Drums);
    let has_part = drums.clone().any(|t| !t.regions.is_empty());
    if has_part && (!start || !style.is_empty()) {
        return Err(
            "There’s a drum part already. Say “Play backing” to hear it, or edit it in Arrange."
                .into(),
        );
    }
    let mut steps = vec![];
    if !has_part {
        if drums.clone().next().is_none() && p.tracks.len() >= MAX_TRACKS {
            return Err("There’s no free track for a drummer.".into());
        }
        let start = if p.cycle.on { p.cycle.start } else { 0 };
        steps.push(Step::new(
            "add_drummer",
            Action::AddGroove {
                groove: groove.id,
                start,
                bars: 8,
            },
            format!("Added eight bars of {}.", groove.name),
        ));
    }
    if let Some(step) =
        tempo.filter(|step| !matches!(step.action, Action::SetTempo { bpm } if bpm == p.tempo))
    {
        steps.push(step);
    }
    if start {
        let tick = if p.cycle.on {
            p.cycle.start
        } else {
            drums
                .flat_map(|t| &t.regions)
                .map(|r| r.start)
                .min()
                .unwrap_or(0)
        };
        steps.push(Step::new(
            "cue_backing",
            Action::Seek { tick },
            "Cued the backing.",
        ));
        if !playing {
            steps.push(play());
        }
    }
    Ok(steps)
}

fn adjust(track: &Track, words: &[&str]) -> Result<Option<Step>, String> {
    let mut mix = track.mix;
    let words = words.strip_prefix(&["set"]).unwrap_or(words);
    let name = &track.name;
    let result = match words {
        ["volume", n] | ["volume", "to", n] | ["track", "volume", n] => {
            mix.volume = percent(n)?;
            format!("{name} volume at {:.0}%.", mix.volume * 100.0)
        }
        ["quieter" | "louder"] | ["make", "it", "quieter" | "louder"] => {
            let delta = if words.last() == Some(&"quieter") {
                -0.1
            } else {
                0.1
            };
            mix.volume = (mix.volume + delta).clamp(0.0, 1.0);
            format!("{name} volume at {:.0}%.", mix.volume * 100.0)
        }
        ["pan", dir @ ("left" | "right"), n] => {
            mix.pan = percent(n)? * if *dir == "left" { -1.0 } else { 1.0 };
            format!("Panned {name} {dir} {:.0}%.", mix.pan.abs() * 100.0)
        }
        ["pan", "center" | "centre"] => {
            mix.pan = 0.0;
            format!("Centred {name}.")
        }
        _ => {
            let (control, delta, amount) = match words {
                ["warmer" | "darker"] | ["make", "it", "warmer" | "darker"] => {
                    ("tone", -0.12, None)
                }
                ["brighter"] | ["make", "it", "brighter"] => ("tone", 0.12, None),
                ["more", control] => (*control, 0.1, None),
                ["less", control] => (*control, -0.1, None),
                [control, n] | [control, "to", n] => (*control, 0.0, Some(*n)),
                _ => return Ok(None),
            };
            let control = match control {
                "reverb" => "space",
                "delay" => "echo",
                _ => control,
            };
            let Some(index) = MACRO_NAMES
                .iter()
                .position(|m| m.eq_ignore_ascii_case(control))
            else {
                return Ok(None);
            };
            let value = match amount {
                Some(n) => percent(n)?,
                None => (track.patch.macros[index] + delta).clamp(0.0, 1.0),
            };
            return Ok(Some(Step::new(
                "set_macro",
                Action::SetMacro {
                    track: track.id,
                    index: index as u8,
                    value,
                },
                format!("{name} · {} at {:.0}%.", MACRO_NAMES[index], value * 100.0),
            )));
        }
    };
    Ok(Some(Step::new(
        "change_track",
        Action::SetMix {
            track: track.id,
            mix,
        },
        result,
    )))
}

fn check_mix(view: &SessionView) -> String {
    let p = &view.project;
    let solo = p.tracks.iter().any(|t| t.mix.solo);
    let mut lines = vec![format!(
        "Main at {:.0}% · {:.0} bpm",
        p.master_volume * 100.0,
        p.tempo
    )];
    for (i, t) in p.tracks.iter().enumerate() {
        let why = if t.mix.mute {
            "muted"
        } else if solo && !t.mix.solo {
            "another track is soloed"
        } else if t.mix.volume == 0.0 {
            "fader down"
        } else if t.mix.solo {
            "solo"
        } else {
            ""
        };
        lines.push(format!(
            "{}. {} · {:.0}% {why}",
            i + 1,
            t.name,
            t.mix.volume * 100.0
        ));
    }
    lines.push(
        if p.master_volume == 0.0 {
            "Main is silent. Try “Main 60”."
        } else if solo {
            "Only soloed tracks can play. Try “Unsolo track 1” with the soloed track’s number."
        } else {
            "Select a track and try “Quieter” or “Pan left 20”."
        }
        .into(),
    );
    lines.join("\n")
}
