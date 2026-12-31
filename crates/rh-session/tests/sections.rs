//! Sections: marks in time, and slices of the whole song that are copied, put in and taken out. Whatever is not
//! touched sounds as before.

mod common;

use common::*;
use rh_model::*;
use std::collections::HashSet;

/// Notes heard so little before a bar line, and over it, belong to what begins there.
const EARLY: Tick = 120;

type Heard = Vec<(Tick, Tick, u8)>;

fn heard(p: &Player) -> Vec<Heard> {
    let tracks = p.project().tracks.iter();
    tracks.map(|t| played(&p.s, t.id)).collect()
}

/// A track with everything that makes cutting hard: loops, tidy timing, blocks off the bar line and hidden notes.
fn any_track(rng: &mut Rng, bar: Tick, id: &mut u32) -> Vec<Region> {
    let mut regions = vec![];
    let mut from = rng.range(0, 2) * bar;
    while from < 24 * bar && regions.len() < 7 {
        if rng.chance(3) {
            from += rng.range(0, bar);
        }
        let len = match rng.below(3) {
            0 => rng.range(60, 5 * bar),
            _ => rng.range(1, 9) * bar,
        };
        *id += 1;
        let mut r = region(*id, from, len);
        r.content_len = match rng.below(4) {
            0 => bar * rng.range(1, 4),
            1 => rng.range(200, 2 * bar),
            2 => len + rng.range(0, bar),
            _ => len,
        };
        r.muted = rng.chance(9);
        r.transpose = rng.range(-12, 13) as i8;
        if rng.chance(2) {
            r.quantize = Quantize {
                grid: rng.pick(&[240, 320, 480, 960, 1920, 3840]).unwrap(),
                strength: rng.pick(&[0.0, 0.3, 0.8, 1.0, 1.0]).unwrap(),
                swing: rng.pick(&[0.0, 0.0, 0.5, 1.0]).unwrap(),
            };
        }
        for _ in 0..rng.range(0, 30) {
            *id += 1;
            // Mostly a little beside the beat, as people play.
            let beat = rng.range(0, r.content_len / 240 + 1) * 240;
            let start = beat + rng.range(-110, 111);
            let start = start.clamp(0, r.content_len - 1);
            let len = rng.pick(&[20, 120, 400, 1500, 9000]).unwrap();
            r.notes.push(note(*id, start, len, rng.range(40, 80) as u8));
        }
        r.notes.sort_by_key(|n| (n.start, n.key, n.id));
        from += len;
        regions.push(r);
    }
    regions
}

/// Where a note that was heard before should be heard now, `None` if it went.
type Way<'a> = &'a dyn Fn(Tick) -> Option<Tick>;

/// Every note of `before` that begins in `from..to` goes the `way`, with the end it had or the one that `to` gives
/// it. Around the edges themselves either side may have it.
fn check_slice(before: &Heard, after: &Heard, (from, to): (Tick, Tick), way: Way, what: &str) {
    let inside = |at: Tick| (from..to - EARLY).contains(&at);
    let mut expected: Heard = vec![];
    for (start, end, key) in before.iter().filter(|n| inside(n.0)) {
        if let Some(at) = way(*start) {
            expected.push((at, at + end - start, *key));
        }
    }
    let Some(first) = way(from) else { return };
    let there = |at: Tick| inside(at - first + from);
    let found: Heard = after.iter().filter(|n| there(n.0)).copied().collect();
    let starts = |notes: &Heard| -> Vec<(Tick, u8)> {
        let mut starts: Vec<_> = notes.iter().map(|n| (n.0, n.2)).collect();
        starts.sort_unstable();
        starts
    };
    assert_eq!(starts(&found), starts(&expected), "{what}");
    let edge = to.saturating_add(first - from);
    let ends = |notes: &Heard| -> Vec<Tick> {
        // How long before the edge a note is cut depends on what comes there.
        let end = |n: &(Tick, Tick, u8)| n.1.min(edge.saturating_sub(EARLY));
        let mut ends: Vec<_> = notes.iter().map(end).collect();
        ends.sort_unstable();
        ends
    };
    assert_eq!(ends(&found), ends(&expected), "ends of {what}");
}

#[test]
fn whatever_is_not_touched_sounds_as_before() {
    let count = std::env::var("CHAOS").ok().and_then(|n| n.parse().ok());
    for seed in 0..count.unwrap_or(150) {
        let rng = &mut Rng(seed);
        let sig = |num, den| TimeSig { num, den };
        let sigs = [sig(4, 4), sig(4, 4), sig(3, 4), sig(7, 8), sig(5, 4)];
        let sig = rng.pick(&sigs).unwrap();
        let bar = sig.bar_ticks();
        let mut id = 100;
        let tracks = (0..3).map(|_| any_track(rng, bar, &mut id)).collect();
        let mut song = song(tracks);
        song.time_sig = sig;
        let mut p = open(&song);
        let (a, b) = (rng.range(0, 12), rng.range(13, 22));
        let (from, to) = (a * bar, b * bar);
        mark(&mut p, &[(from, "Chorus"), (to, "Ending")]);
        let marked = p.project().clone();
        let before = heard(&p);
        let what = section(&p, "Chorus");
        let len = to - from;
        let same: Way = &Some;
        let later: Way = &|at| Some(at + len);
        let earlier: Way = &|at| Some(at - len);

        // Twice in a row, then the copy goes again.
        p.act(Action::Duplicate { what: what.clone() });
        let twice = heard(&p);
        for (was, is) in before.iter().zip(&twice) {
            check_slice(was, is, (0, from), same, &format!("before, seed {seed}"));
            check_slice(was, is, (from, to), same, &format!("original, seed {seed}"));
            check_slice(was, is, (from, to), later, &format!("copy, seed {seed}"));
            let rest = (to, Tick::MAX);
            check_slice(was, is, rest, later, &format!("rest, seed {seed}"));
        }
        let made = p.s.view().made.clone().unwrap();
        p.act(Action::Delete { what: made });
        for (was, is) in before.iter().zip(&heard(&p)) {
            check_slice(was, is, (0, to), same, &format!("back, seed {seed}"));
            let rest = (to, Tick::MAX);
            check_slice(was, is, rest, same, &format!("back after, seed {seed}"));
        }
        p.act(Action::Undo);
        p.act(Action::Undo);
        assert_same(p.project(), &marked);

        p.act(Action::Cut { what });
        for (was, is) in before.iter().zip(&heard(&p)) {
            check_slice(
                was,
                is,
                (0, from),
                same,
                &format!("before cut, seed {seed}"),
            );
            // An early first beat that would now be before the song begins with it.
            let rest = (to + Tick::from(a == 0), Tick::MAX);
            check_slice(was, is, rest, earlier, &format!("after cut, seed {seed}"));
        }
        // And in again somewhere else.
        let at = rng.range(0, 20) * bar;
        let cut = heard(&p);
        p.act(Action::Paste { at });
        for ((was, all), is) in cut.iter().zip(&before).zip(&heard(&p)) {
            check_slice(
                was,
                is,
                (0, at),
                same,
                &format!("before paste, seed {seed}"),
            );
            check_slice(
                was,
                is,
                (at, Tick::MAX),
                later,
                &format!("after paste, seed {seed}"),
            );
            let there: Way = &|t| Some(t - from + at);
            let slice = (from + Tick::from(at == 0), to);
            check_slice(all, is, slice, there, &format!("pasted, seed {seed}"));
        }
        p.act(Action::Undo);
        p.act(Action::Undo);
        assert_same(p.project(), &marked);
    }
}

