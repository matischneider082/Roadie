//! What the model is told, and the JSON shape it must answer in.
//!
//! The system text never changes while the app runs, so services can cache it. Everything about the player's
//! wish goes into the messages. Names and ranges of the fields come from the table in `format.rs`.

use crate::{format, reply, Ask, Turn};
use rh_model::{Category, InstrumentInfo};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/// Earlier exchanges the model gets to see. More cost time and rarely matter.
const TURNS: usize = 4;
/// Longest part of an unusable answer that is sent back for repair.
const MAX_BAD_ANSWER: usize = 12_000;
/// Longest wish that is passed on, in characters.
const MAX_WISH: usize = 2_000;

/// Speaker role for a sound-design conversation turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    User,
    Assistant,
}

/// Single user or assistant message sent to a language-model provider.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: Role,
    pub text: String,
}
impl Message {
    /// Build a user message.
    fn user(text: String) -> Self {
        Self {
            role: Role::User,
            text,
        }
    }
    /// Build an assistant message.
    fn assistant(text: String) -> Self {
        Self {
            role: Role::Assistant,
            text,
        }
    }
}

/// How much to tell the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Detail {
    /// The whole course: every voice and control, recipes, two worked examples.
    Full,
    /// For small models on the player's own computer, which often read only a few thousand words.
    Short,
}

/// The system text.
pub fn system(detail: Detail) -> &'static str {
    static FULL: OnceLock<String> = OnceLock::new();
    static SHORT: OnceLock<String> = OnceLock::new();
    match detail {
        Detail::Full => FULL.get_or_init(full),
        Detail::Short => SHORT.get_or_init(short),
    }
}

/// Opening role instructions giving MIDI keyboards and MIDI guitars equal standing.
const ROLE: &str = "\
You design sounds for Roadie, an instrument played live on a MIDI keyboard or MIDI guitar. The player \
describes a sound in words; you answer with complete settings, and the app plays them at once. Think like a \
record producer with good taste: decide which instrument it is, how it was played and recorded and in what \
room, then set the controls to match. Believable and playable beats spectacular.
";

/// Controller-agnostic playing guidance covering MIDI keyboards, MIDI guitars, and MPE.
const PLAYING: &str = "\
# How it is played
- Players use MIDI keyboards and MIDI guitars alike (guitar strings span keys 40, low E, to about 88). Full \
chords can stack five or six notes down to keys 40 to 47. Chord sounds need clear lows, so do not transpose \
them down and keep shape.low at 0 or below when they get heavy.
- MIDI guitars and MPE controllers send per-note bends, slides, pressure and finger vibrato, while keyboards \
use pitch bend and aftertouch; leave wide built-in vibrato to leads.
- Touch and picking vary widely. velocityCurve 0.6 to 0.85 lets soft playing speak while leaving room for \
loud accents.
- Not every setup has a sustain pedal (MIDI guitars stop when a string is muted), so ringing sounds need \
natural decay and macros.sustain at 50 or more.
- The six macros are knobs the player turns afterwards. Start them where both directions are useful: tone 40 to \
65, sustain 45 to 65. Use drive, space and echo as much as the sound needs and no more; 0 is a fine value.
";

/// Signal-chain order and tonal guidance for amps, cabinets, mics, dirt, and motion.
const PATH: &str = "\
# Signal path
Signal order is layers, gate, squash, dirt, amp and EQ, width, motion, echo and space. Use preEcho true \
to drive echo and space into the amp. Keep gate at 0 unless noise needs taming. Choose comp fet for fast \
attacks or stomp for guitar sustain. Use ampMod preampBoost for bite and hotRod for cascaded gain. \
Try spring for surf, plate for bright rhythm, hall for ballads or shimmer for rising octaves. \
Use vibrato for pitch wobble and microPitch for wide doubling.
Amps: none for acoustic and studio sounds; suitcase round and warm, for electric piano; tweed warm mids with soft \
break-up; clean glassy and scooped, for clean guitar; chime bright, jangling when pushed; stack thick mids, \
classic rock, sings when driven; modern tight and scooped, for heavy riffs, closes at once on damped notes; bass \
deep without top; tape worn, wobbly and soft, for old and lo-fi sounds; radio thin and boxy, as an effect; \
smallStudio five-watt bloom; plexi power-stage crunch; boutique vocal smooth overdrive; jazzSolid clean transistor; \
california singing compressed lead; britishHigh biting hot gain; rectifier heavy saggy lows; stoner dark doom wall; \
acoustic wide cedar air. shape.cab chooses the speaker (matched follows amp, direct skips cab and mic) and \
shape.mic chooses the microphone. \
macros.drive sets how hard an amp is pushed: above 60 chime, stack and modern sustain for seconds.
Dirt is a pedal into that amp. Overdrive at 25 to 45 livens a clean, chime or tweed amp and pushes a stack into \
singing leads; distortion suits a clean or stack amp; fuzz suits a clean or tweed amp. Dirt and drive add up, so \
with much of one keep the other low. High gain wants few notes, squash 0 and space below 25. Everything but \
guitar, bass, organ and leads usually has none.
A little room (20 to 35) and squash (15 to 35) make nearly every sound more believable. Without any room it \
sounds pasted on; only basses, organs through the rotary and wide pads do well without.
Motions: tremolo pulses like an amp; autoPan swings left and right, for electric piano; chorus widens and \
softens; rotary is the organ's turning speaker, slow below 50 and fast above; phaser swirls; flanger is a jet-like \
sweep; wah opens like a mouth on every pluck, for funk, 50 to 80. With motion none, set macros.motion to 0.
";

