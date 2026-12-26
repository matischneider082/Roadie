//! The sound format models read and write: one table for everything.
//!
//! Models do better with whole numbers and names than with fractions and positions, so a sound looks a little
//! different to them than in a project file: knobs run from 0 to 100, macros have names, drawbars are nine
//! digits. The tables here say what each field is called, what it may hold and what it does. The JSON schema,
//! the field guide in the prompt, reading and writing all follow from them. Names are those of `rh_model`; a
//! test fails when a field is added there and forgotten here.

use rh_model::{InstrumentInfo, Patch, VoiceParams, MACRO_NAMES};
use serde_json::{json, Map, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    /// 0..=100 for 0..=1.
    Knob,
    /// -100..=100 for -1..=1.
    Balance,
    /// A whole number with a unit.
    Whole(f64, f64, &'static str),
    /// A number with decimals and a unit.
    Decimal(f64, f64, &'static str),
    Switch,
    Choice(&'static [&'static str]),
    /// Nine digits from 0 to 8.
    Drawbars,
    /// Id of a recorded instrument.
    Instrument,
}

pub(crate) struct Field {
    pub name: &'static str,
    pub kind: Kind,
    /// What it does to the sound.
    pub about: &'static str,
}

pub(crate) struct Voice {
    /// The `type` tag.
    pub tag: &'static str,
    pub about: &'static str,
    pub fields: &'static [Field],
}

const fn field(name: &'static str, kind: Kind, about: &'static str) -> Field {
    Field { name, kind, about }
}

use Kind::*;

pub(crate) const CATEGORIES: &[&str] =
    &["keys", "organ", "guitar", "bass", "pads", "leads", "drums"];
// Keep picker names aligned with the model so generated patches round-trip through serde.
pub(crate) const MOTIONS: &[&str] = &[
    "none",
    "tremolo",
    "autoPan",
    "chorus",
    "rotary",
    "phaser",
    "flanger",
    "wah",
    "vibrato",
    "microPitch",
];
pub(crate) const DIRTS: &[&str] = &[
    "none",
    "overdrive",
    "distortion",
    "fuzz",
    "boost",
    "transparent",
    "rodent",
    "octaveFuzz",
];
pub(crate) const AMPS: &[&str] = &[
    "none",
    "suitcase",
    "tweed",
    "clean",
    "chime",
    "stack",
    "modern",
    "bass",
    "tape",
    "radio",
    "smallStudio",
    "plexi",
    "boutique",
    "jazzSolid",
    "california",
    "britishHigh",
    "rectifier",
    "stoner",
    "acoustic",
];
/// Loudspeaker cabinet choices after the amp head.
pub(crate) const CABS: &[&str] = &[
    "matched",
    "direct",
    "combo1x8",
    "combo1x12Tweed",
    "combo1x12American",
    "combo2x12Open",
    "combo2x12Alnico",
    "cab2x12Closed",
    "cab4x12Green",
    "cab4x12Vintage",
    "cab4x12Scooped",
    "cab1x15Warm",
    "cab4x10Bass",
    "cab8x10Fridge",
    "suitcase4x12",
    "pocketRadio",
];
/// Microphone choices in front of the cabinet.
pub(crate) const MICS: &[&str] = &[
    "dynamic57",
    "dynamicOffAxis",
    "ribbon121",
    "condenser87",
    "blend57121",
    "roomMic",
];
/// Plucked-string pickup sensing choices.
pub(crate) const PICKUPS: &[&str] = &[
    "auto",
    "singleCoilNeck",
    "singleCoilBridge",
    "singleCoilQuack",
    "p90",
    "humbuckerNeck",
    "humbuckerBridge",
    "active",
    "piezo",
];
/// Footswitches of the pedalboard, in the order the sound passes them.
pub(crate) const SWITCHES: &[&str] = &["leveler", "dirt", "amp", "motion", "echo", "space"];
/// The voice of a track that plays the player's own guitar. Models may see it and leave it, never choose it.
const LIVE: &str = "live";
const MATERIALS: &[&str] = &["nylon", "steel", "bassFlat", "bassRound"];
const KITS: &[&str] = &["brushes", "studio", "vinyl", "machine"];

/// In the order of [`rh_model::MACRO_NAMES`].
pub(crate) const MACROS: [Field; 6] = [
    field(
        "tone",
        Knob,
        "0 dark and felted, 50 neutral, 100 bright and open",
    ),
    field(
        "drive",
        Knob,
        "0 clean, 15 warm, 40 gritty, 80 thick; also pushes the amp",
    ),
    field("motion", Knob, "depth and speed of the motion effect"),
    field(
        "space",
        Knob,
        "send to a dark hall of about 2 seconds: 20 a room, 40 a hall, 70 far away",
    ),
    field(
        "echo",
        Knob,
        "tempo-synced echo bouncing left and right: 10 a hint, 25 clear, 50 a wash",
    ),
    field(
        "sustain",
        Knob,
        "0 short and tight, 50 neutral, 100 long ring and release",
    ),
];

pub(crate) const DIRT: &[Field] = &[
    field(
        "kind",
        Choice(DIRTS),
        "warm overdrive, tight distortion, thick fuzz, clean boost, transparent mid push, rodent hard clipping or octaveFuzz octave up",
    ),
    field(
        "amount",
        Knob,
        "15 a little hair, 45 crunch, 80 saturated and singing",
    ),
    field("tone", Knob, "0 dark to 100 bright, reversed on rodent"),
];

// Describe the same controls for full sounds and partial edits so either can select a rig.
pub(crate) const SHAPE: &[Field] = &[
    field("amp", Choice(AMPS), "amplifier head the sound goes through"),
    field(
        "ampMod",
        Choice(&["stock", "preampBoost", "hotRod"]),
        "extra input push or cascaded gain on a modeled head",
    ),
    field(
        "comp",
        Choice(&["optical", "fet", "stomp"]),
        "smooth, fast or snappy compression controlled by squash",
    ),
    field(
        "echoKind",
        Choice(&["tape", "analog", "digital", "reverse"]),
        "warm, dark drifting, clear or backwards repeats",
    ),
    field(
        "spaceKind",
        Choice(&["studio", "spring", "plate", "hall", "shimmer"]),
        "room and reverb character",
    ),
    field(
        "gate",
        Knob,
        "input noise threshold before compression, 0 off, 25 gentle, 70 tight",
    ),
    field(
        "preEcho",
        Switch,
        "true sends echo and space through the amp, false puts them after motion",
    ),
    field(
        "cab",
        Choice(CABS),
        "loudspeaker cabinet; matched follows the head, direct skips cab and mic",
    ),
    field("mic", Choice(MICS), "microphone in front of the cabinet"),
    field("low", Balance, "bass below 120 Hz, 100 is +12 dB"),
    field("mid", Balance, "a wide bell at midHz, 100 is +12 dB"),
    field(
        "midHz",
        Whole(200.0, 5000.0, "Hz"),
        "centre of mid: 300 mud and warmth, 900 body, 3000 bite",
    ),
    field("high", Balance, "treble above 5 kHz, 100 is +12 dB"),
    field(
        "squash",
        Knob,
        "levelling: evens out soft and loud notes and lets them ring longer",
    ),
    field(
        "room",
        Knob,
        "early echoes of a small wooden room, puts a close sound in a place",
    ),
    field("width", Knob, "0 mono, 50 as it is, 100 extra wide"),
];

pub(crate) const PLAY: &[Field] = &[
    field("mono", Switch, "true: one note at a time, sliding between tied notes. For leads and synth basses"),
    field("glideMs", Whole(0.0, 1000.0, "ms"), "length of that slide, 40 to 90 sings; 0 without mono"),
    field("velocityCurve", Decimal(0.3, 2.0, ""), "below 1 lifts soft picking: 0.5 even, 0.75 natural, 1 needs a firm hand"),
    field("expression", Knob, "how far the ringing of the guitar string shapes loudness: 0 for keys, 20 for plucked, 40 to 70 for pads and leads"),
];

/// Without the voice.
pub(crate) const LAYER: &[Field] = &[
    field("level", Knob, "loudness of this layer"),
    field(
        "transpose",
        Whole(-24.0, 24.0, "semitones"),
        "-12 for basses, 12 for a shimmer above",
    ),
    field("pan", Balance, "-100 left, 100 right"),
];

pub(crate) const VOICES: &[Voice] = &[
    Voice {
        tag: "sampled",
        about: "recordings of a real instrument, the most believable choice for anything acoustic or vintage",
        fields: &[
            field("instrument", Instrument, "which recording"),
            field("softness", Knob, "0 follows the picking, 100 always the gentlest, darkest takes"),
            field("swell", Knob, "0 as recorded, 100 no attack, notes bloom like a pad"),
            field("noise", Knob, "keys, hammers, fingers: 0 none, 50 as recorded, 100 very close"),
            field("size", Knob, "50 as recorded, lower a bigger darker instrument, higher a smaller one"),
        ],
    },
    Voice {
        tag: "electric",
        about: "electric piano, a struck tine or reed in front of a pickup",
        fields: &[
            field("bell", Knob, "glassy ping at the start: 20 round, 80 crystalline"),
            field("bark", Knob, "growl on hard notes: 15 polite, 60 dirty"),
            field("offset", Knob, "pickup position: 30 hollow with a strong octave, 70 round and full"),
            field("felt", Knob, "hammer: 10 hard and clear, 80 soft and muffled"),
            field("decaySecs", Decimal(1.0, 30.0, "seconds"), "ring of a middle note, 6 short to 16 long"),
            field("reed", Knob, "0 singing tine, 100 nasal reed"),
        ],
    },
    Voice {
        tag: "grand",
        about: "modelled acoustic piano, from open grand to felted upright",
        fields: &[
            field("felt", Knob, "10 open and bright, 60 mellow, 90 muted with a cloth"),
            field("noise", Knob, "knock of hammers and keys, 40 and up feels intimate"),
            field("shimmer", Knob, "detune between strings: 20 pure, 45 lively, 80 worn upright, 100 honky-tonk"),
            field("width", Knob, "spread of low to high notes from left to right"),
            field("decaySecs", Decimal(2.0, 40.0, "seconds"), "6 short and dry, 12 natural, 20 endless"),
        ],
    },
    Voice {
        tag: "organ",
        about: "tonewheel organ, holds as long as the string rings or the note is held",
        fields: &[
            field(
                "drawbars",
                Drawbars,
                "nine digits 0 to 8 for 16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1'. 838000000 mellow, 888000000 full jazz, 888888888 everything, 008080000 flute-like",
            ),
            field("percussion", Knob, "short ping at the start of each note"),
            field("click", Knob, "key click: 10 soft, 50 percussive"),
            field("attackMs", Whole(0.0, 2000.0, "ms"), "5 at once, 60 soft, 400 swelling"),
        ],
    },
    Voice {
        tag: "plucked",
        about: "modelled strings: guitar and bass, with every bend",
        fields: &[
            field("material", Choice(MATERIALS), "nylon mellow, steel bright, bassFlat round and thumpy, bassRound growling"),
            field("pickPosition", Knob, "0 at the bridge, thin and nasal, 100 at the middle, hollow and soft"),
            field("body", Knob, "wooden body: 0 electric guitar, 60 acoustic"),
            field("decaySecs", Decimal(0.3, 20.0, "seconds"), "1 muted, 5 natural, 12 endless"),
            field("attack", Knob, "0 bare finger, 100 hard pick"),
            field(
                "pickup",
                Choice(PICKUPS),
                "pickup sensing; auto follows the string material",
            ),
            field("palmMute", Knob, "0 open, 100 heavy palm mute at the bridge"),
        ],
    },
    Voice {
        tag: "synth",
        about: "oscillators, sub and noise through a low-pass filter: pads, strings, leads, synth bass, breath, digital bells",
        fields: &[
            field("shape", Knob, "0 sine, 33 triangle, 66 saw, 100 square, blends between"),
            field("spread", Knob, "detuned copies across the stereo field: 0 a single pure tone, 50 lush, 80 huge"),
            field("sub", Knob, "sine one octave below"),
            field("noise", Knob, "breath and air: 5 a hint, 60 flute-like"),
            field("cutoff", Knob, "filter: 25 very dark, 40 warm, 55 open, 75 bright"),
            field("resonance", Knob, "10 smooth, 40 vocal, 75 squelching"),
            field("envAmount", Knob, "how far each note opens the filter: 10 still, 30 lively, 60 plucky"),
            field("attackMs", Whole(0.0, 5000.0, "ms"), "5 at once, 50 soft, 300 pad, 1000 slow swell"),
            field("decayMs", Whole(10.0, 10000.0, "ms"), "time to fall to sustain"),
            field("sustain", Knob, "level while held: 0 plucked, 70 to 90 for pads"),
            field("releaseMs", Whole(10.0, 10000.0, "ms"), "100 tight, 400 natural, 1500 lingering"),
            field("vibrato", Knob, "comes in on held notes: 25 singing, 60 dramatic"),
            field("drop", Knob, "each note starts above its pitch and falls onto it, for booming basses, log drums and toms: 0 off, 30 a knock, 50 an octave, 100 two"),
            field("dropMs", Whole(5.0, 400.0, "ms"), "length of that fall: 15 a click, 50 a punch, 120 a tumble"),
            field("glass", Knob, "bell overtones, strongest on hard notes, fading as they ring: 0 none, 25 a glint, 55 digital piano, 85 clang. Heard above a dark filter, too"),
            field("glassRatio", Decimal(0.5, 9.0, ""), "their pitch: 1 full, 2 hollow, 3 sweet, 7 tinkling; between whole numbers, like 3.5, metallic"),
        ],
    },
    Voice {
        tag: "drums",
        about: "drum kit, only with category drums and as the only layer",
        fields: &[
            field("kit", Choice(KITS), "brushes soft jazz, studio natural, vinyl dusty, machine electronic"),
            field("tune", Knob, "50 neutral, lower is bigger"),
            field("damp", Knob, "0 ringing, 100 dead"),
        ],
    },
];

impl Kind {
    /// The permitted values in words, for schema descriptions and the prompt.
    fn range(self) -> String {
        match self {
            Knob => "0 to 100".into(),
            Balance => "-100 to 100, 0 changes nothing".into(),
            Whole(lo, hi, unit) => format!("{lo} to {hi} {unit}").trim_end().into(),
            Decimal(lo, hi, unit) => format!("{lo} to {hi} {unit}").trim_end().into(),
            Switch | Choice(_) | Drawbars | Instrument => String::new(),
        }
    }

    /// From a project file's value to the model's.
    fn write(self, value: &Value) -> Value {
        let number = value.as_f64().filter(|v| v.is_finite()).unwrap_or(0.0);
        match self {
            Knob | Balance => json!((number * 100.0).round() as i64),
            Whole(..) => json!(number.round() as i64),
            Decimal(..) => json!((number * 100.0).round() / 100.0),
            Drawbars => {
                let bars = value.as_array().into_iter().flatten();
                bars.map(|b| b.as_u64().unwrap_or(0).min(8).to_string())
                    .collect::<String>()
                    .into()
            }
            Switch | Choice(_) | Instrument => value.clone(),
        }
    }

    /// From the model's value to a project file's, brought into range. `None` when it makes no sense.
    /// `fractions`: this model writes knobs from 0 to 1.
    fn read(self, value: &Value, fractions: bool) -> Option<Value> {
        let number = || number(value);
        let knob = |lo: f64| {
            let v = number()? * if fractions { 1.0 } else { 0.01 };
            Some(json!(v.clamp(lo, 1.0)))
        };
        match self {
            Knob => knob(0.0),
            Balance => knob(-1.0),
            Whole(lo, hi, _) => Some(json!(number()?.clamp(lo, hi).round() as i64)),
            Decimal(lo, hi, _) => Some(json!(number()?.clamp(lo, hi))),
            Switch => match value {
                Value::Bool(b) => Some(json!(b)),
                Value::String(s) => match plain(s).as_str() {
                    "true" | "yes" | "on" => Some(json!(true)),
                    "false" | "no" | "off" => Some(json!(false)),
                    _ => None,
                },
                _ => number().map(|v| json!(v != 0.0)),
            },
            Choice(options) => choose(options, value.as_str()?).map(|c| json!(c)),
            Drawbars => read_drawbars(value),
            Instrument => find_instrument(value.as_str()?).map(|i| json!(i.id)),
        }
    }

    /// What to answer a model that sent something unusable.
    fn wanted(self) -> String {
        match self {
            Switch => "true or false".into(),
            Choice(options) => format!("one of {}", options.join(", ")),
            Drawbars => "nine digits from 0 to 8, like \"838000000\"".into(),
            Instrument => match instruments() {
                [] => "left out: no recordings are installed, use a modelled voice".into(),
                all => {
                    let ids: Vec<&str> = all.iter().map(|i| i.id.as_str()).collect();
                    format!("one of {}", ids.join(", "))
                }
            },
            _ => format!("a number, {}", self.range()),
        }
    }
}

pub(crate) fn instruments() -> &'static [InstrumentInfo] {
    rh_dsp::samples::library()
}