const REPLACED: &str = "This replaced part of another block. Undo brings it back.";
const TOO_EARLY: &str = "Notes that would come before the first bar were left out.";

/// A track whose notes crowd round the bar lines.
fn busy_edges(rng: &mut Rng, bar: Tick, id: &mut u32) -> Vec<Region> {
    let mut out = vec![];
    let mut at = rng.range(0, 3) * bar;
    while at < 24 * bar {
        let mut next = || {
            *id += 1;
            *id
        };
        let len = rng.range(1, 9) * bar;
        let mut r = region(next(), at, len);
        r.muted = rng.chance(12);
        r.transpose = rng.pick(&[0, 0, -30, 45]).unwrap();
        if rng.chance(3) {
            r.content_len = rng.range(1, 3) * bar;
        }
        if rng.chance(3) {
            r.quantize = Quantize {
                grid: rng.pick(&[240, 320, 480, 960]).unwrap(),
                strength: rng.pick(&[1.0, 0.5]).unwrap(),
                swing: rng.pick(&[0.0, 0.0, 0.6]).unwrap(),
            };
        }
        for line in 0..=r.content_len / bar {
            for _ in 0..rng.below(4) {
                let start = line * bar + rng.range(-200, 100);
                if (0..r.content_len).contains(&start) {
                    let len = rng.pick(&[20, 60, 100, 240, 960]).unwrap();
                    let key = 30 + rng.below(80) as u8;
                    r.notes.push(note(next(), start, len, key));
                }
            }
        }
        r.notes.sort_by_key(|n| (n.start, n.key, n.id));
        at += len + rng.range(0, 2) * bar;
        out.push(r);
    }
    out
}

/// No note goes missing round the edges either, however short it is and whatever begins there.
#[test]
fn nothing_is_lost_round_the_edges_without_a_word() {
    let count = std::env::var("CHAOS").ok().and_then(|n| n.parse().ok());
    let mut told = 0;
    let count = count.unwrap_or(1500);
    for seed in 0..count {
        let rng = &mut Rng(seed);
        let sig = |num, den| TimeSig { num, den };
        let sig = rng.pick(&[sig(4, 4), sig(3, 4), sig(7, 8)]).unwrap();
        let bar = sig.bar_ticks();
        let mut song = song(vec![vec![], busy_edges(rng, bar, &mut 100)]);
        song.time_sig = sig;
        let mut p = open(&song);
        let (from, to) = (rng.range(0, 10) * bar, rng.range(11, 20) * bar);
        mark(&mut p, &[(from, "Chorus"), (to, "Ending")]);
        let before = played(&p.s, 2);
        // What begins a hair before a bar line and rings over it belongs to what begins there, and so does
        // everything after it.
        let belongs = |edge: Tick| {
            let early = |n: &&(Tick, Tick, u8)| (edge - EARLY..edge).contains(&n.0) && n.1 > edge;
            before
                .iter()
                .filter(early)
                .map(|n| n.0)
                .min()
                .unwrap_or(edge)
        };
        let (first, last) = (belongs(from), belongs(to));
        let len = to - from;
        let what = section(&p, "Chorus");
        let delete = rng.chance(2);
        let mut expected: Vec<(Tick, u8)> = vec![];
        for (at, _, key) in &before {
            if delete {
                expected.extend((*at < first).then_some((*at, *key)));
                expected.extend((*at >= last).then_some(((*at - len).max(0), *key)));
            } else {
                expected.extend((*at < last).then_some((*at, *key)));
                expected.extend((*at >= first).then_some((*at + len, *key)));
            }
        }
        p.act(match delete {
            true => Action::Delete { what },
            false => Action::Duplicate { what },
        });
        let after = played(&p.s, 2).into_iter().map(|n| (n.0, n.2));
        let after: HashSet<(Tick, u8)> = after.collect();
        let expected: HashSet<(Tick, u8)> = expected.into_iter().collect();
        let what = format!("seed {seed}, delete {delete}, {from} to {to}");
        let extra: Vec<_> = after.difference(&expected).collect();
        assert!(extra.is_empty(), "{what}: {extra:?} is new");
        let lost: Vec<_> = expected.difference(&after).collect();
        if p.notice().is_empty() {
            assert!(lost.is_empty(), "{what}: {lost:?} is gone");
        } else {
            told += 1;
            let edges = [from, to, to + len];
            let at_edge = |at: Tick| edges.iter().any(|e| (e - EARLY..=*e).contains(&at));
            assert!(
                lost.iter().all(|n| at_edge(n.0)),
                "{what}: {lost:?} is gone"
            );
        }
    }
    println!("{told} of {count} times something could not be kept");
    assert!(told * 20 < count, "that is a rare thing");
}

/// Blocks of so many bars with one long note in every bar, on two tracks.
fn verse_and_chorus() -> Player {
    let bars = |id: RegionId, from: Tick, to: Tick| {
        let mut r = region(id, from * BAR, (to - from) * BAR);
        let on_bar = |i: Tick| note(id + 1 + i as u32, i * BAR, 960, 48 + (from + i) as u8);
        r.notes = (0..to - from).map(on_bar).collect();
        r
    };
    let drums = vec![bars(100, 0, 16)];
    let bass = vec![bars(200, 0, 4), bars(300, 4, 8), bars(400, 8, 16)];
    let mut p = open(&song(vec![drums, bass]));
    mark(
        &mut p,
        &[(0, "Verse"), (4 * BAR, "Chorus"), (8 * BAR, "Ending")],
    );
    p
}

/// In which bar of the old song the music of each bar comes from, by what is heard on its first beat.
fn order(p: &Player, track: TrackId) -> Vec<Option<Tick>> {
    let notes = played(&p.s, track);
    let bars = notes.iter().map(|n| n.0 / BAR + 1).max().unwrap_or(0);
    let on_bar = |bar: Tick| notes.iter().find(|n| n.0 == bar * BAR);
    (0..bars)
        .map(|bar| on_bar(bar).map(|n| n.2 as Tick - 48))
        .collect()
}

fn from(parts: &[std::ops::Range<Tick>]) -> Vec<Option<Tick>> {
    parts.iter().cloned().flatten().map(Some).collect()
}

fn named(list: &[(&str, Tick, Tick)]) -> Vec<(String, Tick, Tick)> {
    list.iter()
        .map(|(n, a, b)| (n.to_string(), *a, *b))
        .collect()
}

// ---------------------------------------------------------------- marks

#[test]
fn a_section_lasts_until_the_next_one_or_to_the_end_of_the_music() {
    let mut p = verse_and_chorus();
    assert_eq!(
        sections(&p),
        named(&[("Verse", 0, 4), ("Chorus", 4, 8), ("Ending", 8, 16)])
    );
    // Music that ends within a bar ends the section with that bar, and one without any music is a bar long.
    p.act(Action::ResizeRegion {
        region: 400,
        len: 6 * BAR + 10,
    });
    p.act(Action::ResizeRegion {
        region: 100,
        len: BAR,
    });
    assert_eq!(sections(&p)[2], ("Ending".into(), 8, 15));
    mark(&mut p, &[(20 * BAR, "Coda")]);
    assert_eq!(
        sections(&p)[2..],
        named(&[("Ending", 8, 20), ("Coda", 20, 21)])
    );
    let song = p.project().clone();
    p.act(Action::Undo);
    assert_eq!(sections(&p).len(), 3);
    p.act(Action::Redo);
    assert_same(p.project(), &song);
}

