//! From the model's text to safe, playable [`Patch`]es.
//!
//! Models write sounds in their own format, described by [`prompt::sound_schema`](crate::prompt::sound_schema):
//! whole numbers from 0 to 100 for knobs, macros by name, drawbars as nine digits. Reading is forgiving,
//! what comes out never is: every value is in range and every sound is as loud as the others.

use crate::{
    format::{self, get, Overlay},
    listen, loose, Reply,
};
use rh_model::{
    Category, Layer, MotionKind, Patch, PlayStyle, Shape, StringMaterial, VoiceParams,
    NEUTRAL_MACROS,
};
use serde_json::{json, Map, Value};
use std::fmt;

const MAX_NAME: usize = 32;
const MAX_BLURB: usize = 120;
const MAX_SAY: usize = 400;
/// Places in an answer where a sound may start. More is not an answer.
const MAX_STARTS: usize = 40;

/// An answer that holds no usable sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    /// What is wrong, written for the model, for one repair request.
    pub problem: String,
}
/// The sentence for the player.
impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(crate::provider::UNREADABLE)
    }
}
impl std::error::Error for Unreadable {}

/// Read a model's whole answer: `{ say, sounds }`, or just one sound or a list, with anything around it.
/// Levels every sound, which takes a moment: call it off the audio thread.
pub fn read_reply(text: &str) -> Result<Reply, Unreadable> {
    let answer = find_answer(text).map_err(|problem| Unreadable { problem })?;
    let mut sounds: Vec<Patch> = Vec::new();
    let mut problems = Vec::new();
    for (i, sound) in answer.sounds.iter().take(3).enumerate() {
        let read = read_sound(sound).and_then(|mut patch| {
            patch.name = fresh_name(&patch, &sounds);
            listen::level(&mut patch)?;
            patch.id = new_id(&patch);
            Ok(patch)
        });
        match read {
            Ok(patch) => sounds.push(patch),
            Err(problem) => problems.push(format!("sounds[{i}]: {problem}")),
        }
    }
    if sounds.is_empty() {
        let problem = problems.join(" ");
        return Err(Unreadable { problem });
    }
    let say = match one_line(&answer.say, MAX_SAY) {
        say if say.is_empty() => format!("{}: {}", sounds[0].name, sounds[0].blurb),
        say => say,
    };
    Ok(Reply { say, sounds })
}

/// One sound in the model's format to a checked, not yet levelled patch with an id of its own.
/// The error is written for the model.
pub fn read_sound(sound: &Value) -> Result<Patch, String> {
    let Value::Object(fields) = sound else {
        return Err("A sound must be an object with name, category and layers.".into());
    };
    let mut target = serde_json::to_value(blank()).map_err(|e| e.to_string())?;
    let mut fields = fields.clone();
    // A single voice written straight into the sound.
    if get(&fields, "layers")
        .or_else(|| get(&fields, "layer"))
        .is_none()
    {
        let layer = match get(&fields, "voice") {
            Some(voice) => json!({"voice": voice, "level": 100}),
            None => return Err("The sound has no layers.".into()),
        };
        fields.insert("layers".into(), json!([layer]));
    }
    let overlay = Overlay {
        strict: false,
        fractions: format::in_fractions(sound),
    };
    // A second layer that makes no sense should not cost the whole sound.
    if let Err(problem) = overlay.sound(&mut target, &fields) {
        if target["layers"].as_array().is_none_or(Vec::is_empty) {
            return Err(problem);
        }
    }
    if target["layers"].as_array().is_none_or(Vec::is_empty) {
        return Err("The sound has no layers.".into());
    }
    let mut patch: Patch = serde_json::from_value(target).map_err(|e| e.to_string())?;
    if get(&fields, "category")
        .and_then(Value::as_str)
        .is_none_or(|c| !known_category(c))
    {
        patch.category = category_of(&patch);
    }
    sanitize(&mut patch);
    patch.id = new_id(&patch);
    Ok(patch)
}

/// A sound in the model's format.
pub fn write_sound(patch: &Patch) -> Value {
    format::write(patch)
}

/// `change`, any part of a sound in the model's format, laid over `current`. `{"macros":{"tone":20}}` turns one
/// knob; `{"layers":[{},{"level":40}]}` changes only the second layer, `{"layers":[{},{"remove":true}]}` takes it
/// away. Everything that is not mentioned stays exactly as it was. Not yet levelled.
///
/// Unknown fields and unusable values are errors, so a model learns that they did nothing.
pub fn change_sound(current: &Patch, change: &Value) -> Result<Patch, String> {
    let Value::Object(fields) = change else {
        return Err("change must be an object, like {\"macros\": {\"tone\": 20}}.".into());
    };
    let mut target = serde_json::to_value(current).map_err(|e| e.to_string())?;
    let overlay = Overlay {
        strict: true,
        fractions: format::in_fractions(change),
    };
    overlay.sound(&mut target, fields)?;
    let mut patch: Patch = serde_json::from_value(target).map_err(|e| e.to_string())?;
    if patch == *current {
        return Err("This changes nothing: the sound already has these values. Values are absolute, not relative.".into());
    }
    sanitize(&mut patch);
    patch.id = new_id(&patch);
    Ok(patch)
}