fn find_instrument(id: &str) -> Option<&'static InstrumentInfo> {
    let wanted = plain(id);
    let all = instruments().iter();
    all.clone()
        .find(|i| plain(&i.id) == wanted)
        .or_else(|| all.clone().find(|i| plain(&i.name) == wanted))
}

/// Letters and digits only, in lower case, so that `decay_secs`, `DecaySecs` and `decaySecs` are the same.
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn choose(options: &[&'static str], text: &str) -> Option<&'static str> {
    let wanted = plain(text);
    options.iter().copied().find(|o| plain(o) == wanted)
}

/// A number, also when written as text: "40", "40 %", "12 dB".
fn number(value: &Value) -> Option<f64> {
    let v = match value {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let s = s.trim().trim_start_matches('+');
            let end = s
                .find(|c: char| !(c.is_ascii_digit() || ".-".contains(c)))
                .unwrap_or(s.len());
            s[..end].parse().ok()?
        }
        _ => return None,
    };
    v.is_finite().then_some(v)
}

fn read_drawbars(value: &Value) -> Option<Value> {
    let mut bars: Vec<u64> = match value {
        Value::Array(list) => list
            .iter()
            .filter_map(number)
            .map(|v| v.clamp(0.0, 8.0) as u64)
            .collect(),
        Value::String(s) => s
            .chars()
            .filter_map(|c| c.to_digit(10))
            .map(|d| d.min(8) as u64)
            .collect(),
        // 008080000 loses its zeros on the way through a number.
        Value::Number(n) => format!("{:09}", n.as_u64()?)
            .chars()
            .filter_map(|c| c.to_digit(10))
            .map(|d| d.min(8) as u64)
            .collect(),
        _ => return None,
    };
    if bars.iter().all(|b| *b == 0) {
        return None;
    }
    bars.resize(9, 0);
    Some(json!(bars))
}

// ---------------------------------------------------------------- writing

pub(crate) fn write(patch: &Patch) -> Value {
    let from = serde_json::to_value(patch).unwrap_or_default();
    let object = |fields: &[Field], from: &Value| -> Map<String, Value> {
        let entry = |f: &Field| (f.name.to_string(), f.kind.write(&from[f.name]));
        fields.iter().map(entry).collect()
    };
    let layers: Vec<Value> = from["layers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|layer| {
            let mut out = Map::new();
            let tag = &layer["voice"]["type"];
            if let Some(voice) = VOICES.iter().find(|v| *tag == *v.tag) {
                let mut fields = Map::from_iter([("type".to_string(), json!(voice.tag))]);
                fields.extend(object(voice.fields, &layer["voice"]));
                out.insert("voice".into(), fields.into());
            } else if *tag == LIVE {
                out.insert("voice".into(), json!({"type": LIVE}));
            }
            out.extend(object(LAYER, layer));
            out.into()
        })
        .collect();
    let macros: Map<String, Value> = MACROS
        .iter()
        .zip(patch.macros)
        .map(|(f, v)| (f.name.to_string(), f.kind.write(&json!(v))))
        .collect();
    let off = |name: &&&str| from["bypass"][**name] == json!(true);
    json!({
        "name": patch.name,
        "blurb": patch.blurb,
        "category": from["category"],
        "layers": layers,
        "dirt": object(DIRT, &from["dirt"]),
        "shape": object(SHAPE, &from["shape"]),
        "motion": from["motion"],
        "macros": macros,
        "bypass": SWITCHES.iter().filter(off).collect::<Vec<_>>(),
        "play": object(PLAY, &from["play"]),
    })
}