#[test]
fn a_mark_goes_to_the_start_of_the_bar_and_one_bar_has_one_mark() {
    let mut p = verse_and_chorus();
    mark(&mut p, &[(5 * BAR - 1, "  Hook\n"), (13 * BAR + 5, "Coda")]);
    assert_eq!(p.s.view().undo_label, "Add section");
    let marked = [
        ("Verse", 0, 4),
        ("Hook", 4, 8),
        ("Ending", 8, 13),
        ("Coda", 13, 16),
    ];
    assert_eq!(sections(&p), named(&marked));
    // The same name again is nothing to undo.
    let before = p.s.view().clone();
    mark(&mut p, &[(4 * BAR, "Hook")]);
    assert_eq!(p.s.view(), &before);
    mark(&mut p, &[(Tick::MAX, "Far out")]);
    let last = sections(&p).pop().unwrap();
    assert_eq!((last.1, last.2), (1999, 2000));
}

#[test]
fn a_mark_without_a_name_ends_the_section_before_it() {
    let mut p = verse_and_chorus();
    mark(&mut p, &[(6 * BAR, " \n ")]);
    assert_eq!(p.s.view().undo_label, "End section");
    let ended = [
        ("Verse", 0, 4),
        ("Chorus", 4, 6),
        ("", 6, 8),
        ("Ending", 8, 16),
    ];
    assert_eq!(sections(&p), named(&ended));
    // Where no section goes on there is none to end.
    let before = p.s.view().clone();
    mark(&mut p, &[(7 * BAR, "")]);
    assert_eq!(p.s.view(), &before);
    // The chorus goes, and with it the mark that ended it.
    let Chosen::Section { id: section } = section(&p, "Chorus") else {
        panic!()
    };
    p.act(Action::RemoveSection { section });
    assert_eq!(p.s.view().undo_label, "Remove section name");
    assert_eq!(sections(&p)[..2], named(&[("Verse", 0, 6), ("", 6, 8)]));
    mark(&mut p, &[(0, "")]);
    assert_eq!(sections(&p), named(&[("Ending", 8, 16)]));
    // At the end of the music it keeps what is recorded later out of the ending.
    mark(&mut p, &[(16 * BAR, "")]);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 16 * BAR,
        len: 4 * BAR,
    });
    assert_eq!(sections(&p), named(&[("Ending", 8, 16), ("", 16, 20)]));
}

#[test]
fn a_section_keeps_its_name_when_the_new_one_is_blank() {
    let mut p = verse_and_chorus();
    let Chosen::Section { id: section } = section(&p, "Chorus") else {
        panic!()
    };
    let mut rename = |name: &str| {
        let name = name.to_owned();
        p.act(Action::RenameSection { section, name });
        sections(&p)[1].0.clone()
    };
    assert_eq!(rename("Hook"), "Hook");
    assert_eq!(rename("Hook 2"), "Hook 2");
    for blank in ["", "   ", "\n\t", "\u{200b}"] {
        assert_eq!(rename(blank), "Hook 2");
    }
    assert_eq!(rename(&"x".repeat(300)).len(), 80);
    // Typing a name is one step.
    p.act(Action::Undo);
    assert_eq!(sections(&p)[1].0, "Chorus");
}

#[test]
fn a_mark_moves_between_its_neighbours_and_takes_no_music_along() {
    let mut p = verse_and_chorus();
    let before = p.project().clone();
    let Chosen::Section { id: section } = section(&p, "Chorus") else {
        panic!()
    };
    let mut go = |start: Tick| {
        p.act(Action::MoveSection { section, start });
        sections(&p)[1].1
    };
    assert_eq!(go(6 * BAR + 1000), 6);
    assert_eq!(go(5 * BAR - 1000), 5);
    assert_eq!(go(0), 1);
    assert_eq!(go(Tick::MIN), 1);
    assert_eq!(go(Tick::MAX), 7);
    assert_eq!(p.s.view().undo_label, "Move section");
    assert_eq!(p.project().tracks, before.tracks);
    p.act(Action::EndGesture);
    p.act(Action::Undo);
    assert_same(p.project(), &before);
    // Back where it came from is nothing to undo.
    let label = p.s.view().undo_label.clone();
    for bar in [5, 6, 4] {
        let start = bar * BAR;
        p.act(Action::MoveSection { section, start });
    }
    assert_same(p.project(), &before);
    assert_eq!(p.s.view().undo_label, label);
}

#[test]
fn there_is_a_most_of_sections() {
    let mut p = open(&song(vec![vec![]]));
    for i in 0..MAX_SECTIONS as Tick {
        mark(&mut p, &[(i * BAR, "Part")]);
    }
    assert_eq!(sections(&p).len(), 128);
    let before = p.project().clone();
    mark(&mut p, &[(500 * BAR, "One more")]);
    assert_eq!(
        p.notice(),
        "A song can hold 128 sections. Remove one to make room."
    );
    p.act(Action::Duplicate {
        what: section(&p, "Part"),
    });
    assert_eq!(
        p.notice(),
        "A song can hold 128 sections. Remove one to make room."
    );
    assert_same(p.project(), &before);
    // Another name for one that is there is fine.
    mark(&mut p, &[(5 * BAR, "Chorus")]);
    assert_eq!((p.notice(), sections(&p)[5].0.as_str()), ("", "Chorus"));
}

#[test]
fn another_time_signature_reads_marks_at_the_nearest_bar_line() {
    let mut p = verse_and_chorus();
    mark(&mut p, &[(9 * BAR, "Coda")]);
    let before = p.project().clone();
    let sig = |p: &mut Player, num, den| {
        let sig = TimeSig { num, den };
        p.act(Action::SetTimeSig { sig });
        p.act(Action::EndGesture);
    };
    // Bars of 2880 ticks: 15360 is nearest to 14400, 30720 to 31680, and 34560 is one.
    sig(&mut p, 3, 4);
    let read = [
        ("Verse", 0, 5),
        ("Chorus", 5, 11),
        ("Ending", 11, 12),
        ("Coda", 12, 22),
    ];
    assert_eq!(sections(&p), named(&read));
    assert_eq!(p.project().sections, before.sections, "nothing has moved");
    // Bars of 15360: the last two meet, and the later one counts.
    sig(&mut p, 16, 4);
    assert_eq!(
        sections(&p),
        named(&[("Verse", 0, 1), ("Chorus", 1, 2), ("Coda", 2, 4)])
    );
    sig(&mut p, 4, 4);
    assert_same(p.project(), &before);
    // Once something is done to them they are where they were shown.
    sig(&mut p, 3, 4);
    p.act(Action::Delete {
        what: section(&p, "Chorus"),
    });
    assert_eq!(
        sections(&p),
        named(&[("Verse", 0, 5), ("Ending", 5, 6), ("Coda", 6, 16)])
    );
    let bar = 3 * PPQ;
    let starts: Vec<Tick> = p.project().sections.iter().map(|s| s.start).collect();
    assert_eq!(starts, [0, 5 * bar, 6 * bar]);
}

// ---------------------------------------------------------------- whole sections

