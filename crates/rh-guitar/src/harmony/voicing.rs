//! Enumerate playable chord grips within a four-fret reach. Keep only the most ergonomic
//! shapes per bass note, in playing order.
use serde::Serialize;
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Shape {
    pub bass: u8,
    /// String 1 first. None is a mute, zero is open.
    pub frets: [Option<u8>; 6],
    pub fingers: [u8; 6],
}

type Grip = [Option<u8>; 6];

const MAX_FRET: u8 = 15;
const MAX_REACH: u8 = 3;
const KEEP_PER_BASS: usize = 5;
const POOL_PER_BASS: usize = 24;

pub fn shapes(root: u8, intervals: &[u8], tuning: &[u8; 6]) -> Vec<Shape> {
    let root = root % 12;
    let wanted = intervals
        .iter()
        .fold(0u16, |mask, step| mask | 1 << ((root + step % 12) % 12));
    if wanted == 0 || wanted.count_ones() > 6 {
        return Vec::new();
    }
    let mut search = Search {
        root,
        wanted,
        tones: wanted.count_ones() as u8,
        tuning,
        pool: std::array::from_fn(|_| Vec::new()),
    };
    search.next(6, [None; 6], 0, 0, 0);
    search.pool.into_iter().flat_map(select_best).collect()
}

#[derive(Clone)]
struct Candidate {
    cost: u16,
    low: u8,
    bass_string: u8,
    has_open: bool,
    full_barre: bool,
    shape: Shape,
}

struct Search<'a> {
    root: u8,
    wanted: u16,
    tones: u8,
    tuning: &'a [u8; 6],
    pool: [Vec<Candidate>; 12],
}

impl Search<'_> {
    fn next(&mut self, left: usize, mut grip: Grip, heard: u16, low: u8, high: u8) {
        if (self.wanted & !heard).count_ones() as usize > left {
            return;
        }
        if left == 0 {
            self.keep(grip, low, high);
            return;
        }
        let i = left - 1;
        self.next(i, grip, heard, low, high);
        let open = self.tuning[i];
        let end = if low == 0 {
            MAX_FRET
        } else {
            (low + MAX_REACH).min(MAX_FRET)
        };
        for fret in 0..=end {
            if fret != 0 && fret + MAX_REACH < high {
                continue;
            }
            let Some(key) = open.checked_add(fret).filter(|k| *k <= 127) else {
                continue;
            };
            let bit = 1 << (key % 12);
            if self.wanted & bit == 0 {
                continue;
            }
            grip[i] = Some(fret);
            let first = if low == 0 || (fret > 0 && fret < low) {
                fret
            } else {
                low
            };
            self.next(i, grip, heard | bit, first, high.max(fret));
        }
    }

    fn keep(&mut self, grip: Grip, low: u8, high: u8) {
        let mut bass_key = u8::MAX;
        let mut next_key = u8::MAX;
        let mut bass_string = 0u8;
        let mut strings = 0u16;
        let mut first = 6usize;
        let mut last = 0usize;
        let mut opens = 0u16;

        for (i, fret) in grip.iter().enumerate() {
            if let Some(f) = fret {
                let key = self.tuning[i] + f;
                if key < bass_key {
                    next_key = bass_key;
                    bass_key = key;
                    bass_string = i as u8;
                } else if key > bass_key && key < next_key {
                    next_key = key;
                }
                strings += 1;
                first = first.min(i);
                last = i;
                if *f == 0 {
                    opens += 1;
                }
            }
        }
        if strings < 2 {
            return;
        }

        let holes = (last + 1 - first) as u16 - strings;
        let muted_treble = first as u16;
        let muted_bass = (5 - last) as u16;
        let span = u16::from(high - low);
        let bass = bass_key % 12;

        // Power chords (two pitch classes) naturally sit on 2-3 bass strings; larger chords should
        // strum cleanly through the treble strings rather than stopping short.
        let mut base_cost = 18 * holes + 2 * u16::from(low) + span * span;
        if self.tones == 2 {
            base_cost += muted_treble + 6 * muted_bass;
            if strings == 2 {
                base_cost += 3;
            } else if strings > 3 {
                base_cost += 3 * (strings - 3);
            }
        } else {
            base_cost += 10 * muted_treble + 3 * muted_bass;
            if strings < 4 {
                base_cost += 12 * (4 - strings);
            }
        }

        // Open strings belong in open position; mixing them with higher frets makes awkward drones.
        if opens > 0 && low > 0 {
            if low >= 4 {
                base_cost += 16 + 2 * u16::from(low - 4);
            } else if high >= 5 {
                base_cost += 14;
            } else if low == 3 && high >= 4 {
                base_cost += 9;
            } else if high >= 4 {
                base_cost += 4;
            }
        }

        // Keep the low register clear: close clashes and root-position low fourths sound muddy.
        if next_key != u8::MAX && bass_key < 52 {
            let gap = next_key - bass_key;
            if gap <= 2 {
                base_cost += 8;
            } else if gap == 6 {
                base_cost += 4;
            } else if gap == 5 && bass == self.root && bass_key < 50 {
                base_cost += 5;
            }
        }

        let pool = &mut self.pool[bass as usize];
        let ceiling = if pool.len() == POOL_PER_BASS {
            pool[POOL_PER_BASS - 1].cost
        } else {
            u16::MAX
        };
        if base_cost >= ceiling {
            return;
        }

        let Some(fingering) = best_fingering(&grip, low, high, ceiling - base_cost) else {
            return;
        };
        let cost = base_cost + fingering.cost;
        if cost >= ceiling {
            return;
        }

        let candidate = Candidate {
            cost,
            low,
            bass_string,
            has_open: opens > 0,
            full_barre: fingering.full_barre,
            shape: Shape {
                bass,
                frets: grip,
                fingers: fingering.fingers,
            },
        };
        let at = pool.partition_point(|other| cmp_candidate(other, &candidate).is_le());
        if at < POOL_PER_BASS {
            pool.insert(at, candidate);
            pool.truncate(POOL_PER_BASS);
        }
    }
}

