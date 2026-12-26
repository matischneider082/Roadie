//! Render factory sounds with optional rig, pickup, palm-mute and phrase overrides.
//!
//! Usage:
//! - `cargo run -p rh-dsp --example audition` (list factory patch IDs)
//! - `cargo run -p rh-dsp --example audition -- <id|all> <dir> [--amp AMP] [--cab CAB] [--mic MIC] [--pickup PICKUP] [--palm-mute FLOAT] [--phrase legacy|strum|riff|lead|soft|chug|bend]`

use rh_dsp::fx::amp::matched_cab;
use rh_dsp::{factory_patches, find_patch, TrackSound, MAX_BLOCK};
use rh_lab as lab;
use rh_model::{AmpKind, CabKind, MicKind, NoteId, Patch, PickupKind, VoiceParams};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Fixed audition sample rate in hertz.
const SR: f32 = 48_000.0;
/// Fixed audition tempo matching the original two-argument render.
const TEMPO: f32 = 86.0;
/// Total frames for the calibration-matched and custom 3.2 s phrases at 48 kHz.
const SHORT_FRAMES: usize = 153_600;
/// Target fundamental frequency (B3, MIDI 59) for the +2 semitone bend plateau on A3.
const BEND_PLATEAU_HZ: f32 = 246.941_65;

/// Audition phrase selection controlling event scheduling and measurement windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phrase {
    Legacy,
    Strum,
    Riff,
    Lead,
    Soft,
    Chug,
    Bend,
}

impl Phrase {
    /// Parse a CLI phrase name strictly without falling back.
    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "legacy" => Some(Self::Legacy),
            "strum" => Some(Self::Strum),
            "riff" => Some(Self::Riff),
            "lead" => Some(Self::Lead),
            "soft" => Some(Self::Soft),
            "chug" => Some(Self::Chug),
            "bend" => Some(Self::Bend),
            _ => None,
        }
    }

    /// Canonical wire string used in filenames and diagnostic output.
    fn as_str(self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::Strum => "strum",
            Self::Riff => "riff",
            Self::Lead => "lead",
            Self::Soft => "soft",
            Self::Chug => "chug",
            Self::Bend => "bend",
        }
    }
}

/// Parsed CLI options and optional per-run overrides.
struct Options {
    id: String,
    dir: PathBuf,
    has_flags: bool,
    amp: Option<AmpKind>,
    cab: Option<CabKind>,
    mic: Option<MicKind>,
    pickup: Option<PickupKind>,
    palm_mute: Option<f32>,
    phrase: Phrase,
}

/// Exact-frame MIDI event kind used by `chug` and `bend`, ordered Off -> On -> Bend -> Expr.
#[derive(Clone, Copy, Debug)]
enum EventKind {
    Off,
    On {
        key: u8,
        vel: u8,
    },
    Bend(f32),
    #[allow(dead_code)]
    Expr(f32),
}

impl EventKind {
    /// Deterministic tie-break priority when multiple events land on the same frame.
    fn order(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::On { .. } => 1,
            Self::Bend(_) => 2,
            Self::Expr(_) => 3,
        }
    }
}

/// Frame-accurate scheduled event for split-block rendering.
#[derive(Clone, Copy, Debug)]
struct FrameEvent {
    frame: usize,
    note: NoteId,
    kind: EventKind,
}

/// Print concise CLI usage to stderr for exit-2 validation failures.
fn print_usage() {
    eprintln!(
        "usage:\n  audition\n  audition <id|all> <dir> [--amp AMP] [--cab CAB] [--mic MIC] [--pickup PICKUP] [--palm-mute FLOAT] [--phrase legacy|strum|riff|lead|soft|chug|bend]"
    );
}

/// Exit with code 2 after printing a validation error and usage to stderr.
fn usage_err(msg: &str) -> Result<Options, ExitCode> {
    eprintln!("error: {msg}");
    print_usage();
    Err(ExitCode::from(2))
}

/// Decode a Section 1 camelCase enum wire string through serde_json.
fn parse_enum<T: DeserializeOwned>(flag: &str, raw: &str) -> Result<T, String> {
    serde_json::from_value(Value::String(raw.to_owned()))
        .map_err(|_| format!("unknown value `{raw}` for {flag}"))
}

/// Serialize a known Section 1 enum value back to its canonical camelCase wire string.
fn wire_name<T: Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(s)) => s,
        _ => unreachable!("enum must serialize as a JSON string"),
    }
}