/// Reference voice and pedalboard recipes used as starting points.
const RECIPES: &str = "\
# Starting points
- Felt piano: grand felt 75, noise 45, shimmer 30, width 50, decaySecs 11; room 30, squash 25, high -20; tone \
45, space 25.
- Concert grand: grand felt 15, noise 15, shimmer 40, width 85, decaySecs 15; room 30, squash 10; tone 62, space \
30.
- Stage electric piano: electric bell 45, bark 50, offset 65, felt 35, decaySecs 10; amp suitcase, room 25, squash \
30; autoPan, motion 40; drive 20, space 20.
- Lo-fi keys: electric bell 25, bark 20, offset 75, felt 70; amp tape, high -45, low -10, squash 40, room 25; \
chorus 30; tone 38, drive 20, space 15.
- Music box: electric bell 95, bark 0, offset 35, felt 5, decaySecs 4, transpose 12; high 15, room 30; sustain \
40, space 35.
- Marimba: electric bell 10, bark 0, offset 90, felt 75, decaySecs 1.5; room 40; sustain 35.
- Gospel organ: organ 888800008, percussion 0, click 35, attackMs 5; amp tweed; rotary, motion 70; drive 30, \
space 30. \
Quiet church organ: 868400000, click 5, attackMs 80, rotary 15, space 65.
- Nylon guitar: plucked nylon, pickPosition 45, body 60, attack 20, decaySecs 6; room 30, squash 20; expression 20.
- Shimmering guitar: plucked steel, pickPosition 35, body 5, attack 45, decaySecs 9, with a synth pad an octave \
up at level 25; amp clean, squash 35; chorus 35; echo 25, space 45.
- Muted guitar: plucked steel, decaySecs 0.8, attack 60; sustain 20.
- The next guitars: plucked steel, pickPosition 20, body 0, attack 60, decaySecs 8; room 20.
- Crunch: amp stack; drive 45. Jangle: amp chime, squash 30; drive 40.
- Heavy riffs: amp modern, low 15; drive 75, space 5.
- Lead guitar: overdrive amount 40, tone 55; amp stack; drive 60, echo 20, space 25; mono, expression 40.
- Fuzz guitar: fuzz amount 60, tone 40; amp tweed; drive 15.
- Funk guitar: amp clean, squash 40; wah, motion 65; drive 10, space 10.
- Finger bass: plucked bassFlat, transpose -12, pickPosition 50, attack 15; amp bass, squash 35; space 0.
- Slap bass: plucked bassRound, transpose -12, pickPosition 15, attack 95, decaySecs 4; squash 55, mid -35 at \
500, high 45; tone 65, space 0.
- Synth bass: synth shape 40, spread 0, sub 40, cutoff 34, envAmount 30, attackMs 4, sustain 70, releaseMs 180, \
transpose -12; mono with glideMs 60.
- Sliding low bass: synth shape 12, spread 0, sub 0, cutoff 45, envAmount 30, attackMs 2, decayMs 3500, sustain \
25, releaseMs 350, drop 60, dropMs 45, transpose -12; drive 35, space 0; mono with glideMs 90.
- Log drum: synth shape 5, spread 0, sub 0, cutoff 50, resonance 20, envAmount 35, attackMs 1, decayMs 700, \
sustain 0, releaseMs 180, drop 30, dropMs 70, glass 30, glassRatio 1, transpose -12; squash 40; space 10.
- Digital bell piano: synth shape 0, spread 25, sub 0, cutoff 75, envAmount 10, attackMs 1, decayMs 4500, sustain \
0, releaseMs 350, glass 55, glassRatio 7; chorus 30; space 30.
- Breathy pad: synth shape 22, spread 55, noise 28, cutoff 48, envAmount 12, attackMs 350, sustain 85, releaseMs \
1600; chorus 25; space 55; expression 50, velocityCurve 0.6.
- String section: synth shape 63, spread 72, cutoff 52, envAmount 16, attackMs 190, sustain 85, releaseMs 1100, \
vibrato 28; chorus 25; space 50.
- Singing lead: synth shape 45, spread 0, cutoff 44, envAmount 25, attackMs 12, sustain 85, releaseMs 300, \
vibrato 30; mono, glideMs 50, expression 60; echo 22, space 35.
- Flute-like lead: synth shape 15, spread 0, noise 60, cutoff 52, attackMs 45, vibrato 40; mono, glideMs 60.
";

/// Guidance preferring sampled instruments for acoustic requests.
const RECORDED: &str = "\
Prefer a recording when the wish names a real instrument; use modelled voices for everything else, or as the \
second layer. Softness, swell and size turn one recording into many instruments.
";

