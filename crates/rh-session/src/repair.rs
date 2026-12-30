//! Making values safe: out-of-range numbers from a UI, and damaged or hand-edited files.

use crate::{compile::LIVE_IDS, regions::*};
use rh_model::*;
use std::collections::HashSet;

pub const MAX_NAME: usize = 80;

/// `value` limited to `lo..=hi`, or `other` if it is not a number.
pub fn within(value: f32, lo: f32, hi: f32, other: f32) -> f32 {
    if value.is_nan() {
        other
    } else {
        value.clamp(lo, hi)
    }
}

pub fn tempo(bpm: f32, other: f32) -> f32 {
    within(bpm, 30.0, 300.0, other)
}

pub fn time_sig(sig: TimeSig) -> TimeSig {
    let den = match sig.den {
        0..=2 => 2,
        3..=5 => 4,
        _ => 8,
    };
    TimeSig {
        num: sig.num.clamp(1, 16),
        den,
    }
}

/// Backwards cycles are turned around, empty ones become one bar.
pub fn cycle(cycle: Cycle, bar: Tick) -> Cycle {
    let (a, b) = (cycle.start.clamp(0, MAX_TICK), cycle.end.clamp(0, MAX_TICK));
    let (mut start, mut end) = (a.min(b), a.max(b));
    if end - start < PPQ / 4 {
        start = start.min(MAX_TICK - bar);
        end = start + bar;
    }
    Cycle {
        on: cycle.on,
        start,
        end,
    }
}

pub fn metronome(new: Metronome, old: Metronome) -> Metronome {
    Metronome {
        count_in_bars: new.count_in_bars.min(2),
        volume: within(new.volume, 0.0, 1.0, old.volume),
        ..new
    }
}

pub fn mix(new: Mix, old: Mix) -> Mix {
    Mix {
        volume: within(new.volume, 0.0, 1.0, old.volume),
        pan: within(new.pan, -1.0, 1.0, old.pan),
        ..new
    }
}

pub fn quantize(new: Quantize, old: Quantize) -> Quantize {
    Quantize {
        grid: if new.grid <= 0 {
            0
        } else {
            new.grid.clamp(PPQ / 32, PPQ * 4)
        },
        strength: within(new.strength, 0.0, 1.0, old.strength),
        swing: within(new.swing, 0.0, 1.0, old.swing),
    }
}

/// Neither a roll nor a laid-back player is ever half a beat late.
pub fn tidy(new: Tidy) -> Tidy {
    Tidy {
        quantize: quantize(new.quantize, Quantize::default()),
        roll: new.roll.clamp(0, PPQ / 2),
        behind: new.behind.clamp(-PPQ / 2, PPQ / 2),
        ..new
    }
}

pub fn input(config: InputConfig) -> InputConfig {
    InputConfig {
        bend_range: config
            .bend_range
            .filter(|r| r.is_finite())
            .map(|r| r.clamp(1.0, 96.0)),
        first_channel: config.first_channel.clamp(1, 16),
        tuning: config.tuning.map(|k| k.min(127)),
        transpose: config.transpose.clamp(-48, 48),
        ..config
    }
}

/// Characters nobody sees, but a language model that is told the names of tracks would read, and those that turn
/// the direction of writing round. Joiners stay: some scripts and emoji need them.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{e0000}'..='\u{e007f}')
}

/// A tidy one-line name, or `other` if nothing is left of it.
pub fn name(text: &str, other: &str) -> String {
    let clean: String = text
        .chars()
        .filter(|c| !c.is_control() && !invisible(*c))
        .take(MAX_NAME)
        .collect();
    match clean.trim() {
        "" => other.to_owned(),
        clean => clean.to_owned(),
    }
}

/// Text on one line, at most `max` characters long.
pub fn line(text: &str, max: usize) -> String {
    let one_line = |c: char| if c.is_control() { ' ' } else { c };
    let clean: String = text.chars().map(one_line).take(max).collect();
    clean.trim().to_owned()
}

/// `base` if it is free, else `base 2`, `base 3` and so on. "Bass 2" is followed by "Bass 3".
pub fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_owned();
    }
    let numbered = base.rsplit_once(' ').and_then(|(stem, digits)| {
        let number = digits.parse::<u32>().ok().filter(|n| *n >= 2)?;
        taken(stem).then_some((stem, number))
    });
    let (stem, number) = numbered.unwrap_or((base, 1));
    // Long names lose their end rather than their number.
    let stem: String = stem.chars().take(MAX_NAME - 5).collect();
    (number.saturating_add(1)..)
        .map(|n| format!("{} {n}", stem.trim_end()))
        .find(|name| !taken(name))
        .unwrap_or_else(|| base.to_owned())
}

