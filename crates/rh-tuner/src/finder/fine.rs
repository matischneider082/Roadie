//! The exact pitch, from the partials of the string.
//!
//! Each partial is mixed down to a standstill: multiplied by a rotation at the frequency it should
//! have. If that frequency is right the result holds still, and if it is a little off it turns
//! slowly, which can be measured to a fraction of a cent within a few hundred milliseconds.
//!
//! A real string is stiff, so its partials are not whole multiples of the fundamental: partial `k`
//! is sharp by the factor `sqrt(1 + B k²)`. Whoever ignores this reads a low E several cents sharp,
//! and differently for every pick stroke. So pitch and stiffness are fitted together to all partials
//! that can be heard, each trusted according to how still it holds. That also makes one partial
//! disturbed by mains hum, or a fundamental the microphone cannot pick up, matter little.

use super::leftover::Leftover;
use std::f64::consts::TAU;

/// Longest stretch looked at, in samples.
pub const LONGEST: usize = 4096;
/// Partials that are worth the effort.
const PARTIALS: usize = 12;
/// Short sums per stretch, at most.
const SUMS: usize = 72;

/// One cent as a natural logarithm.
const CENT: f64 = std::f64::consts::LN_2 / 1200.0;
/// How far partials of real strings stray from the formula.
const STRAY: f64 = 0.6 * CENT;
/// Uncertainty of a partial that may be mixed with that of another string.
const SHARED: f64 = 4.0 * CENT;
/// Half the stiffness `B` of an ordinary guitar string, and how much strings differ.
const USUAL_BEND: (f64, f64) = (4e-5, 1e-4);
/// Stiffer than any string.
const MOST_BEND: f64 = 8e-4;
/// Partials weaker than this, compared to the strongest, are left out.
const FAINT: f32 = 0.003;
/// Two ways to be mistaken about the octave. The other one, four times, is twice two times.
const STEPS: [Step; 2] = [
    Step {
        factor: 2.0,
        between: [1.0, 3.0, 5.0, 7.0],
        proof: 0.05,
    },
    Step {
        factor: 3.0,
        between: [1.0, 2.0, 4.0, 5.0],
        proof: 0.1,
    },
];
const WHOLE: [f64; 4] = [1.0, 2.0, 3.0, 4.0];
/// Periods it takes to rule a note out.
const ENOUGH: f64 = 10.0;

/// Telling a note from another one `factor` times higher.
struct Step {
    factor: f64,
    /// Partials that only the lower note has.
    between: [f64; 4],
    /// They must be at least this strong, compared to the others. Fainter ones may come from
    /// another string: the B string shakes the third partial of the low E, and the high E that of
    /// the A string.
    proof: f32,
}

/// Whether a pitch is in the right octave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Octave {
    Right,
    /// So far it looks right.
    Likely,
    /// So far it does not.
    Doubtful,
    /// The pitch is this many times higher.
    Times(f64),
}

/// How a stretch of sound is divided to measure one frequency.
#[derive(Clone, Copy)]
struct Plan {
    /// Samples from one sum to the next. Each sum reaches this far to both sides.
    block: usize,
    sums: usize,
    /// Sums under the bell-shaped window that slides along them.
    window: usize,
}

impl Plan {
    /// A block is a quarter of a period, or whole periods, because sums over those lengths cancel
    /// the other partials.
    fn new(len: usize, period: f64) -> Option<Self> {
        let periods = len as f64 / period;
        let block = if periods <= 16.0 {
            period / 4.0
        } else {
            (periods / 48.0).ceil() * period
        };
        let block = (block.round() as usize).max(1);
        let sums = (len / block).saturating_sub(1).min(SUMS);
        // Two periods is the least that tells neighbouring partials apart.
        let least = (2.0 * period / block as f64).round() as usize;
        let window = (sums / 2).max(least);
        (sums >= window + 2).then_some(Self {
            block,
            sums,
            window,
        })
    }
}

/// One partial as heard.
#[derive(Clone, Copy, Debug, Default)]
struct Partial {
    /// 1 is the fundamental.
    number: f64,
    /// Logarithm of its frequency relative to `number` times the reference.
    offset: f64,
    /// Uncertainty of `offset`.
    doubt: f64,
    size: f32,
}

/// The result: a fundamental and how stiff its string is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exact {
    pub hz: f64,
    /// Share of the sound that belongs to this note, 0..=1.
    pub share: f32,
    /// What was learned about stiffness, for the next time the same string is heard.
    pub bend: Bend,
}

