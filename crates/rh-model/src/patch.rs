use serde::{Deserialize, Serialize};

/// The same six controls on every sound, always in this order, all 0..=1.
///
/// | index | name    | 0.0              | 1.0                     |
/// |-------|---------|------------------|-------------------------|
/// | 0     | Tone    | dark, felted     | bright, open            |
/// | 1     | Drive   | clean            | saturated               |
/// | 2     | Motion  | still            | deep, faster modulation |
/// | 3     | Space   | dry              | large reverb send       |
/// | 4     | Echo    | none             | loud tempo-synced delay |
/// | 5     | Sustain | short, tight     | long ring and release   |
pub const MACRO_COUNT: usize = 6;
pub const MACRO_NAMES: [&str; MACRO_COUNT] =
    ["Tone", "Drive", "Motion", "Space", "Echo", "Sustain"];
pub type Macros = [f32; MACRO_COUNT];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Keys,
    Organ,
    Guitar,
    Bass,
    Pads,
    Leads,
    Drums,
}

/// A complete sound: one or two layered voices, a motion effect and the six macro defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    /// Stable slug, e.g. `velvet-room`. Projects refer to factory sounds by this.
    pub id: String,
    pub name: String,
    pub category: Category,
    /// One short line telling a player when to reach for it.
    pub blurb: String,
    /// 1 or 2 entries.
    pub layers: Vec<Layer>,
    /// The pedal in front of the amplifier.
    #[serde(default)]
    pub dirt: Dirt,
    /// Leveler, amplifier, tone bands, width and room. The order on the way to the ear is: layers, leveler,
    /// dirt, amplifier with its bands, width, motion, echo, room, and the hall of the Space macro.
    #[serde(default)]
    pub shape: Shape,
    pub motion: MotionKind,
    /// Parts of the pedalboard that are switched off for now, with their settings kept.
    #[serde(default)]
    pub bypass: Bypass,
    pub macros: Macros,
    pub play: PlayStyle,
    /// Loudness trim so presets match when switching mid-song.
    pub gain_db: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub voice: VoiceParams,
    /// 0..=1 linear.
    pub level: f32,
    /// Semitones.
    pub transpose: i8,
    /// -1 left ..= 1 right.
    pub pan: f32,
}

