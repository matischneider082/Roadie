//! Measure and picture audio, so sounds can be checked without ears. Development only.

use std::{f32::consts::TAU, io::Write, path::Path};

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}
pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}
pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}
pub fn dc(x: &[f32]) -> f32 {
    x.iter().sum::<f32>() / x.len().max(1) as f32
}
/// True if every sample is a finite number.
pub fn finite(x: &[f32]) -> bool {
    x.iter().all(|v| v.is_finite())
}
/// Largest jump between neighbouring samples; big values mean clicks.
pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

/// Windowed magnitude spectrum. `x.len()` is truncated to a power of two; returns half as many bins.
pub fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = if x.is_empty() {
        return vec![];
    } else {
        1usize << x.len().ilog2()
    };
    let mut re: Vec<f32> = (0..n)
        .map(|i| x[i] * (0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()))
        .collect();
    let mut im = vec![0.0f32; n];
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-TAU * k as f32 / len as f32).sin_cos();
            for i in (k..n).step_by(len) {
                let j = i + len / 2;
                let (tr, ti) = (re[j] * c - im[j] * s, re[j] * s + im[j] * c);
                (re[j], im[j]) = (re[i] - tr, im[i] - ti);
                re[i] += tr;
                im[i] += ti;
            }
        }
        len *= 2;
    }
    (0..n / 2)
        .map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() * 4.0 / n as f32)
        .collect()
}

/// Spectral centroid in hertz: a rough measure of brightness.
pub fn centroid(x: &[f32], sr: f32) -> f32 {
    let s = spectrum(x);
    let hz = sr / (s.len().max(1) * 2) as f32;
    let (a, b) = s.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, m)| {
        (a + i as f32 * hz * m * m, b + m * m)
    });
    a / b.max(1e-12)
}

/// Level in dB of the strongest bin within +/-3 % of `hz`.
pub fn level_at(x: &[f32], sr: f32, hz: f32) -> f32 {
    let s = spectrum(x);
    let bin = sr / (s.len().max(1) * 2) as f32;
    let (a, b) = (
        (hz * 0.97 / bin) as usize,
        (hz * 1.03 / bin).ceil() as usize,
    );
    db(s[a.min(s.len() - 1)..=b.min(s.len() - 1)]
        .iter()
        .copied()
        .fold(0.0, f32::max))
}

/// Tuning error in cents of the periodicity nearest `expect_hz` (searches +/-1 semitone).
/// Use at least 0.2 s of steady sound.
pub fn cents_off(x: &[f32], sr: f32, expect_hz: f32) -> f32 {
    let (lo, hi) = (sr / (expect_hz * 1.06), sr / (expect_hz * 0.944));
    // Look several periods away for precision.
    let k = ((0.05 * expect_hz) as usize).clamp(1, 12) as f32;
    let (a, b) = ((lo * k) as usize, (hi * k).ceil() as usize + 1);
    let n = x.len().saturating_sub(b + 1).min(16384);
    let ac = |lag: usize| -> f64 { (0..n).map(|i| x[i] as f64 * x[i + lag] as f64).sum() };
    let expect = sr / expect_hz * k;
    // Prefer the peak closest to the expected lag, since neighbours are whole periods away.
    let half = (expect / k / 2.0) as usize;
    let (a, b) = (
        a.max((expect as usize).saturating_sub(half)),
        b.min(expect as usize + half),
    );
    let v: Vec<f64> = (a..=b).map(ac).collect();
    let Some((i, _)) = v.iter().enumerate().max_by(|p, q| p.1.total_cmp(q.1)) else {
        return f32::NAN;
    };
    let frac = if i > 0 && i + 1 < v.len() {
        let (p, q, r) = (v[i - 1], v[i], v[i + 1]);
        0.5 * (p - r) / (p - 2.0 * q + r)
    } else {
        0.0
    };
    let lag = (a + i) as f64 + frac;
    1200.0 * (expect as f64 / lag).log2() as f32
}

/// Seconds for the level to fall 60 dB, extrapolated from the slope between `from` and `to` seconds.
pub fn t60(x: &[f32], sr: f32, from: f32, to: f32) -> f32 {
    let w = (sr * 0.05) as usize;
    let at = |t: f32| {
        let i = ((t * sr) as usize).min(x.len().saturating_sub(w));
        db(rms(&x[i..(i + w).min(x.len())]))
    };
    60.0 * (to - from) / (at(from) - at(to)).max(1e-3)
}