/// Layering and automatic loudness-matching rules.
const LAYERS: &str = "\
# Layers and level
One good layer is often enough. Add a second only when it does another job: air above, body below, a bloom \
behind the attack. The main layer has level 100, the second 20 to 55. Loudness is matched to the other sounds \
automatically, so never try to make a sound louder. Drums are a category of their own and cannot be layered.
";

/// Rules for incremental edits versus fresh sound designs.
const REFINING: &str = "\
# Changing a sound
The request holds the sound the player hears now. If the wish builds on it (darker, more of this, keep the \
piano but, less echo), start from exactly those settings, change what was asked by a clearly audible amount, 15 \
to 35 on a knob, and leave everything else as it is. If the wish describes something new, start afresh.
Darker: tone, felt, softness, shape.high, cutoff, glass. Warmer: shape.low and mid at 300, drive, amp tape or \
suitcase. Softer attack: felt, softness, attack or attackMs. More distant: space, room, less high. Older: amp tape, \
shimmer, less high. More alive: velocityCurve up, bark, envAmount. Heavier or dirtier: dirt amount, drive, or a \
louder amp. Cleaner: dirt none, less drive.
A part listed in bypass is switched off and not heard; its settings are kept for later. Leave the list as it is \
unless the wish needs one of those parts.
When several sounds are asked for, make them clearly different answers to the wish: another instrument, another \
era, another room.
";

/// Naming, blurb, and plain-spoken reply rules without brand or artist names.
const STYLE: &str = "\
# Words
- name: 2 or 3 evocative words in title case, such as Smoky Cellar or Paper Lanterns. Give a changed sound a new \
name. If the player names an artist, a band, a song, a film or a maker of instruments, capture the character of \
that sound but never repeat the name, not in the name, the blurb or say.
- blurb: one short line telling a player when to reach for it, such as Close, felted piano for quiet verses.
- say: one or two friendly, plain sentences to the player, in the player's language: what you made or changed, \
and one thing to try, such as a knob to turn or a way to play it. No exclamation marks, no numbers, no field \
names.
- If the wish is not about sound, turn its mood into a sound.
";

