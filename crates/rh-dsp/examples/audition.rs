//! Render a factory sound to look at and listen to:
//! `cargo run -p rh-dsp --example audition -- velvet-room out_dir`
//! Writes `<id>.wav`, `<id>.png` (spectrogram) and prints measurements. No arguments: list ids.
//! The phrase: E2, A3, E5 alone (soft, medium, hard), then a slow Am9 chord with a bend on top.

use rh_dsp::{factory_patches, find_patch, TrackSound, MAX_BLOCK};
use rh_lab as lab;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [id, dir] = args.as_slice() else {
        factory_patches().iter().for_each(|p| println!("{}", p.id));
        return;
    };
    let ids: Vec<_> = if id == "all" {
        factory_patches().iter().collect()
    } else {
        vec![find_patch(id).expect("unknown sound")]
    };
    std::fs::create_dir_all(dir).unwrap();
    for patch in ids {
        let sr = 48000.0;
        let mut s = TrackSound::new(sr, patch);
        s.set_tempo(86.0);
        // (time, note, key, vel or 0 for off)
        let mut ev = vec![
            (0.0, 1, 40, 60),
            (0.9, 1, 40, 0),
            (1.0, 2, 57, 90),
            (1.9, 2, 57, 0),
            (2.0, 3, 76, 120),
            (2.9, 3, 76, 0),
        ];
        for (i, k) in [45u8, 52, 60, 67, 71].into_iter().enumerate() {
            ev.push((3.0 + i as f32 * 0.03, 10 + i as u32, k, 84));
            ev.push((6.0, 10 + i as u32, k, 0));
        }
        let frames = (8.0 * sr) as usize;
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        let (mut a, mut b) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
        for at in (0..frames).step_by(MAX_BLOCK) {
            let t0 = at as f32 / sr;
            let t1 = (at + MAX_BLOCK) as f32 / sr;
            for (t, n, k, v) in &ev {
                if *t >= t0 && *t < t1 {
                    if *v > 0 {
                        s.note_on(*n, *k, *v)
                    } else {
                        s.note_off(*n)
                    }
                }
            }
            if t0 > 4.0 && t0 < 5.0 {
                s.bend(14, (t0 - 4.0) * 2.0);
            }
            let n = MAX_BLOCK.min(frames - at);
            s.render(
                &mut l[at..at + n],
                &mut r[at..at + n],
                &mut a[..n],
                &mut b[..n],
            );
        }
        let mid: Vec<f32> = l.iter().zip(&r).map(|(a, b)| (a + b) * 0.5).collect();
        let part = |from: f32, to: f32| &mid[(from * sr) as usize..(to * sr) as usize];
        println!(
            "{:<18} peak {:>6.1} dB  chord rms {:>6.1} dB  dc {:+.4}  tune A3 {:+.1}c  bright soft/med/hard {:>5.0}/{:>5.0}/{:>5.0} Hz  step {:.3}",
            patch.id,
            lab::db(lab::peak(&l).max(lab::peak(&r))),
            lab::db(lab::rms(part(3.2, 5.8))),
            lab::dc(&mid),
            lab::cents_off(part(1.2, 1.8), sr, 220.0),
            lab::centroid(part(0.05, 0.4), sr),
            lab::centroid(part(1.05, 1.4), sr),
            lab::centroid(part(2.05, 2.4), sr),
            lab::max_step(&mid),
        );
        lab::write_wav(format!("{dir}/{}.wav", patch.id), &l, &r, sr as u32).unwrap();
        lab::write_spectrogram(format!("{dir}/{}.png", patch.id), &mid, sr).unwrap();
    }
}