/// Bring every value into range and repair names, layers and unknown instruments. Never fails.
pub fn sanitize(patch: &mut Patch) {
    patch.name = tidy_name(&patch.name);
    patch.blurb = without_brands(&one_line(&patch.blurb, MAX_BLURB));
    patch.layers.truncate(2);
    if patch.layers.is_empty() {
        patch.layers = stand_in(patch.category);
    }
    for layer in &mut patch.layers {
        if let VoiceParams::Sampled(p) = &layer.voice {
            if !format::instruments().iter().any(|i| i.id == p.instrument) {
                layer.voice = stand_in(patch.category).remove(0).voice;
            }
        }
    }
    let is_kit = |l: &Layer| matches!(l.voice, VoiceParams::Drums(_));
    if patch.layers.iter().any(is_kit) {
        // A kit's keys are drums, not notes: nothing melodic can go along with it.
        patch.layers.retain(is_kit);
        patch.layers.truncate(1);
        patch.category = Category::Drums;
    } else if patch.category == Category::Drums {
        patch.category = category_of(patch);
    }
    let gain = if patch.gain_db.is_finite() {
        patch.gain_db.clamp(-30.0, 18.0)
    } else {
        0.0
    };
    // Not a number and out of range alike are settled in JSON, where the table of fields can reach them.
    let clamped = serde_json::to_value(&*patch).ok().and_then(|mut value| {
        value["gainDb"] = json!(gain);
        let before = value.clone();
        format::clamp(&mut value);
        if value == before && patch.gain_db == gain {
            None
        } else {
            serde_json::from_value(value).ok()
        }
    });
    if let Some(clamped) = clamped {
        *patch = clamped;
    }
}

/// A stable id made of the name and the settings, e.g. `dusty-upright-3f9a`. Never a factory sound's.
pub fn new_id(patch: &Patch) -> String {
    let settings = json!([
        patch.layers,
        patch.dirt,
        patch.shape,
        patch.motion,
        patch.bypass,
        patch.macros,
        patch.play,
        patch.name
    ]);
    let hash = settings
        .to_string()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
        });
    let slug: Vec<String> = patch
        .name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let slug = if slug.is_empty() {
        "sound".into()
    } else {
        slug.join("-")
    };
    let short: String = slug.chars().take(48).collect();
    format!(
        "{}-{:04x}",
        short.trim_end_matches('-'),
        (hash ^ (hash >> 32)) & 0xffff
    )
}

// ---------------------------------------------------------------- finding the answer in the text

struct Answer {
    say: String,
    sounds: Vec<Value>,
}

fn find_answer(text: &str) -> Result<Answer, String> {
    let text = without_thoughts(text);
    let starts = text
        .char_indices()
        .filter(|(_, c)| matches!(c, '{' | '['))
        .take(MAX_STARTS);
    let starts: Vec<usize> = starts.map(|(i, _)| i).collect();
    // At each place proper JSON first, then whatever can be made of it. Going on to the next place before
    // that would find a layer inside a slightly broken answer and take it for the whole.
    let found = starts.iter().find_map(|at| {
        let rest = &text[*at..];
        let mut values = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        as_answer(
            values
                .next()
                .and_then(Result::ok)
                .unwrap_or_else(|| loose::read(rest)),
        )
    });
    found.ok_or_else(|| {
        if starts.is_empty() {
            "The answer held no JSON. Answer with one JSON object {\"say\": ..., \"sounds\": [...]} and nothing else.".into()
        } else {
            "The JSON held no sound with layers. Answer with {\"say\": ..., \"sounds\": [{\"name\": ..., \"layers\": [...]}]}.".into()
        }
    })
}

/// Some models think out loud first, and local servers pass it on.
fn without_thoughts(text: &str) -> &str {
    for end in ["</think>", "</thinking>", "</reasoning>"] {
        if let Some(at) = text.rfind(end) {
            return &text[at + end.len()..];
        }
    }
    text
}

