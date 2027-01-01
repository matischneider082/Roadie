//! The piano roll as plain geometry and plain edits: no egui state, no dispatching.

use crate::ui::arrange::{
    heard::{self, Heard},
    time::Axis,
};
use eframe::egui::{pos2, Pos2, Rect};
use rh_model::{Note, NoteId, Region, Tick, PPQ};

/// Shortest note an edit leaves behind.
pub const SHORTEST: Tick = PPQ / 8;
/// Height of one key: from an overview to a comfortable target.
const ROWS: (f32, f32) = (6.0, 48.0);
/// How far from a note a tap still means it.
const NEAR: f32 = 13.0;

/// Which key each row of the roll plays, from the bottom up. Everywhere but on drums that is simply
/// all keys; a drum track only shows its drums, in the order a drummer thinks of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rows {
    keys: [u8; 128],
    count: usize,
}

impl Rows {
    pub fn all() -> Self {
        Self {
            keys: std::array::from_fn(|i| i as u8),
            count: 128,
        }
    }

    /// The drums, and whatever other keys the region uses.
    pub fn drums(region: &Region) -> Self {
        const KIT: [u8; 14] = [36, 38, 37, 39, 42, 44, 46, 41, 45, 48, 51, 49, 54, 70];
        let mut rows = Self {
            keys: [0; 128],
            count: 0,
        };
        let mut used: Vec<u8> = region
            .notes
            .iter()
            .map(|n| (n.key as i32 + region.transpose as i32).clamp(0, 127) as u8)
            .collect();
        used.sort_unstable();
        for key in KIT.into_iter().chain(used) {
            if !rows.keys[..rows.count].contains(&key) {
                rows.keys[rows.count] = key;
                rows.count += 1;
            }
        }
        rows
    }

    pub fn count(&self) -> i32 {
        self.count as i32
    }

    pub fn key(&self, row: i32) -> Option<u8> {
        let row = usize::try_from(row).ok()?;
        self.keys[..self.count].get(row).copied()
    }

    pub fn row(&self, key: u8) -> i32 {
        if self.count == 128 {
            return key as i32;
        }
        let at = self.keys[..self.count].iter().position(|k| *k == key);
        at.map_or(0, |i| i as i32)
    }
}

/// A window onto the notes: time across, keys upwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll {
    pub axis: Axis,
    /// The row at the upper edge, plus one; in between while scrolling.
    pub top: f32,
    /// Height of one row.
    pub row: f32,
    pub rows: Rows,
    /// Even the shortest note is drawn this wide.
    pub least: f32,
}

impl Roll {
    /// Show the whole content if it is not too long, and every key it uses.
    pub fn fit(region: &Region, drums: bool, area: Rect, bar: Tick, playhead: Tick) -> Self {
        let most = 8 * bar;
        let shown = region.content_len.min(region.len).clamp(bar, most);
        // A long region opens where the song is.
        let inside = (region.start..region.start + region.len).contains(&playhead);
        let mut from = region.start;
        if inside && region.len > most {
            from += (playhead - region.start) / shown * shown;
        }
        let (rows, low, high, air) = if drums {
            let rows = Rows::drums(region);
            (rows, 0, rows.count() - 1, 0.0)
        } else {
            let (low, high) = heard::key_range(region).unwrap_or((52, 72));
            // Bends reach further than the keys they start from.
            let bent = |n: &Note| {
                let ends = n.bends.iter().map(|b| b.value);
                let (down, up) = ends.fold((0.0f32, 0.0f32), |(a, b), v| (a.min(v), b.max(v)));
                let key = n.key as f32 + region.transpose as f32;
                ((key + down).floor() as i32, (key + up).ceil() as i32)
            };
            let reach = region.notes.iter().map(bent);
            let (low, high) = reach.fold((low as i32, high as i32), |(a, b), (l, h)| {
                (a.min(l), b.max(h))
            });
            (Rows::all(), low.max(0), high.min(127), 2.0)
        };
        let row = area.height() / ((high - low + 1) as f32 + air);
        let row = row.clamp(ROWS.0, 20.0);
        let middle = (low + high + 1) as f32 / 2.0;
        let mut roll = Self {
            axis: Axis::fit(from, from + shown, area.width()),
            top: middle + area.height() / row / 2.0,
            row,
            rows,
            least: if drums { 8.0 } else { 4.0 },
        };
        roll.confine(region, area);
        roll
    }