/// Parse all CLI arguments strictly before touching the filesystem.
fn parse_args(args: &[String]) -> Result<Option<Options>, ExitCode> {
    if args.is_empty() {
        return Ok(None);
    }
    if args.len() < 2 {
        return usage_err("expected <id|all> <dir>").map(Some);
    }
    if args[0].starts_with("--") || args[1].starts_with("--") {
        return usage_err("first two arguments must be <id|all> and <dir>").map(Some);
    }

    let mut opts = Options {
        id: args[0].clone(),
        dir: PathBuf::from(&args[1]),
        has_flags: args.len() > 2,
        amp: None,
        cab: None,
        mic: None,
        pickup: None,
        palm_mute: None,
        phrase: Phrase::Legacy,
    };
    let mut saw_phrase = false;
    let mut i = 2usize;

    while i < args.len() {
        let flag = args[i].as_str();
        if !flag.starts_with("--") {
            return usage_err(&format!("unexpected positional argument `{flag}`")).map(Some);
        }
        let Some(val) = args.get(i + 1) else {
            return usage_err(&format!("missing value for {flag}")).map(Some);
        };
        match flag {
            "--amp" => {
                if opts.amp.is_some() {
                    return usage_err("duplicate flag --amp").map(Some);
                }
                opts.amp = Some(match parse_enum("--amp", val) {
                    Ok(v) => v,
                    Err(e) => return usage_err(&e).map(Some),
                });
            }
            "--cab" => {
                if opts.cab.is_some() {
                    return usage_err("duplicate flag --cab").map(Some);
                }
                opts.cab = Some(match parse_enum("--cab", val) {
                    Ok(v) => v,
                    Err(e) => return usage_err(&e).map(Some),
                });
            }
            "--mic" => {
                if opts.mic.is_some() {
                    return usage_err("duplicate flag --mic").map(Some);
                }
                opts.mic = Some(match parse_enum("--mic", val) {
                    Ok(v) => v,
                    Err(e) => return usage_err(&e).map(Some),
                });
            }
            "--pickup" => {
                if opts.pickup.is_some() {
                    return usage_err("duplicate flag --pickup").map(Some);
                }
                opts.pickup = Some(match parse_enum("--pickup", val) {
                    Ok(v) => v,
                    Err(e) => return usage_err(&e).map(Some),
                });
            }
            "--palm-mute" => {
                if opts.palm_mute.is_some() {
                    return usage_err("duplicate flag --palm-mute").map(Some);
                }
                let parsed: f32 = match val.parse() {
                    Ok(v) => v,
                    Err(_) => {
                        return usage_err(&format!("invalid float `{val}` for --palm-mute"))
                            .map(Some);
                    }
                };
                if !parsed.is_finite() || !(0.0..=1.0).contains(&parsed) {
                    return usage_err("--palm-mute must be a finite number in [0, 1]").map(Some);
                }
                // Normalize -0.0 to +0.0 so filename hashes are canonical.
                opts.palm_mute = Some(if parsed == 0.0 { 0.0 } else { parsed });
            }
            "--phrase" => {
                if saw_phrase {
                    return usage_err("duplicate flag --phrase").map(Some);
                }
                saw_phrase = true;
                opts.phrase = match Phrase::parse(val) {
                    Some(p) => p,
                    None => {
                        return usage_err(&format!("unknown phrase `{val}` for --phrase")).map(Some)
                    }
                };
            }
            _ => return usage_err(&format!("unknown flag `{flag}`")).map(Some),
        }
        i += 2;
    }

    Ok(Some(opts))
}

/// True if a patch contains at least one plucked string layer.
fn has_plucked_layer(patch: &Patch) -> bool {
    patch
        .layers
        .iter()
        .any(|l| matches!(l.voice, VoiceParams::Plucked(_)))
}

/// Apply only the explicitly supplied CLI overrides to a cloned patch.
fn apply_overrides(patch: &mut Patch, opts: &Options) {
    if let Some(amp) = opts.amp {
        patch.shape.amp = amp;
    }
    if let Some(cab) = opts.cab {
        patch.shape.cab = cab;
    }
    if let Some(mic) = opts.mic {
        patch.shape.mic = mic;
    }
    for layer in &mut patch.layers {
        if let VoiceParams::Plucked(ref mut plucked) = layer.voice {
            if let Some(pickup) = opts.pickup {
                plucked.pickup = pickup;
            }
            if let Some(mute) = opts.palm_mute {
                plucked.palm_mute = mute;
            }
        }
    }
}