/// `B / 2` and its uncertainty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend(f64, f64);

impl Default for Bend {
    fn default() -> Self {
        Self(USUAL_BEND.0, USUAL_BEND.1)
    }
}

pub struct Fine {
    rate: f64,
    /// One more than is used, to have a place for the last half of a sum.
    sums: [(f64, f64); SUMS + 2],
    bell: [f64; SUMS],
}

impl Fine {
    pub fn new(rate: f32) -> Self {
        Self {
            rate: f64::from(rate),
            sums: [(0.0, 0.0); SUMS + 2],
            bell: [0.0; SUMS],
        }
    }

    /// Measure the note that `rough_hz` is close to. Partials that `old` notes have as well are
    /// trusted less. `None` when the stretch is too short.
    pub fn measure(
        &mut self,
        sound: &[f32],
        rough_hz: f64,
        bend: Bend,
        old: &Leftover,
    ) -> Option<Exact> {
        let sound = &sound[sound.len().saturating_sub(LONGEST)..];
        let plan = self.prepare(sound.len(), rough_hz)?;
        // The rough pitch counts as well, which steadies the first readings after a pluck.
        let periods = sound.len() as f64 * rough_hz / self.rate;
        let rough_doubt = if old.is_empty() { 5.0 } else { 15.0 };
        let start = Fit::new((30.0 / periods).max(rough_doubt) * CENT, bend);
        let mut fit = start;
        let mut partials = [Partial::default(); PARTIALS];
        let mut count = 0;
        let mut loudest = 0.0f32;
        for number in 1..=PARTIALS {
            let number = number as f64;
            let expected = rough_hz * number * fit.at(number).exp();
            if expected > 0.4 * self.rate {
                break;
            }
            let Some(mut partial) = self.partial(sound, plan, number, rough_hz, expected) else {
                continue;
            };
            if old.owns(expected) {
                partial.doubt = partial.doubt.max(SHARED);
            }
            loudest = loudest.max(partial.size);
            let off = (partial.offset - fit.at(number)).abs();
            let limit = 3.0 * (partial.doubt.powi(2) + fit.variance(number)).sqrt() + 6.0 * CENT;
            if partial.size < FAINT * loudest || off > limit {
                continue;
            }
            fit.add(&partial, 1.0);
            partials[count] = partial;
            count += 1;
        }
        let partials = &partials[..count];
        let fit = agree(partials, fit, start);
        let power: f32 = partials.iter().map(|p| p.size * p.size * 0.5).sum();
        let total = sound.iter().map(|x| x * x).sum::<f32>() / sound.len() as f32;
        (count > 0).then(|| Exact {
            hz: rough_hz * fit.at(1.0).exp(),
            share: (power / total.max(1e-12)).min(1.0),
            bend: fit.bend(),
        })
    }

    /// Whether `hz` is the pitch, or two or three times too high or too low, judging by which
    /// partials are there. Those that `old` notes have as well do not count.
    pub fn octave(
        &mut self,
        sound: &[f32],
        hz: f64,
        lowest: f64,
        old: &Leftover,
    ) -> Option<Octave> {
        let sound = &sound[sound.len().saturating_sub(LONGEST)..];
        let periods = sound.len() as f64 * hz / self.rate;
        for step in &STEPS {
            // Hum can make two or three periods look better than one. Then only every second or
            // third partial is there.
            let plan = self.prepare(sound.len(), hz)?;
            let (own, count) = self.power(sound, plan, hz, &step.between, old);
            let above = self.power(sound, plan, hz * step.factor, &WHOLE, old).0;
            let absent = own < step.proof * step.proof * above;
            if absent && periods > ENOUGH {
                return Some(Octave::Times(step.factor));
            }
            // A single one may be hum.
            if absent || (count < 2 && own < above && periods < 2.0 * ENOUGH) {
                return Some(Octave::Doubtful);
            }
        }
        for step in &STEPS {
            let low = hz / step.factor;
            if low < lowest {
                continue;
            }
            let Some(plan) = self.prepare(sound.len(), low) else {
                return Some(Octave::Likely);
            };
            let own = self.power(sound, plan, hz, &WHOLE, old).0;
            let (between, count) = self.power(sound, plan, low, &step.between, old);
            if count >= 2 && between > step.proof * step.proof * own {
                return Some(Octave::Times(1.0 / step.factor));
            }
            if periods < ENOUGH * step.factor {
                return Some(Octave::Likely);
            }
        }
        Some(Octave::Right)
    }