fn cmp_candidate(a: &Candidate, b: &Candidate) -> Ordering {
    (a.cost, a.low, a.shape.frets).cmp(&(b.cost, b.low, b.shape.frets))
}

fn is_fret_subset(sub: &Grip, sup: &Grip) -> bool {
    let mut strict = false;
    for (a, b) in sub.iter().zip(sup.iter()) {
        match (a, b) {
            (None, Some(_)) => strict = true,
            (None, None) => {}
            (Some(x), Some(y)) if x == y => {}
            _ => return false,
        }
    }
    strict
}

fn select_best(pool: Vec<Candidate>) -> Vec<Shape> {
    // Drop strict sub-voicings of an already-kept shape unless the smaller grip avoids a full barre
    // (e.g. keeping the 4-string beginner F xx3211 alongside the 6-string F barre 133211).
    let mut kept: Vec<Candidate> = Vec::with_capacity(pool.len());
    for cand in pool {
        let dominated = kept.iter().any(|better| {
            is_fret_subset(&cand.shape.frets, &better.shape.frets)
                && !(better.full_barre && !cand.full_barre)
        });
        if !dominated {
            kept.push(cand);
        }
    }

    // Pick up to KEEP_PER_BASS shapes, nudging toward distinct neck zones (distinguishing open from
    // closed grips) so movable barre shapes appear alongside open chords.
    let mut chosen: Vec<Candidate> = Vec::with_capacity(KEEP_PER_BASS);
    let mut used = vec![false; kept.len()];
    for _ in 0..KEEP_PER_BASS.min(kept.len()) {
        let mut best_idx = None;
        let mut best_score = u16::MAX;
        for (idx, cand) in kept.iter().enumerate() {
            if used[idx] {
                continue;
            }
            let same_zone = chosen
                .iter()
                .filter(|c| {
                    c.has_open == cand.has_open
                        && c.low.abs_diff(cand.low) <= 1
                        && c.bass_string == cand.bass_string
                })
                .count() as u16;
            let score = cand.cost + 8 * same_zone;
            if score < best_score {
                best_score = score;
                best_idx = Some(idx);
            }
        }
        let Some(idx) = best_idx else { break };
        used[idx] = true;
        chosen.push(kept[idx].clone());
    }
    chosen.sort_by(cmp_candidate);
    chosen.into_iter().map(|c| c.shape).collect()
}

#[derive(Clone, Copy, Default)]
struct Group {
    fret: u8,
    from: usize,
    to: usize,
    mask: u8,
    count: u8,
    /// True when the barre bridges over higher-fretted interior strings (e.g. E-shape barre).
    non_contiguous: bool,
}

#[derive(Clone, Copy, Default)]
struct GroupList {
    items: [Group; 6],
    len: usize,
}

impl GroupList {
    fn push(&mut self, group: Group) {
        self.items[self.len] = group;
        self.len += 1;
    }

    fn as_slice(&self) -> &[Group] {
        &self.items[..self.len]
    }
}

struct Fingering {
    fingers: [u8; 6],
    cost: u16,
    full_barre: bool,
}

/// Find the most ergonomic finger assignment (1..=4) for a grip, or None if physically unplayable
/// with four fingers or worse than `budget`.
fn best_fingering(grip: &Grip, low: u8, high: u8, budget: u16) -> Option<Fingering> {
    if low == 0 {
        return Some(Fingering {
            fingers: [0; 6],
            cost: 0,
            full_barre: false,
        });
    }

    let mut options = [GroupList::default(); 8];
    let mut opt_len = [0usize; 4];
    let mut fret_count = 0usize;

    for fret in low..=high {
        let mut strings = [0usize; 6];
        let mut count = 0usize;
        for (i, &f) in grip.iter().enumerate() {
            if f == Some(fret) {
                strings[count] = i;
                count += 1;
            }
        }
        if count == 0 {
            continue;
        }
        let slot = fret_count * 2;
        for &s in &strings[..count] {
            options[slot].push(single_group(fret, s));
        }
        opt_len[fret_count] = 1;

        if count >= 2 {
            if let Some(barre_groups) = barre_option(grip, fret, low, &strings[..count]) {
                options[slot + 1] = barre_groups;
                opt_len[fret_count] = 2;
            }
        }
        fret_count += 1;
    }

    let mut best: Option<Fingering> = None;
    let total_combos = opt_len[..fret_count].iter().product::<usize>();
    for mut combo in 0..total_combos {
        let mut groups = [Group::default(); 4];
        let mut g_len = 0usize;
        let mut too_many = false;
        for (fi, &choices) in opt_len[..fret_count].iter().enumerate() {
            let pick = combo % choices;
            combo /= choices;
            let src = options[fi * 2 + pick].as_slice();
            if g_len + src.len() > 4 {
                too_many = true;
                break;
            }
            for &g in src {
                groups[g_len] = g;
                g_len += 1;
            }
        }
        if too_many || g_len == 0 {
            continue;
        }
        let limit = best.as_ref().map_or(budget, |b| b.cost);
        if 2 * g_len as u16 >= limit {
            continue;
        }
        eval_partition(&groups[..g_len], low, limit, &mut best);
    }
    best
}