/// Select and prepare the requested patches before opening any output directories or files.
fn select_patches(opts: &Options) -> Result<(Vec<Patch>, usize), ExitCode> {
    let needs_plucked = opts.pickup.is_some() || opts.palm_mute.is_some();
    if opts.id == "all" {
        let mut selected = Vec::new();
        let mut skipped = 0usize;
        for base in factory_patches() {
            if needs_plucked && !has_plucked_layer(base) {
                skipped += 1;
                continue;
            }
            let mut cloned = base.clone();
            apply_overrides(&mut cloned, opts);
            selected.push(cloned);
        }
        if selected.is_empty() {
            eprintln!("error: zero eligible patches matched the requested overrides");
            print_usage();
            return Err(ExitCode::from(2));
        }
        return Ok((selected, skipped));
    }

    let Some(base) = find_patch(&opts.id) else {
        eprintln!("error: unknown sound `{}`", opts.id);
        print_usage();
        return Err(ExitCode::from(2));
    };
    if needs_plucked && !has_plucked_layer(base) {
        eprintln!(
            "error: sound `{}` has no plucked layer for --pickup/--palm-mute overrides",
            opts.id
        );
        print_usage();
        return Err(ExitCode::from(2));
    }
    let mut cloned = base.clone();
    apply_overrides(&mut cloned, opts);
    Ok((vec![cloned], 0))
}

/// Build the deterministic output filename stem from the patch ID and supplied flags.
fn output_stem(patch_id: &str, opts: &Options) -> String {
    if !opts.has_flags {
        return patch_id.to_owned();
    }
    let mut stem = format!("{patch_id}__{}", opts.phrase.as_str());
    if let Some(amp) = opts.amp {
        stem.push_str(&format!("__a-{}", wire_name(amp)));
    }
    if let Some(cab) = opts.cab {
        stem.push_str(&format!("__c-{}", wire_name(cab)));
    }
    if let Some(mic) = opts.mic {
        stem.push_str(&format!("__m-{}", wire_name(mic)));
    }
    if let Some(pickup) = opts.pickup {
        stem.push_str(&format!("__p-{}", wire_name(pickup)));
    }
    if let Some(mute) = opts.palm_mute {
        let norm = if mute == 0.0 { 0.0f32 } else { mute };
        stem.push_str(&format!("__u-{:08x}", norm.to_bits()));
    }
    stem
}

/// Format effective amp, cab, mic, pickup, palm-mute, bypass and phrase diagnostics.
fn format_effective_config(patch: &Patch, phrase: Phrase) -> String {
    let resolved_cab = match patch.shape.cab {
        CabKind::Matched => matched_cab(patch.shape.amp),
        explicit => explicit,
    };
    let mic_state = if patch.bypass.amp {
        "ignored:amp-bypassed"
    } else if resolved_cab == CabKind::Direct {
        "ignored:direct"
    } else {
        "active"
    };
    let mut pickups = Vec::new();
    let mut mutes = Vec::new();
    for layer in &patch.layers {
        if let VoiceParams::Plucked(pl) = layer.voice {
            pickups.push(wire_name(pl.pickup));
            mutes.push(format!("{:.3}", pl.palm_mute));
        }
    }
    let pickup_str = if pickups.is_empty() {
        "none".to_owned()
    } else {
        pickups.join(",")
    };
    let mute_str = if mutes.is_empty() {
        "none".to_owned()
    } else {
        mutes.join(",")
    };
    let bypass_note = if patch.bypass.amp {
        " [amp BYPASSED]"
    } else {
        ""
    };
    format!(
        "phrase={} amp={} cab={}(->{}) mic={}({}) pickup={} mute={}{}",
        phrase.as_str(),
        wire_name(patch.shape.amp),
        wire_name(patch.shape.cab),
        wire_name(resolved_cab),
        wire_name(patch.shape.mic),
        mic_state,
        pickup_str,
        mute_str,
        bypass_note,
    )
}