fn as_answer(value: Value) -> Option<Answer> {
    fn is_sound(value: &Value) -> bool {
        let has = |o: &Map<String, Value>, name| get(o, name).is_some();
        // A layer has a voice, too, but no name.
        let whole = |o| has(o, "layers") || has(o, "voice") && (has(o, "name") || has(o, "macros"));
        value.as_object().is_some_and(whole)
    }
    fn sounds_in(value: &Value, depth: u8) -> Vec<Value> {
        if is_sound(value) {
            return vec![value.clone()];
        }
        match value {
            Value::Array(list) => list.iter().filter(|v| is_sound(v)).cloned().collect(),
            Value::Object(o) if depth < 3 => {
                let known = [
                    "sounds", "sound", "ideas", "patches", "patch", "presets", "preset",
                ];
                let named = known.iter().filter_map(|name| get(o, name));
                let all = named.chain(o.values());
                all.map(|v| sounds_in(v, depth + 1))
                    .find(|s| !s.is_empty())
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }
    let sounds = sounds_in(&value, 0);
    if sounds.is_empty() {
        return None;
    }
    let empty = Map::new();
    let object = value.as_object().unwrap_or(&empty);
    let say = [
        "say",
        "message",
        "reply",
        "explanation",
        "description",
        "text",
    ]
    .iter()
    .find_map(|name| get(object, name).and_then(Value::as_str))
    .unwrap_or_default();
    Some(Answer {
        say: say.to_string(),
        sounds,
    })
}

// ---------------------------------------------------------------- filling gaps

fn blank() -> Patch {
    Patch {
        id: String::new(),
        name: String::new(),
        category: Category::Keys,
        blurb: String::new(),
        layers: Vec::new(),
        dirt: Default::default(),
        bypass: Default::default(),
        shape: Shape::default(),
        motion: MotionKind::None,
        macros: NEUTRAL_MACROS,
        play: PlayStyle::default(),
        gain_db: 0.0,
    }
}

/// What to play when a sound has no voice of its own.
fn stand_in(category: Category) -> Vec<Layer> {
    let mut all = rh_dsp::factory_patches().iter();
    let modelled = |p: &&Patch| {
        !p.layers
            .iter()
            .any(|l| matches!(l.voice, VoiceParams::Sampled(_)))
    };
    let same = all
        .clone()
        .filter(modelled)
        .find(|p| p.category == category);
    match same.or_else(|| all.find(modelled)) {
        Some(p) => p.layers.clone(),
        None => vec![Layer {
            voice: VoiceParams::Grand(Default::default()),
            level: 1.0,
            transpose: 0,
            pan: 0.0,
        }],
    }
}

fn known_category(text: &str) -> bool {
    let wanted = format::plain(text);
    format::CATEGORIES.contains(&wanted.as_str())
}

fn category_of(patch: &Patch) -> Category {
    let Some(layer) = patch.layers.first() else {
        return Category::Keys;
    };
    match &layer.voice {
        VoiceParams::Sampled(p) => format::instruments()
            .iter()
            .find(|i| i.id == p.instrument)
            .map_or(Category::Keys, |i| i.category),
        VoiceParams::Electric(_) | VoiceParams::Grand(_) => Category::Keys,
        VoiceParams::Live(_) => Category::Guitar,
        VoiceParams::Organ(_) => Category::Organ,
        VoiceParams::Plucked(p) => match p.material {
            StringMaterial::Nylon | StringMaterial::Steel => Category::Guitar,
            StringMaterial::BassFlat | StringMaterial::BassRound => Category::Bass,
        },
        VoiceParams::Synth(_) if layer.transpose <= -12 => Category::Bass,
        VoiceParams::Synth(_) if patch.play.mono => Category::Leads,
        VoiceParams::Synth(_) => Category::Pads,
        VoiceParams::Drums(_) => Category::Drums,
    }
}

// ---------------------------------------------------------------- names

fn one_line(text: &str, max: usize) -> String {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    let line = words.join(" ");
    if line.chars().count() <= max {
        return line;
    }
    // Cut at the end of a word.
    let cut: String = line.chars().take(max).collect();
    cut.rsplit_once(' ')
        .map_or(cut.clone(), |(start, _)| start.to_string())
}

fn tidy_name(name: &str) -> String {
    let name = without_brands(&one_line(name, MAX_NAME));
    let name = name.trim_matches(|c: char| !c.is_alphanumeric() && c != ')' && c != '(');
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if !name.chars().any(char::is_uppercase) => {
            first.to_uppercase().chain(chars).collect()
        }
        Some(_) => name.to_string(),
        None => "New Sound".into(),
    }
}

/// Instrument makers' names have no place on a sound. The prompt says so; this is for models that forget.
fn without_brands(text: &str) -> String {
    const BRANDS: [(&str, &str); 14] = [
        ("rhodes", "Tines"),
        ("wurlitzer", "Reeds"),
        ("wurli", "Reeds"),
        ("hammond", "Organ"),
        ("leslie", "Rotary"),
        ("fender", "Clean"),
        ("stratocaster", "Electric"),
        ("strat", "Electric"),
        ("gibson", "Electric"),
        ("steinway", "Grand"),
        ("mellotron", "Tape Keys"),
        ("moog", "Analog"),
        ("juno", "Analog"),
        ("prophet", "Analog"),
    ];
    let words = text.split(' ').map(|word| {
        let bare = word
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        match BRANDS.iter().find(|(brand, _)| *brand == bare) {
            Some((_, better)) => *better,
            None => word,
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Two sounds with one name are hard to tell apart in a list.
fn fresh_name(patch: &Patch, others: &[Patch]) -> String {
    let taken = |name: &str| {
        let mut all = rh_dsp::factory_patches().iter().chain(others);
        all.any(|p| p.name.eq_ignore_ascii_case(name))
    };
    if !taken(&patch.name) {
        return patch.name.clone();
    }
    (2..100)
        .map(|n| format!("{} {n}", patch.name))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
