//! "Fix my timing", "Tighten the rhythm a little", "Timing as I played it".

use super::Step;
use rh_model::*;
use rh_session::find_timing;

/// Close to the beat, and still played by somebody.
const USUAL: f32 = 0.8;
const LITTLE: f32 = 0.5;

/// How much somebody wants, 0 being as it was played. `None` when this is about something else.
pub fn wanted(words: &[&str]) -> Option<f32> {
    const SMALL: &[&str] = &["the", "my", "up", "a", "it", "i", "in", "please"];
    let words: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !SMALL.contains(w))
        .collect();
    let (is_deed, rest) = match words.as_slice() {
        ["fix" | "tighten" | "correct" | "clean" | "tidy" | "straighten" | "repair", "timing" | "rhythm", rest @ ..] => {
            (true, rest)
        }
        ["quantize" | "quantise", rest @ ..] => match rest {
            ["notes" | "timing" | "recording" | "take" | "part", rest @ ..] => (true, rest),
            _ => (true, rest),
        },
        ["timing" | "rhythm", rest @ ..] => (false, rest),
        ["loosen" | "restore", "timing" | "rhythm"] | ["original", "timing" | "rhythm"] => {
            return Some(0.0)
        }
        _ => return None,
    };
    match rest {
        [] if is_deed => Some(USUAL),
        ["little" | "bit" | "slightly"] if is_deed => Some(LITTLE),
        ["completely" | "fully" | "exactly" | "hard"] if is_deed => Some(1.0),
        ["as", "played"] => Some(0.0),
        _ => None,
    }
}

/// Look for the rhythm, and say what was found and what it changes.
pub fn fix(track: &Track, tempo: f32, strength: f32) -> Result<Step, String> {
    let name = &track.name;
    if track.regions.iter().all(|r| r.muted || r.notes.is_empty()) {
        return Err(format!("There is nothing recorded on {name} yet."));
    }
    let found = find_timing(track, None, tempo, strength);
    let result = match found {
        // The song says why, in the words it has for that.
        None => String::new(),
        Some(_) if strength == 0.0 => format!("{name} plays the way you played it."),
        Some(found) => {
            let mut rhythms: Vec<String> = found.changes.iter().map(|(_, q)| rhythm(q)).collect();
            rhythms.sort();
            rhythms.dedup();
            let mut said = format!(
                "Fixed the timing of {name}: {} in {}. You were {:.0} ms off on average, and now it is {:.0} ms.",
                rhythms.join(" and "),
                blocks(found.changes.len()),
                found.before_ms,
                found.after_ms,
            );
            if found.unclear > 0 {
                let left = blocks(found.unclear);
                said += &format!(" I found no steady rhythm in {left}, so that stays as it is.");
            }
            said + " What you played is kept. “Timing as I played it” brings it back."
        }
    };
    let action = Action::FixTiming {
        track: track.id,
        region: None,
        strength,
    };
    Ok(Step::new("fix_timing", action, result))
}

fn blocks(count: usize) -> String {
    format!("{count} block{}", if count == 1 { "" } else { "s" })
}

fn rhythm(q: &Quantize) -> String {
    let name = match PPQ / q.grid {
        1 => "quarters",
        2 => "eighths",
        3 => "eighth triplets",
        4 => "sixteenths",
        _ => "sixteenth triplets",
    };
    let swung = if q.swing > 0.0 { "swung " } else { "" };
    format!("{swung}{name}")
}