#[test]
fn a_chorus_is_repeated_and_the_rest_makes_room() {
    let mut p = verse_and_chorus();
    let before = p.project().clone();
    p.act(Action::Copy {
        what: section(&p, "Chorus"),
    });
    let clip = ClipInfo {
        name: "Chorus".into(),
        section: true,
        regions: 2,
        len: 4 * BAR,
    };
    assert_eq!(p.s.view().clip.as_ref(), Some(&clip));
    assert_same(p.project(), &before);

    // A tap on Ending puts the playhead there.
    p.act(Action::Paste { at: 8 * BAR + 100 });
    assert_eq!(p.s.view().undo_label, "Paste section");
    let pasted = [
        ("Verse", 0, 4),
        ("Chorus", 4, 8),
        ("Chorus", 8, 12),
        ("Ending", 12, 20),
    ];
    assert_eq!(sections(&p), named(&pasted));
    for track in [1, 2] {
        assert_eq!(order(&p, track), from(&[0..8, 4..8, 8..16]));
    }
    let made = p.s.view().made.clone().unwrap();
    assert_eq!(
        made,
        Chosen::Section {
            id: p.s.view().sections[2].id
        }
    );
    assert_eq!(p.notice(), "", "nothing was replaced");
    let after = p.project().clone();
    p.act(Action::Undo);
    assert_same(p.project(), &before);
    p.act(Action::Redo);
    assert_same(p.project(), &after);

    // Duplicate goes on from the copy it has made.
    p.act(Action::Undo);
    let mut what = section(&p, "Verse");
    for _ in 0..2 {
        p.act(Action::Duplicate { what });
        what = p.s.view().made.clone().unwrap();
    }
    assert_eq!(p.s.view().undo_label, "Duplicate section");
    assert_eq!(order(&p, 2), from(&[0..4, 0..4, 0..16]));
    let starts: Vec<Tick> = sections(&p).iter().map(|s| s.1).collect();
    assert_eq!(starts, [0, 4, 8, 12, 16]);
    assert_eq!(
        what,
        Chosen::Section {
            id: p.s.view().sections[2].id
        }
    );
}

#[test]
fn cut_and_paste_move_a_section() {
    let mut p = verse_and_chorus();
    p.act(Action::Cut {
        what: section(&p, "Chorus"),
    });
    assert_eq!(p.s.view().undo_label, "Cut section");
    assert_eq!(sections(&p), named(&[("Verse", 0, 4), ("Ending", 4, 12)]));
    assert_eq!(order(&p, 1), from(&[0..4, 8..16]));
    p.act(Action::Paste { at: 0 });
    assert_eq!(order(&p, 1), from(&[4..8, 0..4, 8..16]));
    assert_eq!(
        sections(&p),
        named(&[("Chorus", 0, 4), ("Verse", 4, 8), ("Ending", 8, 16)])
    );
    p.act(Action::Delete {
        what: section(&p, "Verse"),
    });
    assert_eq!(p.s.view().undo_label, "Delete section");
    assert_eq!(order(&p, 2), from(&[4..8, 8..16]));
}

#[test]
fn a_section_pasted_into_another_splits_it() {
    let mut p = verse_and_chorus();
    p.act(Action::Copy {
        what: section(&p, "Verse"),
    });
    p.act(Action::Paste { at: 6 * BAR });
    assert_eq!(order(&p, 1), from(&[0..6, 0..4, 6..16]));
    let split = [
        ("Verse", 0, 4),
        ("Chorus", 4, 6),
        ("Verse", 6, 10),
        ("Chorus", 10, 12),
        ("Ending", 12, 20),
    ];
    assert_eq!(sections(&p), named(&split));
}

#[test]
fn a_section_pasted_where_none_goes_on_ends_where_it_did() {
    let mut p = verse_and_chorus();
    p.act(Action::Copy {
        what: section(&p, "Chorus"),
    });
    for name in ["Verse", "Chorus"] {
        let Chosen::Section { id: section } = section(&p, name) else {
            panic!()
        };
        p.act(Action::RemoveSection { section });
    }
    assert_eq!(sections(&p), named(&[("Ending", 8, 16)]));
    p.act(Action::Paste { at: 2 * BAR });
    let one = [("Chorus", 2, 6), ("", 6, 12), ("Ending", 12, 20)];
    assert_eq!(sections(&p), named(&one));
    // Behind the end of the music it needs no mark to end it, unless it ends with silence.
    p.act(Action::Paste { at: 20 * BAR });
    assert_eq!(
        sections(&p)[2..],
        named(&[("Ending", 12, 20), ("Chorus", 20, 24)])
    );
    p.act(Action::Undo);
    let track = 1;
    mark(&mut p, &[(30 * BAR, "Quiet"), (33 * BAR, "Coda")]);
    p.act(Action::AddRegion {
        track,
        start: 30 * BAR,
        len: BAR,
    });
    p.act(Action::Copy {
        what: section(&p, "Quiet"),
    });
    p.act(Action::Paste { at: 40 * BAR });
    let end = [
        ("Quiet", 30, 33),
        ("Coda", 33, 40),
        ("Quiet", 40, 43),
        ("", 43, 44),
    ];
    assert_eq!(sections(&p)[3..], named(&end));
}

#[test]
fn an_empty_section_is_copied_as_empty_bars() {
    let mut p = open(&song(vec![vec![region(10, 4 * BAR, BAR)]]));
    mark(&mut p, &[(0, "Silence"), (2 * BAR, "Riff")]);
    p.act(Action::Duplicate {
        what: section(&p, "Silence"),
    });
    assert_eq!(p.project().tracks[0].regions[0].start, 6 * BAR);
    assert_eq!(
        sections(&p),
        named(&[("Silence", 0, 2), ("Silence", 2, 4), ("Riff", 4, 7)])
    );
}

#[test]
fn a_drum_block_through_the_whole_song_is_copied_only_where_the_chorus_is() {
    let mut drums = region(10, 0, 32 * BAR);
    drums.content_len = 2 * BAR;
    drums.notes = (0..16)
        .map(|i| note(11 + i, i as Tick * 480, 120, 36 + i as u8))
        .collect();
    let mut p = open(&song(vec![vec![drums]]));
    mark(&mut p, &[(9 * BAR, "Chorus"), (12 * BAR, "Ending")]);
    let before = played(&p.s, 1);
    p.act(Action::Copy {
        what: section(&p, "Chorus"),
    });
    assert_eq!(
        p.project().tracks[0].regions.len(),
        1,
        "a copy cuts nothing"
    );
    p.act(Action::Paste { at: 12 * BAR });
    let mut expected: Heard = vec![];
    for (start, end, key) in before {
        let mut add = |by: Tick| expected.push((start + by, end + by, key));
        if start < 12 * BAR {
            add(0);
        }
        if (9 * BAR..12 * BAR).contains(&start) {
            add(3 * BAR);
        }
        if start >= 12 * BAR {
            add(3 * BAR);
        }
    }
    expected.sort_unstable();
    assert_eq!(played(&p.s, 1), expected);
    // It is still a loop on either side.
    let lens = p.project().tracks[0].regions.iter().map(|r| r.content_len);
    assert!(lens.into_iter().all(|len| len == 2 * BAR));
}

#[test]
fn a_ringing_note_ends_at_the_cut_with_the_bend_it_has() {
    let mut r = region(10, 0, 8 * BAR);
    let mut long = note(11, 3 * BAR, 2 * BAR, 60);
    long.bends = vec![
        Point { at: 0, value: 0.0 },
        Point {
            at: 2 * BAR,
            value: 2.0,
        },
    ];
    long.expr = vec![Point { at: 0, value: 0.4 }];
    r.notes = vec![long.clone(), note(12, 6 * BAR, 480, 62)];
    let mut p = open(&song(vec![vec![r]]));
    let before = p.project().clone();
    mark(&mut p, &[(4 * BAR, "Chorus")]);
    p.act(Action::Duplicate {
        what: section(&p, "Chorus"),
    });
    // Nothing is cut where the chorus begins, and the copy begins without the note.
    let again = [6 * BAR, 10 * BAR].map(|at| (at, at + 480, 62));
    let whole = (3 * BAR, 5 * BAR, 60);
    assert_eq!(played(&p.s, 1), [vec![whole], again.to_vec()].concat());
    p.act(Action::Undo);
    p.act(Action::Delete {
        what: section(&p, "Chorus"),
    });
    assert_eq!(played(&p.s, 1), [(3 * BAR, 4 * BAR, 60)]);
    assert_eq!(p.project().tracks[0].regions[0].notes, [long]);
    p.act(Action::Undo);
    p.act(Action::Undo);
    assert_same(p.project(), &before);
}

