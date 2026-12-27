use crate::{sample, Audio, MAX_SECONDS};

/// Prepare audio for a speed from 50% to 110% without resampling its pitch.
///
/// Align overlapping grains by waveform similarity. The average distance between their source
/// positions sets the speed, while each grain plays at the original sample rate.
pub fn stretch(audio: &Audio, speed: f32) -> Audio {
    let speed = if speed.is_finite() {
        speed.clamp(0.5, 1.1)
    } else {
        1.0
    };
    let rate = audio.rate;
    if !(8_000..=192_000).contains(&rate) {
        return Audio {
            samples: Vec::new(),
            rate,
        };
    }
    let input = &audio.samples[..audio.samples.len().min(rate as usize * MAX_SECONDS)];
    let length = (input.len() as f64 / f64::from(speed)).round() as usize;
    if speed == 1.0 || input.is_empty() {
        return Audio {
            samples: input.iter().copied().map(sample).collect(),
            rate,
        };
    }

    let hop = (rate as usize * 18 / 1000).min(input.len().div_ceil(2));
    let radius = rate as usize * 10 / 1000;
    let mut samples = vec![0.0; length];
    let first = (2 * hop).min(length).min(input.len());
    for (out, original) in samples.iter_mut().zip(&input[..first]) {
        *out = sample(*original);
    }

    let mut anchor = 0;
    for start in (hop..length).step_by(hop) {
        let expected = (start as f64 * f64::from(speed)).round() as usize;
        let overlap = hop.min(length - start);
        let grain = (2 * hop).min(length - start).min(input.len());
        let max_position = input.len() - grain;
        let centre = expected.min(max_position);
        let low = centre.saturating_sub(radius).max(anchor);
        let high = (centre + radius).min(max_position);
        anchor = align(
            input,
            &samples[start..start + overlap.min(grain)],
            centre,
            low,
            high,
        );
        let take = &input[anchor..anchor + grain];
        for (i, (out, original)) in samples[start..start + grain]
            .iter_mut()
            .zip(take)
            .enumerate()
        {
            let weight = (i as f32 / hop as f32).min(1.0);
            *out += (sample(*original) - *out) * weight;
        }
    }
    Audio { samples, rate }
}

fn align(input: &[f32], tail: &[f32], centre: usize, low: usize, high: usize) -> usize {
    let decimate = (tail.len() / 80).max(1);
    let energy = tail.iter().step_by(decimate).map(|x| x * x).sum::<f32>();
    if energy < 1e-5 || low >= high {
        return centre;
    }

    let similarity = |start: usize| {
        let mut dot = 0.0;
        let mut squared = 0.0;
        for (a, b) in tail
            .iter()
            .zip(&input[start..start + tail.len()])
            .step_by(decimate)
        {
            let b = sample(*b);
            dot += a * b;
            squared += b * b;
        }
        let penalty = start.abs_diff(centre) as f32 / (high - low) as f32 * 0.06;
        dot / (squared * energy + 1e-10).sqrt() - penalty
    };

    let step = decimate * 2;
    let mut best = centre.clamp(low, high);
    let mut score = similarity(best);
    for start in (low..=high).step_by(step) {
        let candidate = similarity(start);
        if candidate > score {
            best = start;
            score = candidate;
        }
    }
    let closest = best.saturating_sub(step).max(low)..=(best + step).min(high);
    for start in closest {
        let candidate = similarity(start);
        if candidate > score {
            best = start;
            score = candidate;
        }
    }
    best
}