    pub fn confine(&mut self, region: &Region, area: Rect) {
        let end = (region.start + region.len) as f64;
        let half = area.width() as f64 * 0.5 / self.axis.scale;
        let most = (end - half).max(region.start as f64);
        self.axis.from = self.axis.from.clamp(region.start as f64, most);
        let shown = area.height() / self.row;
        let count = self.rows.count() as f32;
        self.top = if shown >= count {
            count / 2.0 + shown / 2.0
        } else {
            self.top.clamp(shown, count)
        };
    }

    pub fn zoom_keys(&mut self, y: f32, factor: f32) {
        let held = self.top - y / self.row;
        self.row = (self.row * factor).clamp(ROWS.0, ROWS.1);
        self.top = held + y / self.row;
    }

    /// The upper edge of a row, from the top of the area.
    pub fn y(&self, row: i32) -> f32 {
        (self.top - row as f32 - 1.0) * self.row
    }

    pub fn row_at(&self, y: f32) -> i32 {
        (self.top - y / self.row).ceil() as i32 - 1
    }

    pub fn key_at(&self, y: f32) -> Option<u8> {
        self.rows.key(self.row_at(y))
    }

    /// The rows that are at least partly visible, with their keys.
    pub fn visible(&self, height: f32) -> impl Iterator<Item = (i32, u8)> + '_ {
        (self.row_at(height).max(0)..=self.row_at(0.0)).map_while(|r| Some((r, self.rows.key(r)?)))
    }

    pub fn note(&self, area: Rect, h: &Heard) -> Rect {
        let x0 = area.left() + self.axis.x(h.start as f64);
        let x1 = area.left() + self.axis.x(h.end as f64);
        let y = area.top() + self.y(self.rows.row(h.key));
        let air = (self.row * 0.1).clamp(0.4, 1.0);
        Rect::from_min_max(
            pos2(x0, y + air),
            pos2((x1 - 1.0).max(x0 + self.least), y + self.row - air),
        )
    }

    /// Scroll as little as possible so that a note can be seen, with a row of air. Returns whether that was sideways.
    pub fn reveal(&mut self, area: Rect, h: &Heard) -> bool {
        /// As far as a note must be from the right edge to be seen as one.
        const EDGE: f32 = 40.0;
        let least = self.rows.row(h.key) as f32 + 2.0;
        let most = least + area.height() / self.row - 3.0;
        self.top = self.top.clamp(least, most.max(least));
        if (0.0..area.width() - EDGE).contains(&self.axis.x(h.start as f64)) {
            return false;
        }
        self.axis.from = h.start as f64 - (area.width() / 3.0) as f64 / self.axis.scale;
        true
    }

    /// The moments at the edges of the area.
    pub fn span(&self, area: Rect) -> (Tick, Tick) {
        (
            self.axis.tick(0.0) as Tick - 1,
            self.axis.tick(area.width()) as Tick + 1,
        )
    }

    /// The note a tap at `pos` means: the one under it, or the nearest one very close by. Selected
    /// notes come first, because their handles must win.
    pub fn note_at<'a>(
        &self,
        region: &'a Region,
        area: Rect,
        pos: Pos2,
        selected: &[NoteId],
    ) -> Option<Heard<'a>> {
        let reach = (NEAR as f64 / self.axis.scale) as Tick;
        let at = self.axis.tick(pos.x - area.left()) as Tick;
        let mut best: Option<(f32, Heard)> = None;
        heard::between(region, at - reach - 1, at + reach + 1, |h| {
            let rect = self.note(area, &h);
            // Short notes on narrow rows get a generous border, but rows keep apart when they can.
            let (dx, dy) = (
                (rect.left() - pos.x).max(pos.x - rect.right()).max(0.0),
                (rect.top() - pos.y).max(pos.y - rect.bottom()).max(0.0),
            );
            if dx > NEAR || dy > (NEAR - self.row / 2.0).max(2.0) {
                return;
            }
            let bonus = if selected.contains(&h.note.id) {
                4.0
            } else {
                0.0
            };
            let distance = dx + dy * 1.5 - bonus;
            if best.is_none_or(|(d, _)| distance <= d) {
                best = Some((distance, h));
            }
        });
        best.map(|(_, h)| h)
    }

    /// Notes touched by a box, each once.
    pub fn notes_in(&self, region: &Region, area: Rect, selection: Rect) -> Vec<NoteId> {
        let (from, to) = (
            self.axis.tick(selection.left() - area.left()) as Tick,
            self.axis.tick(selection.right() - area.left()) as Tick,
        );
        let mut ids = vec![];
        heard::between(region, from, to.max(from + 1), |h| {
            if self.note(area, &h).intersects(selection) && !ids.contains(&h.note.id) {
                ids.push(h.note.id);
            }
        });
        ids
    }
}