/// Overdrive, distortion or fuzz in front of the amplifier. Kept as loud as without it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct Dirt {
    pub kind: DirtKind,
    /// 0 barely ..= 1 as much as it has.
    pub amount: f32,
    /// 0 dark ..= 1 biting.
    pub tone: f32,
}
impl Default for Dirt {
    fn default() -> Self {
        Self {
            kind: DirtKind::None,
            amount: 0.5,
            tone: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum DirtKind {
    #[default]
    None,
    /// Warm and responsive: cleans up when picked softly. Mid-forward.
    Overdrive,
    /// Tight, saturated and even, for riffs and long lead notes.
    Distortion,
    /// Thick, woolly and wild, close to a square wave.
    Fuzz,
}

/// True means switched off. The order is that of the footswitches on the pedalboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct Bypass {
    /// `Shape::squash`.
    pub leveler: bool,
    pub dirt: bool,
    /// The amplifier with its loudspeaker, the Drive macro and the tone bands.
    pub amp: bool,
    pub motion: bool,
    pub echo: bool,
    /// The Space macro and `Shape::room`.
    pub space: bool,
}

/// What stands between the instrument and the listener. The default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct Shape {
    pub amp: AmpKind,
    /// -1 cuts 12 dB ..= 1 boosts 12 dB; 0 is flat. Low shelf at 120 Hz.
    pub low: f32,
    /// The same for a wide bell at `mid_hz`.
    pub mid: f32,
    /// 200..=5000.
    pub mid_hz: f32,
    /// The same for a high shelf at 5 kHz.
    pub high: f32,
    /// 0 none ..= 1 heavy levelling: evens out loud and soft notes and lets them ring longer.
    pub squash: f32,
    /// 0 dry ..= 1: early reflections of a small wooden room. Makes a close recording sit in a place.
    pub room: f32,
    /// 0 mono ..= 0.5 as it is ..= 1 extra wide.
    pub width: f32,
}
impl Default for Shape {
    fn default() -> Self {
        Self {
            amp: AmpKind::None,
            low: 0.0,
            mid: 0.0,
            mid_hz: 900.0,
            high: 0.0,
            squash: 0.0,
            room: 0.0,
            width: 0.5,
        }
    }
}

/// Amplifier and loudspeaker. The Drive macro sets how hard it is pushed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum AmpKind {
    /// Straight into the desk.
    #[default]
    None,
    /// The four-speaker cabinet under a stage electric piano: round, no fizz.
    Suitcase,
    /// Small tube guitar combo: warm mids, soft break-up.
    Tweed,
    /// Bigger clean combo: scooped and glassy.
    Clean,
    /// Chiming combo: bright, compressed, jangling when pushed.
    Chime,
    /// Loud stack with four big speakers: thick mids, the sound of classic rock.
    Stack,
    /// High-gain head: tight low end, scooped, for heavy riffs.
    Modern,
    /// Bass cabinet: deep, no top.
    Bass,
    /// Worn tape machine: soft top, gentle wobble and saturation.
    Tape,
    /// Pocket radio: thin and boxy.
    Radio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum MotionKind {
    None,
    /// Mono volume pulse, like an amp.
    Tremolo,
    /// Stereo suitcase-piano tremolo.
    AutoPan,
    Chorus,
    /// Two-rotor speaker cabinet. Motion below 0.5 is slow, above is fast, with inertia.
    Rotary,
    Phaser,
    /// Jet-like sweep.
    Flanger,
    /// Vowel-like filter that opens with every pluck: funk.
    Wah,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct PlayStyle {
    /// One note at a time with legato glide.
    pub mono: bool,
    pub glide_ms: f32,
    /// Gamma on 0..=1 velocity. Below 1 lifts soft picking.
    pub velocity_curve: f32,
    /// 0..=1: how strongly the guitar's string envelope shapes loudness.
    pub expression: f32,
}

impl Default for PlayStyle {
    fn default() -> Self {
        Self {
            mono: false,
            glide_ms: 0.0,
            velocity_curve: 0.8,
            expression: 0.0,
        }
    }
}

/// Which voice makes the sound, with its parameters. All values are 0..=1 unless noted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum VoiceParams {
    /// Recordings of a real instrument.
    Sampled(SampledParams),
    /// The strings themselves: whatever arrives at the audio input. Desktop app only; silent elsewhere.
    Live(LiveParams),
    Electric(ElectricParams),
    Grand(GrandParams),
    Organ(OrganParams),
    Plucked(PluckedParams),
    Synth(SynthParams),
    Drums(DrumParams),
}

/// A real guitar plugged into an audio input and played through the pedalboard.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct LiveParams {
    /// -24..=36 dB.
    pub gain_db: f32,
    /// Noise gate: 0 off ..= 1 only loud notes pass.
    pub gate: f32,
}
impl Default for LiveParams {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            gate: 0.3,
        }
    }
}

/// A recorded instrument from the sample library.
///
/// Until its recordings are loaded, or when they are missing, the modelled voice that comes closest
/// plays instead, so a sound is never silent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct SampledParams {
    /// Id of an entry in [`Catalog::instruments`](crate::Catalog).
    pub instrument: String,
    /// 0 as played ..= 1 always the gentlest recordings, darker and rounder.
    pub softness: f32,
    /// 0 as recorded ..= 1 the attack is gone and notes swell in, like a pad.
    pub swell: f32,
    /// Hammers, keys, dampers, fingers on strings: 0 none, 0.5 as recorded, 1 close to the microphone.
    pub noise: f32,
    /// Body size: 0.5 as recorded, lower is a bigger and darker instrument, higher a smaller one.
    /// The pitch stays.
    pub size: f32,
}
impl Default for SampledParams {
    fn default() -> Self {
        Self {
            instrument: String::new(),
            softness: 0.0,
            swell: 0.0,
            noise: 0.5,
            size: 0.5,
        }
    }
}

/// What the sample library offers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct InstrumentInfo {
    /// Also the file name: `assets/instruments/<id>.rhpack`.
    pub id: String,
    pub name: String,
    pub category: Category,
    /// What it sounds like and suits, for people and for language models.
    pub blurb: String,
    pub low_key: u8,
    pub high_key: u8,
    pub size_mb: f32,
    /// Who recorded it and under which licence. Shown in the app; some licences require it.
    pub credit: String,
}

/// Electric piano: a struck tine or reed in front of a pickup.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct ElectricParams {
    /// Bell-like attack partial.
    pub bell: f32,
    /// How hard loud notes growl through the pickup.
    pub bark: f32,
    /// Pickup offset: 0 centred (hollow, octave-rich) ..= 1 offset (round, fundamental).
    pub offset: f32,
    /// Hammer softness: 0 hard ..= 1 felt.
    pub felt: f32,
    /// Seconds for A3 to fall 60 dB at Sustain 0.5.
    pub decay_secs: f32,
    /// 0 tine ..= 1 reed.
    pub reed: f32,
}
impl Default for ElectricParams {
    fn default() -> Self {
        Self {
            bell: 0.35,
            bark: 0.35,
            offset: 0.6,
            felt: 0.5,
            decay_secs: 9.0,
            reed: 0.0,
        }
    }
}

