//! Where notes lie on the neck. In per-string modes the guitar says so; for single-channel input
//! and on-screen keys this works it out the way a player would finger it.

use rh_model::STRINGS;

pub(crate) const FRETS: u8 = 24;

/// Best place on the neck for a key: `(string 1..=6, fret)`, preferring low positions near
/// `near_fret`. `None` if the key is off the neck.
pub fn place_on_neck(key: u8, tuning: &[u8; STRINGS], near_fret: u8) -> Option<(u8, u8)> {
    place_on_free_strings(key, tuning, near_fret, |_| true)
}

/// Like [`place_on_neck`], using only strings that `free` allows.
pub(crate) fn place_on_free_strings(
    key: u8,
    tuning: &[u8; STRINGS],
    near_fret: u8,
    free: impl Fn(u8) -> bool,
) -> Option<(u8, u8)> {
    (1..=STRINGS as u8)
        .filter(|string| free(*string))
        .filter_map(|string| Some((string, fret_on(string, key, tuning)?)))
        // One fret further from the hand outweighs up to four frets further up the neck.
        .min_by_key(|(_, fret)| {
            (
                4 * u32::from(fret.abs_diff(near_fret)) + u32::from(*fret),
                *fret,
            )
        })
}

/// The fret that plays `key` on a string, if it has one.
pub(crate) fn fret_on(string: u8, key: u8, tuning: &[u8; STRINGS]) -> Option<u8> {
    key.checked_sub(open_key(string, tuning))
        .filter(|fret| *fret <= FRETS)
}

/// The open key of string 1..=6.
pub(crate) fn open_key(string: u8, tuning: &[u8; STRINGS]) -> u8 {
    tuning[usize::from(string.clamp(1, STRINGS as u8)) - 1]
}

/// The fretting hand: which fret the index finger is at. It covers four frets and moves only as
/// far as it has to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hand(u8);

impl Hand {
    const REACH: u8 = 3;

    pub const fn new() -> Self {
        Self(1)
    }

    /// The `near_fret` that keeps a melody inside the current position. In open position the open
    /// strings are the natural choice, so aim lower there.
    pub fn near(self) -> u8 {
        if self.0 <= 1 {
            1
        } else {
            self.0 + 2
        }
    }

    /// A chord shape shows exactly where the hand is.
    pub fn hold(&mut self, lowest_fret: u8) {
        self.0 = lowest_fret;
    }

    /// Play one fret, shifting only if it is out of reach. Open strings need no hand.
    pub fn reach(&mut self, fret: u8) {
        if fret > 0 {
            self.0 = self.0.min(fret).max(fret.saturating_sub(Self::REACH));
        }
    }
}

/// A sounding note that needs a place.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Finger {
    pub key: u8,
    /// The string it is drawn on now; 0 for a new note.
    pub shown: u8,
}

/// `(string, fret)`, or `(0, 0)` when a note does not fit.
pub(crate) type Place = (u8, u8);
pub(crate) const NOWHERE: Place = (0, 0);

/// Finger up to six notes together: one string each, within reach of one hand if possible, close
/// to where the hand is, moving notes that already have a place only for good reason.
pub(crate) fn finger_chord(
    notes: &[Finger],
    tuning: &[u8; STRINGS],
    hand: Hand,
) -> [Place; STRINGS] {
    let notes = &notes[..notes.len().min(STRINGS)];
    let mut order = [0; STRINGS];
    for (i, slot) in order.iter_mut().enumerate() {
        *slot = i;
    }
    order[..notes.len()].sort_unstable_by_key(|i| notes[*i].key);

    let mut search = Search {
        notes,
        order: &order[..notes.len()],
        tuning,
        hand,
        places: [NOWHERE; STRINGS],
        best: [NOWHERE; STRINGS],
        best_cost: f32::INFINITY,
    };
    search.place_from(0, 0.0, 0, None);
    search.best
}

/// Exhaustive search with pruning. At most six notes on six strings, so it stays small.
struct Search<'a> {
    notes: &'a [Finger],
    /// Indices into `notes`, lowest key first.
    order: &'a [usize],
    tuning: &'a [u8; STRINGS],
    hand: Hand,
    places: [Place; STRINGS],
    best: [Place; STRINGS],
    best_cost: f32,
}

