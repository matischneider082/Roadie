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
    /// The pedalboard after the layers. Pre-echo moves echo and room between dirt and the head.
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
    Boost,
    Transparent,
    Rodent,
    OctaveFuzz,
}

/// Circuit options for modelled heads. Desk and tape ignore this setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum AmpMod {
    #[default]
    Stock,
    PreampBoost,
    HotRod,
}

/// Detector and release character of the leveler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum CompKind {
    #[default]
    Optical,
    Fet,
    Stomp,
}

/// The repeat path behind the Echo macro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum EchoKind {
    #[default]
    Tape,
    Analog,
    Digital,
    Reverse,
}

/// Acoustic character of the local Room control and Space tail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum SpaceKind {
    #[default]
    Studio,
    Spring,
    Plate,
    Hall,
    Shimmer,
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
    // Preserve the original signal path when a project predates these controls.
    #[serde(default)]
    pub amp_mod: AmpMod,
    #[serde(default)]
    pub comp: CompKind,
    #[serde(default)]
    pub echo_kind: EchoKind,
    #[serde(default)]
    pub space_kind: SpaceKind,
    /// Stereo input threshold, 0 off to 1 for hard picking only.
    #[serde(default)]
    pub gate: f32,
    /// Move delay and room before the head so their tails drive the amp.
    #[serde(default)]
    pub pre_echo: bool,
    // In Shape, choose the recorded signal path without changing the head.
    /// The loudspeaker the amplifier plays into. `Matched` follows the head; `Direct` skips speaker and mic.
    #[serde(default)]
    pub cab: CabKind,
    /// The microphone in front of that loudspeaker. Kept, but unheard, while the cabinet is `Direct`.
    #[serde(default)]
    pub mic: MicKind,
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
    // Keep new controls neutral so loading an old patch preserves its sound.
    fn default() -> Self {
        Self {
            amp: AmpKind::None,
            amp_mod: AmpMod::Stock,
            comp: CompKind::Optical,
            echo_kind: EchoKind::Tape,
            space_kind: SpaceKind::Studio,
            gate: 0.0,
            pre_echo: false,
            cab: CabKind::Matched,
            mic: MicKind::Dynamic57,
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

/// Amplifier head. The Drive macro sets how hard it is pushed; `Shape::cab` picks its loudspeaker.
// Keep old discriminants first so every existing serialized amp retains its meaning.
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
    /// Five watt room: one single-ended valve in a little combo, blooming early.
    SmallStudio,
    /// Amber hall: big early British head, clean preamp, breaking up in its power stage.
    Plexi,
    /// Silk current: smooth hand-wired overdrive with a soft, vocal mid lift.
    Boutique,
    /// Glass avenue: high-headroom transistor combo, clean and sparkling.
    JazzSolid,
    /// Coastline lead: cascaded Californian lead channel, singing and compressed.
    California,
    /// Night wire: hot British high-gain with a cold-biased extra stage.
    BritishHigh,
    /// Fault line: saggy modern high-gain, huge lows and a slow recovery.
    Rectifier,
    /// Low sun: thick, dark doom head with a fixed tone stack.
    Stoner,
    /// Cedar air: clean, wide acoustic amplifier for piezo and body sounds.
    Acoustic,
}

/// Loudspeaker cabinet after the amplifier head.
// Preserve the user's selection so changing the head can resolve Matched again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum CabKind {
    /// Whatever loudspeaker this head usually plays into.
    #[default]
    Matched,
    /// No loudspeaker and no microphone: straight into the desk.
    Direct,
    /// One small 8-inch speaker in an open-backed practice combo.
    Combo1x8,
    /// One 12-inch speaker in a finger-jointed tweed combo.
    Combo1x12Tweed,
    /// One 12-inch speaker in a tight American lead combo.
    Combo1x12American,
    /// Two 12-inch speakers in a big open-backed clean combo.
    Combo2x12Open,
    /// Two chiming alnico 12-inch speakers, open back.
    Combo2x12Alnico,
    /// Two 12-inch speakers in a closed box: focused, firm lows.
    Cab2x12Closed,
    /// Four 12-inch greenback-style speakers: warm, woody mids.
    Cab4x12Green,
    /// Four 12-inch vintage-style speakers: bright upper mids, tight low end.
    Cab4x12Vintage,
    /// Four 12-inch speakers voiced scooped for modern metal.
    Cab4x12Scooped,
    /// One 15-inch speaker: round, warm and slow.
    Cab1x15Warm,
    /// Four 10-inch bass speakers: punchy, no top.
    Cab4x10Bass,
    /// Eight 10-inch bass speakers in a tall closed box.
    Cab8x10Fridge,
    /// The four-speaker cabinet under a stage electric piano.
    Suitcase4x12,
    /// The tiny speaker of a pocket radio.
    PocketRadio,
}