/// Required top-level JSON response envelope.
const ANSWER: &str = "\
# Answer
One JSON object {\"say\": ..., \"sounds\": [...]} with as many sounds as asked for and every field filled in. Whole \
numbers unless a field says otherwise. Nothing before or after it.
";

/// Assemble the full system prompt with field guide, instruments, recipes, and examples.
fn full() -> String {
    let mut out = String::with_capacity(20_000);
    for part in [ROLE, PLAYING, PATH] {
        out += part;
        out.push('\n');
    }
    out += "# Fields\nKnobs run from 0 to 100.\n";
    out += &format::guide(true);
    out.push('\n');
    if !format::instruments().is_empty() {
        out += "# Recorded instruments\n";
        out += &recordings(format::instruments(), true);
        out += RECORDED;
        out.push('\n');
    }
    for part in [RECIPES, LAYERS, REFINING, STYLE, ANSWER] {
        out += part;
        out.push('\n');
    }
    for example in examples(format::instruments()) {
        out += &format!(
            "# Example\nRequest:\n{}\nAnswer:\n{}\n\n",
            example.request, example.answer
        );
    }
    out.trim_end().to_string()
}

/// Assemble the compact system prompt for smaller local models.
fn short() -> String {
    let mut out = String::with_capacity(6_000);
    out += "You design sounds for Roadie, played live on a MIDI keyboard or MIDI guitar. The player describes a \
        sound; you answer with settings as JSON.\n\nKnobs run from 0 to 100. Fields:\n";
    out += &format::guide(false);
    if !format::instruments().is_empty() {
        out +=
            "Recorded instruments for the sampled voice, the best choice for real instruments:\n";
        out += &recordings(format::instruments(), false);
    }
    out += "\n\
        tone 50 and sustain 50 are neutral. spaceKind colours space, echoKind colours echo. preEcho puts both before the amp. drive pushes the amp. dirt is a \
        pedal before it, kind none for most sounds. cutoff 30 is dark, 60 open. Basses: transpose -12. Leads and \
        synth basses: mono true. Pads: attackMs 300, sustain 85, releaseMs 1500. Old and lo-fi: amp tape. Electric piano: amp suitcase, motion autoPan. Organ: motion \
        rotary. Loudness is matched automatically. A little room and squash, 20 to 30, suit nearly every sound.\n\
        Felt piano: grand felt 75, noise 45, shimmer 30. Old piano: grand felt 50, noise 55, shimmer 85, amp tape, \
        room 50. Stage piano: electric bell 45, bark 50, felt 35, amp suitcase, motion 40. Music box: electric bell \
        95, bark 0, felt 5, decaySecs 4, transpose 12. Gospel organ: drawbars 888800008, click 35, motion 70. Nylon \
        guitar: plucked nylon, body 60, attack 20. Rock guitar: plucked steel, pickPosition 20, body 0, amp stack, \
        drive 50. Heavy: amp modern, drive 75. Funk: amp clean, motion wah. Slap bass: plucked bassRound, pickPosition 15, attack 95, squash \
        55. Finger bass: plucked bassFlat, amp bass. Breathy pad: synth shape 22, spread 55, noise 28, cutoff 48, \
        attackMs 350, motion chorus, space 55. Digital bell piano: synth shape 0, spread 25, cutoff 75, decayMs 4500, \
        sustain 0, glass 55, glassRatio 7. Log drum: synth shape 5, spread 0, cutoff 50, decayMs 700, sustain 0, \
        drop 30, dropMs 70, glass 30, glassRatio 1, transpose -12. Lead: synth shape 45, spread 0, cutoff 44, \
        vibrato 30, mono true, glideMs 50, echo 22.\n\
        If the wish changes the current sound (darker, less echo), copy its settings and change only what was \
        asked, by 15 to 35. Otherwise make a new one.\n\
        name: 2 or 3 evocative words, never an artist, song or brand. blurb: one short line. say: one friendly \
        sentence to the player.\n\nAnswer with one JSON object and nothing else. Example:\n";
    let [example, _] = examples(format::instruments());
    out += &example.answer;
    out
}

/// Format available sampled instruments for the full or compact system prompt.
fn recordings(all: &[InstrumentInfo], blurbs: bool) -> String {
    let one = |i: &InstrumentInfo| match blurbs {
        true => format!(
            "- {}: {}. {} Keys {} to {}.\n",
            i.id, i.name, i.blurb, i.low_key, i.high_key
        ),
        false => format!("- {}: {}\n", i.id, i.name),
    };
    all.iter().map(one).collect()
}

// ---------------------------------------------------------------- examples

/// Paired request and JSON answer example embedded in the system prompt.
struct Example {
    request: String,
    answer: String,
}

/// Something new, then a change to an existing sound.
fn examples(instruments: &[InstrumentInfo]) -> [Example; 2] {
    let mut upright = serde_json::from_str::<Value>(DUSTY_UPRIGHT).unwrap_or_default();
    // With recordings at hand the example should show how to use one.
    let piano = instruments.iter().filter(|i| i.category == Category::Keys);
    let piano = piano
        .clone()
        .find(|i| i.id.contains("upright"))
        .or_else(|| piano.clone().find(|i| i.id.contains("piano")));
    if let Some(piano) = piano {
        upright["sounds"][0]["layers"][0]["voice"] = json!({
            "type": "sampled", "instrument": piano.id, "softness": 45, "swell": 0, "noise": 70, "size": 45,
        });
    }
    let velvet = rh_dsp::find_patch("velvet-room")
        .map(reply::write_sound)
        .unwrap_or_default();
    let mut darker = velvet.clone();
    darker["name"] = json!("Embers Low");
    darker["blurb"] = json!("Dark, close soul keys for late verses.");
    darker["macros"]["tone"] = json!(28);
    darker["macros"]["space"] = json!(12);
    darker["shape"]["high"] = json!(-35);
    darker["shape"]["room"] = json!(15);
    let darker = json!({
        "say": "I closed the lid on it: the top is gone and it sits right next to you instead of in a hall. Turn \
            Tone up a little if single notes get lost.",
        "sounds": [darker],
    });
    [
        Example {
            request: request("an old upright piano in a dusty saloon", None, 1, None),
            answer: upright.to_string(),
        },
        Example {
            request: request(
                "much darker and closer, like the end of the night",
                Some(&velvet),
                1,
                None,
            ),
            answer: darker.to_string(),
        },
    ]
}

/// Canonical JSON example answer for a new upright piano sound.
const DUSTY_UPRIGHT: &str = r#"{
  "say": "Here is a tired old upright with worn hammers, a little out of tune, in a small wooden room. Dig in on the low strings and it gets honky.",
  "sounds": [{
    "name": "Sawdust Upright",
    "blurb": "Worn saloon piano for ragged chords and slow blues.",
    "category": "keys",
    "layers": [{
      "voice": {"type": "grand", "felt": 48, "noise": 55, "shimmer": 84, "width": 35, "decaySecs": 7},
      "level": 100, "transpose": 0, "pan": 0
    }],
    "dirt": {"kind": "none", "amount": 50, "tone": 50},
    "shape": {"amp": "tape", "ampMod": "stock", "comp": "optical", "echoKind": "tape", "spaceKind": "studio", "gate": 0, "preEcho": false, "cab": "matched", "mic": "dynamic57", "low": -15, "mid": 20, "midHz": 900, "high": -25, "squash": 25, "room": 50, "width": 40},
    "motion": "none",
    "macros": {"tone": 48, "drive": 14, "motion": 0, "space": 12, "echo": 0, "sustain": 50},
    "bypass": [],
    "play": {"mono": false, "glideMs": 0, "velocityCurve": 0.75, "expression": 0}
  }]
}"#;

// ---------------------------------------------------------------- the conversation