// ---------------------------------------------------------------- reading

/// Lays what a model wrote over a sound in project-file form.
pub(crate) struct Overlay {
    /// Complain about unknown fields and unusable values instead of leaving them out.
    pub strict: bool,
    /// Knobs are written from 0 to 1.
    pub fractions: bool,
}

type Object = Map<String, Value>;

/// The value of a field, whatever its spelling.
pub(crate) fn get<'a>(object: &'a Object, name: &str) -> Option<&'a Value> {
    object.get(name).or_else(|| {
        let wanted = plain(name);
        object
            .iter()
            .find(|(key, _)| plain(key) == wanted)
            .map(|(_, v)| v)
    })
}

impl Overlay {
    /// `target` is a serialised [`Patch`]. Layers are matched by position; a layer of another type of voice
    /// starts from that voice's defaults.
    pub fn sound(&self, target: &mut Value, change: &Object) -> Result<(), String> {
        const TOP: [&str; 10] = [
            "name", "blurb", "category", "layers", "dirt", "shape", "motion", "macros", "bypass",
            "play",
        ];
        // Loudness is matched automatically and ids are ours, so these say nothing.
        const IGNORED: [&str; 4] = ["gaindb", "id", "type", "why"];
        self.known(
            change,
            |key| TOP.iter().any(|t| plain(t) == key) || IGNORED.contains(&key),
            "a sound",
            &TOP,
        )?;
        for name in ["name", "blurb"] {
            if let Some(text) = get(change, name).and_then(Value::as_str) {
                target[name] = json!(text);
            }
        }
        for (name, options) in [("category", CATEGORIES), ("motion", MOTIONS)] {
            if let Some(value) = get(change, name) {
                self.field(
                    &mut target[name],
                    &field(name, Choice(options), ""),
                    value,
                    "",
                )?;
            }
        }
        for (name, fields) in [("dirt", DIRT), ("shape", SHAPE), ("play", PLAY)] {
            match get(change, name) {
                // Just "fuzz", as the motion is just "wah".
                Some(kind @ Value::String(_)) if name == "dirt" => {
                    self.fields(&mut target[name], fields, &json!({"kind": kind}), name)?
                }
                Some(value) => self.fields(&mut target[name], fields, value, name)?,
                None => {}
            }
        }
        if let Some(value) = get(change, "bypass") {
            self.switches(&mut target["bypass"], value)?;
        }
        if let Some(value) = get(change, "macros") {
            self.macros(&mut target["macros"], value)?;
        }
        if let Some(value) = get(change, "layers").or_else(|| get(change, "layer")) {
            self.layers(&mut target["layers"], value)?;
        }
        Ok(())
    }

