//! The notes of a region as they sound: repeated, tidied, transposed and cut.
//!
//! The timeline and the editor draw these rather than the raw recording, so that a note is under
//! the playhead exactly when it is heard. This mirrors `rh-session`'s `compile.rs`, and a test
//! holds the two together.

use rh_model::{Note, NoteId, Point, Quantize, Region, Tick};

/// Notes this close together were strummed as one chord.
const STRUM: Tick = 90;

/// One note at one place on the timeline.
#[derive(Clone, Copy, Debug)]
pub struct Heard<'a> {
    pub note: &'a Note,
    /// Which time around the loop; 0 is the original.
    pub repeat: Tick,
    pub key: u8,
    /// Both from the start of the song.
    pub start: Tick,
    pub end: Tick,
}

/// Call `each` with every note of `region` that sounds between `from` and `to`.
pub fn between<'a>(region: &'a Region, from: Tick, to: Tick, mut each: impl FnMut(Heard<'a>)) {
    let content = region.content_len.max(1);
    let stop = region.start + region.len;
    // Tidied notes can come from up to a grid step further away.
    let slack = region.quantize.grid;
    let first = ((from - slack - region.start).max(0) / content).max(0);
    let last = (to.min(stop) + slack - region.start - 1).div_euclid(content);
    for repeat in first..=last {
        let base = region.start + repeat * content;
        if base >= stop {
            break;
        }
        let mut chord = Chord::default();
        for note in &region.notes {
            let raw = base + note.start;
            if note.start >= content || raw >= stop {
                break;
            }
            let chord = base + chord.start(note.start, region.quantize.grid);
            let start = tidied(raw, chord, &region.quantize, region.start, stop);
            let seam = region.start + ((start - region.start) / content + 1) * content;
            let end = (start + note.len).min(seam).min(stop).max(start + 1);
            if end > from && start < to {
                let key = (note.key as i32 + region.transpose as i32).clamp(0, 127) as u8;
                each(Heard {
                    note,
                    repeat,
                    key,
                    start,
                    end,
                });
            }
        }
    }
}

/// A note as it sounds the first time around.
pub fn first_time(region: &Region, note: NoteId) -> Option<Heard<'_>> {
    // Tidying can take one over the end of the loop.
    let to = region.start + region.content_len + region.quantize.grid;
    let mut found = None;
    between(region, region.start, to, |h| {
        if h.repeat == 0 && h.note.id == note {
            found = Some(h);
        }
    });
    found
}

/// Follows the notes of a region and tells which chord each belongs to.
struct Chord(Tick);

impl Default for Chord {
    fn default() -> Self {
        Self(Tick::MIN / 2)
    }
}

impl Chord {
    fn start(&mut self, note: Tick, grid: Tick) -> Tick {
        if note - self.0 > STRUM.min(grid / 4) {
            self.0 = note;
        }
        self.0
    }
}

fn tidied(raw: Tick, chord: Tick, q: &Quantize, from: Tick, to: Tick) -> Tick {
    if q.grid <= 0 {
        return raw;
    }
    let line = nearest_line(chord, q);
    if line >= to {
        return raw;
    }
    let pull = (line - raw) as f64 * q.strength as f64;
    (raw + pull.round() as Tick).clamp(from, to - 1)
}

/// Grid lines count from the start of the song; swing delays every second one.
pub fn nearest_line(tick: Tick, q: &Quantize) -> Tick {
    let i = tick.div_euclid(q.grid.max(1));
    [i - 1, i, i + 1]
        .map(|i| line(i, q))
        .into_iter()
        .filter(|l| *l >= 0)
        .min_by_key(|l| (l - tick).abs())
        .unwrap_or(0)
}

fn line(i: Tick, q: &Quantize) -> Tick {
    let late = (q.swing as f64 * q.grid as f64 / 3.0).round() as Tick;
    i * q.grid + if i.rem_euclid(2) == 1 { late } else { 0 }
}

/// Lowest and highest key of a region as it sounds.
pub fn key_range(region: &Region) -> Option<(u8, u8)> {
    let shift = |k: u8| (k as i32 + region.transpose as i32).clamp(0, 127) as u8;
    let keys = || region.notes.iter().map(|n| n.key);
    Some((shift(keys().min()?), shift(keys().max()?)))
}