    /// Power of some partials of `hz`, and how many of them are where they should be.
    fn power(
        &mut self,
        sound: &[f32],
        plan: Plan,
        hz: f64,
        numbers: &[f64],
        old: &Leftover,
    ) -> (f32, usize) {
        let mut found = (0.0, 0);
        for number in numbers {
            let expected = hz * number * (USUAL_BEND.0 * number * number).exp();
            if expected > 0.4 * self.rate {
                break;
            }
            if old.owns(expected) {
                continue;
            }
            let partial = self.partial(sound, plan, *number, hz, expected);
            let near = |p: &Partial| p.offset.abs() < 14.0 * CENT && p.doubt < 8.0 * CENT;
            if let Some(partial) = partial.filter(near) {
                found.0 += partial.size * partial.size;
                found.1 += 1;
            }
        }
        found
    }

    fn prepare(&mut self, len: usize, hz: f64) -> Option<Plan> {
        let plan = Plan::new(len, self.rate / hz)?;
        for (i, weight) in self.bell[..plan.window].iter_mut().enumerate() {
            *weight = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / plan.window as f64).cos();
        }
        Some(plan)
    }

    fn partial(
        &mut self,
        sound: &[f32],
        plan: Plan,
        number: f64,
        base_hz: f64,
        expected: f64,
    ) -> Option<Partial> {
        let window_secs = (plan.window * plan.block) as f64 / self.rate;
        let mut hz = expected;
        let mut turning = self.turning(sound, plan, hz)?;
        // Too far off centre it is heard through the edge of the window; aim again.
        if turning.hz.abs() * window_secs > 0.3 {
            hz += turning.hz;
            turning = self.turning(sound, plan, hz)?;
        }
        let hz = hz + turning.hz;
        if hz <= 0.0 {
            return None;
        }
        Some(Partial {
            number,
            offset: (hz / (number * base_hz)).ln(),
            doubt: STRAY.hypot(turning.doubt / hz),
            size: turning.size,
        })
    }

    /// Mix one frequency down to a standstill and see how fast it still turns.
    fn turning(&mut self, sound: &[f32], plan: Plan, hz: f64) -> Option<Turning> {
        self.mix_down(sound, plan, hz);
        let frames = plan.sums - plan.window + 1;
        let bell = &self.bell[..plan.window];
        let secs_per_block = plan.block as f64 / self.rate;
        let mut line = Line::default();
        let (mut before, mut angle) = ((0.0, 0.0), 0.0f64);
        for frame in 0..frames {
            // The first sum is only half full.
            let sums = &self.sums[frame + 1..=frame + plan.window];
            let (mut re, mut im) = (0.0, 0.0);
            for ((r, i), weight) in sums.iter().zip(bell) {
                re += r * weight;
                im += i * weight;
            }
            if frame == 0 {
                angle = im.atan2(re);
            } else {
                let (r, i) = before;
                angle += (im * r - re * i).atan2(re * r + im * i);
            }
            before = (re, im);
            line.add(frame as f64 * secs_per_block, angle, re * re + im * im);
        }
        let (slope, scatter) = line.slope()?;
        let span = (frames - 1) as f64 * secs_per_block;
        let bell_sum: f64 = bell.iter().sum::<f64>() * plan.block as f64;
        Some(Turning {
            hz: slope / TAU,
            // Neighbouring frames share most of their sound, so they agree more than they should.
            doubt: 3.0 * (0.01 + 2.0 * scatter) / (TAU * span),
            size: (2.0 * (line.weight / frames as f64).sqrt() / bell_sum) as f32,
        })
    }

    /// Every sample counts towards the sums on both sides of it, more for the nearer one. Such
    /// overlapping sums are far better at cancelling the other partials than plain ones.
    fn mix_down(&mut self, sound: &[f32], plan: Plan, hz: f64) {
        let turn = TAU * hz / self.rate;
        let (step_re, step_im) = (turn.cos(), -turn.sin());
        let (mut re, mut im) = (1.0, 0.0);
        let blocks = plan.sums + 1;
        let start = sound.len() - blocks * plan.block;
        let nearer = 1.0 / plan.block as f64;
        self.sums[..=blocks].fill((0.0, 0.0));
        for (index, block) in sound[start..].chunks_exact(plan.block).enumerate() {
            let (mut whole, mut after) = ((0.0, 0.0), (0.0, 0.0));
            let mut share = 0.5 * nearer;
            for x in block {
                let x = f64::from(*x);
                let (r, i) = (x * re, x * im);
                whole = (whole.0 + r, whole.1 + i);
                after = (after.0 + share * r, after.1 + share * i);
                share += nearer;
                (re, im) = (re * step_re - im * step_im, re * step_im + im * step_re);
            }
            let sum = &mut self.sums[index];
            *sum = (sum.0 + whole.0 - after.0, sum.1 + whole.1 - after.1);
            self.sums[index + 1] = after;
        }
    }
}

