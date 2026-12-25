//! Plays a recording of raw MIDI through [`GuitarInput`] and prints what becomes of every note.
//!
//! ```text
//! cargo run --example replay -- recording.csv [light|medium|strong|off] [from seconds] [to seconds]
//! ```
//!
//! The recording is one message per line, `port,milliseconds,status,data1,data2`, under a header line.

use rh_guitar::{chord_name, GuitarInput, InputEvent};
use rh_model::*;
use std::{env, fs, process::ExitCode};

struct Line {
    at: f64,
    key: u8,
    vel: u8,
    text: String,
    note: Option<NoteId>,
    channel: u8,
    ended: bool,
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(csv) = args.next().and_then(|path| fs::read_to_string(path).ok()) else {
        eprintln!("usage: replay recording.csv [light|medium|strong|off] [from] [to]");
        return ExitCode::FAILURE;
    };
    let cleanup = match args.next().as_deref() {
        Some("off") => Cleanup::Off,
        Some("medium") => Cleanup::Medium,
        Some("strong") => Cleanup::Strong,
        _ => Cleanup::Light,
    };
    let mut seconds = args.filter_map(|arg| arg.parse::<f64>().ok());
    let (from, to) = (seconds.next().unwrap_or(0.0), seconds.next().unwrap_or(1e9));

    let config = InputConfig {
        cleanup,
        ..InputConfig::default()
    };
    let mut input = GuitarInput::new();
    let mut lines: Vec<Line> = vec![];
    input.set_config(config, &mut |_| {});
    for row in csv.lines().skip(1) {
        let numbers: Vec<f64> = row.split(',').filter_map(|x| x.parse().ok()).collect();
        let [_, ms, status, first, second] = numbers[..] else {
            continue;
        };
        let (at, bytes) = (ms / 1000.0, [status as u8, first as u8, second as u8]);
        replay(&mut input, &mut lines, at, bytes);
    }

    let shown = lines.iter().filter(|line| (from..=to).contains(&line.at));
    let (mut kept, mut dropped) = (0, 0);
    for line in shown {
        println!("{}", line.text);
        kept += u32::from(line.note.is_some());
        dropped += u32::from(line.note.is_none() && line.vel > 0);
    }
    println!("{kept} kept, {dropped} dropped");
    ExitCode::SUCCESS
}

fn replay(input: &mut GuitarInput, lines: &mut Vec<Line>, at: f64, bytes: [u8; 3]) {
    let mut events = vec![];
    input.feed(&bytes, at, &mut |event| events.push(event));
    let (kind, channel) = (bytes[0] & 0xF0, (bytes[0] & 0x0F) + 1);
    let is_on = kind == 0x90 && bytes[2] > 0;
    if kind == 0x80 || (kind == 0x90 && !is_on) {
        let ends =
            |line: &&mut Line| !line.ended && line.channel == channel && line.key == bytes[1];
        if let Some(line) = lines.iter_mut().rev().find(ends) {
            line.ended = true;
            line.text += &format!("  {:4.0} ms", (at - line.at) * 1000.0);
        }
    }
    let mut played = None;
    for event in events {
        match event {
            InputEvent::ModeChanged(mode) => lines.push(Line {
                at,
                key: 0,
                vel: 0,
                text: format!(
                    "{at:8.3} --- {mode:?}, bend range {}, high e first: {}",
                    input.bend_range(),
                    input.high_first()
                ),
                note: None,
                channel: 0,
                ended: true,
            }),
            InputEvent::Play(PerfEvent::On {
                note, vel, string, ..
            }) => played = Some((note, vel, string)),
            _ => {}
        }
    }
    if !is_on {
        return;
    }
    let (key, vel) = (bytes[1], bytes[2]);
    let what = match played {
        Some((_, loud, string)) => {
            let frets = input.strings();
            let live = frets.iter().find(|s| s.on && s.key == key);
            let sounding: Vec<u8> = (0..128)
                .filter(|k| input.keys()[usize::from(k / 32)] >> (k % 32) & 1 == 1)
                .collect();
            format!(
                "string {string} fret {:2} loud {loud:3}  {}",
                live.map_or(0, |s| s.fret),
                chord_name(&sounding).unwrap_or_default()
            )
        }
        None => "DROPPED".into(),
    };
    lines.push(Line {
        at,
        key,
        vel,
        text: format!("{at:8.3} ch {channel} key {key} vel {vel:3}  {what:34}"),
        note: played.map(|p| p.0),
        channel,
        ended: false,
    });
}