fn single_group(fret: u8, s: usize) -> Group {
    Group {
        fret,
        from: s,
        to: s,
        mask: 1 << s,
        count: 1,
        non_contiguous: false,
    }
}

/// Build an anatomically valid barre grouping for `fret`, if one exists.
/// A flat finger comes from the treble side of the neck, so strings thinner than `from` must be
/// muted or fretted at or above `fret`, never left open or fretted lower.
fn barre_option(grip: &Grip, fret: u8, low: u8, strings: &[usize]) -> Option<GroupList> {
    let mut out = GroupList::default();
    if fret == low {
        let from = strings[0];
        let to = *strings.last()?;
        let interior_clear = grip[from..=to].iter().all(|f| f.is_some_and(|g| g >= fret));
        let treble_clear = grip[..from].iter().all(|f| f.is_none_or(|g| g >= fret));
        if !(interior_clear && treble_clear) {
            return None;
        }
        let mask = strings.iter().fold(0u8, |m, &s| m | (1 << s));
        out.push(Group {
            fret,
            from,
            to,
            mask,
            count: strings.len() as u8,
            non_contiguous: (to - from + 1) > strings.len(),
        });
        return Some(out);
    }

    // Higher-fret partial barre on a contiguous run of strings (e.g. ring finger on C9 x32333).
    let (run_start, run_end) = find_partial_barre(grip, fret)?;
    let mut run_mask = 0u8;
    for s in run_start..=run_end {
        run_mask |= 1 << s;
    }
    out.push(Group {
        fret,
        from: run_start,
        to: run_end,
        mask: run_mask,
        count: (run_end - run_start + 1) as u8,
        non_contiguous: false,
    });
    for &s in strings {
        if s < run_start || s > run_end {
            out.push(single_group(fret, s));
        }
    }
    Some(out)
}

fn find_partial_barre(grip: &Grip, fret: u8) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < 6 {
        if grip[i] == Some(fret) {
            let start = i;
            while i < 6 && grip[i] == Some(fret) {
                i += 1;
            }
            let end = i - 1;
            if end > start && grip[..start].iter().all(|f| f.is_none_or(|g| g >= fret)) {
                return Some((start, end));
            }
        } else {
            i += 1;
        }
    }
    None
}

fn eval_partition(groups: &[Group], low: u8, mut limit: u16, best: &mut Option<Fingering>) {
    let n = groups.len();
    let mut runs = [(0usize, 0usize); 4];
    let mut run_count = 0usize;
    let mut has_wide_step = false;
    let mut start = 0;
    while start < n {
        let mut end = start + 1;
        while end < n && groups[end].fret == groups[start].fret {
            end += 1;
        }
        if end < n && groups[end].fret - groups[start].fret >= 2 {
            has_wide_step = true;
        }
        runs[run_count] = (start, end);
        run_count += 1;
        start = end;
    }

    // Skipping a finger can only improve on consecutive 1..=n when bridging a >= 2-fret jump
    // (e.g. 1-3-4 on Fm 133111 or C5 x355xx), using a higher-fret partial barre, or avoiding an
    // awkward wide index-middle split on the same fret (e.g. 2-3 on 300003).
    let has_higher_barre = groups.iter().any(|g| g.count > 1 && g.fret > low);
    let has_wide_same_fret = groups.windows(2).any(|w| {
        w[0].fret == w[1].fret
            && w[0].count == 1
            && w[1].count == 1
            && group_string_dist(&w[0], &w[1]) >= 4
    });
    let compact_only = !has_wide_step && !has_higher_barre && !has_wide_same_fret;

    const COMPACT: [&[&[u8]]; 5] = [&[], &[&[1]], &[&[1, 2]], &[&[1, 2, 3]], &[&[1, 2, 3, 4]]];
    const ALL_SUBSETS: [&[&[u8]]; 5] = [
        &[],
        &[&[1]],
        &[&[1, 2], &[1, 3], &[1, 4], &[2, 3], &[2, 4]],
        &[&[1, 2, 3], &[1, 2, 4], &[1, 3, 4], &[2, 3, 4]],
        &[&[1, 2, 3, 4]],
    ];
    let subsets = if compact_only {
        COMPACT[n]
    } else {
        ALL_SUBSETS[n]
    };

    let order_combos = 1usize << run_count;
    let mut ordered = [groups[0]; 4];
    for mask in 0..order_combos {
        let mut skip = false;
        let mut pos = 0;
        for (ri, &(s, e)) in runs[..run_count].iter().enumerate() {
            let reverse = (mask >> ri) & 1 != 0;
            let len = e - s;
            if reverse && !(2..=3).contains(&len) {
                skip = true;
                break;
            }
            let mut slice = [groups[s]; 4];
            slice[..len].copy_from_slice(&groups[s..e]);
            slice[..len].sort_by_key(|g| if reverse { g.from } else { 6 - g.to });
            for &g in &slice[..len] {
                ordered[pos] = g;
                pos += 1;
            }
        }
        if skip {
            continue;
        }

        for &finger_set in subsets {
            if let Some(cand) = score_assignment(&ordered[..n], finger_set, low, limit) {
                limit = cand.cost;
                *best = Some(cand);
            }
        }
    }
}