    /// The parts that are switched off, as a list, or as an object like `{"dirt": true}` that leaves the
    /// others as they are.
    fn switches(&self, target: &mut Value, value: &Value) -> Result<(), String> {
        let named = |text: &str| {
            choose(SWITCHES, text).ok_or_else(|| {
                format!(
                    "bypass lists parts that are switched off, of {}, not {text:?}.",
                    SWITCHES.join(", ")
                )
            })
        };
        let mut press = Vec::new();
        match value {
            Value::Null => return Ok(()),
            Value::Array(list) => {
                press.extend(SWITCHES.iter().map(|name| (*name, false)));
                for part in list {
                    match named(part.as_str().unwrap_or_default()) {
                        Ok(name) => press.push((name, true)),
                        Err(problem) => self.complain(problem)?,
                    }
                }
            }
            Value::Object(parts) => {
                for (part, off) in parts {
                    match (named(part), Switch.read(off, false)) {
                        (Ok(name), Some(off)) => press.push((name, off == json!(true))),
                        (Err(problem), _) => self.complain(problem)?,
                        (_, None) => {
                            self.complain(format!("bypass.{part} must be true or false."))?
                        }
                    }
                }
            }
            _ => {
                return self
                    .complain("bypass must be a list like [\"dirt\"], or [] for all on.".into())
            }
        }
        for (name, off) in press {
            target[name] = json!(off);
        }
        Ok(())
    }