/// The conversation so far and the new wish. Starts and ends with the user, and alternates.
pub fn messages(ask: &Ask) -> Vec<Message> {
    let mut out = Vec::new();
    let mut picked = None;
    let first = ask.turns.len().saturating_sub(TURNS);
    for turn in &ask.turns[first..] {
        out.push(Message::user(request(
            &turn.wish,
            None,
            turn.reply.sounds.len(),
            picked,
        )));
        out.push(Message::assistant(answer(turn)));
        picked = turn
            .picked
            .and_then(|i| turn.reply.sounds.get(i))
            .map(|p| p.name.as_str());
    }
    let current = reply::write_sound(&ask.current);
    let ideas = ask.ideas.clamp(1, 3) as usize;
    out.push(Message::user(request(
        &ask.wish,
        Some(&current),
        ideas,
        picked,
    )));
    out
}

/// [`messages`], then the answer that could not be used and what was wrong with it.
pub fn repair(ask: &Ask, bad_answer: &str, problem: &str) -> Vec<Message> {
    let mut out = messages(ask);
    let shown: String = bad_answer.chars().take(MAX_BAD_ANSWER).collect();
    // Services refuse empty messages.
    let shown = if shown.trim().is_empty() {
        "(no answer)".into()
    } else {
        shown
    };
    out.push(Message::assistant(shown));
    out.push(Message::user(format!(
        "That could not be used. {problem}\nAnswer the same wish again with one complete JSON object, corrected."
    )));
    out
}

/// Said when a track plays the audio input. The answer format asks for a voice all the same.
const OWN_GUITAR: &str = "\
The player's own guitar is plugged into this track and stays there. Design everything behind it, from squash to \
space. As the only layer give a plain plucked steel guitar; it stands in for the real one.
";

/// Serialize a past assistant turn back into the prompt's JSON answer format.
fn answer(turn: &Turn) -> String {
    let sounds: Vec<Value> = turn.reply.sounds.iter().map(reply::write_sound).collect();
    json!({"say": turn.reply.say, "sounds": sounds}).to_string()
}

/// Format the user turn with chosen prior sound, current patch JSON, and wish.
fn request(wish: &str, current: Option<&Value>, ideas: usize, picked: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(name) = picked {
        out += &format!("The player went on with {name}.\n");
    }
    if let Some(sound) = current {
        out += &format!("The sound now:\n{sound}\n");
        let layers = sound["layers"].as_array().into_iter().flatten();
        if layers.into_iter().any(|l| l["voice"]["type"] == "live") {
            out += OWN_GUITAR;
        }
    }
    let wish: String = wish.trim().chars().take(MAX_WISH).collect();
    out += &format!(
        "Wish: {}\nSounds to return: {ideas}",
        if wish.is_empty() {
            "surprise me"
        } else {
            &wish
        }
    );
    out
}

// ---------------------------------------------------------------- the schema

/// JSON schema of an answer: `{ say, sounds: [sound] }`. Follows the rules every service shares: every
/// property required, no extra ones, no number ranges, one union (the voice).
pub fn schema() -> &'static Value {
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    SCHEMA.get_or_init(|| {
        let properties = Map::from_iter([
            (
                "say".to_string(),
                json!({"type": "string", "description": "one or two friendly sentences to the player"}),
            ),
            (
                "sounds".to_string(),
                json!({"type": "array", "description": "as many as asked for, 1 to 3", "items": sound_schema()}),
            ),
        ]);
        format::object_schema(properties, None)
    })
}

