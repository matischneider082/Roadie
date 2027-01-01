//! Brings a part within reach of what there is to play on. What the player sees, what is judged and
//! what is said about it all follow from the one answer, so nobody is asked for a note that is not there.
use super::{asked, Chart, Cue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// `count` keys side by side from a C, the best one for the part unless the player chose `low`.
    /// They are not the `only` ones when a controller or an instrument of one's own has the rest.
    Keys {
        count: u8,
        low: Option<u8>,
        only: bool,
    },
    /// The open strings with the capo on, and as many frets as can be reached.
    Neck { open: [u8; 6], frets: u8 },
}

/// The lowest key can be any of these.
const CS: [u8; 6] = [24, 36, 48, 60, 72, 84];
const OCTAVE: i32 = 12;
/// Moving a part keeps its melody, moving single notes does not. So the whole part goes to another
/// octave as soon as more than one note in this many would have to move by itself.
const FEW: u32 = 4;

pub struct Fit {
    /// Where the keys begin.
    pub low: u8,
    /// How far the whole part moves, in octaves. Negative is down.
    pub octaves: i8,
    /// Single notes move as well, because the part is wider than what can be reached.
    pub folded: bool,
    to: [u8; 128],
}

impl Fit {
    /// For the whole part, whichever bars are played, so that practising four of them teaches the
    /// notes of the whole song.
    pub fn new(notes: &[Cue], level: u8, reach: Reach) -> Self {
        let mut often = [0u32; 128];
        for key in notes.iter().flat_map(|note| asked(&note.keys, level)) {
            often[usize::from(key)] += 1;
        }
        let beside = |has: &dyn Fn(i32) -> bool, octaves: i32| -> u32 {
            (0..128)
                .filter(|&key| !has(key + octaves * OCTAVE))
                .map(|key| often[key as usize])
                .sum()
        };
        let used = |key: &usize| often[*key] > 0;
        let (low, octaves, has): (u8, i32, Box<dyn Fn(i32) -> bool>) = match reach {
            Reach::Keys { count, low, only } => {
                let holds = move |low: u8, key: i32| {
                    (0..i32::from(count)).contains(&(key - i32::from(low)))
                };
                let middle = (0..128).find(used).unwrap_or(60) + (0..128).rfind(used).unwrap_or(60);
                let off_centre =
                    |low: u8| (2 * i32::from(low) + i32::from(count) - 1).abs_diff(middle as i32);
                let low = low.unwrap_or_else(|| {
                    CS.into_iter()
                        .min_by_key(|&low| (beside(&|key| holds(low, key), 0), off_centre(low)))
                        .unwrap_or(CS[0])
                });
                (low, 0, Box::new(move |key| !only || holds(low, key)))
            }
            Reach::Neck { open, frets } => {
                let has = move |key: i32| {
                    let on = |open: u8| (0..=i32::from(frets)).contains(&(key - i32::from(open)));
                    (0..128).contains(&key) && open.into_iter().any(on)
                };
                let all: u32 = often.iter().sum();
                let octaves = if beside(&has, 0) * FEW <= all {
                    0
                } else {
                    // The nearest one, and up before down, where two are as good.
                    [0, 1, -1, 2, -2, 3, -3, 4, -4]
                        .into_iter()
                        .min_by_key(|&octaves| beside(&has, octaves))
                        .unwrap_or(0)
                };
                (CS[0], octaves, Box::new(has))
            }
        };
        let to: [u8; 128] = std::array::from_fn(|key| {
            let at = key as i32 + octaves * OCTAVE;
            (0..=10)
                .flat_map(|n| [at + n * OCTAVE, at - n * OCTAVE])
                .find(|&key| (0..128).contains(&key) && has(key))
                .map_or(key as u8, |key| key as u8)
        });
        let folded = (0..128)
            .filter(used)
            .any(|key| i32::from(to[key]) != key as i32 + octaves * OCTAVE);
        Self {
            low,
            octaves: octaves as i8,
            folded,
            to,
        }
    }

    pub fn key(&self, key: u8) -> u8 {
        self.to.get(usize::from(key)).copied().unwrap_or(key)
    }

    /// Two notes of a chord that meet are one.
    pub(crate) fn keys(&self, keys: &[u8]) -> Vec<u8> {
        let mut keys: Vec<u8> = keys.iter().map(|&key| self.key(key)).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    pub fn chart(&self, chart: &Chart) -> Chart {
        let mut chart = chart.clone();
        for cue in &mut chart.cues {
            cue.keys = self.keys(&cue.keys);
        }
        chart
    }
}