    fn known(
        &self,
        object: &Object,
        is_known: impl Fn(&str) -> bool,
        place: &str,
        names: &[&str],
    ) -> Result<(), String> {
        let stranger = object.keys().find(|key| !is_known(&plain(key)));
        match stranger.filter(|_| self.strict) {
            Some(key) => Err(format!(
                "{place} has no field {key:?}. It has: {}.",
                names.join(", ")
            )),
            None => Ok(()),
        }
    }

    fn fields(
        &self,
        target: &mut Value,
        fields: &[Field],
        value: &Value,
        place: &str,
    ) -> Result<(), String> {
        let Value::Object(change) = value else {
            return self.complain(format!("{place} must be an object."));
        };
        let names: Vec<&str> = fields.iter().map(|f| f.name).collect();
        self.known(
            change,
            |key| key == "type" || names.iter().any(|n| plain(n) == key),
            place,
            &names,
        )?;
        for f in fields {
            if let Some(value) = get(change, f.name) {
                self.field(&mut target[f.name], f, value, place)?;
            }
        }
        Ok(())
    }

    fn field(
        &self,
        target: &mut Value,
        f: &Field,
        value: &Value,
        place: &str,
    ) -> Result<(), String> {
        if value.is_null() {
            return Ok(());
        }
        match f.kind.read(value, self.fractions) {
            Some(value) => *target = value,
            None => {
                let path = [place, f.name].join(".");
                return self.complain(format!(
                    "{} must be {}, not {value}.",
                    path.trim_start_matches('.'),
                    f.kind.wanted()
                ));
            }
        }
        Ok(())
    }