/// Up a whole tone within half a beat, as heard by somebody who joins so much later.
fn bend(later: Tick) -> Vec<Point> {
    let to = |at: Tick, value| Point { at, value };
    vec![to(0, 0.0), to(480 - later, 2.0)]
}

/// One block over both sections, with a chord so long before the chorus.
fn led_in(by: Tick, len: Tick) -> Player {
    let mut r = region(10, 0, 8 * BAR);
    r.notes = vec![
        note(11, 3 * BAR, BAR + 960, 40),
        note(12, 4 * BAR - by, len, 60),
        note(13, 4 * BAR - by, len, 64),
        note(14, 5 * BAR, 480, 62),
    ];
    r.notes[1].bends = bend(0);
    r.notes.sort_by_key(|n| (n.start, n.key));
    let mut p = open(&song(vec![vec![r]]));
    mark(&mut p, &[(0, "Verse"), (4 * BAR, "Chorus")]);
    p
}

#[test]
fn a_chord_a_hair_before_the_chorus_belongs_to_it() {
    for by in [1, 50, EARLY] {
        let mut p = led_in(by, 960);
        let before = p.project().clone();
        p.act(Action::Duplicate {
            what: section(&p, "Chorus"),
        });
        let chord = |at: Tick| [60, 64].map(|key| (at - by, at - by + 960, key));
        let expected = [
            vec![(3 * BAR, 4 * BAR + 960, 40)],
            chord(4 * BAR).to_vec(),
            vec![(5 * BAR, 5 * BAR + 480, 62)],
            chord(8 * BAR).to_vec(),
            vec![(9 * BAR, 9 * BAR + 480, 62)],
        ]
        .concat();
        assert_eq!(played(&p.s, 1), expected);
        // No note was moved to make this work. The block begins a little earlier instead.
        let copy = &p.project().tracks[0].regions[1];
        assert_eq!((copy.start, copy.notes[0].start), (8 * BAR - by, 0));
        p.act(Action::Undo);
        // Without the chorus the bass ends where the chord began.
        p.act(Action::Cut {
            what: section(&p, "Chorus"),
        });
        assert_eq!(played(&p.s, 1), [(3 * BAR, 4 * BAR - by, 40)]);
        // Without the verse the chord begins with the song, and ends when it did.
        p.act(Action::Undo);
        assert_same(p.project(), &before);
        p.act(Action::Delete {
            what: section(&p, "Verse"),
        });
        let expected = [(0, 960 - by, 60), (0, 960 - by, 64), (BAR, BAR + 480, 62)];
        assert_eq!(played(&p.s, 1), expected);
        let first = &p.project().tracks[0].regions[0].notes[0];
        assert_eq!((first.key, first.bends.clone()), (60, bend(by)));
    }
}

/// The chorus has begun a hair before the bar line since it was cut out, and the verse ends there. As blocks they
/// still count from bar line to bar line.
#[test]
fn blocks_cut_out_of_a_section_stay_on_the_beat() {
    let by = 50;
    let mut p = led_in(by, 960);
    // Room between the verse and the chorus, and after it.
    mark(&mut p, &[(20 * BAR, "Space"), (24 * BAR, "End")]);
    p.act(Action::Copy {
        what: section(&p, "Space"),
    });
    p.act(Action::Paste { at: 4 * BAR });
    let heard = |p: &Player, from: Tick| -> Heard {
        let notes = played(&p.s, 1).into_iter();
        let there = notes.filter(|n| (from - by..from + 4 * BAR - by).contains(&n.0));
        there.map(|n| (n.0 - from, n.1 - from, n.2)).collect()
    };
    let (verse, chorus) = (heard(&p, 0), heard(&p, 8 * BAR));
    assert_eq!((verse.len(), chorus.len()), (1, 3));
    let regions = &p.project().tracks[0].regions;
    assert_eq!(regions[0].start + regions[0].len, 4 * BAR - by);
    assert_eq!(regions[1].start, 8 * BAR - by);
    let ids = [regions[0].id, regions[1].id];
    let block = |i: usize| Chosen::Regions { ids: vec![ids[i]] };
    let start = p.project().clone();

    p.act(Action::Duplicate { what: block(0) });
    assert_eq!((p.notice(), heard(&p, 4 * BAR)), ("", verse.clone()));
    p.act(Action::Duplicate { what: block(1) });
    assert_eq!((p.notice(), heard(&p, 12 * BAR)), ("", chorus.clone()));
    p.act(Action::Undo);
    p.act(Action::Undo);
    assert_same(p.project(), &start);

    p.act(Action::Copy { what: block(1) });
    assert_eq!(p.s.view().clip.as_ref().unwrap().len, 4 * BAR);
    p.act(Action::Paste { at: 4 * BAR });
    assert_eq!((p.notice(), heard(&p, 4 * BAR)), ("", chorus.clone()));
    assert_eq!(heard(&p, 8 * BAR), chorus, "the early chord after it stays");
    // At the start of the song only what is left of the early chord.
    p.act(Action::Paste { at: 0 });
    let first = [(0, 960 - by, 60), (0, 960 - by, 64), (BAR, BAR + 480, 62)];
    assert_eq!(heard(&p, 0), first);
    assert!(p.notice().contains("replaced"), "the verse was there");
    p.act(Action::Undo);
    p.act(Action::Undo);

    // Both together, eight bars and the four in between.
    let what = Chosen::Regions { ids: ids.to_vec() };
    p.act(Action::Duplicate { what });
    assert_eq!((p.notice(), heard(&p, 12 * BAR)), ("", verse));
    assert_eq!(heard(&p, 20 * BAR), chorus);
}

/// The copy begins a hair before the bar line, where the last bar before it still has a short note, or a whole block.
#[test]
fn a_short_note_before_an_early_first_beat_stays() {
    let pickup = (8 * BAR - 80, 8 * BAR - 30, 64);
    for (apart, muted) in [(false, false), (true, false), (true, true)] {
        let mut r = region(10, 0, 12 * BAR);
        r.notes = vec![
            note(11, 0, 960, 40),
            note(12, 4 * BAR - 110, 960, 60),
            note(13, 8 * BAR, 480, 65),
        ];
        let mut track = vec![r];
        if apart {
            // In a block of its own, which is nowhere but in that hair.
            let rest = Region {
                notes: vec![note(23, 0, 480, 65)],
                ..region(20, 8 * BAR, 4 * BAR)
            };
            let mut tiny = region(30, 8 * BAR - 90, 80);
            tiny.muted = muted;
            tiny.notes = vec![note(31, 10, 50, 64)];
            track[0].len = 8 * BAR - 90;
            track.extend([tiny, rest]);
            track[0].notes.pop();
        } else {
            track[0].notes.insert(2, note(14, 8 * BAR - 80, 50, 64));
        }
        let mut p = open(&song(vec![vec![], track]));
        mark(
            &mut p,
            &[(0, "Verse"), (4 * BAR, "Chorus"), (8 * BAR, "End")],
        );
        let before = p.project().clone();
        let what = section(&p, "Chorus");
        p.act(Action::Duplicate { what });
        let later = |n: (Tick, Tick, u8)| (n.0 + 4 * BAR, n.1 + 4 * BAR, n.2);
        let chord = (4 * BAR - 110, 4 * BAR + 850, 60);
        let mut expected = vec![(0, 960, 40), chord, later(chord)];
        if muted {
            // A block is muted as a whole, so this one cannot go on in the other.
            assert_eq!(p.notice(), REPLACED);
        } else {
            assert_eq!(p.notice(), "");
            expected.extend([pickup, later(pickup)]);
        }
        expected.push(later((8 * BAR, 8 * BAR + 480, 65)));
        expected.sort_unstable();
        assert_eq!(played(&p.s, 2), expected);
        p.act(Action::Undo);
        assert_same(p.project(), &before);
    }
}