fn group_string_dist(a: &Group, b: &Group) -> usize {
    a.from.saturating_sub(b.to).max(b.from.saturating_sub(a.to))
}

fn group_cost(g: Group, k: u8, idx: usize, low: u8) -> Option<(u16, bool)> {
    let mut cost = 0u16;
    let mut full_barre = false;
    if g.count > 1 {
        let span = g.to - g.from + 1;
        full_barre = span >= 4;
        if g.non_contiguous {
            if k != 1 {
                return None;
            }
            cost += if span >= 4 {
                6 + u16::from(low == 1)
            } else {
                10
            };
        } else if k == 1 {
            cost += if span <= 3 {
                2
            } else {
                5 + u16::from(low == 1)
            };
        } else if k == 3 && span <= 4 {
            // Ring-finger partial barre (C9 x32333, Cm9 x31333, C6 x35555).
            cost += if span <= 3 { 6 } else { 7 };
        } else if k == 2 && span <= 4 {
            cost += 9;
        } else if k == 4 && span == 2 {
            cost += 13;
        } else {
            return None;
        }
    } else if k == 4 {
        cost += 1;
    }

    if idx == 0 && k > 1 {
        cost += 2 * u16::from(k - 1);
    }
    Some((cost, full_barre))
}

fn pair_cost(
    groups: &[Group],
    finger_set: &[u8],
    p: usize,
    low: u8,
    has_barre: bool,
    span: u8,
) -> Option<u16> {
    let a = &groups[p];
    let b = &groups[p + 1];
    let ka = finger_set[p];
    let kb = finger_set[p + 1];
    let dk = kb - ka;
    let df = b.fret - a.fret;
    let ds = group_string_dist(a, b);
    let mut cost = 0u16;

    // Horizontal stretch limits and one-finger-per-fret spacing.
    if dk == 1 {
        if df >= 3 {
            return None;
        }
        if df == 2 {
            if ka == 1 {
                if a.count == 1 && ds >= 3 && low <= 2 {
                    return None;
                }
                cost += if a.count > 1 {
                    2 + u16::from(low == 1)
                } else {
                    5 + 2 * u16::from(low == 1)
                };
            } else {
                if ds >= 2 || low <= 2 {
                    return None;
                }
                cost += 10;
            }
        }
    } else if df > dk {
        cost += 5 * u16::from(df - dk);
    } else if df <= 1 {
        cost += 2 * u16::from(dk - 1);
    }

    if df == 0 {
        let rest = &groups[p + 2..];
        let no_higher_fret = rest.iter().all(|c| c.fret == a.fret);
        if a.count == 1 && b.count == 1 {
            let sa = a.from;
            let sb = b.from;
            let (lo_s, hi_s) = if sa < sb { (sa, sb) } else { (sb, sa) };
            // Trapping higher-fret fingers inside a wide open same-fret split is unplayable
            // without a thumb over the neck (e.g. 103210, x10331).
            if ds >= 4
                && rest
                    .iter()
                    .any(|c| c.fret > a.fret && c.from > lo_s && c.to < hi_s)
            {
                return None;
            }
            if sa > sb {
                if ka == 1 && ds >= 4 {
                    return None;
                }
                cost += match ds {
                    0 | 1 => 0,
                    2 => 1,
                    3 => 3,
                    _ if ka >= 2 && no_higher_fret && !has_barre && span <= 1 => 2,
                    _ if has_barre => 12,
                    _ => 8,
                };
            } else if kb == 4 {
                cost += 6 + ds as u16;
            } else {
                cost += 3 + ds as u16;
            }
        } else {
            // A higher finger cannot reach bass-ward over a flat barre on the same fret.
            if b.from > a.to {
                return None;
            }
            cost += 2 * ds.saturating_sub(1) as u16;
        }
    } else {
        let extra_ds = ds.saturating_sub(1) as u16;
        cost += if ka == 1 { extra_ds / 2 } else { 2 * extra_ds };
    }

    Some(cost)
}