    fn complain(&self, problem: String) -> Result<(), String> {
        if self.strict {
            Err(problem)
        } else {
            Ok(())
        }
    }

    /// By name, or all six in order.
    fn macros(&self, target: &mut Value, value: &Value) -> Result<(), String> {
        let change = match value {
            Value::Object(change) => change.clone(),
            Value::Array(list) if list.len() == MACROS.len() => MACROS
                .iter()
                .map(|f| f.name.to_string())
                .zip(list.iter().cloned())
                .collect(),
            _ => return self.complain("macros must be an object like {\"tone\": 40}.".into()),
        };
        let names = MACROS.map(|f| f.name);
        self.known(&change, |key| names.contains(&key), "macros", &names)?;
        for (i, f) in MACROS.iter().enumerate() {
            if let Some(value) = get(&change, f.name) {
                self.field(&mut target[i], f, value, "macros")?;
            }
        }
        Ok(())
    }

    fn layers(&self, target: &mut Value, value: &Value) -> Result<(), String> {
        let list = match value {
            Value::Array(list) => list.as_slice(),
            Value::Object(_) => std::slice::from_ref(value),
            _ => return self.complain("layers must be a list of one or two layers.".into()),
        };
        if self.strict && list.len() > 2 {
            return Err("A sound has at most two layers.".into());
        }
        let Some(layers) = target.as_array_mut() else {
            return Ok(());
        };
        let mut removed = None;
        for (i, change) in list.iter().take(2).enumerate() {
            let Value::Object(change) = change else {
                self.complain(format!("layers[{i}] must be an object."))?;
                continue;
            };
            if get(change, "remove").is_some_and(|v| *v == json!(true)) {
                removed = Some(i);
                continue;
            }
            self.layer(layers, i, change)?;
        }
        if let Some(i) = removed.filter(|i| layers.len() > 1 && *i < layers.len()) {
            layers.remove(i);
        }
        Ok(())
    }

    fn layer(&self, layers: &mut Vec<Value>, i: usize, change: &Object) -> Result<(), String> {
        let place = format!("layers[{i}]");
        // Some models write the voice's fields straight into the layer.
        let flat = get(change, "voice").is_none() && get(change, "type").is_some();
        let voice = match get(change, "voice") {
            Some(Value::Object(voice)) => Some(voice.clone()),
            Some(Value::String(tag)) => Some(Object::from_iter([("type".to_string(), json!(tag))])),
            _ if flat => Some(change.clone()),
            _ => None,
        };
        let now = layers.get(i).and_then(|l| voice_of(&l["voice"]["type"]));
        let own_guitar = layers.get(i).is_some_and(|l| l["voice"]["type"] == LIVE);
        let named = voice.as_ref().and_then(|v| get(v, "type"));
        if own_guitar && named.is_none_or(|tag| *tag == LIVE) {
            // The player's own guitar stays plugged in. Only its place in the sound can change.
            let mut rest = change.clone();
            rest.retain(|key, _| plain(key) != "voice");
            return self.fields(&mut layers[i], LAYER, &rest.into(), &place);
        }
        let wanted = match &voice {
            Some(v) => match (get(v, "type"), now) {
                (Some(tag), _) => Some(voice_of(tag).ok_or_else(|| {
                    format!("{place}.voice.type must be one of {}, not {tag}.", tags())
                })?),
                (None, Some(now)) => Some(now),
                (None, None) => guess_voice(v),
            },
            None => now,
        };
        let Some(wanted) = wanted else {
            return Err(format!(
                "{place} needs a voice with a type: one of {}.",
                tags()
            ));
        };
        if now.is_none_or(|now| now.tag != wanted.tag) {
            let fresh =
                json!({"level": 1.0, "transpose": 0, "pan": 0.0, "voice": default_voice(wanted)});
            match layers.get_mut(i) {
                Some(layer) => layer["voice"] = fresh["voice"].clone(),
                None => layers.push(fresh),
            }
        }
        // An unusable first layer leaves its place to the next one.
        let Some(layer) = (if i < layers.len() {
            layers.get_mut(i)
        } else {
            layers.last_mut()
        }) else {
            return Ok(());
        };
        if flat || !self.strict {
            let _ = Overlay {
                strict: false,
                ..*self
            }
            .fields(layer, LAYER, &json!(change), &place);
        } else {
            let mut rest = change.clone();
            rest.retain(|key, _| plain(key) != "voice");
            self.fields(layer, LAYER, &rest.into(), &place)?;
        }
        if let Some(voice) = voice {
            let strict = Overlay {
                strict: self.strict && !flat,
                ..*self
            };
            strict.fields(
                &mut layer["voice"],
                wanted.fields,
                &voice.into(),
                &format!("{place}.voice"),
            )?;
        }
        Ok(())
    }
}