/// Acoustic piano built from inharmonic partials with two-stage decay.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct GrandParams {
    /// 0 open grand ..= 1 felt-muted upright.
    pub felt: f32,
    /// Mechanical hammer and key noise.
    pub noise: f32,
    /// Unison string detune.
    pub shimmer: f32,
    /// Stereo spread from low to high keys.
    pub width: f32,
    pub decay_secs: f32,
}
impl Default for GrandParams {
    fn default() -> Self {
        Self {
            felt: 0.5,
            noise: 0.25,
            shimmer: 0.35,
            width: 0.6,
            decay_secs: 12.0,
        }
    }
}

/// Nine-drawbar tonewheel organ.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct OrganParams {
    /// Each 0..=8, in 16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1' order.
    pub drawbars: [u8; 9],
    pub percussion: f32,
    pub click: f32,
    /// Soften the attack into a swell, in milliseconds.
    pub attack_ms: f32,
}
impl Default for OrganParams {
    fn default() -> Self {
        Self {
            drawbars: [8, 0, 8, 4, 0, 0, 0, 0, 0],
            percussion: 0.0,
            click: 0.15,
            attack_ms: 8.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum StringMaterial {
    Nylon,
    Steel,
    BassFlat,
    BassRound,
}

/// Plucked string model.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct PluckedParams {
    pub material: StringMaterial,
    /// 0 at the bridge ..= 1 at the middle of the string.
    pub pick_position: f32,
    /// Wooden body resonance.
    pub body: f32,
    pub decay_secs: f32,
    /// 0 bare finger ..= 1 hard pick.
    pub attack: f32,
}
impl Default for PluckedParams {
    fn default() -> Self {
        Self {
            material: StringMaterial::Nylon,
            pick_position: 0.4,
            body: 0.5,
            decay_secs: 5.0,
            attack: 0.3,
        }
    }
}

/// Two detunable oscillators, sub and noise into a resonant low-pass.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct SynthParams {
    /// 0 sine, 0.33 triangle, 0.66 saw, 1 square; blends between.
    pub shape: f32,
    /// Unison spread across the stereo field.
    pub spread: f32,
    pub sub: f32,
    pub noise: f32,
    /// 0 = 60 Hz ..= 1 = 16 kHz, before key tracking and the Tone macro.
    pub cutoff: f32,
    pub resonance: f32,
    /// How far the filter envelope opens the cutoff.
    pub env_amount: f32,
    pub attack_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub release_ms: f32,
    /// Delayed vibrato depth.
    pub vibrato: f32,
    /// The pitch starts above the note and drops onto it: 0 not at all, 0.5 an octave, 1 two octaves.
    /// With a sine this makes tuned kick basses and log drums.
    pub drop: f32,
    /// How long the drop takes, 5..=400.
    pub drop_ms: f32,
    /// Bell-like overtones from frequency modulation, fading as the note decays. Glassy digital keys.
    pub glass: f32,
    /// Their pitch relative to the note, 0.5..=9. Whole numbers are sweet, others clang.
    pub glass_ratio: f32,
}
impl Default for SynthParams {
    fn default() -> Self {
        Self {
            shape: 0.66,
            spread: 0.3,
            sub: 0.2,
            noise: 0.0,
            cutoff: 0.55,
            resonance: 0.15,
            env_amount: 0.3,
            attack_ms: 10.0,
            decay_ms: 400.0,
            sustain: 0.7,
            release_ms: 300.0,
            vibrato: 0.0,
            drop: 0.0,
            drop_ms: 60.0,
            glass: 0.0,
            glass_ratio: 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Kit {
    Brushes,
    Studio,
    Vinyl,
    Machine,
}

/// Synthesised drums on General MIDI keys (36 kick, 37 rim, 38 snare, 39 clap, 42/44/46 hats,
/// 41/45/48 toms, 49 crash, 51 ride, 54 tambourine, 70 shaker).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct DrumParams {
    pub kit: Kit,
    /// 0.5 is neutral.
    pub tune: f32,
    pub damp: f32,
}
impl Default for DrumParams {
    fn default() -> Self {
        Self {
            kit: Kit::Studio,
            tune: 0.5,
            damp: 0.4,
        }
    }
}