/// As much of the loop as the region has room for.
pub fn once(region: &Region) -> Tick {
    region.content_len.min(region.len)
}

/// The notes that are heard. Those behind the end of a region that was cut shorter are kept, but silent.
fn audible(region: &Region) -> &[Note] {
    let end = region.notes.partition_point(|n| n.start < once(region));
    &region.notes[..end]
}

/// A moment of the song as one of the loop: the nearest there is, for one outside the region.
pub fn inside(region: &Region, tick: Tick) -> Tick {
    let within = (tick - region.start).clamp(0, (region.len - 1).max(0));
    within % region.content_len.max(1)
}

/// The note nearest to a moment of the song, and of a chord the lowest.
pub fn near(region: &Region, tick: Tick) -> Option<&Note> {
    let at = inside(region, tick);
    audible(region).iter().min_by_key(|n| (n.start - at).abs())
}

/// The one before or after the place of another, by time and then by pitch. Beyond the last one there is that one.
pub fn beside<'a>(region: &'a Region, from: &Note, way: i32) -> Option<&'a Note> {
    let notes = audible(region);
    let place = |n: &Note| (n.start, n.key, n.id);
    let from = place(from);
    if way > 0 {
        let next = notes.iter().find(|n| place(n) > from);
        next.or(notes.last())
    } else {
        let next = notes.iter().rev().find(|n| place(n) < from);
        next.or(notes.first())
    }
}

/// Move notes together, `by` in time and `up` in rows, as far as all of them can go. `transpose` is
/// the region's: rows are what sounds, notes keep what was played.
pub fn moved(
    notes: &[Note],
    by: Tick,
    up: i32,
    content: Tick,
    rows: &Rows,
    transpose: i8,
) -> Vec<Note> {
    let first = notes.iter().map(|n| n.start).min().unwrap_or(0);
    let last = notes.iter().map(|n| n.start).max().unwrap_or(0);
    let by = by.clamp(-first, (content - 1 - last).max(-first));
    let sounds = |n: &Note| (n.key as i32 + transpose as i32).clamp(0, 127) as u8;
    let row = |n: &Note| rows.row(sounds(n));
    let low = notes.iter().map(row).min().unwrap_or(0);
    let high = notes.iter().map(row).max().unwrap_or(0);
    let up = up.clamp(-low, (rows.count() - 1 - high).max(-low));
    let shift = |n: &Note| {
        let key = rows.key(row(n) + up).filter(|_| up != 0);
        let raw = key.map_or(n.key as i32, |k| k as i32 - transpose as i32);
        Note {
            start: n.start + by,
            key: raw.clamp(0, 127) as u8,
            // A string cannot play every key, but its colour still tells where the note came from.
            ..n.clone()
        }
    };
    notes.iter().map(shift).collect()
}

/// Make notes longer or shorter by the same amount.
pub fn stretched(notes: &[Note], by: Tick) -> Vec<Note> {
    let stretch = |n: &Note| Note {
        len: (n.len + by).max(SHORTEST.min(n.len)),
        ..n.clone()
    };
    notes.iter().map(stretch).collect()
}