/// Loudness as the ear judges it, in LUFS (ITU-R BS.1770): deep bass counts for less, the upper
/// middle for more, and pauses do not count. 0 dB more signal is 0 dB more loudness; a full-scale
/// 1 kHz sine on both sides is about 0.
pub fn loudness(l: &[f32], r: &[f32], sr: f32) -> f32 {
    let (l, r) = (k_weighted(l, sr), k_weighted(r, sr));
    let block = ((0.4 * sr) as usize).min(l.len()).max(1);
    let power: Vec<f64> = (0..=l.len().saturating_sub(block))
        .step_by((block / 4).max(1))
        .map(|at| {
            let sum: f64 = l[at..at + block]
                .iter()
                .chain(&r[at..at + block])
                .map(|v| v * v)
                .sum();
            sum / block as f64
        })
        .collect();
    let lufs = |p: f64| -0.691 + 10.0 * p.max(1e-20).log10();
    let mean_above = |gate: f64| {
        let loud: Vec<f64> = power.iter().copied().filter(|p| lufs(*p) > gate).collect();
        loud.iter().sum::<f64>() / loud.len().max(1) as f64
    };
    lufs(mean_above(lufs(mean_above(-70.0)) - 10.0)) as f32
}

/// The two filters of BS.1770: a shelf for what the head does, and a gentle cut of the lows.
fn k_weighted(x: &[f32], sr: f32) -> Vec<f64> {
    let sr = sr as f64;
    let shelf = {
        let (k, q, high) = (
            (std::f64::consts::PI * 1681.974450955533 / sr).tan(),
            0.7071752369554196,
            1.584864701130855f64,
        );
        let band = high.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        (
            [
                (high + band * k / q + k * k) / a0,
                2.0 * (k * k - high) / a0,
                (high - band * k / q + k * k) / a0,
            ],
            [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        )
    };
    let cut = {
        let (k, q) = (
            (std::f64::consts::PI * 38.13547087602444 / sr).tan(),
            0.5003270373238773,
        );
        let a0 = 1.0 + k / q + k * k;
        (
            [1.0, -2.0, 1.0],
            [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        )
    };
    let mut out: Vec<f64> = x.iter().map(|v| *v as f64).collect();
    for (b, a) in [shelf, cut] {
        let (mut s1, mut s2) = (0.0, 0.0);
        for v in &mut out {
            let x = *v;
            let y = b[0] * x + s1;
            s1 = b[1] * x - a[0] * y + s2;
            s2 = b[2] * x - a[1] * y;
            *v = y;
        }
    }
    out
}

/// 16-bit stereo WAV.
pub fn write_wav(path: impl AsRef<Path>, l: &[f32], r: &[f32], sr: u32) -> std::io::Result<()> {
    std::fs::File::create(path)?.write_all(&wav(l, r, sr))
}

/// Encode the same 16-bit stereo preview in memory for clients without a shared filesystem.
pub fn wav(l: &[f32], r: &[f32], sr: u32) -> Vec<u8> {
    let n = l.len().min(r.len());
    let mut out = Vec::with_capacity(44 + n * 4);
    let bytes = (n * 4) as u32;
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 2, 0]);
    out.extend(sr.to_le_bytes());
    out.extend((sr * 4).to_le_bytes());
    out.extend([4, 0, 16, 0]);
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for i in 0..n {
        for v in [l[i], r[i]] {
            out.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
    }
    out
}

/// Spectrogram picture: time left to right, 40 Hz to 16 kHz bottom to top (log scale), 90 dB range,
/// with the waveform envelope along the bottom. Open the PNG to look at a sound.
pub fn write_spectrogram(path: impl AsRef<Path>, x: &[f32], sr: f32) -> std::io::Result<()> {
    const W: usize = 900;
    const H: usize = 420;
    const ENV: usize = 80;
    let win = 4096.min(x.len().max(1));
    let mut img = vec![12u8; W * (H + ENV) * 3];
    for col in 0..W {
        let at = (x.len().saturating_sub(win)) * col / W;
        let s = spectrum(&x[at..(at + win).min(x.len())]);
        if s.is_empty() {
            continue;
        }
        let bin = sr / (s.len() * 2) as f32;
        for row in 0..H {
            let f = |y: usize| 40.0 * 400f32.powf(y as f32 / H as f32);
            let (a, b) = ((f(row) / bin) as usize, (f(row + 1) / bin) as usize);
            let m = s[a.min(s.len() - 1)..=b.min(s.len() - 1)]
                .iter()
                .copied()
                .fold(0.0, f32::max);
            let v = ((db(m) + 90.0) / 90.0).clamp(0.0, 1.0);
            let px = ((H - 1 - row) * W + col) * 3;
            img[px] = (255.0 * (v * 1.6 - 0.3).clamp(0.0, 1.0)) as u8;
            img[px + 1] = (255.0 * (v * 1.4 - 0.55).clamp(0.0, 1.0)) as u8;
            img[px + 2] = (255.0 * (v * 1.5).min(1.6 - v * 1.4).clamp(0.05, 1.0)) as u8;
        }
        let (a, b) = (
            x.len() * col / W,
            (x.len() * (col + 1) / W).max(x.len() * col / W + 1),
        );
        let h = (peak(&x[a.min(x.len())..b.min(x.len())]).min(1.0) * ENV as f32) as usize;
        for y in 0..h {
            let px = ((H + ENV - 1 - y) * W + col) * 3;
            img[px..px + 3].copy_from_slice(&[255, 193, 99]);
        }
    }
    write_png(path, W, H + ENV, &img)
}

/// Minimal RGB PNG writer (stored, uncompressed).
pub fn write_png(path: impl AsRef<Path>, w: usize, h: usize, rgb: &[u8]) -> std::io::Result<()> {
    fn crc(data: &[u8]) -> u32 {
        !data.iter().fold(!0u32, |c, b| {
            (0..8).fold(c ^ *b as u32, |c, _| {
                if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                }
            })
        })
    }
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for row in rgb.chunks(w * 3).take(h) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks = raw.chunks(65535).count();
    for (i, c) in raw.chunks(65535).enumerate() {
        z.push((i + 1 == blocks) as u8);
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), v| {
        let a = (a + *v as u32) % 65521;
        (a, (b + a) % 65521)
    });
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut head = Vec::new();
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    for (kind, data) in [(b"IHDR", &head), (b"IDAT", &z), (b"IEND", &vec![])] {
        out.extend((data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend(data);
        out.extend(&c);
        out.extend(crc(&c).to_be_bytes());
    }
    std::fs::File::create(path)?.write_all(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(hz: f32, secs: f32) -> Vec<f32> {
        (0..(secs * 48000.0) as usize)
            .map(|i| (TAU as f64 * hz as f64 * i as f64 / 48000.0).sin() as f32 * 0.5)
            .collect()
    }
    #[test]
    fn measures_a_sine() {
        let x = sine(440.0, 0.5);
        assert!((db(rms(&x)) + 9.03).abs() < 0.1);
        assert!((centroid(&x, 48000.0) - 440.0).abs() < 5.0);
        assert!(level_at(&x, 48000.0, 440.0) > -8.0);
        assert!(level_at(&x, 48000.0, 2000.0) < -60.0);
    }

    // Pin the browser profiler's reference signals without changing any production measurements.
    #[test]
    fn profiler_parity_vectors() {
        // A half-scale concert A has a known peak, average level, tuning and centroid.
        let sr = 48_000.0;
        let tone = sine(440.0, 1.0);
        assert!((db(peak(&tone)) + 6.0206).abs() < 0.001);
        assert!((db(rms(&tone)) + 9.0309).abs() < 0.001);
        assert!((centroid(&tone, sr) - 440.0).abs() < 0.01);
        assert!(cents_off(&tone, sr, 440.0).abs() < 0.1);

        // The second and fifth partials raise the centroid while sharing a 1.5-second decay.
        let pluck: Vec<f32> = (0..48_000)
            .map(|i| {
                // Use double precision until the PCM boundary, just like the browser vector.
                let t = i as f64 / 48_000.0;
                let a = std::f64::consts::TAU * 440.0 * t;
                ((0.5 * a.sin() + 0.25 * (2.0 * a).sin() + 0.125 * (5.0 * a).sin())
                    * 0.001_f64.powf(t / 1.5)) as f32
            })
            .collect();
        assert!((t60(&pluck, sr, 0.05, 0.55) - 1.5).abs() < 0.001);
        assert!((centroid(&pluck, sr) - 607.619).abs() < 0.02);
        assert!(centroid(&pluck, sr) > centroid(&tone, sr));
    }
    #[test]
    fn loudness_matches_the_standard() {
        // The reference points of BS.1770 and EBU Tech 3341, for a sine on both sides.
        let level = |hz: f32, db: f32| {
            let x: Vec<f32> = sine(hz, 3.0)
                .iter()
                .map(|v| v * 2.0 * 10f32.powf(db / 20.0))
                .collect();
            loudness(&x, &x, 48000.0)
        };
        assert!(
            (level(1000.0, -23.0) + 23.0).abs() < 0.1,
            "{}",
            level(1000.0, -23.0)
        );
        assert!((level(1000.0, -33.0) + 33.0).abs() < 0.1);
        assert!(level(40.0, -23.0) < -27.0 && level(4000.0, -23.0) > -21.0);
        // A pause does not make it softer.
        let mut x = sine(1000.0, 3.0);
        let before = loudness(&x, &x, 48000.0);
        x.extend(vec![0.0; 96000]);
        assert!((loudness(&x, &x, 48000.0) - before).abs() < 0.3);
    }
    #[test]
    fn hears_cents() {
        for (hz, cents) in [(82.41, 0.0), (440.0, 5.0), (1318.5, -8.0)] {
            let x = sine(hz * 2f32.powf(cents / 1200.0), 0.5);
            assert!(
                (cents_off(&x, 48000.0, hz) - cents).abs() < 0.6,
                "{hz} {}",
                cents_off(&x, 48000.0, hz)
            );
        }
    }
}