fn score_assignment(groups: &[Group], finger_set: &[u8], low: u8, limit: u16) -> Option<Fingering> {
    let n = groups.len();
    let mut cost: u16 = 2 * n as u16;
    let mut full_barre = false;
    let has_barre = groups.iter().any(|g| g.count > 1);
    let span = groups[n - 1].fret - low;

    for (idx, (&g, &k)) in groups.iter().zip(finger_set.iter()).enumerate() {
        let (add, is_full) = group_cost(g, k, idx, low)?;
        full_barre |= is_full;
        cost += add;
        if cost >= limit {
            return None;
        }
    }

    for p in 0..n - 1 {
        cost += pair_cost(groups, finger_set, p, low, has_barre, span)?;
        if cost >= limit {
            return None;
        }
    }

    let mut fingers = [0u8; 6];
    for (&g, &k) in groups.iter().zip(finger_set.iter()) {
        for (s, slot) in fingers.iter_mut().enumerate() {
            if g.mask & (1 << s) != 0 {
                *slot = k;
            }
        }
    }

    Some(Fingering {
        fingers,
        cost,
        full_barre,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STANDARD: [u8; 6] = [64, 59, 55, 50, 45, 40];
    const DROP_D: [u8; 6] = [64, 59, 55, 50, 45, 38];
    const HALF_DOWN: [u8; 6] = [63, 58, 54, 49, 44, 39];
    const DADGAD: [u8; 6] = [62, 57, 55, 50, 45, 38];
    const OPEN_G: [u8; 6] = [62, 59, 55, 50, 43, 38];
    const OPEN_D: [u8; 6] = [62, 57, 54, 50, 45, 38];
    const NASHVILLE: [u8; 6] = [64, 59, 67, 62, 57, 52];

    const ALL_CHORDS: &[&[u8]] = &[
        &[0, 4, 7],        // Major
        &[0, 3, 7],        // Minor
        &[0, 4, 7, 10],    // Dominant 7
        &[0, 4, 7, 11],    // Major 7
        &[0, 3, 7, 10],    // Minor 7
        &[0, 7],           // Power chord
        &[0, 2, 7],        // Sus2
        &[0, 5, 7],        // Sus4
        &[0, 3, 6],        // Dim
        &[0, 4, 8],        // Aug
        &[0, 4, 7, 9],     // Major 6
        &[0, 3, 7, 9],     // Minor 6
        &[0, 3, 6, 10],    // Half diminished
        &[0, 3, 6, 9],     // Dim 7
        &[0, 2, 4, 7],     // Add 9
        &[0, 2, 3, 7],     // Minor add 9
        &[0, 2, 4, 7, 10], // Dominant 9
        &[0, 2, 4, 7, 11], // Major 9
        &[0, 2, 3, 7, 10], // Minor 9
        &[0, 5, 7, 10],    // Dominant 7 sus4
        &[0, 3, 7, 11],    // Minor major 7
    ];

    /// Parse low-to-high tab strings like `"x 3 2 0 1 0"` into string-1-first frets.
    fn tab(spec: &str) -> [Option<u8>; 6] {
        let parts: Vec<&str> = spec.split_whitespace().collect();
        assert_eq!(parts.len(), 6, "{spec}");
        let mut frets = [None; 6];
        for (i, token) in parts.iter().rev().enumerate() {
            frets[i] = if *token == "x" {
                None
            } else {
                Some(token.parse().unwrap())
            };
        }
        frets
    }

    /// Parse low-to-high finger strings like `"0 3 2 0 1 0"` into string-1-first fingers.
    fn fing(spec: &str) -> [u8; 6] {
        let parts: Vec<&str> = spec.split_whitespace().collect();
        assert_eq!(parts.len(), 6, "{spec}");
        let mut out = [0; 6];
        for (i, token) in parts.iter().rev().enumerate() {
            out[i] = token.parse().unwrap();
        }
        out
    }

    fn for_bass(root: u8, intervals: &[u8], bass: u8, tuning: &[u8; 6]) -> Vec<Shape> {
        shapes(root, intervals, tuning)
            .into_iter()
            .filter(|s| s.bass == bass % 12)
            .collect()
    }

    fn assert_valid_shapes(root: u8, intervals: &[u8], tuning: &[u8; 6], list: &[Shape]) {
        let wanted = intervals.iter().fold(0u16, |mask, step| {
            mask | 1 << ((root % 12 + step % 12) % 12)
        });
        let mut counts = [0usize; 12];
        for (idx, s) in list.iter().enumerate() {
            assert!(s.bass < 12, "invalid bass in {s:?}");
            counts[s.bass as usize] += 1;
            assert!(
                counts[s.bass as usize] <= KEEP_PER_BASS,
                "too many shapes for bass {}",
                s.bass
            );
            assert!(
                !list[..idx].iter().any(|prev| prev.frets == s.frets),
                "duplicate grip {:?}",
                s.frets
            );

            let mut heard = 0u16;
            let mut lowest_key = u8::MAX;
            let mut sounded = 0usize;
            let mut low = u8::MAX;
            let mut high = 0u8;
            let mut finger_fret = [None::<u8>; 5];

            for i in 0..6 {
                match s.frets[i] {
                    None => assert_eq!(s.fingers[i], 0, "muted string has finger: {s:?}"),
                    Some(0) => {
                        assert_eq!(s.fingers[i], 0, "open string has finger: {s:?}");
                        let key = tuning[i];
                        assert!(key <= 127);
                        heard |= 1 << (key % 12);
                        lowest_key = lowest_key.min(key);
                        sounded += 1;
                    }
                    Some(f) => {
                        assert!(f <= MAX_FRET, "fret out of range: {s:?}");
                        let finger = s.fingers[i];
                        assert!(
                            (1..=4).contains(&finger),
                            "fretted string must use finger 1..=4: {s:?}"
                        );
                        if let Some(prev) = finger_fret[finger as usize] {
                            assert_eq!(prev, f, "one finger on two frets: {s:?}");
                        } else {
                            finger_fret[finger as usize] = Some(f);
                        }
                        let key = tuning[i].checked_add(f).expect("MIDI overflow");
                        assert!(key <= 127, "MIDI key out of range: {s:?}");
                        heard |= 1 << (key % 12);
                        lowest_key = lowest_key.min(key);
                        sounded += 1;
                        low = low.min(f);
                        high = high.max(f);
                    }
                }
            }

            assert!(sounded >= 2, "too few strings: {s:?}");
            assert_eq!(heard, wanted, "pitch class mismatch for {s:?}");
            assert_eq!(lowest_key % 12, s.bass, "bass mismatch for {s:?}");
            if low != u8::MAX {
                assert!(high - low <= MAX_REACH, "reach exceeds four frets: {s:?}");
            }

            let mut prev_fret = 0u8;
            for f in finger_fret.into_iter().skip(1).flatten() {
                assert!(f >= prev_fret, "finger frets not monotone: {s:?}");
                prev_fret = f;
            }

            // Any barre (same finger on >= 2 strings) must clear interior and treble strings.
            for k in 1..=4u8 {
                if let Some(f) = finger_fret[k as usize] {
                    let at: Vec<usize> = (0..6).filter(|&i| s.fingers[i] == k).collect();
                    if at.len() >= 2 {
                        let from = at[0];
                        let to = *at.last().unwrap();
                        assert!(
                            s.frets[from..=to].iter().all(|g| g.is_some_and(|v| v >= f)),
                            "barre crosses open/muted/lower string: {s:?}"
                        );
                        assert!(
                            s.frets[..from].iter().all(|g| g.is_none_or(|v| v >= f)),
                            "barre chokes open/lower treble string: {s:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn common_beginner_open_shapes_and_fingerings() {
        let maj = &[0, 4, 7][..];
        let min = &[0, 3, 7][..];
        let dom7 = &[0, 4, 7, 10][..];
        let maj7 = &[0, 4, 7, 11][..];
        let min7 = &[0, 3, 7, 10][..];
        let sus4 = &[0, 5, 7][..];
        let add9 = &[0, 2, 4, 7][..];
        let dom9 = &[0, 2, 4, 7, 10][..];

        let expected: &[(&str, u8, &[u8], &str, &str)] = &[
            ("C", 0, maj, "x 3 2 0 1 0", "0 3 2 0 1 0"),
            ("G", 7, maj, "3 2 0 0 0 3", "2 1 0 0 0 3"),
            ("D", 2, maj, "x x 0 2 3 2", "0 0 0 1 3 2"),
            ("A", 9, maj, "x 0 2 2 2 0", "0 0 1 2 3 0"),
            ("E", 4, maj, "0 2 2 1 0 0", "0 2 3 1 0 0"),
            ("Am", 9, min, "x 0 2 2 1 0", "0 0 2 3 1 0"),
            ("Em", 4, min, "0 2 2 0 0 0", "0 1 2 0 0 0"),
            ("Dm", 2, min, "x x 0 2 3 1", "0 0 0 2 3 1"),
            ("G7", 7, dom7, "3 2 0 0 0 1", "3 2 0 0 0 1"),
            ("D7", 2, dom7, "x x 0 2 1 2", "0 0 0 2 1 3"),
            ("A7", 9, dom7, "x 0 2 0 2 0", "0 0 1 0 2 0"),
            ("E7", 4, dom7, "0 2 0 1 0 0", "0 2 0 1 0 0"),
            ("B7", 11, dom7, "x 2 1 2 0 2", "0 2 1 3 0 4"),
            ("Cmaj7", 0, maj7, "x 3 2 0 0 0", "0 2 1 0 0 0"),
            ("Gmaj7", 7, maj7, "3 2 0 0 0 2", "3 2 0 0 0 1"),
            ("Dmaj7", 2, maj7, "x x 0 2 2 2", "0 0 0 1 1 1"),
            ("Amaj7", 9, maj7, "x 0 2 1 2 0", "0 0 2 1 3 0"),
            ("Fmaj7", 5, maj7, "x x 3 2 1 0", "0 0 3 2 1 0"),
            ("Am7", 9, min7, "x 0 2 0 1 0", "0 0 2 0 1 0"),
            ("Em7", 4, min7, "0 2 0 0 0 0", "0 1 0 0 0 0"),
            ("Dm7", 2, min7, "x x 0 2 1 1", "0 0 0 2 1 1"),
            ("Esus4", 4, sus4, "0 2 2 2 0 0", "0 1 2 3 0 0"),
            ("Asus4", 9, sus4, "x 0 2 2 3 0", "0 0 1 2 3 0"),
            ("Cadd9", 0, add9, "x 3 2 0 3 0", "0 2 1 0 3 0"),
            ("C9", 0, dom9, "x 3 2 3 3 3", "0 2 1 3 3 3"),
        ];

        for &(name, root, iv, want_frets, want_fingers) in expected {
            let found = for_bass(root, iv, root, &STANDARD);
            assert!(!found.is_empty(), "{name} produced no shapes");
            assert_eq!(found[0].frets, tab(want_frets), "{name} #1 frets");
            assert_eq!(found[0].fingers, fing(want_fingers), "{name} #1 fingers");
        }

        // Four-finger open G should sit right behind three-finger open G with distinct fingers 3 & 4.
        let g = for_bass(7, maj, 7, &STANDARD);
        assert_eq!(g[1].frets, tab("3 2 0 0 3 3"));
        assert_eq!(g[1].fingers, fing("2 1 0 0 3 4"));
    }

    #[test]
    fn ergonomic_barre_and_power_chord_shapes() {
        let maj = &[0, 4, 7][..];
        let min = &[0, 3, 7][..];
        let dom7 = &[0, 4, 7, 10][..];
        let pow5 = &[0, 7][..];

        // Beginner F mini-barre and full F barre should both lead F major.
        let f = for_bass(5, maj, 5, &STANDARD);
        assert_eq!(f[0].frets, tab("x x 3 2 1 1"));
        assert_eq!(f[0].fingers, fing("0 0 3 2 1 1"));
        assert_eq!(f[1].frets, tab("1 3 3 2 1 1"));
        assert_eq!(f[1].fingers, fing("1 3 4 2 1 1"));

        // Minor E-shape barres use 1-3-4 (one finger per fret), not 1-2-3.
        let fm = for_bass(5, min, 5, &STANDARD);
        assert_eq!(fm[0].frets, tab("x x 3 1 1 1"));
        assert_eq!(fm[0].fingers, fing("0 0 3 1 1 1"));
        assert_eq!(fm[1].frets, tab("1 3 3 1 1 1"));
        assert_eq!(fm[1].fingers, fing("1 3 4 1 1 1"));

        let fsharp_m = for_bass(6, min, 6, &STANDARD);
        assert_eq!(fsharp_m[1].frets, tab("2 4 4 2 2 2"));
        assert_eq!(fsharp_m[1].fingers, fing("1 3 4 1 1 1"));

        // Classic A-shape, Am-shape, and dominant-7 barres lead their chords.
        for (name, root, iv, want_frets, want_fingers) in [
            ("Bb", 10, maj, "x 1 3 3 3 1", "0 1 2 3 4 1"),
            ("B", 11, maj, "x 2 4 4 4 2", "0 1 2 3 4 1"),
            ("Bm", 11, min, "x 2 4 4 3 2", "0 1 3 4 2 1"),
            ("Cm", 0, min, "x 3 5 5 4 3", "0 1 3 4 2 1"),
            ("C7", 0, dom7, "x 3 5 3 5 3", "0 1 3 1 4 1"),
            ("F7", 5, dom7, "1 3 1 2 1 1", "1 3 1 2 1 1"),
        ] {
            let list = for_bass(root, iv, root, &STANDARD);
            assert_eq!(list[0].frets, tab(want_frets), "{name} #1 frets");
            assert_eq!(list[0].fingers, fing(want_fingers), "{name} #1 fingers");
        }

        // Open chords also offer classic movable barre shapes among their alternatives.
        for (name, root, iv, barre_frets, barre_fingers) in [
            ("C barre", 0, maj, "x 3 5 5 5 3", "0 1 2 3 4 1"),
            ("G barre", 7, maj, "3 5 5 4 3 3", "1 3 4 2 1 1"),
            ("D barre", 2, maj, "x 5 7 7 7 5", "0 1 2 3 4 1"),
            ("A barre", 9, maj, "5 7 7 6 5 5", "1 3 4 2 1 1"),
            ("Am barre", 9, min, "5 7 7 5 5 5", "1 3 4 1 1 1"),
        ] {
            let list = for_bass(root, iv, root, &STANDARD);
            let found = list
                .iter()
                .find(|s| s.frets == tab(barre_frets))
                .unwrap_or_else(|| panic!("{name} missing from {list:?}"));
            assert_eq!(found.fingers, fing(barre_fingers), "{name} fingers");
        }

        // Power chords sit on the bass strings with one-finger-per-fret numbering.
        for (name, root, want_frets, want_fingers) in [
            ("E5", 4, "0 2 2 x x x", "0 1 2 0 0 0"),
            ("A5", 9, "x 0 2 2 x x", "0 0 1 2 0 0"),
            ("G5", 7, "3 5 5 x x x", "1 3 4 0 0 0"),
            ("C5", 0, "x 3 5 5 x x", "0 1 3 4 0 0"),
        ] {
            let list = for_bass(root, pow5, root, &STANDARD);
            assert_eq!(list[0].frets, tab(want_frets), "{name} frets");
            assert_eq!(list[0].fingers, fing(want_fingers), "{name} fingers");
        }
    }

    #[test]
    fn slash_chords_and_bass_tracking() {
        let maj = &[0, 4, 7][..];
        for (name, root, bass, want_frets, want_fingers) in [
            ("C/E", 0, 4, "0 3 2 0 1 0", "0 3 2 0 1 0"),
            ("C/G", 0, 7, "3 3 2 0 1 0", "3 4 2 0 1 0"),
            ("D/F#", 2, 6, "2 0 0 2 3 2", "1 0 0 2 4 3"),
            ("D/A", 2, 9, "x 0 0 2 3 2", "0 0 0 1 3 2"),
            ("G/B", 7, 11, "x 2 0 0 0 3", "0 1 0 0 0 2"),
            ("F/C", 5, 0, "x 3 3 2 1 1", "0 3 4 2 1 1"),
        ] {
            let list = for_bass(root, maj, bass, &STANDARD);
            assert!(!list.is_empty(), "{name} missing");
            assert_eq!(list[0].frets, tab(want_frets), "{name} frets");
            assert_eq!(list[0].fingers, fing(want_fingers), "{name} fingers");
        }

        // Re-entrant tuning: bass is the lowest sounding MIDI pitch, not string 6.
        let nash = shapes(0, maj, &NASHVILLE);
        assert!(!nash.is_empty());
        assert_valid_shapes(0, maj, &NASHVILLE, &nash);
        for s in &nash {
            let lowest = s
                .frets
                .iter()
                .zip(NASHVILLE)
                .filter_map(|(f, open)| f.map(|f| open + f))
                .min()
                .unwrap();
            assert_eq!(s.bass, lowest % 12);
        }
    }

    #[test]
    fn alternate_tunings_produce_idiomatic_shapes() {
        let maj = &[0, 4, 7][..];
        let pow5 = &[0, 7][..];
        let sus4 = &[0, 5, 7][..];

        // Drop D: six-string open D, open D5, and one-finger barre G5.
        let d_drop = for_bass(2, maj, 2, &DROP_D);
        assert_eq!(d_drop[0].frets, tab("0 0 0 2 3 2"));
        assert_eq!(d_drop[0].fingers, fing("0 0 0 1 3 2"));

        let d5_drop = for_bass(2, pow5, 2, &DROP_D);
        assert_eq!(d5_drop[0].frets, tab("0 0 0 x x x"));
        assert_eq!(d5_drop[0].fingers, fing("0 0 0 0 0 0"));

        let g5_drop = for_bass(7, pow5, 7, &DROP_D);
        assert_eq!(g5_drop[0].frets, tab("5 5 5 x x x"));
        assert_eq!(g5_drop[0].fingers, fing("1 1 1 0 0 0"));

        // DADGAD: all-open Dsus4 and clean open D major.
        let dsus4 = for_bass(2, sus4, 2, &DADGAD);
        assert_eq!(dsus4[0].frets, tab("0 0 0 0 0 0"));
        assert_eq!(dsus4[0].fingers, fing("0 0 0 0 0 0"));

        let d_dadgad = for_bass(2, maj, 2, &DADGAD);
        assert_eq!(d_dadgad[0].frets, tab("0 0 4 2 0 0"));

        // Open G: five-string open G and one-finger barre C at fret 5.
        let g_openg = for_bass(7, maj, 7, &OPEN_G);
        assert_eq!(g_openg[0].frets, tab("x 0 0 0 0 0"));
        assert_eq!(g_openg[0].fingers, fing("0 0 0 0 0 0"));

        let c_openg = for_bass(0, maj, 0, &OPEN_G);
        assert_eq!(c_openg[0].frets, tab("x 5 5 5 5 5"));
        assert_eq!(c_openg[0].fingers, fing("0 1 1 1 1 1"));
    }

    #[test]
    fn coverage_and_invariants_across_tunings() {
        for (name, tuning, check_all_inversions) in [
            ("Standard", STANDARD, true),
            ("Drop D", DROP_D, true),
            ("Half step down", HALF_DOWN, true),
            ("DADGAD", DADGAD, true),
            ("Open G", OPEN_G, false),
            ("Open D", OPEN_D, false),
        ] {
            for root in 0..12u8 {
                for &intervals in ALL_CHORDS {
                    let list = shapes(root, intervals, &tuning);
                    assert_valid_shapes(root, intervals, &tuning, &list);
                    assert!(
                        list.iter().any(|s| s.bass == root),
                        "{name}: missing root-position shape for root={root}, iv={intervals:?}"
                    );
                    if check_all_inversions {
                        for &step in intervals {
                            let bass = (root + step) % 12;
                            assert!(
                                list.iter().any(|s| s.bass == bass),
                                "{name}: missing inversion bass={bass} for root={root}, iv={intervals:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn edge_cases_and_determinism() {
        assert!(shapes(0, &[], &STANDARD).is_empty());
        assert!(shapes(0, &[0, 2, 4, 5, 7, 9, 11], &STANDARD).is_empty());
        assert!(shapes(0, &[0, 4, 7], &[128; 6]).is_empty());

        // High MIDI tunings never overflow 127.
        let high_tuning = [127, 125, 124, 122, 120, 118];
        let high = shapes(0, &[0, 4, 7], &high_tuning);
        assert_valid_shapes(0, &[0, 4, 7], &high_tuning, &high);

        // Non-normalized roots and duplicate/octave-shifted intervals behave identically.
        let a = shapes(0, &[0, 4, 7], &STANDARD);
        let b = shapes(24, &[12, 16, 19, 0], &STANDARD);
        assert_eq!(a, b);
    }
}
