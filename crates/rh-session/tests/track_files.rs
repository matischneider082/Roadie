//! One audio file for each track: which ones there are, what they are called, and that they add up.

mod common;

use common::*;
use rh_model::*;
use rh_session::{Made, TrackFiles, NOTHING_TO_EXPORT};

const RATE: u32 = 48_000;
/// The mix comes out of its limiter so many frames late.
const LATE: usize = 48;

struct Made24 {
    name: String,
    /// Left and right in turn.
    samples: Vec<f32>,
}

/// A 24-bit stereo file at [`RATE`], checked on the way.
fn read(wav: &[u8]) -> Vec<f32> {
    let long = |at: usize| u32::from_le_bytes(wav[at..at + 4].try_into().unwrap());
    assert_eq!((&wav[..4], &wav[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
    assert_eq!((long(20), long(24), wav[34]), (0x0002_0001, RATE, 24));
    assert_eq!(long(4) as usize, wav.len() - 8);
    assert_eq!(long(40) as usize, wav.len() - 44);
    samples(wav)
}

fn samples(wav: &[u8]) -> Vec<f32> {
    let (samples, rest) = wav[44..].as_chunks::<3>();
    assert!(rest.is_empty());
    let value = |[a, b, c]: &[u8; 3]| i32::from_le_bytes([0, *a, *b, *c]) >> 8;
    samples
        .iter()
        .map(|s| value(s) as f32 / 8_388_607.0)
        .collect()
}

/// Do what an app does, and also return how often everything had to be thrown away.
fn make_all(files: &mut TrackFiles) -> (Vec<Made24>, usize) {
    let (mut made, mut thrown_away) = (vec![], 0);
    let mut wav = vec![];
    while let Some(now) = files.now() {
        assert_eq!(
            now.words,
            format!(
                "Track {} of {}: {}",
                now.number,
                now.of,
                &now.file[3..now.file.len() - 4]
            )
        );
        match files.make(&mut wav, || true) {
            Made::File => {
                assert_eq!(wav.len() as u64, files.file_bytes());
                made.push(Made24 {
                    name: now.file,
                    samples: read(&wav),
                });
            }
            Made::TooLoud => {
                assert!(wav.is_empty());
                made.clear();
                thrown_away += 1;
            }
            Made::Stopped => panic!("nobody stopped it"),
        }
    }
    (made, thrown_away)
}

fn sum(files: &[Made24]) -> Vec<f32> {
    let mut sum = vec![0.0; files[0].samples.len()];
    for file in files {
        assert_eq!(file.samples.len(), sum.len(), "{}", file.name);
        sum.iter_mut().zip(&file.samples).for_each(|(s, x)| *s += x);
    }
    sum
}

fn names(files: &TrackFiles) -> Vec<&str> {
    files.names().collect()
}

fn mix(p: &mut Player, track: usize, change: impl FnOnce(&mut Mix)) {
    let track = &p.project().tracks[track];
    let (id, mut mix) = (track.id, track.mix);
    change(&mut mix);
    p.act(Action::SetMix { track: id, mix });
}

/// Two bars with something to play on each of the four tracks.
fn short_song() -> Player {
    let mut p = Player::new(Template::SlowSoul);
    let tracks: Vec<_> = p.project().tracks.iter().map(|t| t.id).collect();
    for track in tracks {
        let first = |p: &Player| {
            let track = p.project().tracks.iter().find(|t| t.id == track);
            track.and_then(|t| t.regions.first()).map(|r| r.id)
        };
        if let Some(region) = first(&p) {
            p.act(Action::ResizeRegion {
                region,
                len: 2 * BAR,
            });
            continue;
        }
        p.act(Action::AddRegion {
            track,
            start: 0,
            len: 2 * BAR,
        });
        let region = first(&p).unwrap();
        for beat in [1, 3, 6] {
            p.act(Action::AddNote {
                region,
                note: new_note(beat * PPQ, PPQ, 64 + beat as u8),
            });
        }
    }
    p
}

#[test]
fn the_files_add_up_to_the_mix() {
    let mut p = short_song();
    // So quiet that the limiter has nothing to do.
    p.act(Action::SetMaster { volume: 0.6 });
    let mut files = p.s.track_files(RATE).unwrap();
    let place = |i: usize| format!("{:02} {}.wav", i + 1, p.project().tracks[i].name);
    assert_eq!(names(&files), [place(0), place(1), place(2), place(3)]);
    let (made, thrown_away) = make_all(&mut files);
    assert_eq!((made.len(), thrown_away), (4, 0));
    assert_eq!(files.summary(), "Made 4 audio files.");

    let mix = read(&p.s.export_wav(RATE));
    let sum = sum(&made);
    let loudest = rh_lab::peak(&mix);
    assert!((0.05..0.9).contains(&loudest), "{loudest}");
    let left_over: Vec<f32> = mix[2 * LATE..]
        .iter()
        .zip(&sum)
        .map(|(a, b)| a - b)
        .collect();
    let worst = rh_lab::db(rh_lab::peak(&left_over));
    assert!(worst < -100.0, "{worst} dBFS");
}

#[test]
fn one_that_is_too_loud_turns_all_of_them_down_alike() {
    let mut p = short_song();
    let (mut as_they_are, _) = make_all(&mut p.s.track_files(RATE).unwrap());
    // Both faders to the top come to 12 dB, for the last track only.
    p.act(Action::SetMaster { volume: 1.0 });
    let tracks = p.project().tracks.len();
    for i in 0..tracks {
        mix(&mut p, i, |m| {
            m.volume = if i == tracks - 1 { 1.0 } else { 0.5 }
        });
    }
    let mut files = p.s.track_files(RATE).unwrap();
    assert_eq!(files.now().unwrap().note, None);
    let mut wav = vec![];
    for _ in 1..tracks {
        assert_eq!(files.make(&mut wav, || true), Made::File);
    }
    assert_eq!(files.make(&mut wav, || true), Made::TooLoud);
    let again = files.now().unwrap();
    assert_eq!(again.number, 1);
    assert!(again.note.unwrap().contains("too loud"));

    let (made, thrown_away) = make_all(&mut files);
    assert_eq!((made.len(), thrown_away), (tracks, 0));
    let loudest = rh_lab::peak(&made[tracks - 1].samples);
    assert!((loudest - 0.965).abs() < 1e-4, "{loudest}");
    let summary = files.summary();
    assert!(
        summary.contains("All files were turned down by "),
        "{summary}"
    );

    // Against the files made before, all of them have the change of their own fader and one thing in common.
    let level = |file: &Made24| f64::from(rh_lab::rms(&file.samples));
    let before = as_they_are.drain(..).zip(&made);
    let changes = before.enumerate().map(|(i, (old, new))| {
        let own = if i == tracks - 1 { 1.0 } else { 0.5 };
        let was = f64::from(fader_gain(short_song().project().tracks[i].mix.volume));
        level(new) / level(&old) * was / f64::from(fader_gain(own))
    });
    let changes: Vec<f64> = changes.collect();
    for change in &changes {
        assert!((change / changes[0] - 1.0).abs() < 0.001, "{changes:?}");
    }
}

/// The engine takes a million events. In a song with more, every track gives up some repeats of its loops, and
/// a file on its own has to give up the same ones.
#[test]
fn a_song_that_is_too_full_for_the_engine_adds_up_too() {
    /// A quarter note of dense playing, sixteen times over: 260,000 events on each of four tracks.
    const NOTES: Tick = 8_130;
    const LOW_RATE: u32 = 8_000;
    let mut p = Player::new(Template::SlowSoul);
    let mut song = p.project().clone();
    song.master_volume = 0.4;
    let mut id = song.next_id;
    let mut next = || {
        id += 1;
        id
    };
    for (i, track) in song.tracks.iter_mut().enumerate() {
        let note = |at: Tick, id| Note {
            id,
            start: at * PPQ / NOTES,
            len: 60,
            key: 40 + (at % 24) as u8 + i as u8,
            vel: 90,
            string: 0,
            bends: vec![],
            expr: vec![],
        };
        track.regions = vec![Region {
            id: next(),
            start: 0,
            len: 16 * PPQ,
            content_len: PPQ,
            name: "Dense".into(),
            muted: false,
            quantize: Quantize::default(),
            transpose: 0,
            notes: (0..NOTES).map(|at| note(at, next())).collect(),
        }];
    }
    song.next_id = next() + 1;
    let json = serde_json::to_string(&song).unwrap();
    // Not by way of the player, who would check a million events again and again.
    p.s.dispatch(Action::LoadProject { json });
    assert!(p.notice().contains("so full"), "{}", p.notice());

    let mut files = p.s.track_files(LOW_RATE).unwrap();
    let (mut wav, mut sum) = (vec![], vec![]);
    while files.now().is_some() {
        assert_eq!(files.make(&mut wav, || true), Made::File);
        let samples = samples(&wav);
        sum.resize(samples.len(), 0.0f32);
        sum.iter_mut().zip(samples).for_each(|(s, x)| *s += x);
    }
    let mix = samples(&p.s.export_wav(LOW_RATE));
    let late = LATE * LOW_RATE as usize / RATE as usize;
    let loudest = rh_lab::peak(&mix);
    assert!((0.02..0.9).contains(&loudest), "{loudest}");
    let left_over: Vec<f32> = mix[2 * late..]
        .iter()
        .zip(&sum)
        .map(|(a, b)| a - b)
        .collect();
    let worst = rh_lab::db(rh_lab::peak(&left_over));
    assert!(worst < -100.0, "{worst} dBFS");
}

/// The rule about who gets a file is written down here and in the engine. They must agree.
#[test]
fn exactly_the_tracks_that_can_be_heard_get_a_file() {
    let mut p = short_song();
    let keys = p.project().tracks[0].patch.clone();
    let mut with_guitar = keys.clone();
    with_guitar.layers.truncate(1);
    with_guitar.layers.push(Layer {
        voice: VoiceParams::Live(LiveParams::default()),
        ..keys.layers[0].clone()
    });
    let mut guitar = with_guitar.clone();
    guitar.layers.remove(0);
    let mut silent = keys;
    silent.layers.iter_mut().for_each(|l| l.level = 0.0);
    let id = |p: &Player, i: usize| p.project().tracks[i].id;
    type Change = Box<dyn Fn(&mut Player)>;
    let sound = |i: usize, patch: Patch| -> Change {
        Box::new(move |p| {
            let track = id(p, i);
            p.act(Action::SetSound {
                track,
                patch: patch.clone(),
            });
        })
    };
    let fader = |i: usize, change: fn(&mut Mix)| -> Change { Box::new(move |p| mix(p, i, change)) };
    let cases: Vec<(&str, Vec<Change>, &[usize])> = vec![
        ("as it is", vec![], &[1, 2, 3, 4]),
        ("one muted", vec![fader(2, |m| m.mute = true)], &[1, 2, 4]),
        (
            "two soloed, one of them muted",
            vec![
                fader(0, |m| m.solo = true),
                fader(3, |m| (m.solo, m.mute) = (true, true)),
            ],
            &[1],
        ),
        (
            "a fader down",
            vec![fader(1, |m| m.volume = 0.0)],
            &[1, 3, 4],
        ),
        (
            "blocks muted, and no blocks",
            vec![Box::new(|p| {
                let regions = [0, 1].map(|i| p.project().tracks[i].regions[0].id);
                p.act(Action::MuteRegion {
                    region: regions[0],
                    muted: true,
                });
                p.act(Action::DeleteRegion { region: regions[1] });
            })],
            &[3, 4],
        ),
        ("a live guitar", vec![sound(0, guitar)], &[2, 3, 4]),
        ("one with keys", vec![sound(0, with_guitar)], &[1, 2, 3, 4]),
        (
            "a sound with its level at zero",
            vec![sound(0, silent)],
            &[2, 3, 4],
        ),
    ];
    for (what, changes, expected) in cases {
        let before = p.s.to_json();
        changes.iter().for_each(|change| change(&mut p));
        let files = p.s.track_files(RATE).unwrap();
        let places: Vec<usize> = names(&files)
            .iter()
            .map(|n| n[..2].parse().unwrap())
            .collect();
        assert_eq!(places, expected, "{what}");

        let song = loaded(&p.s);
        for (i, track) in song.tracks.iter().enumerate() {
            let mut heard = false;
            rh_engine::render_track(&song, track.id, RATE as f32, |l, r| {
                heard |= l.iter().chain(r).any(|x| *x != 0.0);
                !heard
            });
            assert_eq!(heard, expected.contains(&(i + 1)), "track {} {what}", i + 1);
        }
        p.act(Action::LoadProject { json: before });
    }
}

#[test]
fn what_is_left_out_is_named() {
    let mut p = short_song();
    let tracks: Vec<_> = p.project().tracks.iter().map(|t| t.id).collect();
    for (track, name) in tracks
        .iter()
        .zip(["Same", "CON", "Same", "Kit: loud/quiet"])
    {
        p.act(Action::RenameTrack {
            track: *track,
            name: name.into(),
        });
    }
    p.act(Action::RenameProject {
        name: "Con.fire?".into(),
    });
    let files = p.s.track_files(RATE).unwrap();
    assert_eq!(files.folder(), "Con.fire song tracks");
    let all = [
        "01 Same.wav",
        "02 CON.wav",
        "03 Same.wav",
        "04 Kit loud quiet.wav",
    ];
    assert_eq!(names(&files), all);

    mix(&mut p, 2, |m| m.solo = true);
    let files = p.s.track_files(RATE).unwrap();
    assert_eq!(names(&files), ["03 Same.wav"]);
    assert_eq!(
        files.summary(),
        "Made 1 audio file. Left out, because they are silent in the mix: Same, CON, Kit: loud/quiet."
    );
}

#[test]
fn without_anything_to_hear_there_are_reasons_instead_of_files() {
    for template in [Template::Empty, Template::JustPlay] {
        let p = Player::new(template);
        assert_eq!(p.s.track_files(RATE).err(), Some(NOTHING_TO_EXPORT));
        assert!(p.s.export_wav(RATE).is_empty(), "nor is there a mix");
    }
    let mut p = short_song();
    p.act(Action::SetMaster { volume: 0.0 });
    let reason = p.s.track_files(RATE).err().unwrap();
    assert!(
        reason.contains("Check Mute, Solo and the faders"),
        "{reason}"
    );
}

#[test]
fn it_can_be_stopped_and_later_edits_do_not_matter() {
    let mut p = short_song();
    let mut files = p.s.track_files(RATE).unwrap();
    let mut other = p.s.track_files(RATE).unwrap();
    p.act(Action::NewProject {
        template: Template::Empty,
    });
    let (mut wav, mut asked) = (vec![1, 2, 3], 0);
    let made = files.make(&mut wav, || {
        asked += 1;
        asked < 5
    });
    assert_eq!((made, asked, wav.len()), (Made::Stopped, 5, 0));
    assert_eq!(files.now().unwrap().number, 1, "it can be made again");
    assert_eq!(files.make(&mut wav, || true), Made::File);
    let mut same = vec![];
    other.make(&mut same, || true);
    assert!(wav == same);
}
