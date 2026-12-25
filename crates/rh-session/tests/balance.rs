//! How loud the drummer and the ready-made song are, measured the way ears judge it.

use rh_lab as lab;
use rh_model::*;
use rh_session::{catalog, Session};

const RATE: f32 = 48_000.0;

struct Heard {
    /// LUFS.
    loudness: f32,
    /// dBFS.
    peak: f32,
}

fn listen(session: &Session) -> Heard {
    let Some(EngineCmd::Load { project }) = session.full_sync().into_iter().next() else {
        panic!("a full sync starts with everything")
    };
    let sound = rh_engine::render_project(&project, RATE);
    let side = |i: usize| -> Vec<f32> { sound.iter().skip(i).step_by(2).copied().collect() };
    let (l, r) = (side(0), side(1));
    Heard {
        loudness: lab::loudness(&l, &r, RATE),
        peak: lab::db(lab::peak(&sound)),
    }
}

fn session(template: Template) -> Session {
    let mut s = Session::new();
    s.dispatch(Action::NewProject { template });
    s
}

/// Every groove as the app lays it down, and the sound it chose for it.
fn grooves() -> Vec<(String, String, Heard)> {
    let grooves = catalog().grooves.into_iter();
    grooves
        .map(|g| {
            let mut s = session(Template::Empty);
            s.dispatch(Action::SetTempo { bpm: g.tempo });
            s.dispatch(Action::AddGroove {
                groove: g.id.clone(),
                start: 0,
                bars: 8,
            });
            let heard = listen(&s);
            println!(
                "{:<20} {:>6.1} LUFS, peak {:>5.1} dB",
                g.id, heard.loudness, heard.peak
            );
            let kit = s.view().project.tracks[0].patch.id.clone();
            (g.id, kit, heard)
        })
        .collect()
}

#[test]
fn grooves_are_equally_loud() {
    let all = grooves();
    let mut levels: Vec<f32> = all.iter().map(|g| g.2.loudness).collect();
    levels.sort_by(f32::total_cmp);
    let typical = levels[levels.len() / 2];
    for (id, kit, heard) in &all {
        let off = heard.loudness - typical;
        assert!(off.abs() <= 3.0, "{id} is {off:+.1} dB from the others");
        assert!(heard.peak <= 0.0, "{id} peaks at {:.1} dB", heard.peak);
        for (other, _, theirs) in all.iter().filter(|g| g.1 == *kit) {
            let apart = heard.loudness - theirs.loudness;
            assert!(apart.abs() <= 2.0, "{id} is {apart:+.1} dB from {other}");
        }
    }
}

/// The song with only the tracks that `play` says.
fn part(song: &Session, play: impl Fn(&Track) -> bool) -> Heard {
    let mut s = Session::new();
    s.dispatch(Action::LoadProject {
        json: song.to_json(),
    });
    for t in s.view().project.tracks.clone() {
        let mix = Mix {
            mute: !play(&t),
            ..t.mix
        };
        s.dispatch(Action::SetMix { track: t.id, mix });
    }
    listen(&s)
}

/// The ready-made song with somebody playing along: a ninth chord every half bar, as firmly as this
/// guitar is played on average.
fn with_a_player() -> Session {
    const CHORDS: [[u8; 5]; 4] = [
        [50, 61, 64, 66, 69],
        [49, 59, 64, 66, 68],
        [47, 57, 61, 62, 66],
        [52, 57, 62, 66, 69],
    ];
    let mut s = session(Template::SlowSoul);
    let track = s.view().project.tracks[0].id;
    s.dispatch(Action::AddRegion {
        track,
        start: 0,
        len: 8 * 4 * PPQ,
    });
    let region = s.view().project.tracks[0].regions[0].id;
    for half in 0..16 {
        for (i, key) in CHORDS[half as usize / 2 % 4].into_iter().enumerate() {
            let note = NewNote {
                start: half * 2 * PPQ + i as Tick * 10,
                len: 2 * PPQ - 60,
                key,
                vel: 75,
                string: 0,
            };
            s.dispatch(Action::AddNote { region, note });
        }
    }
    s
}

#[test]
fn the_ready_made_song_is_balanced() {
    let song = session(Template::SlowSoul);
    let all = listen(&song);
    println!("all: {:.1} LUFS, peak {:.1} dB", all.loudness, all.peak);
    let tracks = &song.view().project.tracks;
    let parts: Vec<(&Track, f32)> = tracks
        .iter()
        .filter(|t| !t.regions.is_empty())
        .map(|t| (t, part(&song, |x| x.id == t.id).loudness - all.loudness))
        .collect();
    for (t, level) in &parts {
        println!("{:<20} {level:+.1} dB against the mix", t.name);
    }
    let level = |c: Category| {
        let part = parts.iter().find(|(t, _)| t.patch.category == c);
        part.expect("a part").1
    };
    // Room for the keys the player adds: the pad lies underneath, bass and drums carry it.
    assert!((-9.0..=-1.0).contains(&level(Category::Bass)));
    assert!((-9.0..=-1.0).contains(&level(Category::Drums)));
    assert!((-16.0..=-5.0).contains(&level(Category::Pads)));
    assert!((-26.0..=-14.0).contains(&all.loudness), "{}", all.loudness);
    assert!(all.peak <= -3.0, "no room for playing along: {}", all.peak);

    // With the player's chords on top: in front of the band, but not alone.
    let jam = with_a_player();
    let keys = part(&jam, |t| t.patch.category == Category::Keys).loudness - all.loudness;
    let together = listen(&jam);
    println!("the player: {keys:+.1} dB against the band");
    println!(
        "together: {:.1} LUFS, peak {:.1} dB",
        together.loudness, together.peak
    );
    assert!((-1.0..=5.0).contains(&keys), "{keys}");
    assert!(together.peak <= -0.5, "{}", together.peak);
}