pub fn louder(notes: &[Note], by: i32) -> Vec<Note> {
    let change = |n: &Note| Note {
        vel: (n.vel as i32 + by).clamp(1, 127) as u8,
        ..n.clone()
    };
    notes.iter().map(change).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_model::Quantize;

    const BAR: Tick = PPQ * 4;

    fn note(id: u32, start: Tick, key: u8) -> Note {
        Note {
            id,
            start,
            len: PPQ,
            key,
            vel: 80,
            string: 3,
            bends: vec![],
            expr: vec![],
        }
    }

    fn region(notes: Vec<Note>) -> Region {
        Region {
            id: 1,
            start: 2 * BAR,
            len: 4 * BAR,
            content_len: 2 * BAR,
            name: String::new(),
            muted: false,
            quantize: Quantize::default(),
            transpose: 0,
            notes,
        }
    }

    fn area() -> Rect {
        Rect::from_min_max(pos2(100.0, 50.0), pos2(1100.0, 450.0))
    }

    #[test]
    fn everything_is_visible_when_it_opens() {
        let mut region = region(vec![note(1, 0, 40), note(2, PPQ, 64)]);
        let roll = Roll::fit(&region, false, area(), BAR, 0);
        for n in [40, 64] {
            let y = roll.y(n);
            assert!(
                y >= 0.0 && y + roll.row <= area().height() + 0.1,
                "{n}: {y}"
            );
        }
        assert!((roll.axis.x(2.0 * BAR as f64) - 14.0).abs() < 0.1);
        assert_eq!(roll.key_at(roll.y(52) + 1.0), Some(52));
        assert_eq!(roll.key_at(roll.y(52) + roll.row - 1.0), Some(52));

        region.notes[1].key = 71;
        let drums = Roll::fit(&region, true, area(), BAR, 0);
        let keys: Vec<u8> = drums.visible(area().height()).map(|(_, k)| k).collect();
        assert_eq!(
            keys.len(),
            16,
            "the kit and the two keys that are not part of it"
        );
        assert_eq!(
            (keys[0], keys[1]),
            (36, 38),
            "kick at the bottom, then the snare"
        );
        assert!(keys.contains(&40) && keys.contains(&71));
    }

    #[test]
    fn drum_hits_move_from_drum_to_drum() {
        let region = region(vec![note(1, 0, 36), note(2, PPQ, 42)]);
        let rows = Rows::drums(&region);
        let up = moved(&region.notes, 0, 1, BAR, &rows, 0);
        assert_eq!((up[0].key, up[1].key), (38, 44));
        let down = moved(&region.notes, 0, -3, BAR, &rows, 0);
        assert_eq!(
            (down[0].key, down[1].key),
            (36, 42),
            "the kick is at the bottom"
        );
    }

    #[test]
    fn a_tap_finds_the_note_it_means_also_in_a_repeat() {
        let region = region(vec![note(1, 0, 60), note(2, 0, 61), note(3, PPQ * 3, 60)]);
        let roll = Roll::fit(&region, false, area(), BAR, 0);
        let find = |tick: Tick, key: i32, dx: f32, selected: &[NoteId]| {
            let pos = pos2(
                area().left() + roll.axis.x((2 * BAR + tick) as f64) + dx,
                area().top() + roll.y(key) + roll.row / 2.0,
            );
            roll.note_at(&region, area(), pos, selected)
                .map(|h| (h.note.id, h.repeat))
        };
        assert_eq!(find(PPQ / 2, 60, 0.0, &[]), Some((1, 0)));
        assert_eq!(find(PPQ / 2, 61, 0.0, &[1]), Some((2, 0)));
        assert_eq!(find(0, 60, -8.0, &[]), Some((1, 0)), "just beside it");
        assert_eq!(find(2 * PPQ, 60, 0.0, &[]), None);
        let wide = Roll {
            axis: Axis {
                scale: roll.axis.scale / 2.0,
                ..roll.axis
            },
            ..roll
        };
        let x = area().left() + wide.axis.x((4 * BAR + PPQ / 2) as f64);
        let y = area().top() + wide.y(60) + 4.0;
        let hit = wide.note_at(&region, area(), pos2(x, y), &[]).unwrap();
        assert_eq!((hit.note.id, hit.repeat), (1, 1));
    }

    #[test]
    fn notes_move_together_and_stop_together() {
        let notes = [note(1, 100, 1), note(2, 900, 120)];
        let all = Rows::all();
        let down = moved(&notes, -5000, -12, BAR, &all, 0);
        assert_eq!((down[0].start, down[1].start), (0, 800));
        assert_eq!((down[0].key, down[1].key), (0, 119));
        let up = moved(&notes, BAR * 9, 12, BAR, &all, 0);
        assert_eq!(up[1].start, BAR - 1);
        assert_eq!(up[1].start - up[0].start, 800);
        assert_eq!(up[1].key, 127);
        // In a region that is transposed up, keys are kept as played.
        assert_eq!(moved(&notes[1..], 0, -2, BAR, &all, 5)[0].key, 118);
    }

    #[test]
    fn lengths_and_loudness_stay_sensible() {
        let mut short = note(1, 0, 60);
        short.len = 40;
        let out = stretched(&[note(2, 0, 60), short], -5000);
        assert_eq!((out[0].len, out[1].len), (SHORTEST, 40));
        assert_eq!(louder(&[note(1, 0, 60)], 500)[0].vel, 127);
        assert_eq!(louder(&[note(1, 0, 60)], -500)[0].vel, 1);
    }

    #[test]
    fn the_keys_find_a_note_and_then_the_ones_beside_it() {
        let mut region = region(vec![
            note(1, 0, 60),
            note(2, PPQ, 50),
            note(3, PPQ, 64),
            note(4, PPQ * 3, 48),
            note(5, PPQ * 9, 48),
        ]);
        let id = |found: Option<&Note>| found.map(|n| n.id);
        let near = |tick: Tick| id(super::near(&region, tick));
        assert_eq!(near(0), Some(1), "before the region");
        assert_eq!(near(2 * BAR + PPQ + 10), Some(2), "the lowest of a chord");
        assert_eq!(
            near(4 * BAR + PPQ * 3),
            Some(4),
            "in the second time around"
        );
        assert_eq!(near(99 * BAR), Some(4), "behind it");

        let beside = |from: usize, way: i32| id(super::beside(&region, &region.notes[from], way));
        assert_eq!(
            (beside(0, 1), beside(1, 1), beside(2, 1)),
            (Some(2), Some(3), Some(4))
        );
        assert_eq!(beside(3, 1), Some(4), "the next one is never heard");
        assert_eq!((beside(3, -1), beside(0, -1)), (Some(3), Some(1)));
        // Where one was that is no longer there.
        assert_eq!(
            id(super::beside(&region, &note(9, PPQ * 2, 1), -1)),
            Some(3)
        );
        region.notes.clear();
        assert_eq!(
            (
                id(super::near(&region, 0)),
                id(super::beside(&region, &note(9, 0, 1), 1))
            ),
            (None, None)
        );
    }

    #[test]
    fn a_note_comes_into_sight_with_as_little_scrolling_as_possible() {
        let notes = vec![note(1, 0, 60), note(2, PPQ, 90), note(3, PPQ * 7, 61)];
        let region = region(notes);
        let mut roll = Roll::fit(&region, false, area(), BAR, 0);
        let heard = |id: u32| heard::first_time(&region, id).unwrap();
        let whole = roll;
        assert!(
            !roll.reveal(area(), &heard(1)) && roll == whole,
            "it is there"
        );

        roll.zoom_keys(0.0, 3.0);
        roll.axis.zoom(0.0, 4.0);
        assert!(!roll.reveal(area(), &heard(1)));
        let y = roll.y(60);
        assert!(y > 0.0 && y + roll.row <= area().height(), "{y}");
        assert!(roll.reveal(area(), &heard(3)));
        let x = roll.axis.x((2 * BAR + PPQ * 7) as f64);
        assert!(
            (area().width() * 0.2..area().width() * 0.5).contains(&x),
            "{x}"
        );
        assert_eq!(roll.y(60), y, "a row further up is seen as well");
    }

    #[test]
    fn a_box_catches_what_it_touches() {
        let region = region(vec![
            note(1, 0, 60),
            note(2, PPQ * 2, 64),
            note(3, PPQ * 6, 60),
        ]);
        let roll = Roll::fit(&region, false, area(), BAR, 0);
        let x = |t: Tick| area().left() + roll.axis.x((2 * BAR + t) as f64);
        let y = |k: i32| area().top() + roll.y(k);
        let selection = Rect::from_min_max(pos2(x(PPQ / 2), y(65)), pos2(x(PPQ * 3), y(60) + 5.0));
        assert_eq!(roll.notes_in(&region, area(), selection), [1, 2]);
    }

    #[test]
    fn zooming_keeps_the_key_between_the_fingers() {
        let region = region(vec![note(1, 0, 60)]);
        let mut roll = Roll::fit(&region, false, area(), BAR, 0);
        let before = roll.top - 120.0 / roll.row;
        roll.zoom_keys(120.0, 1.4);
        assert!((roll.top - 120.0 / roll.row - before).abs() < 1e-3);
        roll.top = 500.0;
        roll.confine(&region, area());
        assert!(roll.top <= 128.0);
    }
}