/// An early chord begins with the song when nothing is before it any more. A note that was over by then cannot.
#[test]
fn the_player_is_told_about_notes_before_the_first_bar() {
    let mut p = led_in(100, 960);
    let region = p.project().tracks[0].regions[0].id;
    p.act(Action::AddNote {
        region,
        note: new_note(4 * BAR - 80, 40, 50),
    });
    let what = section(&p, "Verse");
    p.act(Action::Delete { what: what.clone() });
    assert_eq!(p.notice(), TOO_EARLY);
    let expected = [(0, 860, 60), (0, 860, 64), (BAR, BAR + 480, 62)];
    assert_eq!(played(&p.s, 1), expected);
    p.act(Action::Undo);
    p.act(Action::Copy {
        what: section(&p, "Chorus"),
    });
    p.act(Action::Paste { at: 0 });
    assert_eq!(p.notice(), TOO_EARLY);
    p.act(Action::Paste { at: 4 * BAR });
    assert_eq!(p.notice(), "");
}

#[test]
fn a_chord_that_is_too_early_or_over_too_soon_stays_behind() {
    for (by, len) in [(EARLY + 1, 960), (200, 960), (50, 50), (100, 20)] {
        let mut p = led_in(by, len);
        p.act(Action::Copy {
            what: section(&p, "Chorus"),
        });
        p.act(Action::Paste { at: 20 * BAR });
        let pasted = played(&p.s, 1);
        let pasted: Vec<_> = pasted.iter().filter(|n| n.0 >= 19 * BAR).collect();
        assert_eq!(
            pasted,
            [&(21 * BAR, 21 * BAR + 480, 62)],
            "{by} before, {len} long"
        );
    }
}

/// What counts is where a note is heard, not where it is stored.
#[test]
fn tidy_timing_decides_where_a_note_belongs() {
    let tidy = |strength, swing| Quantize {
        grid: 480,
        strength,
        swing,
    };
    // Played so long before the bar line, and what should be heard in the copy, counted from its first beat.
    for (early, quantize, heard_at) in [
        // Pulled onto the line.
        (40, tidy(1.0, 0.0), 0),
        // From further away than any early note may be.
        (230, tidy(1.0, 0.0), 0),
        // Pulled only half of the way.
        (100, tidy(0.5, 0.0), -50),
        (220, tidy(0.5, 0.0), -110),
        // Played after the line before it, which swing has put 40 ticks before the bar.
        (80, tidy(1.0, 1.0), 0),
    ] {
        let mut r = region(10, 0, 8 * BAR);
        r.quantize = quantize;
        r.notes = vec![
            note(11, 3 * BAR, 240, 40),
            note(12, 4 * BAR - early, 960, 60),
            note(13, 5 * BAR, 480, 62),
        ];
        let mut p = open(&song(vec![vec![r]]));
        mark(&mut p, &[(0, "Verse"), (4 * BAR, "Chorus")]);
        let before = played(&p.s, 1);
        let at = 4 * BAR + heard_at;
        assert_eq!(
            before[1],
            (at, at + 960, 60),
            "{early} before with {quantize:?}"
        );
        p.act(Action::Duplicate {
            what: section(&p, "Chorus"),
        });
        let mut expected = before.clone();
        let later = |n: &(Tick, Tick, u8)| (n.0 + 4 * BAR, n.1 + 4 * BAR, n.2);
        expected.extend(before[1..].iter().map(later));
        assert_eq!(
            played(&p.s, 1),
            expected,
            "{early} before with {quantize:?}"
        );
    }
}

/// In 7/8 the last line before the bar can be nearer than the next one, so a note played after the bar line is heard
/// before it.
#[test]
fn a_note_pulled_back_over_the_bar_line_stays_behind_it() {
    let bar = 7 * PPQ / 2;
    let mut r = region(10, 0, 8 * bar);
    r.quantize = Quantize {
        grid: 640,
        strength: 1.0,
        swing: 0.0,
    };
    r.notes = vec![
        note(11, 0, 480, 40),
        note(12, bar + 100, 580, 60),
        note(13, bar + 1000, 480, 62),
    ];
    let mut song = song(vec![vec![r]]);
    song.time_sig = TimeSig { num: 7, den: 8 };
    let mut p = open(&song);
    mark(&mut p, &[(0, "Verse"), (bar, "Chorus")]);
    let (back, third) = (bar - 160, bar + 1120);
    let heard = [
        (0, 480, 40),
        (back, back + 580, 60),
        (third, third + 480, 62),
    ];
    assert_eq!(played(&p.s, 1), heard);
    p.act(Action::Duplicate {
        what: section(&p, "Verse"),
    });
    let heard = [
        (0, 480, 40),
        (back, bar, 60),
        (bar, bar + 480, 40),
        (bar + back, 2 * bar, 60),
        (bar + third, bar + third + 480, 62),
    ];
    assert_eq!(played(&p.s, 1), heard);
}

#[test]
fn hidden_and_muted_content_and_blocks_off_the_line_come_along() {
    let mut hiding = region(10, 4 * BAR, 2 * BAR);
    hiding.content_len = 6 * BAR;
    hiding.notes = vec![note(11, 0, 480, 60), note(12, 5 * BAR, 480, 61)];
    let mut off = region(20, 5 * BAR + 700, BAR);
    (off.muted, off.transpose) = (true, 7);
    off.notes = vec![note(21, 0, 480, 50)];
    let tracks = vec![vec![], vec![hiding], vec![off]];
    let mut p = open(&song(tracks));
    mark(&mut p, &[(4 * BAR, "Chorus")]);
    // It ends with the bar in which the last block ends.
    assert_eq!(sections(&p), named(&[("Chorus", 4, 7)]));
    p.act(Action::Duplicate {
        what: section(&p, "Chorus"),
    });
    let copy = |track: usize| p.project().tracks[track].regions[1].clone();
    let (hiding, off) = (copy(1), copy(2));
    assert_eq!((hiding.start, hiding.len), (7 * BAR, 2 * BAR));
    assert_eq!(hiding.content_len, 6 * BAR);
    assert_eq!(hiding.notes.len(), 2, "still behind the edge");
    assert_eq!(
        (off.start, off.muted, off.transpose),
        (8 * BAR + 700, true, 7)
    );
}