fn tags() -> String {
    // Without recordings there is nothing to choose for a sampled voice.
    let tags = VOICES
        .iter()
        .map(|v| v.tag)
        .filter(|t| *t != "sampled" || !instruments().is_empty());
    tags.collect::<Vec<_>>().join(", ")
}

/// By tag, or by what models like to call it.
fn voice_of(tag: &Value) -> Option<&'static Voice> {
    let tag = match plain(tag.as_str()?).as_str() {
        "sample" | "samples" | "recorded" | "recording" => "sampled".into(),
        "electricpiano" | "ep" | "epiano" | "tine" | "reed" => "electric".into(),
        "piano" | "acousticpiano" | "grandpiano" | "upright" => "grand".into(),
        "tonewheel" | "drawbar" => "organ".into(),
        "pluck" | "string" | "strings" | "guitar" | "bass" => "plucked".into(),
        "synthesizer" | "synthesiser" | "subtractive" | "analog" => "synth".into(),
        "drum" | "drumkit" | "kit" => "drums".into(),
        other => other.to_string(),
    };
    VOICES.iter().find(|v| v.tag == tag)
}

/// The voice most of these fields belong to.
fn guess_voice(fields: &Object) -> Option<&'static Voice> {
    let hits = |v: &Voice| {
        v.fields
            .iter()
            .filter(|f| get(fields, f.name).is_some())
            .count()
    };
    VOICES
        .iter()
        .max_by_key(|v| hits(v))
        .filter(|v| hits(v) > 0)
}

fn default_voice(voice: &Voice) -> Value {
    serde_json::from_value::<VoiceParams>(json!({"type": voice.tag}))
        .and_then(serde_json::to_value)
        .unwrap_or_default()
}