/// Finite, in range, in order.
fn points(points: &mut Vec<Point>, lo: f32, hi: f32) {
    points.retain(|p| p.value.is_finite() && (0..=MAX_TICK).contains(&p.at));
    points.sort_by_key(|p| p.at);
    points.dedup_by_key(|p| p.at);
    points
        .iter_mut()
        .for_each(|p| p.value = p.value.clamp(lo, hi));
}

/// Fit a note into content of the given length.
pub fn note(note: &mut Note, content_len: Tick) {
    note.start = note.start.clamp(0, content_len - 1);
    note.len = note.len.clamp(1, MAX_TICK);
    note.key = note.key.min(127);
    note.vel = note.vel.clamp(1, 127);
    note.string = if note.string > 6 { 0 } else { note.string };
    points(&mut note.bends, -48.0, 48.0);
    points(&mut note.expr, 0.0, 1.0);
}

fn region(region: &mut Region) {
    region.start = region.start.clamp(0, MAX_TICK - 1);
    region.len = region.len.clamp(1, MAX_TICK - region.start);
    region.content_len = region.content_len.clamp(1, MAX_TICK);
    if region.len / region.content_len > 100_000 {
        region.content_len = region.len;
    }
    region.transpose = region.transpose.clamp(-48, 48);
    region.quantize = quantize(region.quantize, Quantize::default());
    region
        .notes
        .retain(|n| (0..region.content_len).contains(&n.start));
    region
        .notes
        .iter_mut()
        .for_each(|n| note(n, region.content_len));
}

fn regions(regions: &mut Vec<Region>) {
    regions.iter_mut().for_each(region);
    regions.sort_by_key(|r| r.start);
    // The later region wins, as when one is dragged onto another.
    for i in 1..regions.len() {
        let next = regions[i].start;
        let r = &mut regions[i - 1];
        r.len = r.len.min(next - r.start);
    }
    regions.retain(|r| r.len > 0);
}

/// Marks inside the song, in order and no two at one place. They need not be on bar lines: whoever reads them
/// takes the nearest one, as the time signature can change.
pub fn sections(marks: &mut Vec<Section>) {
    marks.retain(|s| (0..MAX_TICK).contains(&s.start));
    marks.iter_mut().for_each(|s| s.name = name(&s.name, ""));
    // The later one in the file counts.
    marks.reverse();
    marks.sort_by_key(|s| s.start);
    marks.dedup_by_key(|s| s.start);
}

/// Restore every promise [`Project`]'s documentation makes. Healthy projects are left untouched.
pub fn project(p: &mut Project) {
    let standard = Metronome::default();
    p.version = PROJECT_VERSION;
    p.name = name(&p.name, "Untitled");
    p.tempo = tempo(p.tempo, 120.0);
    p.time_sig = time_sig(p.time_sig);
    p.cycle = cycle(p.cycle, p.time_sig.bar_ticks());
    p.metronome = metronome(p.metronome, standard);
    p.master_volume = within(p.master_volume, 0.0, 1.0, 0.8);
    p.tracks.truncate(MAX_TRACKS);
    for track in &mut p.tracks {
        crate::sounds::repair(&mut track.patch);
        track.name = name(&track.name, &track.patch.name);
        track.mix = mix(track.mix, Mix::default());
        regions(&mut track.regions);
    }
    sections(&mut p.sections);
    p.sections.truncate(MAX_SECTIONS);
    ids(p);
    let notes = p.tracks.iter_mut().flat_map(|t| &mut t.regions);
    notes.for_each(|r| sort_notes(&mut r.notes));
}

/// Every id unique and below `next_id`, with plenty of room left before the live ones.
fn ids(p: &mut Project) {
    fn each(p: &mut Project, f: &mut dyn FnMut(&mut u32)) {
        for track in &mut p.tracks {
            f(&mut track.id);
            for region in &mut track.regions {
                f(&mut region.id);
                region.notes.iter_mut().for_each(|n| f(&mut n.id));
            }
        }
        p.sections.iter_mut().for_each(|s| f(&mut s.id));
    }
    let mut seen = HashSet::new();
    let mut max = 0;
    let mut healthy = true;
    each(p, &mut |id| {
        healthy &= *id != 0 && seen.insert(*id);
        max = max.max(*id);
    });
    if !healthy || max.max(p.next_id) >= LIVE_IDS / 2 {
        let mut next = 0;
        each(p, &mut |id| {
            next += 1;
            *id = next;
        });
        p.next_id = next + 1;
    } else {
        p.next_id = p.next_id.max(max + 1);
    }
}