impl Search<'_> {
    const NO_PLACE: f32 = 40.0;
    /// A lower note on a higher string than its neighbour: possible, seldom played.
    const CROSSED: f32 = 4.0;
    const MOVED: f32 = 0.6;
    /// An open string under a hand that is above this fret.
    const OPEN_UP_THE_NECK: f32 = 0.8;
    const OPEN_POSITION: u8 = 3;

    fn place_from(&mut self, depth: usize, cost: f32, used: u8, reach: Option<(u8, u8)>) {
        if cost + stretch(reach) >= self.best_cost {
            return;
        }
        let Some(&i) = self.order.get(depth) else {
            return self.finish(cost, reach);
        };
        let note = self.notes[i];
        for string in (1..=STRINGS as u8).rev() {
            let bit = 1 << (string - 1);
            if used & bit != 0 {
                continue;
            }
            let Some(fret) = fret_on(string, note.key, self.tuning) else {
                continue;
            };
            // Lower pitches have already been placed. A set bit below this one
            // means one of them lies on a higher string.
            let crossed = (used & (bit - 1)).count_ones();
            let next = match (fret, reach) {
                (0, _) => reach,
                (_, None) => Some((fret, fret)),
                (_, Some((low, high))) => Some((low.min(fret), high.max(fret))),
            };
            let moved = note.shown != 0 && note.shown != string;
            self.places[i] = (string, fret);
            self.place_from(
                depth + 1,
                cost + crossed as f32 * Self::CROSSED + f32::from(u8::from(moved)) * Self::MOVED,
                used | bit,
                next,
            );
            self.places[i] = NOWHERE;
        }
        self.place_from(depth + 1, cost + Self::NO_PLACE, used, reach);
    }

    fn finish(&mut self, cost: f32, reach: Option<(u8, u8)>) {
        let placed = self.places.iter().filter(|p| p.0 != 0).count().max(1) as f32;
        let open = self.places.iter().filter(|p| p.0 != 0 && p.1 == 0).count() as f32;
        let height = self.places.iter().map(|p| f32::from(p.1)).sum::<f32>() / placed;
        let shift = reach.map_or(0.0, |(low, _)| f32::from(low.abs_diff(self.hand.0)));
        let up_the_neck = reach.is_some_and(|(low, _)| low > Self::OPEN_POSITION);
        let odd_open = if up_the_neck {
            open * Self::OPEN_UP_THE_NECK
        } else {
            0.0
        };
        let total = cost + odd_open + stretch(reach) + shift + 0.25 * height;
        if total < self.best_cost {
            (self.best, self.best_cost) = (self.places, total);
        }
    }
}

/// How hard a span of frets is to hold.
fn stretch(reach: Option<(u8, u8)>) -> f32 {
    match reach.map_or(0, |(low, high)| high - low) {
        0..=3 => 0.0,
        4 => 1.5,
        span => 6.0 + 5.0 * f32::from(span - 5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STANDARD: [u8; 6] = [64, 59, 55, 50, 45, 40];

    fn frets(keys: &[u8], hand: u8) -> [Option<u8>; 6] {
        let notes: Vec<Finger> = keys
            .iter()
            .map(|key| Finger {
                key: *key,
                shown: 0,
            })
            .collect();
        let mut shape = [None; 6];
        for (string, fret) in finger_chord(&notes, &STANDARD, Hand(hand)) {
            if string != 0 {
                shape[6 - usize::from(string)] = Some(fret);
            }
        }
        shape
    }

    #[test]
    fn single_notes_prefer_the_hand_then_low_frets() {
        assert_eq!(place_on_neck(64, &STANDARD, 0), Some((1, 0)));
        assert_eq!(place_on_neck(45, &STANDARD, 0), Some((5, 0)));
        assert_eq!(place_on_neck(47, &STANDARD, 0), Some((5, 2)));
        assert_eq!(place_on_neck(45, &STANDARD, 5), Some((6, 5)));
        assert_eq!(place_on_neck(64, &STANDARD, 7), Some((2, 5)));
        assert_eq!(place_on_neck(64, &STANDARD, 9), Some((3, 9)));
        assert_eq!(place_on_neck(88, &STANDARD, 0), Some((1, 24)));
        assert_eq!(place_on_neck(39, &STANDARD, 0), None);
        assert_eq!(place_on_neck(89, &STANDARD, 0), None);
        assert_eq!(place_on_neck(200, &[250; 6], 255), None);
    }

    #[test]
    fn chords_get_playable_shapes() {
        let open_e = [Some(0), Some(2), Some(2), Some(1), Some(0), Some(0)];
        assert_eq!(frets(&[40, 47, 52, 56, 59, 64], 1), open_e);
        let c = [None, Some(3), Some(2), Some(0), Some(1), Some(0)];
        assert_eq!(frets(&[48, 52, 55, 60, 64], 1), c);
        let a_minor_barre = [Some(5), Some(7), Some(7), Some(5), Some(5), Some(5)];
        assert_eq!(frets(&[45, 52, 57, 60, 64, 69], 1), a_minor_barre);
        let shell = [Some(5), None, Some(5), Some(5), None, None];
        assert_eq!(frets(&[45, 55, 60], 5), shell);
    }

    #[test]
    fn a_note_without_a_free_string_is_left_out() {
        let places = finger_chord(
            &[Finger { key: 41, shown: 6 }, Finger { key: 42, shown: 0 }],
            &STANDARD,
            Hand::new(),
        );
        assert_eq!(places[0], (6, 1));
        assert_eq!(places[1], NOWHERE);
    }

    #[test]
    fn hand_moves_as_little_as_needed() {
        let mut hand = Hand(5);
        hand.reach(8);
        assert_eq!(hand.0, 5);
        hand.reach(9);
        assert_eq!(hand.0, 6);
        hand.reach(3);
        assert_eq!(hand.0, 3);
        hand.reach(0);
        assert_eq!(hand.0, 3, "open strings need no hand");
    }
}
