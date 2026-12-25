//! Measurements in words.

use super::{Heard, FOREVER};

impl Heard {
    /// Short plain sentences, e.g. "Dark and warm. Speaks at once and rings for about 6 seconds."
    pub fn describe(&self) -> String {
        if self.silent() {
            return "Silent: nothing can be heard.".into();
        }
        let mut said = vec![self.colour(), self.course()];
        said.extend(self.motion_and_space());
        said.push(self.touch());
        said.push(format!(
            "Loudness {:.1} LUFS, peak {:.1} dB, brightness {:.0} Hz at the start and {:.0} Hz a second later.",
            self.loudness, self.peak_db, self.brightness_hz, self.late_brightness_hz
        ));
        said.join(" ")
    }

    fn colour(&self) -> String {
        let mut traits = vec![match self.brightness_hz {
            hz if hz < 300.0 => "Very dark",
            hz if hz < 480.0 => "Dark",
            hz if hz < 750.0 => "Rounded",
            hz if hz < 1300.0 => "Clear",
            _ => "Bright",
        }
        .to_string()];
        if self.warmth > 60.0 && self.brightness_hz < 900.0 {
            traits.push("warm".into());
        } else if self.warmth + self.low_end < 25.0 && self.brightness_hz > 1500.0 {
            traits.push("thin".into());
        }
        if self.low_end > 30.0 {
            traits.push("deep".into());
        }
        match self.noise {
            n if n > 55.0 => traits.push("breathy".into()),
            n if n > 35.0 => traits.push("slightly noisy".into()),
            _ => {}
        }
        format!("{}.", list(&traits))
    }

    fn course(&self) -> String {
        let start = match self.attack_ms {
            ms if ms < 20.0 => "Speaks at once".to_string(),
            ms if ms < 80.0 => format!("Speaks softly, in {ms:.0} ms"),
            ms if ms < 250.0 => format!("Eases in over {ms:.0} ms"),
            ms => format!("Swells in over {ms:.0} ms"),
        };
        let ring = match self.decay_secs {
            s if s >= FOREVER => "holds as long as the note".to_string(),
            s if s < 0.6 => format!("dies away quickly, 20 dB in {s:.1} seconds"),
            s if s < 2.0 => format!("fades naturally, 20 dB in {s:.1} seconds"),
            s => format!("rings long, 20 dB in {s:.1} seconds"),
        };
        let end = match self.release_secs {
            s if s < 0.15 => "stops dead when let go",
            s if s < 0.6 => "stops softly when let go",
            _ => "lingers after it is let go",
        };
        format!("{start}, {ring}, {end}.")
    }

    fn motion_and_space(&self) -> Option<String> {
        let mut traits = Vec::new();
        if self.movement_db > 0.0 {
            let depth = match self.movement_db {
                d if d < 2.5 => "gently",
                d if d < 6.0 => "clearly",
                _ => "deeply",
            };
            traits.push(format!(
                "moves {depth}, {:.1} times a second",
                self.movement_hz
            ));
        }
        match self.width {
            w if w < 4.0 => traits.push("sits in the middle".into()),
            w if w > 45.0 => traits.push("spreads very wide".into()),
            w if w > 18.0 => traits.push("spreads wide".into()),
            _ => {}
        }
        (!traits.is_empty()).then(|| format!("It {}.", list(&traits)))
    }

    fn touch(&self) -> String {
        match self.dynamics_db {
            d if d < 5.0 => "Soft and hard picking sound almost equally loud.",
            d if d < 14.0 => "Follows the picking.",
            _ => "Reacts strongly to the picking.",
        }
        .into()
    }
}

/// "a", "a and b", "a, b and c".
fn list(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [start @ .., last] => format!("{} and {last}", start.join(", ")),
    }
}

/// What changed from `before` to `after`, in words: "darker, slower attack, a little louder".
/// "about the same" when nothing audible did.
pub fn compare(before: &Heard, after: &Heard) -> String {
    let changes = changes(before, after);
    if changes.is_empty() {
        "about the same".into()
    } else {
        changes.join(", ")
    }
}

/// Whether a listener would notice the change.
pub fn audible(before: &Heard, after: &Heard) -> bool {
    !changes(before, after).is_empty()
}

fn changes(a: &Heard, b: &Heard) -> Vec<String> {
    let mut said = Vec::new();
    if a.silent() || b.silent() {
        if a.silent() != b.silent() {
            said.push(
                if b.silent() {
                    "now silent"
                } else {
                    "no longer silent"
                }
                .to_string(),
            );
        }
        return said;
    }
    // Brightness at the start counts most, but a change of the ring alone is heard as well.
    let ratio = |x: f32, y: f32| (y.max(1.0) / x.max(1.0)).log2();
    let (start, late) = (
        ratio(a.brightness_hz, b.brightness_hz),
        ratio(a.late_brightness_hz, b.late_brightness_hz),
    );
    let tone = if start.abs() >= 0.11 {
        start
    } else {
        late * 0.6
    };
    push(&mut said, tone, [0.11, 0.3, 0.9], "brighter", "darker");
    let attack = ((b.attack_ms + 12.0) / (a.attack_ms + 12.0)).log2();
    push(
        &mut said,
        attack,
        [0.45, 0.9, 2.0],
        "slower attack",
        "quicker attack",
    );
    let ring = ratio(a.decay_secs * 1000.0, b.decay_secs * 1000.0);
    push(
        &mut said,
        ring,
        [0.3, 0.7, 1.6],
        "longer ring",
        "shorter ring",
    );
    let release = ((b.release_secs + 0.15) / (a.release_secs + 0.15)).log2();
    push(
        &mut said,
        release,
        [0.4, 0.9, 1.8],
        "longer tail",
        "shorter tail",
    );
    push(
        &mut said,
        (b.low_end - a.low_end) / 10.0,
        [0.7, 1.5, 3.5],
        "more low end",
        "less low end",
    );
    push(
        &mut said,
        (b.warmth - a.warmth) / 10.0,
        [0.9, 1.8, 3.5],
        "warmer",
        "leaner",
    );
    push(
        &mut said,
        (b.noise - a.noise) / 10.0,
        [1.0, 2.0, 4.0],
        "breathier",
        "cleaner",
    );
    push(
        &mut said,
        (b.width - a.width) / 10.0,
        [0.6, 1.5, 3.5],
        "wider",
        "narrower",
    );
    push(
        &mut said,
        b.movement_db - a.movement_db,
        [1.0, 2.5, 6.0],
        "more movement",
        "calmer",
    );
    if a.movement_db > 1.0 && b.movement_db > 1.0 {
        let speed = ratio(a.movement_hz * 100.0, b.movement_hz * 100.0);
        push(
            &mut said,
            speed,
            [0.35, 0.7, 1.5],
            "faster movement",
            "slower movement",
        );
    }
    push(
        &mut said,
        b.dynamics_db - a.dynamics_db,
        [2.0, 4.0, 9.0],
        "livelier to the touch",
        "more even",
    );
    push(
        &mut said,
        b.loudness - a.loudness,
        [1.0, 2.5, 6.0],
        "louder",
        "quieter",
    );
    said
}

/// `size` against the steps "a little", plain and "much"; below the first it is not worth saying.
fn push(said: &mut Vec<String>, size: f32, steps: [f32; 3], up: &str, down: &str) {
    let word = if size > 0.0 { up } else { down };
    match size.abs() {
        s if s < steps[0] || !s.is_finite() => {}
        s if s < steps[1] => said.push(format!("a little {word}")),
        s if s < steps[2] => said.push(word.into()),
        _ => said.push(format!("much {word}")),
    }
}