/// Render the original 8-second audition phrase unchanged.
fn render_legacy(patch: &Patch) -> (Vec<f32>, Vec<f32>) {
    let mut s = TrackSound::new(SR, patch);
    s.set_tempo(TEMPO);
    // (time, note, key, vel or 0 for off)
    let mut ev = vec![
        (0.0, 1, 40, 60),
        (0.9, 1, 40, 0),
        (1.0, 2, 57, 90),
        (1.9, 2, 57, 0),
        (2.0, 3, 76, 120),
        (2.9, 3, 76, 0),
    ];
    for (i, k) in [45u8, 52, 60, 67, 71].into_iter().enumerate() {
        ev.push((3.0 + i as f32 * 0.03, 10 + i as u32, k, 84));
        ev.push((6.0, 10 + i as u32, k, 0));
    }
    let frames = (8.0 * SR) as usize;
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    let (mut a, mut b) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
    for at in (0..frames).step_by(MAX_BLOCK) {
        let t0 = at as f32 / SR;
        let t1 = (at + MAX_BLOCK) as f32 / SR;
        for (t, n, k, v) in &ev {
            if *t >= t0 && *t < t1 {
                if *v > 0 {
                    s.note_on(*n, *k, *v);
                } else {
                    s.note_off(*n);
                }
            }
        }
        if t0 > 4.0 && t0 < 5.0 {
            s.bend(14, (t0 - 4.0) * 2.0);
        }
        let n = MAX_BLOCK.min(frames - at);
        s.render(
            &mut l[at..at + n],
            &mut r[at..at + n],
            &mut a[..n],
            &mut b[..n],
        );
    }
    (l, r)
}

/// Build the calibration-matched note schedule `(start, end, key, vel)` for strum/riff/lead/soft.
fn calibration_notes(phrase: Phrase) -> Vec<(f32, f32, u8, u8)> {
    let strum = [40u8, 47, 52, 55, 59, 64];
    let riff = [40u8, 40, 43, 40, 45, 40, 46, 45];
    let melody = [69u8, 72, 76, 74, 72, 69, 67, 64];
    let picked = [45u8, 52, 57, 60, 64, 60, 57, 52];
    match phrase {
        Phrase::Strum => (0..12)
            .map(|i| {
                let start = (i / 6) as f32 * 1.6 + (i % 6) as f32 * 0.012;
                (start, start + 1.5, strum[i % 6] + 5 * (i / 6) as u8, 80)
            })
            .collect(),
        Phrase::Riff => (0..36)
            .map(|i| {
                let start = (i / 2) as f32 * 0.17;
                let fifth = 7 * (i % 2) as u8;
                (start, start + 0.07, riff[i / 2 % 8] + fifth, 92)
            })
            .collect(),
        Phrase::Lead => (0..8)
            .map(|i| {
                let start = i as f32 * 0.4;
                (start, start + 0.39, melody[i % 8], 88)
            })
            .collect(),
        Phrase::Soft => (0..8)
            .map(|i| {
                let start = i as f32 * 0.4;
                (start, start + 0.39, picked[i % 8], 45)
            })
            .collect(),
        _ => unreachable!("only calibration phrases use block-quantized schedules"),
    }
}

