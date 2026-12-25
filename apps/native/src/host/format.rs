//! Turning the engine's floats into whatever a sound card takes.

/// Copy to however many channels the device has: mono gets the mix, extra speakers stay silent.
pub fn interleave<T: Copy>(
    left: &[f32],
    right: &[f32],
    out: &mut [T],
    channels: usize,
    convert: impl Fn(f32) -> T,
) {
    if channels == 0 {
        return;
    }
    let silence = convert(0.0);
    for ((l, r), frame) in left.iter().zip(right).zip(out.chunks_exact_mut(channels)) {
        let (l, r) = (safe(*l), safe(*r));
        match frame {
            [mono] => *mono = convert((l + r) * 0.5),
            [a, b, rest @ ..] => {
                (*a, *b) = (convert(l), convert(r));
                rest.fill(silence);
            }
            [] => {}
        }
    }
}

/// The last line of defence for ears and speakers.
fn safe(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Eases a stream in when it starts and out before it ends, so that neither is heard as a click.
#[derive(Clone, Copy, Debug)]
pub struct Ramp {
    gain: f32,
    step: f32,
}

impl Ramp {
    pub fn up(frames: u32) -> Self {
        Self {
            gain: 0.0,
            step: 1.0 / frames.max(1) as f32,
        }
    }

    /// Turn round and reach silence within `frames`.
    pub fn down(&mut self, frames: u32) {
        self.step = -1.0 / frames.max(1) as f32;
    }

    /// Whether everything from here on is silence.
    pub fn silent(&self) -> bool {
        self.gain <= 0.0 && self.step < 0.0
    }

    pub fn apply(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.gain >= 1.0 && self.step > 0.0 {
            return;
        }
        for (l, r) in left.iter_mut().zip(right) {
            self.gain = (self.gain + self.step).clamp(0.0, 1.0);
            *l *= self.gain;
            *r *= self.gain;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramps_reach_both_ends_without_a_jump() {
        let mut ramp = Ramp::up(240);
        let (mut l, mut r) = (vec![1.0; 480], vec![1.0; 480]);
        ramp.apply(&mut l, &mut r);
        assert!(l[0] < 0.01 && l[479] == 1.0);
        assert!(l.windows(2).all(|w| w[1] - w[0] < 0.005));
        ramp.down(480);
        assert!(!ramp.silent());
        let mut l = vec![1.0; 480];
        ramp.apply(&mut l, &mut r);
        assert!(l[0] > 0.99 && l[479] < 0.01 && ramp.silent());
        ramp.apply(&mut l, &mut r);
        assert!(l.iter().all(|v| *v == 0.0), "and it stays silent");
    }
}
