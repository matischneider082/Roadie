//! A small Fourier transform for one fixed size, so that this crate needs no other.

/// Points per transform. Room for the longest stretch compared and the longest shift.
pub const SIZE: usize = 4096;

pub struct Fourier {
    cos: Box<[f32]>,
    sin: Box<[f32]>,
}

impl Fourier {
    pub fn new() -> Self {
        let angle = |i: usize| -std::f64::consts::TAU * i as f64 / SIZE as f64;
        Self {
            cos: (0..SIZE / 2).map(|i| angle(i).cos() as f32).collect(),
            sin: (0..SIZE / 2).map(|i| angle(i).sin() as f32).collect(),
        }
    }

    /// Forward transform in place. Both slices hold [`SIZE`] numbers.
    pub fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let (re, im) = (&mut re[..SIZE], &mut im[..SIZE]);
        let bits = SIZE.trailing_zeros();
        for i in 0..SIZE {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut half = 1;
        while half < SIZE {
            let stride = SIZE / (2 * half);
            for (re, im) in re
                .chunks_exact_mut(2 * half)
                .zip(im.chunks_exact_mut(2 * half))
            {
                let ((re_a, re_b), (im_a, im_b)) = (re.split_at_mut(half), im.split_at_mut(half));
                for k in 0..half {
                    let (c, s) = (self.cos[k * stride], self.sin[k * stride]);
                    let r = re_b[k] * c - im_b[k] * s;
                    let i = re_b[k] * s + im_b[k] * c;
                    (re_b[k], im_b[k]) = (re_a[k] - r, im_a[k] - i);
                    re_a[k] += r;
                    im_a[k] += i;
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_bins_of_two_tones() {
        let tone = |bin: usize, i: usize| {
            (std::f64::consts::TAU * (bin * i % SIZE) as f64 / SIZE as f64).cos() as f32
        };
        let mut re: Vec<f32> = (0..SIZE).map(|i| tone(3, i) + 0.5 * tone(700, i)).collect();
        let mut im = vec![0.0; SIZE];
        Fourier::new().run(&mut re, &mut im);
        for i in 0..SIZE / 2 {
            let size = re[i].hypot(im[i]) / (SIZE / 2) as f32;
            let expected = match i {
                3 => 1.0,
                700 => 0.5,
                _ => 0.0,
            };
            assert!((size - expected).abs() < 1e-4, "bin {i}: {size}");
        }
    }
}