/// Whether a sound's knobs are written from 0 to 1 although whole numbers were asked for.
pub(crate) fn in_fractions(sound: &Value) -> bool {
    fn collect(value: &Value, knob: bool, found: &mut Vec<f64>) {
        match value {
            Value::Object(o) => o
                .iter()
                .for_each(|(key, v)| collect(v, is_knob(key), found)),
            Value::Array(list) => list.iter().for_each(|v| collect(v, false, found)),
            _ if knob => found.extend(number(value)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    collect(sound, false, &mut found);
    found.iter().all(|v| v.abs() <= 1.0) && found.iter().any(|v| v.fract() != 0.0)
}

fn is_knob(key: &str) -> bool {
    let key = plain(key);
    let all = VOICES
        .iter()
        .flat_map(|v| v.fields)
        .chain(&MACROS)
        .chain(DIRT)
        .chain(SHAPE)
        .chain(PLAY)
        .chain(LAYER);
    all.filter(|f| matches!(f.kind, Knob | Balance))
        .any(|f| plain(f.name) == key)
}

/// Every number of a serialised patch brought into its range; what is no number becomes the default.
pub(crate) fn clamp(target: &mut Value) {
    let default_play = serde_json::to_value(rh_model::PlayStyle::default()).unwrap_or_default();
    let default_shape = serde_json::to_value(rh_model::Shape::default()).unwrap_or_default();
    let default_dirt = serde_json::to_value(rh_model::Dirt::default()).unwrap_or_default();
    clamp_fields(&mut target["dirt"], DIRT, &default_dirt);
    clamp_fields(&mut target["shape"], SHAPE, &default_shape);
    clamp_fields(&mut target["play"], PLAY, &default_play);
    for (i, usual) in rh_model::NEUTRAL_MACROS.iter().enumerate() {
        clamp_value(&mut target["macros"][i], Knob, &json!(usual));
    }
    let default_layer = json!({"level": 1.0, "transpose": 0, "pan": 0.0});
    for layer in target["layers"].as_array_mut().into_iter().flatten() {
        clamp_fields(layer, LAYER, &default_layer);
        if let Some(voice) = voice_of(&layer["voice"]["type"]) {
            clamp_fields(&mut layer["voice"], voice.fields, &default_voice(voice));
        }
    }
}

fn clamp_fields(target: &mut Value, fields: &[Field], usual: &Value) {
    for f in fields {
        clamp_value(&mut target[f.name], f.kind, &usual[f.name]);
    }
}

fn clamp_value(target: &mut Value, kind: Kind, usual: &Value) {
    let (lo, hi) = match kind {
        Knob => (0.0, 1.0),
        Balance => (-1.0, 1.0),
        Whole(lo, hi, _) | Decimal(lo, hi, _) => (lo, hi),
        Switch | Choice(_) | Drawbars | Instrument => return,
    };
    match target.as_f64() {
        Some(v) if (lo..=hi).contains(&v) => {}
        // Transposition is a whole number and must stay one.
        Some(v) if target.is_i64() => *target = json!(v.clamp(lo, hi) as i64),
        Some(v) => *target = json!(v.clamp(lo, hi)),
        None => *target = usual.clone(),
    }
}

// ---------------------------------------------------------------- describing

/// JSON schema of a sound. Only what every service accepts: see [`prompt::schema`](crate::prompt::schema).
pub(crate) fn schema() -> Value {
    let voices: Vec<Value> = VOICES
        .iter()
        .filter(|v| v.tag != "sampled" || !instruments().is_empty())
        .map(|voice| {
            let mut schema = fields_schema(voice.fields);
            let mut tag = Object::from_iter([(
                "type".to_string(),
                json!({"type": "string", "enum": [voice.tag]}),
            )]);
            if let Some(Value::Object(rest)) = schema.get_mut("properties") {
                tag.append(rest);
            }
            object_schema(tag, Some(voice.about))
        })
        .collect();
    let mut layer = Object::from_iter([("voice".to_string(), json!({"anyOf": voices}))]);
    if let Some(Value::Object(rest)) = fields_schema(LAYER).get_mut("properties") {
        layer.append(rest);
    }
    let text = |about: &str| json!({"type": "string", "description": about});
    let choice = |options: &[&str], about: &str| json!({"type": "string", "enum": options, "description": about});
    let properties = [
        (
            "name",
            text("2 or 3 evocative words, never an artist, song, band or brand"),
        ),
        (
            "blurb",
            text("one short line telling a player when to reach for it"),
        ),
        ("category", choice(CATEGORIES, "where it is listed")),
        (
            "layers",
            json!({"type": "array", "description": "1 or 2 layers that sound together", "items": object_schema(layer, None)}),
        ),
        ("dirt", fields_schema(DIRT)),
        ("shape", fields_schema(SHAPE)),
        (
            "motion",
            choice(MOTIONS, "what the motion macro does; none switches it off"),
        ),
        ("macros", fields_schema(&MACROS)),
        (
            "bypass",
            json!({
                "type": "array",
                "description": "parts the player has switched off for now, settings kept; empty for a new sound",
                "items": {"type": "string", "enum": SWITCHES},
            }),
        ),
        ("play", fields_schema(PLAY)),
    ];
    object_schema(
        properties
            .map(|(name, v)| (name.to_string(), v))
            .into_iter()
            .collect(),
        None,
    )
}

pub(crate) fn object_schema(properties: Object, about: Option<&str>) -> Value {
    let required: Vec<&String> = properties.keys().collect();
    let mut schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": required,
        "properties": properties,
    });
    if let Some(about) = about {
        schema["description"] = json!(about);
    }
    schema
}

fn fields_schema(fields: &[Field]) -> Value {
    object_schema(
        fields
            .iter()
            .map(|f| (f.name.to_string(), field_schema(f)))
            .collect(),
        None,
    )
}

pub(crate) fn field_schema(f: &Field) -> Value {
    let about = match f.kind.range() {
        range if range.is_empty() => f.about.to_string(),
        range => format!("{range}. {}", f.about),
    };
    let mut schema = json!({"description": about});
    schema["type"] = match f.kind {
        Knob | Balance | Whole(..) => json!("integer"),
        Decimal(..) => json!("number"),
        Switch => json!("boolean"),
        Choice(_) | Drawbars | Instrument => json!("string"),
    };
    match f.kind {
        Choice(options) => schema["enum"] = json!(options),
        Instrument => schema["enum"] = instruments().iter().map(|i| i.id.as_str()).collect(),
        _ => {}
    }
    schema
}

/// The field guide for the prompt. `full` adds what each field does.
pub(crate) fn guide(full: bool) -> String {
    let line = |f: &Field| match (f.kind, full) {
        (Choice(options), true) => format!("{} ({}): {}", f.name, options.join(", "), f.about),
        (Choice(options), false) => format!("{} ({})", f.name, options.join(", ")),
        (Whole(..) | Decimal(..), true) => format!("{} ({}): {}", f.name, f.kind.range(), f.about),
        (Whole(..) | Decimal(..), false) => format!("{} ({})", f.name, f.kind.range()),
        (Switch, false) => format!("{} (true or false)", f.name),
        (Drawbars, false) => format!("{} (text of nine digits 0 to 8)", f.name),
        (_, true) => format!("{}: {}", f.name, f.about),
        (_, false) => f.name.to_string(),
    };
    let lines = |fields: &[Field]| {
        let all = fields.iter().map(line);
        if full {
            all.map(|l| format!("- {l}\n")).collect::<String>()
        } else {
            format!("{}\n", all.collect::<Vec<_>>().join(", "))
        }
    };
    let mut out = String::new();
    for voice in VOICES
        .iter()
        .filter(|v| v.tag != "sampled" || !instruments().is_empty())
    {
        out += &format!(
            "voice \"{}\", {}:\n{}",
            voice.tag,
            voice.about,
            lines(voice.fields)
        );
    }
    out += &format!("Every layer also has:\n{}", lines(LAYER));
    out += &format!(
        "macros, six knobs the player turns while playing:\n{}",
        lines(&MACROS)
    );
    out += &format!("dirt, a pedal ahead of the amp:\n{}", lines(DIRT));
    out += &format!("shape, amp and tone:\n{}", lines(SHAPE));
    out += &format!("motion, the effect: one of {}.\n", MOTIONS.join(", "));
    out += &format!(
        "bypass, a list of parts that are switched off, of {}. Usually [].\n",
        SWITCHES.join(", ")
    );
    out += &format!("play, how it answers the guitar:\n{}", lines(PLAY));
    out
}

/// Position of a macro by name or number.
pub(crate) fn macro_index(name: &str) -> Option<usize> {
    let wanted = plain(name);
    MACRO_NAMES.iter().position(|n| plain(n) == wanted)
}
