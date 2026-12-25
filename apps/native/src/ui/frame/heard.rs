//! What is being played, as a chord or note name.

use eframe::egui::Context;
use rh_model::EngineStatus;

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// `E` for every E.
pub fn note_names(key: u8) -> &'static str {
    NAMES[key as usize % 12]
}

/// `E2` for the open low E string.
pub fn note_name(key: u8) -> String {
    format!("{}{}", note_names(key), key as i32 / 12 - 1)
}

/// The name of what sounds. It stays readable for a moment after the last note ends.
#[derive(Default)]
pub struct Heard {
    keys: [u32; 4],
    name: String,
    /// The single notes of it, from the lowest: "D, F, C, E, A".
    notes: String,
    /// When the last note ended.
    ended: Option<f64>,
}

impl Heard {
    const LINGER: f64 = 1.6;

    /// Call once per frame.
    pub fn listen(&mut self, status: &EngineStatus, now: f64) {
        if status.keys != self.keys {
            self.keys = status.keys;
            let keys: Vec<u8> = (0..128u8)
                .filter(|k| self.keys[*k as usize / 32] >> (k % 32) & 1 == 1)
                .collect();
            if let Some(name) = name_of(&keys) {
                self.name = name;
                self.notes = notes_of(&keys);
            }
        }
        let silent = self.keys == [0; 4];
        match self.ended {
            None if silent => self.ended = Some(now),
            Some(_) if !silent => self.ended = None,
            Some(at) if now - at > Self::LINGER => self.name.clear(),
            _ => {}
        }
    }

    /// The name, and whether it sounds right now.
    pub fn show(&self, ctx: &Context) -> (&str, bool) {
        if self.ended.is_some() && !self.name.is_empty() {
            ctx.request_repaint_after_secs(Self::LINGER as f32 + 0.05);
        }
        (&self.name, self.ended.is_none())
    }

    /// The notes that it is made of, if there is more than one.
    pub fn notes(&self) -> &str {
        &self.notes
    }
}

fn notes_of(keys: &[u8]) -> String {
    let mut names: Vec<&str> = vec![];
    for name in keys.iter().map(|k| note_names(*k)) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    // A single one is the name already.
    if names.len() < 2 {
        return String::new();
    }
    names.join(", ")
}

fn name_of(keys: &[u8]) -> Option<String> {
    let first = keys.first()?;
    if keys.iter().all(|k| k % 12 == first % 12) {
        return Some(note_names(*first).into());
    }
    // A few notes that form no chord are better left unnamed than named wrongly.
    Some(rh_guitar::chord_name(keys).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(keys: &[u8]) -> EngineStatus {
        let mut status = EngineStatus::default();
        for k in keys {
            status.keys[*k as usize / 32] |= 1 << (k % 32);
        }
        status
    }

    #[test]
    fn names_notes_and_chords_and_lets_them_linger() {
        let ctx = Context::default();
        let mut heard = Heard::default();
        heard.listen(&status(&[40]), 0.0);
        assert_eq!(heard.show(&ctx), ("E", true));
        heard.listen(&status(&[40, 47, 52, 55, 59, 64]), 0.1);
        assert_eq!(heard.show(&ctx), ("Em", true));
        assert_eq!(heard.notes(), "E, B, G");
        heard.listen(&status(&[]), 0.2);
        assert_eq!(heard.show(&ctx), ("Em", false));
        heard.listen(&status(&[]), 5.0);
        assert_eq!(heard.show(&ctx).0, "");
        assert_eq!(note_name(40), "E2");
        assert_eq!(note_name(60), "C4");
    }
}