/// Microphone in front of the loudspeaker.
// Keep the close reference mic when loading older projects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum MicKind {
    /// Close dynamic, straight at the cone: the reference sound.
    #[default]
    Dynamic57,
    /// Angled dynamic: softer top, slightly wider.
    DynamicOffAxis,
    /// Soft ribbon: dark, thick and smooth.
    Ribbon121,
    /// Studio condenser a little further back: open and airy.
    Condenser87,
    /// Close dynamic and soft ribbon mixed together.
    Blend57121,
    /// A microphone across the room: distant and wide.
    RoomMic,
}

/// How a plucked string is heard: by which pickup, or the voice's own choice.
// Let older voices retain their material-specific pickup and excitation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum PickupKind {
    /// The string material's own pickup, as before.
    #[default]
    Auto,
    /// Single coil near the neck: round and glassy.
    SingleCoilNeck,
    /// Single coil at the bridge: thin and biting.
    SingleCoilBridge,
    /// Two single coils together, out of phase: hollow and quacky.
    SingleCoilQuack,
    /// Fat single coil: growly mids.
    P90,
    /// Humbucker near the neck: warm and thick.
    HumbuckerNeck,
    /// Humbucker at the bridge: strong mids for rock.
    HumbuckerBridge,
    /// Active pickup: tight, even and loud.
    Active,
    /// Piezo under the saddle: bright, acoustic attack.
    Piezo,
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
    Vibrato,
    MicroPitch,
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
    // In PluckedParams, choose string sensing and bridge damping per layer.
    /// Which pickup senses the string.
    #[serde(default)]
    pub pickup: PickupKind,
    /// 0 open ..= 1 fully muted by the palm at the bridge.
    #[serde(default)]
    pub palm_mute: f32,
}
impl Default for PluckedParams {
    fn default() -> Self {
        Self {
            material: StringMaterial::Nylon,
            pick_position: 0.4,
            body: 0.5,
            decay_secs: 5.0,
            attack: 0.3,
            pickup: PickupKind::Auto,
            palm_mute: 0.0,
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

#[cfg(test)]
mod tests {
    use super::*;

    // Verify all Section 1 enum wire spellings, default serialization, and rejection of invalid values.
    #[test]
    fn shared_contract_enums_and_defaults_round_trip() {
        let amps = [
            (AmpKind::None, "none"),
            (AmpKind::Suitcase, "suitcase"),
            (AmpKind::Tweed, "tweed"),
            (AmpKind::Clean, "clean"),
            (AmpKind::Chime, "chime"),
            (AmpKind::Stack, "stack"),
            (AmpKind::Modern, "modern"),
            (AmpKind::Bass, "bass"),
            (AmpKind::Tape, "tape"),
            (AmpKind::Radio, "radio"),
            (AmpKind::SmallStudio, "smallStudio"),
            (AmpKind::Plexi, "plexi"),
            (AmpKind::Boutique, "boutique"),
            (AmpKind::JazzSolid, "jazzSolid"),
            (AmpKind::California, "california"),
            (AmpKind::BritishHigh, "britishHigh"),
            (AmpKind::Rectifier, "rectifier"),
            (AmpKind::Stoner, "stoner"),
            (AmpKind::Acoustic, "acoustic"),
        ];
        assert_eq!(amps.len(), 19);
        for (value, wire) in amps {
            let encoded = serde_json::to_string(&value).unwrap();
            assert_eq!(encoded, format!("\"{wire}\""));
            assert_eq!(serde_json::from_str::<AmpKind>(&encoded).unwrap(), value);
        }

        let cabs = [
            (CabKind::Matched, "matched"),
            (CabKind::Direct, "direct"),
            (CabKind::Combo1x8, "combo1x8"),
            (CabKind::Combo1x12Tweed, "combo1x12Tweed"),
            (CabKind::Combo1x12American, "combo1x12American"),
            (CabKind::Combo2x12Open, "combo2x12Open"),
            (CabKind::Combo2x12Alnico, "combo2x12Alnico"),
            (CabKind::Cab2x12Closed, "cab2x12Closed"),
            (CabKind::Cab4x12Green, "cab4x12Green"),
            (CabKind::Cab4x12Vintage, "cab4x12Vintage"),
            (CabKind::Cab4x12Scooped, "cab4x12Scooped"),
            (CabKind::Cab1x15Warm, "cab1x15Warm"),
            (CabKind::Cab4x10Bass, "cab4x10Bass"),
            (CabKind::Cab8x10Fridge, "cab8x10Fridge"),
            (CabKind::Suitcase4x12, "suitcase4x12"),
            (CabKind::PocketRadio, "pocketRadio"),
        ];
        assert_eq!(cabs.len(), 16);
        for (value, wire) in cabs {
            let encoded = serde_json::to_string(&value).unwrap();
            assert_eq!(encoded, format!("\"{wire}\""));
            assert_eq!(serde_json::from_str::<CabKind>(&encoded).unwrap(), value);
        }

        let mics = [
            (MicKind::Dynamic57, "dynamic57"),
            (MicKind::DynamicOffAxis, "dynamicOffAxis"),
            (MicKind::Ribbon121, "ribbon121"),
            (MicKind::Condenser87, "condenser87"),
            (MicKind::Blend57121, "blend57121"),
            (MicKind::RoomMic, "roomMic"),
        ];
        assert_eq!(mics.len(), 6);
        for (value, wire) in mics {
            let encoded = serde_json::to_string(&value).unwrap();
            assert_eq!(encoded, format!("\"{wire}\""));
            assert_eq!(serde_json::from_str::<MicKind>(&encoded).unwrap(), value);
        }

        let pickups = [
            (PickupKind::Auto, "auto"),
            (PickupKind::SingleCoilNeck, "singleCoilNeck"),
            (PickupKind::SingleCoilBridge, "singleCoilBridge"),
            (PickupKind::SingleCoilQuack, "singleCoilQuack"),
            (PickupKind::P90, "p90"),
            (PickupKind::HumbuckerNeck, "humbuckerNeck"),
            (PickupKind::HumbuckerBridge, "humbuckerBridge"),
            (PickupKind::Active, "active"),
            (PickupKind::Piezo, "piezo"),
        ];
        assert_eq!(pickups.len(), 9);
        for (value, wire) in pickups {
            let encoded = serde_json::to_string(&value).unwrap();
            assert_eq!(encoded, format!("\"{wire}\""));
            assert_eq!(serde_json::from_str::<PickupKind>(&encoded).unwrap(), value);
        }

        // Reject unknown strings and explicit nulls for all four enums.
        for bad in ["\"unknown\"", "null"] {
            assert!(serde_json::from_str::<AmpKind>(bad).is_err());
            assert!(serde_json::from_str::<CabKind>(bad).is_err());
            assert!(serde_json::from_str::<MicKind>(bad).is_err());
            assert!(serde_json::from_str::<PickupKind>(bad).is_err());
        }

        // Legacy JSON missing cab/mic and pickup/palmMute must match explicit defaults.
        let legacy_shape: Shape = serde_json::from_str(
            r#"{"amp":"stack","low":0.0,"mid":0.0,"midHz":900.0,"high":0.0,"squash":0.0,"room":0.0,"width":0.5}"#,
        )
        .unwrap();
        assert_eq!(
            legacy_shape,
            Shape {
                amp: AmpKind::Stack,
                cab: CabKind::Matched,
                mic: MicKind::Dynamic57,
                ..Shape::default()
            }
        );
        let shape_json = serde_json::to_string(&Shape::default()).unwrap();
        assert!(shape_json.contains(r#""cab":"matched","mic":"dynamic57""#));

        let legacy_plucked: VoiceParams = serde_json::from_str(
            r#"{"type":"plucked","material":"steel","pickPosition":0.2,"body":0.0,"decaySecs":7.0,"attack":0.6}"#,
        )
        .unwrap();
        assert_eq!(
            legacy_plucked,
            VoiceParams::Plucked(PluckedParams {
                material: StringMaterial::Steel,
                pick_position: 0.2,
                body: 0.0,
                decay_secs: 7.0,
                attack: 0.6,
                pickup: PickupKind::Auto,
                palm_mute: 0.0,
            })
        );
        let plucked_json = serde_json::to_string(&PluckedParams::default()).unwrap();
        assert!(plucked_json.contains(r#""pickup":"auto","palmMute":0.0"#));
    }
}