/// Render `strum|riff|lead|soft` matching `fx::level::guitar` block-floor quantization at 48 kHz.
fn render_calibration_phrase(patch: &Patch, phrase: Phrase) -> (Vec<f32>, Vec<f32>) {
    let notes = calibration_notes(phrase);
    let mut sound = TrackSound::new(SR, patch);
    sound.set_tempo(TEMPO);
    let (mut l, mut r) = (vec![0.0; SHORT_FRAMES], vec![0.0; SHORT_FRAMES]);
    let (mut send_l, mut send_r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
    let blocks = SHORT_FRAMES / MAX_BLOCK;
    for block in 0..blocks {
        let now = |secs: f32| (secs * SR) as usize / MAX_BLOCK == block;
        for (i, (start, end, key, vel)) in notes.iter().enumerate() {
            if now(*end) {
                sound.note_off(i as NoteId);
            }
            if now(*start) {
                sound.note_on(i as NoteId, *key, *vel);
            }
        }
        let at = block * MAX_BLOCK;
        sound.render(
            &mut l[at..at + MAX_BLOCK],
            &mut r[at..at + MAX_BLOCK],
            &mut send_l,
            &mut send_r,
        );
    }
    (l, r)
}

/// Convert seconds in `f64` to an exact rounded sample frame at 48 kHz.
fn exact_frame(secs: f64) -> usize {
    (secs * SR as f64).round() as usize
}

/// Build the exact-frame schedule for `chug` or `bend` sorted by frame, kind and note ID.
fn exact_events(phrase: Phrase) -> Vec<FrameEvent> {
    let mut events = Vec::new();
    match phrase {
        Phrase::Chug => {
            let roots = [40u8, 40, 40, 43, 40, 40, 46, 45];
            let vels = [118u8, 85, 97, 104];
            for i in 0..16usize {
                let note = (i + 1) as NoteId;
                let start = 0.125 * i as f64;
                let end = start + 0.070;
                events.push(FrameEvent {
                    frame: exact_frame(start),
                    note,
                    kind: EventKind::On {
                        key: roots[i % 8],
                        vel: vels[i % 4],
                    },
                });
                events.push(FrameEvent {
                    frame: exact_frame(end),
                    note,
                    kind: EventKind::Off,
                });
            }
            for (idx, key) in [40u8, 47].into_iter().enumerate() {
                let note = (17 + idx) as NoteId;
                events.push(FrameEvent {
                    frame: exact_frame(2.0),
                    note,
                    kind: EventKind::On { key, vel: 112 },
                });
                events.push(FrameEvent {
                    frame: exact_frame(2.8),
                    note,
                    kind: EventKind::Off,
                });
            }
        }
        Phrase::Bend => {
            events.push(FrameEvent {
                frame: exact_frame(0.0),
                note: 1,
                kind: EventKind::On { key: 57, vel: 96 },
            });
            for j in 0..=100usize {
                events.push(FrameEvent {
                    frame: exact_frame(0.30 + 0.005 * j as f64),
                    note: 1,
                    kind: EventKind::Bend(2.0 * j as f32 / 100.0),
                });
            }
            for j in 0..=100usize {
                events.push(FrameEvent {
                    frame: exact_frame(1.50 + 0.005 * j as f64),
                    note: 1,
                    kind: EventKind::Bend(2.0 - 2.0 * j as f32 / 100.0),
                });
            }
            events.push(FrameEvent {
                frame: exact_frame(2.60),
                note: 1,
                kind: EventKind::Off,
            });
            events.push(FrameEvent {
                frame: exact_frame(1.55),
                note: 2,
                kind: EventKind::On { key: 52, vel: 68 },
            });
            events.push(FrameEvent {
                frame: exact_frame(2.35),
                note: 2,
                kind: EventKind::Off,
            });
        }
        _ => unreachable!("only chug and bend use exact-frame schedules"),
    }
    events.sort_by_key(|e| (e.frame, e.kind.order(), e.note));
    events
}

/// Apply one frame-accurate event to a `TrackSound`.
fn apply_event(sound: &mut TrackSound, event: FrameEvent) {
    match event.kind {
        EventKind::Off => sound.note_off(event.note),
        EventKind::On { key, vel } => sound.note_on(event.note, key, vel),
        EventKind::Bend(semis) => sound.bend(event.note, semis),
        EventKind::Expr(val) => sound.expression(event.note, val),
    }
}

/// Render `chug` or `bend` by splitting blocks at exact event frames or `MAX_BLOCK`.
fn render_exact_phrase(patch: &Patch, phrase: Phrase) -> (Vec<f32>, Vec<f32>) {
    let events = exact_events(phrase);
    let mut sound = TrackSound::new(SR, patch);
    sound.set_tempo(TEMPO);
    let (mut l, mut r) = (vec![0.0; SHORT_FRAMES], vec![0.0; SHORT_FRAMES]);
    let (mut send_l, mut send_r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);

    let mut cursor = 0usize;
    let mut ev_idx = 0usize;
    while cursor < SHORT_FRAMES {
        while ev_idx < events.len() && events[ev_idx].frame == cursor {
            apply_event(&mut sound, events[ev_idx]);
            ev_idx += 1;
        }
        let next_event = events
            .get(ev_idx)
            .map_or(SHORT_FRAMES, |e| e.frame.min(SHORT_FRAMES));
        let n = MAX_BLOCK.min(next_event - cursor);
        debug_assert!(n > 0);
        sound.render(
            &mut l[cursor..cursor + n],
            &mut r[cursor..cursor + n],
            &mut send_l[..n],
            &mut send_r[..n],
        );
        cursor += n;
    }
    (l, r)
}

/// Dispatch rendering for the chosen phrase.
fn render_phrase(patch: &Patch, phrase: Phrase) -> (Vec<f32>, Vec<f32>) {
    match phrase {
        Phrase::Legacy => render_legacy(patch),
        Phrase::Strum | Phrase::Riff | Phrase::Lead | Phrase::Soft => {
            render_calibration_phrase(patch, phrase)
        }
        Phrase::Chug | Phrase::Bend => render_exact_phrase(patch, phrase),
    }
}

/// Write output WAV and spectrogram PNG, reporting the offending path on any I/O failure.
fn write_outputs(
    dir: &Path,
    stem: &str,
    l: &[f32],
    r: &[f32],
    mid: &[f32],
) -> Result<(), ExitCode> {
    let wav = dir.join(format!("{stem}.wav"));
    if let Err(e) = lab::write_wav(&wav, l, r, SR as u32) {
        eprintln!("{}: {e}", wav.display());
        return Err(ExitCode::from(1));
    }
    let png = dir.join(format!("{stem}.png"));
    if let Err(e) = lab::write_spectrogram(&png, mid, SR) {
        eprintln!("{}: {e}", png.display());
        return Err(ExitCode::from(1));
    }
    Ok(())
}

/// Run the audition CLI and return the process exit code.
fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(Some(opts)) => opts,
        Ok(None) => {
            factory_patches().iter().for_each(|p| println!("{}", p.id));
            return ExitCode::SUCCESS;
        }
        Err(code) => return code,
    };

    let (patches, skipped) = match select_patches(&opts) {
        Ok(v) => v,
        Err(code) => return code,
    };
    if skipped > 0 {
        println!("skipped {skipped} non-plucked patches");
    }

    if let Err(e) = std::fs::create_dir_all(&opts.dir) {
        eprintln!("{}: {e}", opts.dir.display());
        return ExitCode::from(1);
    }

    for patch in &patches {
        let stem = output_stem(&patch.id, &opts);
        let (l, r) = render_phrase(patch, opts.phrase);
        let finite = lab::finite(&l) && lab::finite(&r);
        let mid: Vec<f32> = l.iter().zip(&r).map(|(a, b)| (a + b) * 0.5).collect();

        if !finite {
            eprintln!(
                "error: nonfinite audio produced for `{}` ({stem})",
                patch.id
            );
            return ExitCode::from(1);
        }

        if opts.has_flags || opts.phrase != Phrase::Legacy {
            println!("{}  {}", stem, format_effective_config(patch, opts.phrase));
        }

        if opts.phrase == Phrase::Legacy && !opts.has_flags {
            let part = |from: f32, to: f32| &mid[(from * SR) as usize..(to * SR) as usize];
            println!(
                "{:<18} peak {:>6.1} dB  chord rms {:>6.1} dB  dc {:+.4}  tune A3 {:+.1}c  bright soft/med/hard {:>5.0}/{:>5.0}/{:>5.0} Hz  step {:.3}",
                patch.id,
                lab::db(lab::peak(&l).max(lab::peak(&r))),
                lab::db(lab::rms(part(3.2, 5.8))),
                lab::dc(&mid),
                lab::cents_off(part(1.2, 1.8), SR, 220.0),
                lab::centroid(part(0.05, 0.4), SR),
                lab::centroid(part(1.05, 1.4), SR),
                lab::centroid(part(2.05, 2.4), SR),
                lab::max_step(&mid),
            );
        } else {
            let pitch_note = match opts.phrase {
                Phrase::Legacy => {
                    let seg = &mid[(1.2 * SR) as usize..(1.8 * SR) as usize];
                    format!("  tune A3 {:+.1}c", lab::cents_off(seg, SR, 220.0))
                }
                Phrase::Bend => {
                    let seg = &mid[exact_frame(0.95)..exact_frame(1.45)];
                    format!(
                        "  tune +2 {:+.1}c",
                        lab::cents_off(seg, SR, BEND_PLATEAU_HZ)
                    )
                }
                _ => String::new(),
            };
            println!(
                "{:<18} peak L/R {:>6.1}/{:>6.1} dBFS  rms L/R {:>6.1}/{:>6.1} dBFS  dc L/R {:+.5}/{:+.5}  step L/R {:.4}/{:.4}  lufs {:>6.1}  finite {}  centroid {:>5.0} Hz{}",
                patch.id,
                lab::db(lab::peak(&l)),
                lab::db(lab::peak(&r)),
                lab::db(lab::rms(&l)),
                lab::db(lab::rms(&r)),
                lab::dc(&l),
                lab::dc(&r),
                lab::max_step(&l),
                lab::max_step(&r),
                lab::loudness(&l, &r, SR),
                finite,
                lab::centroid(&mid, SR),
                pitch_note,
            );
        }

        if let Err(code) = write_outputs(&opts.dir, &stem, &l, &r, &mid) {
            return code;
        }
    }

    ExitCode::SUCCESS
}

/// Entry point delegating to `run` so validation and I/O errors return exact exit codes.
fn main() -> ExitCode {
    run()
}