/// JSON schema of one sound, as in [`schema`]. For tools that take a sound.
pub fn sound_schema() -> &'static Value {
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    SCHEMA.get_or_init(format::schema)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{listen, Reply};

    /// Everything a schema may contain; anything else is refused by one service or another.
    fn walk(schema: &Value, path: &str, depth: usize, unions: &mut usize) {
        assert!(depth <= 10, "{path}: nested too deeply for some services");
        let o = schema
            .as_object()
            .unwrap_or_else(|| panic!("{path} is not an object"));
        for key in o.keys() {
            let allowed = [
                "type",
                "description",
                "properties",
                "required",
                "additionalProperties",
                "items",
                "enum",
                "anyOf",
            ];
            assert!(allowed.contains(&key.as_str()), "{path} uses {key}");
        }
        if let Some(any) = o.get("anyOf") {
            *unions += 1;
            assert_eq!(o.len(), 1, "{path}: anyOf must stand alone");
            for (i, branch) in any.as_array().unwrap().iter().enumerate() {
                let tag = &branch["properties"]["type"]["enum"];
                assert_eq!(
                    tag.as_array().map(Vec::len),
                    Some(1),
                    "{path}[{i}] needs a tag"
                );
                assert_eq!(
                    branch["properties"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .next()
                        .unwrap(),
                    "type"
                );
                walk(branch, &format!("{path}|{i}"), depth, unions);
            }
            return;
        }
        match o["type"]
            .as_str()
            .unwrap_or_else(|| panic!("{path}: one type, as text"))
        {
            "object" => {
                assert_eq!(o["additionalProperties"], json!(false), "{path}");
                let properties = o["properties"].as_object().unwrap();
                let required: Vec<&str> = o["required"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r.as_str().unwrap())
                    .collect();
                assert_eq!(
                    required,
                    properties.keys().collect::<Vec<_>>(),
                    "{path}: all fields are required, in order"
                );
                properties
                    .iter()
                    .for_each(|(k, v)| walk(v, &format!("{path}.{k}"), depth + 1, unions));
            }
            "array" => walk(&o["items"], &format!("{path}[]"), depth + 1, unions),
            "string" => {
                if let Some(options) = o.get("enum") {
                    assert!(
                        !options.as_array().unwrap().is_empty(),
                        "{path}: an empty choice is refused"
                    );
                }
            }
            "integer" | "number" | "boolean" => {}
            other => panic!("{path}: {other}"),
        }
    }

    #[test]
    fn schema_keeps_to_what_every_service_accepts() {
        let mut unions = 0;
        walk(schema(), "", 0, &mut unions);
        assert_eq!(unions, 1);
        assert!(schema().to_string().len() < 20_000);
    }

    #[test]
    fn written_sounds_match_the_schema() {
        fn check(schema: &Value, value: &Value, path: &str) {
            if let Some(any) = schema.get("anyOf") {
                let branch = any
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|b| b["properties"]["type"]["enum"][0] == value["type"]);
                // Recordings are only offered when there are any.
                if value["type"] != "sampled" {
                    check(branch.unwrap(), value, path);
                }
                return;
            }
            match schema["type"].as_str().unwrap() {
                "object" => {
                    let (want, got) = (
                        schema["properties"].as_object().unwrap(),
                        value.as_object().unwrap(),
                    );
                    assert_eq!(
                        want.keys().collect::<Vec<_>>(),
                        got.keys().collect::<Vec<_>>(),
                        "{path}"
                    );
                    want.iter()
                        .for_each(|(k, s)| check(s, &got[k], &format!("{path}.{k}")));
                }
                "array" => value
                    .as_array()
                    .unwrap()
                    .iter()
                    .for_each(|v| check(&schema["items"], v, path)),
                "string" => {
                    assert!(value.is_string(), "{path}");
                    if let Some(options) = schema.get("enum") {
                        assert!(
                            options.as_array().unwrap().contains(value),
                            "{path}: {value}"
                        );
                    }
                }
                "integer" => assert!(value.is_i64(), "{path}: {value}"),
                "number" => assert!(value.is_number(), "{path}: {value}"),
                "boolean" => assert!(value.is_boolean(), "{path}: {value}"),
                _ => unreachable!(),
            }
        }
        for patch in rh_dsp::factory_patches() {
            check(sound_schema(), &reply::write_sound(patch), &patch.id);
        }
        for example in examples(&[]) {
            check(
                schema(),
                &serde_json::from_str(&example.answer).unwrap(),
                "example",
            );
        }
    }

    #[test]
    fn examples_sound_like_what_they_say() {
        let [upright, darker] = examples(&[]).map(|e| reply::read_reply(&e.answer).unwrap());
        assert_eq!(upright.sounds[0].name, "Sawdust Upright");
        assert!(!listen::hear(&upright.sounds[0]).silent());
        let before = listen::hear(rh_dsp::find_patch("velvet-room").unwrap());
        let after = listen::hear(&darker.sounds[0]);
        assert!(listen::audible(&before, &after));
        assert!(
            after.brightness_hz < before.brightness_hz,
            "{before:?} {after:?}"
        );
    }

    #[test]
    fn examples_use_a_recording_when_there_is_one() {
        let info = InstrumentInfo {
            id: "old-upright".into(),
            name: "Old Upright".into(),
            category: Category::Keys,
            blurb: "Worn.".into(),
            low_key: 21,
            high_key: 108,
            size_mb: 10.0,
            credit: String::new(),
        };
        let [upright, _] = examples(std::slice::from_ref(&info));
        assert!(upright.answer.contains(r#""instrument":"old-upright""#));
        assert!(
            recordings(&[info], true).contains("- old-upright: Old Upright. Worn. Keys 21 to 108.")
        );
    }

    /// About four characters make a token.
    #[test]
    fn prompt_stays_within_its_budget() {
        let tokens = |text: &str| text.len() / 4;
        let (full, short) = (tokens(system(Detail::Full)), tokens(system(Detail::Short)));
        let schema = tokens(&schema().to_string());
        let ask = tokens(&messages(&ask("darker")).last().unwrap().text);
        println!(
            "about {full} tokens in full, {short} short, {schema} for the schema, {ask} for a wish"
        );
        // Recordings add about 45 tokens each.
        let recorded = format::instruments().len() * 60;
        assert!(full < 5_500 + recorded, "{full}");
        assert!(short < 1_300 + recorded, "{short}");
        assert!(ask < 400);
    }

    fn ask(wish: &str) -> Ask {
        Ask {
            wish: wish.into(),
            current: rh_dsp::factory_patches()[0].clone(),
            turns: Vec::new(),
            ideas: 1,
        }
    }

    #[test]
    fn conversation_alternates_and_ends_with_the_wish() {
        let mut a = ask("  darker  ");
        a.ideas = 9;
        for i in 0..7 {
            let sounds = vec![rh_dsp::factory_patches()[i].clone()];
            let reply = Reply {
                say: format!("take {i}"),
                sounds,
            };
            a.turns.push(Turn {
                wish: format!("wish {i}"),
                reply,
                picked: Some(0),
            });
        }
        let messages = messages(&a);
        assert_eq!(messages.len(), 2 * TURNS + 1);
        for (i, m) in messages.iter().enumerate() {
            assert_eq!(
                m.role,
                if i % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                }
            );
        }
        let last = &messages.last().unwrap().text;
        assert!(last.contains("Wish: darker\nSounds to return: 3"), "{last}");
        assert!(last.contains("The sound now:\n{") && last.contains("The player went on with"));
        assert!(messages[1].text.contains("take 3"));
        // What the model sees of its earlier answers is in the format it has to answer in.
        assert!(reply::read_reply(&messages[1].text).is_ok());
        let repair = repair(&a, "", "It was empty.");
        assert_eq!(repair.len(), messages.len() + 2);
        assert!(repair.iter().all(|m| !m.text.trim().is_empty()));
    }

    /// A guitar as the prompt describes it, with `rest` on top, levelled and heard.
    fn guitar(rest: Value) -> (rh_model::Patch, listen::Heard) {
        let mut sound = json!({
            "name": "Test", "blurb": "x", "category": "guitar",
            "layers": [{"voice": {"type": "plucked", "material": "steel", "pickPosition": 20, "body": 0,
                "attack": 60, "decaySecs": 8}, "level": 100, "transpose": 0, "pan": 0}],
            "shape": {"room": 20},
            "macros": {"tone": 50, "drive": 0, "motion": 0, "space": 20, "echo": 0, "sustain": 50},
        });
        for (key, value) in rest.as_object().unwrap() {
            match sound.get_mut(key).and_then(Value::as_object_mut) {
                Some(old) => old.extend(value.as_object().unwrap().clone()),
                None => sound[key] = value.clone(),
            }
        }
        let mut patch = reply::read_sound(&sound).unwrap();
        listen::level(&mut patch).unwrap();
        let heard = listen::hear(&patch);
        println!("{rest}: {:+.1} dB, {}", patch.gain_db, heard.describe());
        assert!(patch.gain_db.abs() < 15.0 && heard.peak_db < 1.0, "{rest}");
        (patch, heard)
    }

    #[test]
    fn guitars_with_pedals_sound_as_promised() {
        let (_, plain) = guitar(json!({"shape": {"amp": "clean"}}));
        let (_, jangle) =
            guitar(json!({"shape": {"amp": "chime", "squash": 30}, "macros": {"drive": 40}}));
        let (_, crunch) = guitar(json!({"shape": {"amp": "stack"}, "macros": {"drive": 45}}));
        let (_, heavy) = guitar(
            json!({"shape": {"amp": "modern", "low": 15}, "macros": {"drive": 75, "space": 5}}),
        );
        let (lead, singing) = guitar(json!({
            "dirt": {"kind": "overdrive", "amount": 40, "tone": 55}, "shape": {"amp": "stack"},
            "macros": {"drive": 60, "echo": 20, "space": 25}, "play": {"mono": true, "expression": 40},
        }));
        let (fuzzy, fuzz) = guitar(json!({
            "dirt": {"kind": "fuzz", "amount": 60, "tone": 40}, "shape": {"amp": "tweed"},
            "macros": {"drive": 15},
        }));
        let (_, funk) = guitar(json!({
            "shape": {"amp": "clean", "squash": 40}, "motion": "wah",
            "macros": {"motion": 65, "drive": 10, "space": 10},
        }));
        assert!(jangle.brightness_hz > crunch.brightness_hz);
        for (name, dirty) in [
            ("crunch", &crunch),
            ("heavy", &heavy),
            ("lead", &singing),
            ("fuzz", &fuzz),
        ] {
            assert!(
                dirty.decay_secs > 1.2 * plain.decay_secs,
                "{name} holds on longer"
            );
            assert!(listen::audible(&plain, dirty), "{name}");
        }
        assert!(listen::audible(&plain, &funk));
        use rh_model::{AmpKind, DirtKind};
        assert_eq!(
            (lead.dirt.kind, lead.shape.amp),
            (DirtKind::Overdrive, AmpKind::Stack)
        );
        assert_eq!((fuzzy.dirt.amount, fuzzy.dirt.tone), (0.6, 0.4));
    }

    #[test]
    fn the_pedalboard_is_described_in_full_and_the_input_is_not_offered() {
        use rh_model::*;
        let names = |v: Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        let table: Vec<&str> = format::DIRT.iter().map(|f| f.name).collect();
        assert_eq!(names(json!(Dirt::default())), table);
        assert_eq!(names(json!(Bypass::default())), format::SWITCHES);
        for kind in format::DIRTS {
            assert!(
                serde_json::from_value::<DirtKind>(json!(kind)).is_ok(),
                "{kind}"
            );
        }
        let all = system(Detail::Full);
        for word in [
            "overdrive",
            "distortion",
            "fuzz",
            "chime",
            "stack",
            "modern",
            "flanger",
            "wah",
        ] {
            assert!(
                all.contains(word) && system(Detail::Short).contains(word),
                "{word}"
            );
        }
        for text in [all, system(Detail::Short), &schema().to_string()] {
            assert!(!text.contains("\"live\"") && !text.contains("audio input"));
        }
    }

    #[test]
    fn pedals_are_written_read_and_changed() {
        use rh_model::*;
        let mut patch = rh_dsp::find_patch("velvet-room").unwrap().clone();
        patch.dirt = Dirt {
            kind: DirtKind::Fuzz,
            amount: 0.7,
            tone: 0.2,
        };
        patch.bypass.dirt = true;
        patch.bypass.space = true;
        let written = reply::write_sound(&patch);
        assert_eq!(
            written["dirt"],
            json!({"kind": "fuzz", "amount": 70, "tone": 20})
        );
        assert_eq!(written["bypass"], json!(["dirt", "space"]));
        let read = reply::read_sound(&written).unwrap();
        assert_eq!((read.dirt, read.bypass), (patch.dirt, patch.bypass));

        // Exercise the same partial-edit and round-trip paths used for existing sounds.
        let change = |change: Value| reply::change_sound(&patch, &change);
        let rig = change(json!({"shape":{"ampMod":"hotRod","comp":"fet","echoKind":"reverse",
            "spaceKind":"shimmer","preEcho":true,"gate":35}, "motion":"microPitch","dirt":"octaveFuzz"})).unwrap();
        let copy = reply::read_sound(&reply::write_sound(&rig)).unwrap();
        assert_eq!(copy.shape.amp_mod, AmpMod::HotRod);
        assert_eq!(copy.shape.comp, CompKind::Fet);
        assert_eq!(copy.shape.echo_kind, EchoKind::Reverse);
        assert_eq!(copy.shape.space_kind, SpaceKind::Shimmer);
        assert!(copy.shape.pre_echo && (copy.shape.gate - 0.35).abs() < 1e-5);
        assert_eq!(copy.motion, MotionKind::MicroPitch);
        assert_eq!(copy.dirt.kind, DirtKind::OctaveFuzz);
        assert!(!change(json!({"bypass": ["space"]})).unwrap().bypass.dirt);
        let echo_too = change(json!({"bypass": {"echo": true}})).unwrap().bypass;
        assert!(echo_too.echo && echo_too.dirt && echo_too.space);
        assert_eq!(
            change(json!({"dirt": "none"})).unwrap().dirt.kind,
            DirtKind::None
        );
        assert_eq!(
            change(json!({"dirt": {"amount": 500}}))
                .unwrap()
                .dirt
                .amount,
            1.0
        );
        for (wrong, hint) in [
            (json!({"bypass": ["reverb"]}), "leveler, dirt, amp"),
            (json!({"bypass": 3}), "must be a list"),
            (json!({"dirt": {"kind": "metal"}}), "one of none, overdrive"),
            (json!({"dirt": {"gain": 3}}), "kind, amount, tone"),
        ] {
            let problem = change(wrong.clone()).unwrap_err();
            assert!(problem.contains(hint), "{wrong}: {problem}");
        }

        // The player's own guitar stays plugged in, whatever happens to the pedals behind it.
        patch.layers = vec![Layer {
            voice: VoiceParams::Live(LiveParams {
                gain_db: 6.0,
                gate: 0.2,
            }),
            level: 1.0,
            transpose: 0,
            pan: 0.0,
        }];
        let written = reply::write_sound(&patch);
        assert_eq!(written["layers"][0]["voice"], json!({"type": "live"}));
        let mut louder = written.clone();
        louder["dirt"]["amount"] = json!(90);
        louder["layers"][0]["level"] = json!(80);
        let asked = request("heavier", Some(&written), 1, None);
        assert!(asked.contains("own guitar is plugged"));
        assert!(!request("heavier", None, 1, None).contains("plugged"));
        let changed = reply::change_sound(&patch, &louder).unwrap();
        assert_eq!(changed.layers[0].voice, patch.layers[0].voice);
        assert_eq!((changed.dirt.amount, changed.layers[0].level), (0.9, 0.8));
        // Unless another instrument is asked for.
        let piano = json!({"layers": [{"voice": {"type": "grand"}}]});
        let changed = reply::change_sound(&patch, &piano).unwrap();
        assert!(matches!(changed.layers[0].voice, VoiceParams::Grand(_)));
    }

    #[test]
    fn style_keeps_its_own_rules() {
        let text = system(Detail::Full);
        assert!(
            !text.contains('!'),
            "{:?}",
            text.split('!')
                .next()
                .map(|t| &t[t.len().saturating_sub(60)..])
        );
        for word in ["Rhodes", "Wurlitzer", "Hammond", "Leslie", "Fender", "Moog"] {
            assert!(!text.contains(word), "{word}");
        }
    }
}
