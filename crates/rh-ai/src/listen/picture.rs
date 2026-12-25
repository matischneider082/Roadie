//! A small spectrogram as a PNG, for models that can look at pictures.

use super::Phrase;
use rh_lab as lab;

/// The plot and the strip on the left for the labels.
const W: usize = 600;
const H: usize = 300;
const STRIP: usize = 30;
const LOW_HZ: f32 = 40.0;
const HIGH_HZ: f32 = 16_000.0;
/// Quietest level shown.
const FLOOR_DB: f32 = -84.0;
const WINDOW: usize = 4096;
/// The last two palette entries are for lines and labels.
const SHADES: usize = 126;
const LINE: u8 = 126;
const INK: u8 = 127;

/// A small PNG of the phrase: time from left to right, 40 Hz at the bottom to 16 kHz at the top, lines at
/// 100 Hz, 1 kHz and 10 kHz and at every second. Brighter is louder.
pub fn spectrogram(phrase: &Phrase) -> Vec<u8> {
    let mut canvas = Canvas(vec![0; (W + STRIP) * H]);
    let mono = phrase.mono(0..phrase.left.len());
    let secs = mono.len() as f32 / phrase.sample_rate;
    for col in 0..W {
        let at = mono.len().saturating_sub(WINDOW) * col / W;
        let bins = lab::spectrum(&mono[at..(at + WINDOW).min(mono.len())]);
        if bins.is_empty() {
            continue;
        }
        let hz = phrase.sample_rate / (bins.len() * 2) as f32;
        let bin = |row: usize| ((frequency(row) / hz) as usize).min(bins.len() - 1);
        for row in 0..H {
            let level = bins[bin(row)..=bin(row + 1)]
                .iter()
                .copied()
                .fold(0.0, f32::max);
            let shade = (lab::db(level) - FLOOR_DB) / -FLOOR_DB;
            canvas.set(
                STRIP + col,
                H - 1 - row,
                (shade.clamp(0.0, 1.0) * (SHADES - 1) as f32) as u8,
            );
        }
    }
    for second in 1..=secs as usize {
        let x = STRIP + (second as f32 / secs * W as f32) as usize;
        for y in (0..H).step_by(4) {
            canvas.set(x, y, LINE);
        }
        canvas.write(&format!("{second}S"), x + 3, H - 12);
    }
    for (hz, label) in [(100.0, "100"), (1000.0, "1K"), (10_000.0, "10K")] {
        let y = H - 1 - row_of(hz);
        for x in (STRIP..STRIP + W).step_by(4) {
            canvas.set(x, y, LINE);
        }
        canvas.write(label, 4, y.saturating_sub(5));
    }
    png(W + STRIP, H, &canvas.0)
}

fn frequency(row: usize) -> f32 {
    LOW_HZ * (HIGH_HZ / LOW_HZ).powf(row as f32 / H as f32)
}
fn row_of(hz: f32) -> usize {
    ((hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln() * H as f32) as usize
}

/// One palette index per pixel.
struct Canvas(Vec<u8>);

impl Canvas {
    fn set(&mut self, x: usize, y: usize, colour: u8) {
        if x < W + STRIP && y < H {
            self.0[y * (W + STRIP) + x] = colour;
        }
    }

    /// Tiny lettering, 3 by 5 dots at double size.
    fn write(&mut self, text: &str, x: usize, y: usize) {
        for (i, c) in text.chars().enumerate() {
            for (row, dots) in glyph(c).iter().enumerate() {
                for col in (0..3).filter(|col| dots >> (2 - col) & 1 == 1) {
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        self.set(x + i * 8 + col * 2 + dx, y + row * 2 + dy, INK);
                    }
                }
            }
        }
    }
}

/// Rows from top to bottom, three bits each.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [7, 1, 7, 4, 7],
        '3' => [7, 1, 7, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 1, 1, 1],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        'K' => [5, 5, 6, 5, 5],
        'S' => [3, 4, 2, 1, 6],
        _ => [0; 5],
    }
}

/// Night blue through ember to pale yellow.
fn palette() -> Vec<u8> {
    let stops = [
        [8.0, 8.0, 20.0],
        [70.0, 25.0, 90.0],
        [190.0, 60.0, 70.0],
        [250.0, 160.0, 60.0],
        [255.0, 245.0, 200.0],
    ];
    let mut out = Vec::with_capacity(128 * 3);
    for i in 0..SHADES {
        let at = i as f32 / (SHADES - 1) as f32 * (stops.len() - 1) as f32;
        let (a, part) = ((at as usize).min(stops.len() - 2), at);
        let part = part - a as f32;
        for k in 0..3 {
            out.push((stops[a][k] + (stops[a + 1][k] - stops[a][k]) * part) as u8);
        }
    }
    out.extend([110, 140, 160]);
    out.extend([235, 240, 245]);
    out
}

/// PNG with a palette of 128 colours.
fn png(w: usize, h: usize, pixels: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w + 1) * h);
    for row in pixels.chunks(w) {
        raw.push(0);
        raw.extend(row);
    }
    let mut head = Vec::with_capacity(13);
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 3, 0, 0, 0]);
    let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let data = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    for (kind, body) in [
        (b"IHDR", &head),
        (b"PLTE", &palette()),
        (b"IDAT", &data),
        (b"IEND", &Vec::new()),
    ] {
        out.extend((body.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(kind);
        out.extend(body);
        let sum = crc(&out[from..]);
        out.extend(sum.to_be_bytes());
    }
    out
}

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