/// The value of a bend line: at rest before its first point, held after its last.
pub fn value_at(points: &[Point], at: Tick, rest: f32) -> f32 {
    let i = points.partition_point(|p| p.at <= at);
    match (i.checked_sub(1).map(|i| points[i]), points.get(i)) {
        (None, _) => rest,
        (Some(a), None) => a.value,
        (Some(a), Some(b)) => {
            let part = (at - a.at) as f32 / (b.at - a.at).max(1) as f32;
            a.value + (b.value - a.value) * part
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use rh_model::{Action, EngineCmd, PerfEvent, Template, PPQ};
    use rh_session::Session;

    /// What the engine is told to play, as `(start, end, key)`, in order.
    fn compiled(session: &Session, track: usize) -> Vec<(Tick, Tick, u8)> {
        let cmds = session.full_sync();
        let Some(EngineCmd::Load { project }) = cmds.first() else {
            panic!("a full sync loads the song")
        };
        let events = &project.tracks[track].events;
        let mut out = vec![];
        for (i, e) in events.iter().enumerate() {
            let PerfEvent::On { note, key, .. } = e.ev else {
                continue;
            };
            let off = events[i..]
                .iter()
                .find(|o| o.ev == PerfEvent::Off { note })
                .expect("every note ends");
            out.push((e.tick, off.tick, key));
        }
        out.sort_unstable();
        out
    }

    fn drawn(session: &Session, track: usize) -> Vec<(Tick, Tick, u8)> {
        let mut out = vec![];
        for region in &session.view().project.tracks[track].regions {
            between(region, 0, Tick::MAX / 4, |h| {
                out.push((h.start, h.end, h.key))
            });
        }
        out.sort_unstable();
        out
    }

    #[test]
    fn what_is_drawn_is_what_is_heard() {
        let mut s = Session::new();
        s.dispatch(Action::NewProject {
            template: Template::SlowSoul,
        });
        let regions: Vec<u32> = s.view().project.tracks[1..]
            .iter()
            .map(|t| t.regions[0].id)
            .collect();
        for (i, region) in regions.into_iter().enumerate() {
            let i = i as i64;
            s.dispatch(Action::QuantizeRegion {
                region,
                quantize: Quantize {
                    grid: [240, 320, 480][i as usize],
                    strength: 0.7,
                    swing: 0.6,
                },
            });
            s.dispatch(Action::TrimRegionStart {
                region,
                start: 700 + i * 511,
            });
            s.dispatch(Action::ResizeRegion {
                region,
                len: PPQ * 4 * 19 + 333,
            });
            if i < 2 {
                s.dispatch(Action::TransposeRegion {
                    region,
                    semitones: -5,
                });
            }
        }
        for track in 1..4 {
            let heard = compiled(&s, track);
            assert!(heard.len() > 60);
            assert_eq!(drawn(&s, track), heard, "track {track}");
        }
    }

    #[test]
    fn a_part_of_the_song_is_a_part_of_the_whole() {
        let mut s = Session::new();
        s.dispatch(Action::NewProject {
            template: Template::SlowSoul,
        });
        let region = s.view().project.tracks[3].regions[0].id;
        s.dispatch(Action::ResizeRegion {
            region,
            len: PPQ * 4 * 40,
        });
        s.dispatch(Action::QuantizeRegion {
            region,
            quantize: Quantize {
                grid: 480,
                strength: 1.0,
                swing: 1.0,
            },
        });
        let region = &s.view().project.tracks[3].regions[0];
        let (from, to) = (PPQ * 4 * 7 + 100, PPQ * 4 * 17 + 900);
        let gather = |from, to| {
            let mut out = vec![];
            between(region, from, to, |h| out.push((h.start, h.end, h.key)));
            out.sort_unstable();
            out
        };
        let mut all = gather(0, Tick::MAX / 4);
        all.retain(|(start, end, _)| *end > from && *start < to);
        assert_eq!(gather(from, to), all);
    }

    #[test]
    fn a_bend_rests_moves_and_holds() {
        let line = [
            Point {
                at: 100,
                value: 0.0,
            },
            Point {
                at: 200,
                value: 2.0,
            },
        ];
        assert_eq!(value_at(&line, 50, 0.0), 0.0);
        assert_eq!(value_at(&line, 150, 0.0), 1.0);
        assert_eq!(value_at(&line, 900, 0.0), 2.0);
        assert_eq!(value_at(&[], 10, 0.0), 0.0);
    }
}