#[test]
fn a_song_in_another_metre_keeps_its_swing() {
    let sig = TimeSig { num: 7, den: 8 };
    let bar = sig.bar_ticks();
    let mut r = region(10, 0, 6 * bar);
    r.quantize = Quantize {
        grid: 240,
        strength: 1.0,
        swing: 1.0,
    };
    r.notes = (0..84)
        .map(|i| note(11 + i, i as Tick * 240, 100, 30 + i as u8))
        .collect();
    let mut song = song(vec![vec![r]]);
    song.time_sig = sig;
    let mut p = open(&song);
    mark(&mut p, &[(bar, "Odd"), (2 * bar, "Rest")]);
    let before = played(&p.s, 1);
    p.act(Action::Duplicate {
        what: section(&p, "Odd"),
    });
    let mut expected = before.clone();
    expected.retain(|n| n.0 < 2 * bar);
    let later = before.iter().filter(|n| n.0 >= bar);
    expected.extend(later.map(|n| (n.0 + bar, n.1 + bar, n.2)));
    expected.sort_unstable();
    assert_eq!(played(&p.s, 1), expected);
}

#[test]
fn a_copy_takes_whole_bars_of_the_time_signature_it_is_pasted_into() {
    let mut p = verse_and_chorus();
    mark(&mut p, &[(5 * BAR, "Break")]);
    p.act(Action::Copy {
        what: section(&p, "Chorus"),
    });
    assert_eq!(p.s.view().clip.as_ref().unwrap().len, BAR);
    let sig = TimeSig { num: 3, den: 4 };
    p.act(Action::SetTimeSig { sig });
    let bar = sig.bar_ticks();
    assert_eq!(p.s.view().clip.as_ref().unwrap().len, 2 * bar);
    let before = played(&p.s, 2);
    p.act(Action::Paste { at: bar + 5 });
    let after = played(&p.s, 2);
    // The one note of the copy, and the rest two bars later.
    assert!(after.contains(&(bar, bar + 960, 52)));
    let later: Vec<_> = before
        .iter()
        .map(|n| (n.0 + 2 * bar, n.1 + 2 * bar))
        .collect();
    assert_eq!(
        after.iter().filter(|n| later.contains(&(n.0, n.1))).count(),
        before.len() - 1
    );
    assert_eq!(sections(&p)[1], ("Chorus".into(), 1, 3));
}

#[test]
fn the_cycle_goes_with_the_music_around_it() {
    let cycle = |from: Tick, to: Tick| Cycle {
        on: true,
        start: from * BAR,
        end: to * BAR,
    };
    // Bars 4 to 8 are repeated or deleted.
    for (was, repeated, deleted) in [
        (cycle(0, 4), cycle(0, 4), cycle(0, 4)),
        (cycle(4, 8), cycle(4, 8), cycle(4, 5)),
        (cycle(8, 10), cycle(12, 14), cycle(4, 6)),
        (cycle(2, 10), cycle(2, 14), cycle(2, 6)),
        (cycle(5, 7), cycle(5, 7), cycle(4, 5)),
        (cycle(2, 6), cycle(2, 6), cycle(2, 4)),
        (cycle(6, 12), cycle(6, 16), cycle(4, 8)),
    ] {
        let mut p = verse_and_chorus();
        p.act(Action::SetCycle { cycle: was });
        let what = section(&p, "Chorus");
        p.act(Action::Duplicate { what: what.clone() });
        assert_eq!(p.project().cycle, repeated, "{was:?} when it is repeated");
        p.act(Action::Undo);
        assert_eq!(p.project().cycle, was);
        p.act(Action::Delete { what });
        assert_eq!(p.project().cycle, deleted, "{was:?} when it is deleted");
    }
}

#[test]
fn time_has_an_end() {
    let last = MAX_BARS - 4;
    let mut p = open(&song(vec![
        vec![region(10, 0, BAR)],
        vec![region(20, last * BAR, BAR)],
    ]));
    mark(&mut p, &[(0, "Intro"), (4 * BAR, "Verse")]);
    p.act(Action::Copy {
        what: section(&p, "Intro"),
    });
    let before = p.project().clone();
    p.act(Action::Paste { at: 2 * BAR });
    assert_eq!(p.notice(), "The song cannot get any longer.");
    assert_same(p.project(), &before);
    p.act(Action::Paste { at: Tick::MAX });
    assert_same(p.project(), &before);
    // Three bars still fit, and a mark behind the music is as good as music.
    mark(&mut p, &[(BAR, "Verse")]);
    p.act(Action::Duplicate {
        what: section(&p, "Intro"),
    });
    assert_eq!(p.notice(), "");
    mark(&mut p, &[(Tick::MAX, "Far out")]);
    let before = p.project().clone();
    p.act(Action::Duplicate {
        what: section(&p, "Intro"),
    });
    assert_eq!(p.notice(), "The song cannot get any longer.");
    assert_same(p.project(), &before);
}

const MAX_BARS: Tick = rh_session::MAX_TICK / BAR;

#[test]
fn every_track_goes_along_also_those_of_guests() {
    let block = |i: u32| {
        let mut r = region(1000 + 10 * i, 0, 8 * BAR);
        r.notes = (0..8)
            .map(|bar| note(1001 + 10 * i + bar, bar as Tick * BAR, 480, 48 + bar as u8))
            .collect();
        vec![r]
    };
    let mut p = open(&song((0..15).map(block).collect()));
    let (guest, cmds) = p.s.add_player_track("Ana", "velvet-room").unwrap();
    p.books.apply(&cmds);
    p.act(Action::AddRegion {
        track: guest,
        start: 6 * BAR,
        len: BAR,
    });
    mark(&mut p, &[(2 * BAR, "Chorus"), (4 * BAR, "Verse")]);
    let cmds = p.act(Action::Duplicate {
        what: section(&p, "Chorus"),
    });
    for track in 1..=15 {
        assert_eq!(order(&p, track), from(&[0..4, 2..8]));
    }
    let theirs = p.project().tracks.iter().find(|t| t.id == guest).unwrap();
    assert_eq!(theirs.regions[0].start, 8 * BAR);
    assert_eq!(cmds.len(), 15, "the empty one makes no sound");
}

// ---------------------------------------------------------------- while recording, and right after

const FINISH: &str = "Finish recording first. This moves the rest of the song.";

/// Everything that moves the rest of the song.
fn that_move_time(p: &Player) -> Vec<Action> {
    let what = || section(p, "Chorus");
    vec![
        Action::Cut { what: what() },
        Action::Paste { at: 0 },
        Action::Duplicate { what: what() },
        Action::Delete { what: what() },
        Action::Redo,
    ]
}

#[test]
fn the_song_does_not_move_under_a_recording() {
    use TransportState::*;
    for state in [CountIn, Waiting, Recording] {
        let mut p = verse_and_chorus();
        p.act(Action::Copy {
            what: section(&p, "Chorus"),
        });
        let clip = p.s.view().clip.clone();
        p.act(Action::Duplicate {
            what: section(&p, "Verse"),
        });
        p.act(Action::Undo);
        let before = p.project().clone();
        match state {
            Recording => p.start_recording(BAR),
            Waiting => {
                p.act(Action::RecordOnFirstNote);
            }
            _ => {
                p.act(Action::ToggleRecord);
            }
        }
        for action in that_move_time(&p) {
            assert!(p.act(action.clone()).is_empty());
            assert_eq!(p.notice(), FINISH, "{action:?} in {state:?}");
            assert_same(p.project(), &before);
            assert_eq!(p.s.view().clip, clip);
        }
        assert!(p.s.view().can_redo);
        // Blocks, marks and Copy are as free as ever.
        let ids = vec![200];
        p.act(Action::Copy {
            what: Chosen::Regions { ids: ids.clone() },
        });
        p.act(Action::Paste { at: 16 * BAR });
        p.act(Action::MoveRegions {
            regions: ids,
            lead: 200,
            to_track: 2,
            start: 24 * BAR,
        });
        mark(&mut p, &[(10 * BAR, "Coda")]);
        assert_eq!(p.notice(), "");
        let tracks = &p.project().tracks;
        let copies = tracks[1].regions.iter().filter(|r| r.start >= 16 * BAR);
        assert_eq!(copies.count(), 2);
        assert_eq!(sections(&p).len(), 4);
    }
}