/// What is left of a partial after mixing it down.
struct Turning {
    /// Turns per second: how much sharper it is than expected.
    hz: f64,
    /// Uncertainty of `hz`.
    doubt: f64,
    size: f32,
}

/// A straight line through weighted points.
#[derive(Default)]
struct Line {
    weight: f64,
    x: f64,
    y: f64,
    xx: f64,
    xy: f64,
    yy: f64,
}

impl Line {
    fn add(&mut self, x: f64, y: f64, weight: f64) {
        self.weight += weight;
        self.x += weight * x;
        self.y += weight * y;
        self.xx += weight * x * x;
        self.xy += weight * x * y;
        self.yy += weight * y * y;
    }

    /// The slope, and how far the points lie from the line.
    fn slope(&self) -> Option<(f64, f64)> {
        if self.weight <= 1e-18 {
            return None;
        }
        let (x, y) = (self.x / self.weight, self.y / self.weight);
        let xx = self.xx / self.weight - x * x;
        let xy = self.xy / self.weight - x * y;
        let yy = self.yy / self.weight - y * y;
        if xx <= 0.0 {
            return None;
        }
        let slope = xy / xx;
        Some((slope, (yy - slope * xy).max(0.0).sqrt()))
    }
}

/// Weighted least squares for `offset = pitch + bend * number²`, starting from what was expected.
#[derive(Clone, Copy)]
struct Fit {
    w: f64,
    wx: f64,
    wxx: f64,
    wy: f64,
    wxy: f64,
}

impl Fit {
    fn new(pitch_doubt: f64, bend: Bend) -> Self {
        let trust = 1.0 / (bend.1 * bend.1);
        Self {
            w: 1.0 / (pitch_doubt * pitch_doubt),
            wx: 0.0,
            wxx: trust,
            wy: 0.0,
            wxy: trust * bend.0,
        }
    }

    fn add(&mut self, partial: &Partial, trust: f64) {
        let x = partial.number * partial.number;
        let w = trust / (partial.doubt * partial.doubt);
        self.w += w;
        self.wx += w * x;
        self.wxx += w * x * x;
        self.wy += w * partial.offset;
        self.wxy += w * x * partial.offset;
    }

    fn solve(&self) -> (f64, f64) {
        let det = self.w * self.wxx - self.wx * self.wx;
        let bend = ((self.w * self.wxy - self.wx * self.wy) / det).clamp(0.0, MOST_BEND);
        ((self.wy - bend * self.wx) / self.w, bend)
    }

    /// Where partial `number` should be.
    fn at(&self, number: f64) -> f64 {
        let (pitch, bend) = self.solve();
        pitch + bend * number * number
    }

    /// How uncertain that is.
    fn variance(&self, number: f64) -> f64 {
        let x = number * number;
        let det = self.w * self.wxx - self.wx * self.wx;
        ((self.wxx - 2.0 * self.wx * x + self.w * x * x) / det).max(0.0)
    }

    fn bend(&self) -> Bend {
        let det = self.w * self.wxx - self.wx * self.wx;
        // Never so sure that a new string could not change it.
        Bend(
            self.solve().1,
            (self.w / det).sqrt().clamp(2e-5, USUAL_BEND.1),
        )
    }
}

/// Fit again, trusting partials less the further they are from what the others say.
fn agree(partials: &[Partial], mut fit: Fit, start: Fit) -> Fit {
    for _ in 0..3 {
        let mut next = start;
        for partial in partials {
            let off = partial.offset - fit.at(partial.number);
            let scale = 2.0 * partial.doubt;
            next.add(partial, 1.0 / (1.0 + (off / scale).powi(2)));
        }
        fit = next;
    }
    fit
}