#[test]
fn a_step_that_moved_the_song_is_not_undone_during_the_count_in() {
    let mut p = verse_and_chorus();
    p.act(Action::Delete {
        what: section(&p, "Verse"),
    });
    let before = p.project().clone();
    p.act(Action::ToggleRecord);
    p.act(Action::Undo);
    assert_eq!(p.notice(), FINISH);
    assert_same(p.project(), &before);
    p.act(Action::ToggleRecord);
    p.act(Action::Undo);
    assert_eq!(sections(&p).len(), 3);
}

#[test]
fn a_note_that_comes_late_does_not_land_in_an_old_place() {
    let mut p = verse_and_chorus();
    let (guest, cmds) = p.s.add_player_track("Ana", "velvet-room").unwrap();
    p.books.apply(&cmds);
    let late = |p: &mut Player, note: NoteId| {
        p.guest_on(1, guest, 9 * BAR, note, 70);
        p.guest_off(1, guest, 9 * BAR + 480, note);
        p.notes_on(guest).len()
    };
    p.start_recording(8 * BAR);
    p.stop_recording(10 * BAR);
    assert_eq!(late(&mut p, 1), 1, "on its way when the recording ended");
    let what = section(&p, "Chorus");
    p.act(Action::Duplicate { what });
    assert_eq!(late(&mut p, 2), 1);
    // And neither when the song has moved back.
    p.act(Action::Undo);
    assert_eq!(late(&mut p, 3), 1);
    p.start_recording(8 * BAR);
    p.stop_recording(10 * BAR);
    assert_eq!(late(&mut p, 4), 2, "the next recording is another matter");
    p.act(Action::Undo);
    p.act(Action::Undo);
    p.start_recording(8 * BAR);
    p.stop_recording(10 * BAR);
    p.act(Action::Undo);
}

#[test]
fn capture_does_not_put_a_phrase_into_an_old_place() {
    let play = |p: &mut Player| {
        p.act(Action::Seek { tick: 8 * BAR });
        p.act(Action::PlayStop);
        p.status(TransportState::Playing, (8 * BAR) as f64);
        for i in 0..3 {
            let at = 9 * BAR + i * 960;
            p.status(TransportState::Playing, at as f64);
            let id = p.on(at, false, 70, 90);
            p.time += 0.4;
            p.off(at + 700, false, id);
            p.time += 0.2;
        }
        p.status(TransportState::Playing, (11 * BAR) as f64);
    };
    let captured = |p: &mut Player| -> Vec<Tick> {
        let before: Vec<_> = p.notes_on(1);
        p.act(Action::Capture);
        let after = p.notes_on(1).into_iter();
        after
            .filter(|n| n.2 == 70 && !before.contains(n))
            .map(|n| n.0)
            .collect()
    };
    let mut p = verse_and_chorus();
    p.act(Action::ArmTrack { track: 1 });
    play(&mut p);
    assert_eq!(captured(&mut p)[0], 9 * BAR, "where it was played");

    let mut p = verse_and_chorus();
    p.act(Action::ArmTrack { track: 1 });
    play(&mut p);
    p.act(Action::Duplicate {
        what: section(&p, "Verse"),
    });
    // The old bar 9 is bar 13 now. What was played goes to where the playhead is, like something played freely.
    let notes = captured(&mut p);
    assert_eq!((notes.len(), notes[0]), (3, 11 * BAR));
}

/// A thousand notes in a sixteenth, off the grid, over and over.
fn dense(id: u32, start: Tick, len: Tick, notes: u32) -> Region {
    let mut r = region(id, start, len);
    r.content_len = 60;
    r.quantize = Quantize {
        grid: 31,
        strength: 1.0,
        swing: 0.0,
    };
    r.notes = (0..notes)
        .map(|i| note(id * 10_000 + i, Tick::from(i % 60), 30, 60))
        .collect();
    r.notes.sort_by_key(|n| (n.start, n.key, n.id));
    r
}

/// Like [`open`], for songs that the player is told about: they are too full to be heard to the end.
fn open_full(song: &Project) -> Player {
    let mut p = Player::new(Template::Empty);
    let json = serde_json::to_string(song).unwrap();
    p.act(Action::LoadProject { json });
    assert_eq!(p.project().tracks.len(), song.tracks.len());
    p
}

/// A guest could send this: with every repeat written out it would be 127 million notes.
#[test]
fn a_block_can_land_a_hair_before_the_end_of_an_enormous_loop() {
    let line = 1990 * BAR;
    let loud = dense(101, 0, BAR, 1000);
    let mut small = region(102, line + BAR, BAR);
    small.notes = vec![note(9_000_000, 0, 480, 64)];
    let mut p = open_full(&song(vec![vec![], vec![loud, small]]));
    // A file with this many repeats is put right when it is opened. Dragging the edge can still make them.
    p.act(Action::ResizeRegion {
        region: 101,
        len: line - 30,
    });
    p.act(Action::MoveRegion {
        region: 102,
        to_track: 2,
        start: line - 60,
    });
    let regions = &p.project().tracks[1].regions;
    let small = regions.iter().find(|r| r.id == 102).expect("the small one");
    assert_eq!(small.start, line - 60);
    let loop_ = regions.iter().find(|r| r.id == 101).expect("the loop");
    assert_eq!((loop_.start, loop_.len), (0, line - 60));
    assert_eq!(
        (loop_.content_len, loop_.notes.len()),
        (60, 1000),
        "still a loop"
    );
    check_project(p.project());
}

/// 16 tracks of short loops whose timing has to be written down when they move: a small file, and far more notes than
/// a song can hold.
#[test]
fn a_section_that_would_make_far_too_many_notes_is_refused() {
    let track = |t: u32| -> Vec<Region> {
        let mut verse = region(t * 100 + 50, 0, BAR);
        verse.notes = vec![note(20_000_000 + t, 0, 480, 60)];
        let loops = (0..16).map(|i| dense(t * 100 + i, Tick::from(i + 1) * 8 * BAR, 8 * BAR, 100));
        std::iter::once(verse).chain(loops).collect()
    };
    let mut p = open_full(&song((1..=16).map(track).collect()));
    mark(&mut p, &[(0, "Verse"), (BAR, "Rest")]);
    let before = p.project().clone();
    let what = section(&p, "Verse");
    for action in [
        Action::Duplicate { what: what.clone() },
        Action::Delete { what: what.clone() },
        Action::Cut { what },
    ] {
        p.act(action);
        assert!(p.notice().contains("too large"), "{}", p.notice());
        assert_same(p.project(), &before);
    }
}

/// The cut goes through a loop on every track where a note rings, so each would have to be written out.
#[test]
fn copying_far_too_many_notes_is_refused() {
    let tracks = (1..=16).map(|t| {
        let mut r = dense(100 + t, 0, 1990 * BAR, 100);
        r.quantize = Quantize::default();
        r.content_len = 500;
        r.notes.iter_mut().for_each(|n| n.len = 500);
        vec![r]
    });
    let mut p = open_full(&song(tracks.collect()));
    mark(&mut p, &[(0, "Verse"), (4 * BAR, "Rest")]);
    let what = section(&p, "Rest");
    p.act(Action::Copy { what });
    assert!(p.notice().contains("not copied"), "{}", p.notice());
    assert_eq!(p.s.view().clip, None);
}
