/** What can stand in each place of the pedalboard, in plain words. */
import type { AmpKind, AmpMod, CompKind, EchoKind, SpaceKind, CabKind, MicKind, Patch, PickupKind } from '../../core/model';

export interface Kind<T> {
  value: T;
  name: string;
  /** One line that says what it does to the sound. */
  about: string;
  /** The heading it stands under with its neighbours, where a list is too long to be read from end to end. */
  group?: string;
}

export const DIRTS: readonly Kind<Patch['dirt']['kind']>[] = [
  { value: 'none', name: 'No dirt', about: 'The sound goes into the amp as it is.' },
  { value: 'overdrive', name: 'Overdrive', about: 'Warm. Cleans up when you pick softly.' },
  { value: 'distortion', name: 'Distortion', about: 'Tight and even, for riffs and long lead notes.' },
  { value: 'fuzz', name: 'Fuzz', about: 'Thick, woolly and wild.' },
  { value: 'boost', name: 'Boost', about: 'Nudge the front of the amp with a bright, clean lift.' },
  { value: 'transparent', name: 'Clear drive', about: 'Blend clean strings with a focused midrange push.' },
  { value: 'rodent', name: 'Ratchet', about: 'Hard clipping with a reverse tone control. Turn up to darken.' },
  { value: 'octaveFuzz', name: 'Octave fuzz', about: 'Fuzz with an octave above each note.' },
];

/** Choose how the head is driven without changing its cabinet. */
export const AMP_MODS: readonly Kind<AmpMod>[] = [
  { value: 'stock', name: 'Stock', about: 'Use the original head circuit.' },
  { value: 'preampBoost', name: 'Boost', about: 'Push the input for extra bite.' },
  { value: 'hotRod', name: 'Hot rod', about: 'Cascade the gain stages for a thicker sustain.' },
];

/** Choose the response of the leveller to each attack. */
export const COMPS: readonly Kind<CompKind>[] = [
  { value: 'optical', name: 'Optical', about: 'Let the attack through and ride the tail slowly.' },
  { value: 'fet', name: 'FET', about: 'Catch sharp peaks and add a trace of grit.' },
  { value: 'stomp', name: 'Stomp', about: 'Even the pick attack and draw out the sustain.' },
];

/** Choose the colour and direction of the repeats. */
export const ECHOES: readonly Kind<EchoKind>[] = [
  { value: 'tape', name: 'Tape', about: 'Warm repeats bounce across the stereo field.' },
  { value: 'analog', name: 'Analogue', about: 'Dark repeats with a drifting clock.' },
  { value: 'digital', name: 'Digital', about: 'Clear repeats locked to the beat.' },
  { value: 'reverse', name: 'Reverse', about: 'Overlapping backwards swells.' },
];

/** Choose the tank behind the room reflections. */
export const SPACES: readonly Kind<SpaceKind>[] = [
  { value: 'studio', name: 'Studio', about: 'Wooden reflections with a chamber behind them.' },
  { value: 'spring', name: 'Spring', about: 'Metallic ripples on the attack.' },
  { value: 'plate', name: 'Plate', about: 'A bright, dense studio tail.' },
  { value: 'hall', name: 'Hall', about: 'A long, slowly moving concert space.' },
  { value: 'shimmer', name: 'Shimmer', about: 'An octave rises through the reverb.' },
];

/** All nineteen amplifier heads from clean to heavy, with trademark-safe player labels. The desktop app has the same list. */
export const AMPS: readonly Kind<AmpKind>[] = [
  { value: 'none', name: 'No amp', about: 'Straight into the desk.' },
  { group: 'Clean', value: 'suitcase', name: 'Suitcase', about: 'Round and warm, made for electric pianos.' },
  { group: 'Clean', value: 'clean', name: 'Clean', about: 'Big and glassy. Stays clean for long.' },
  { group: 'Clean', value: 'jazzSolid', name: 'Glass avenue', about: 'High-headroom transistor combo, clean and bright.' },
  { group: 'Clean', value: 'acoustic', name: 'Cedar air', about: 'Wide, clean acoustic amp that keeps the wood.' },
  { group: 'Clean', value: 'bass', name: 'Bass', about: 'Deep, with no top.' },
  { group: 'On the edge', value: 'tweed', name: 'Tweed', about: 'Small and warm. Breaks up early.' },
  { group: 'On the edge', value: 'chime', name: 'Chime', about: 'Bright, and jangles when pushed.' },
  { group: 'On the edge', value: 'smallStudio', name: 'Five watt room', about: 'Small single-ended combo that blooms early.' },
  { group: 'On the edge', value: 'plexi', name: 'Amber hall', about: 'Clean preamp, breaking up wide in the power stage.' },
  { group: 'On the edge', value: 'boutique', name: 'Silk current', about: 'Smooth overdrive with a vocal mid lift.' },
  { group: 'Heavy', value: 'stack', name: 'Stack', about: 'Loud with thick mids, for classic rock.' },
  { group: 'Heavy', value: 'modern', name: 'Modern', about: 'Lots of gain and tight lows, for heavy riffs.' },
  { group: 'Heavy', value: 'california', name: 'Coastline lead', about: 'Tight lows and singing, compressed lead mids.' },
  { group: 'Heavy', value: 'britishHigh', name: 'Night wire', about: 'Hot, biting high gain with a cold extra stage.' },
  { group: 'Heavy', value: 'rectifier', name: 'Fault line', about: 'Heavy low end, scooped mids and a slow sag.' },
  { group: 'Heavy', value: 'stoner', name: 'Low sun', about: 'Thick, dark wall of lows for slow riffs.' },
  { group: 'Not an amp', value: 'tape', name: 'Tape', about: 'A worn tape machine. Soft, with a gentle wobble.' },
  { group: 'Not an amp', value: 'radio', name: 'Radio', about: 'A pocket radio. Thin and boxy.' },
];

/** All sixteen loudspeaker cabinet choices in canonical contract order. */
export const CABS: readonly Kind<CabKind>[] = [
  { value: 'matched', name: 'Matched cab', about: 'Uses the cabinet that belongs to this amp.' },
  { value: 'direct', name: 'Direct', about: 'No cabinet and no mic, straight to the desk.' },
  { value: 'combo1x8', name: '1x8 small combo', about: 'Tiny open box with barky upper mids.' },
  { value: 'combo1x12Tweed', name: '1x12 open tweed', about: 'Warm open combo with a loose, woody low end.' },
  { value: 'combo1x12American', name: '1x12 tight combo', about: 'Focused open combo with clear upper mids.' },
  { value: 'combo2x12Open', name: '2x12 open combo', about: 'Wide, airy open combo with scooped mids.' },
  { value: 'combo2x12Alnico', name: '2x12 chime combo', about: 'Bright open pair with sweet, ringing highs.' },
  { value: 'cab2x12Closed', name: '2x12 closed', about: 'Punchy closed pair with firm, even lows.' },
  { value: 'cab4x12Green', name: '4x12 warm stack', about: 'Four warm speakers with woody classic-rock mids.' },
  { value: 'cab4x12Vintage', name: '4x12 bright stack', about: 'Four tight speakers with cutting upper mids.' },
  { value: 'cab4x12Scooped', name: '4x12 heavy stack', about: 'Huge low end and deep scoop for heavy riffs.' },
  { value: 'cab1x15Warm', name: '1x15 warm', about: 'One big, round speaker with soft highs.' },
  { value: 'cab4x10Bass', name: '4x10 bass', about: 'Punchy four-speaker bass box with no fizz.' },
  { value: 'cab8x10Fridge', name: '8x10 tall bass', about: 'Tall closed bass wall, tight and authoritative.' },
  { value: 'suitcase4x12', name: 'Stage piano cab', about: 'Four warm speakers built for electric piano.' },
  { value: 'pocketRadio', name: 'Pocket speaker', about: 'Tiny plastic speaker, thin and boxy.' },
];

/** All six microphone choices in canonical contract order. */
export const MICS: readonly Kind<MicKind>[] = [
  { value: 'dynamic57', name: 'Close dynamic', about: 'Right on the cone. Direct, clear and focused.' },
  { value: 'dynamicOffAxis', name: 'Angled dynamic', about: 'Turned aside to soften the top and widen slightly.' },
  { value: 'ribbon121', name: 'Soft ribbon', about: 'Dark, thick and smooth with rich low mids.' },
  { value: 'condenser87', name: 'Studio condenser', about: 'Open and airy, pulled back a step.' },
  { value: 'blend57121', name: 'Dynamic and ribbon', about: 'Close punch mixed with soft ribbon weight.' },
  { value: 'roomMic', name: 'Across the room', about: 'Distant and wide, picking up the room around it.' },
];

/** All nine plucked-string pickup modes in canonical contract order. */
export const PICKUPS: readonly Kind<PickupKind>[] = [
  { value: 'auto', name: 'Auto', about: 'Follows the string material as before.' },
  { value: 'singleCoilNeck', name: 'Neck single', about: 'Round and glassy near the neck.' },
  { value: 'singleCoilBridge', name: 'Bridge single', about: 'Crisp and biting near the bridge.' },
  { value: 'singleCoilQuack', name: 'Two singles', about: 'Hollow, bright notch between two coils.' },
  { value: 'p90', name: 'Fat single', about: 'Growly, punchy midrange.' },
  { value: 'humbuckerNeck', name: 'Neck double', about: 'Warm, thick and smooth.' },
  { value: 'humbuckerBridge', name: 'Bridge double', about: 'Strong mids built to push an amp.' },
  { value: 'active', name: 'Active', about: 'Tight, even and loud for heavy playing.' },
  { value: 'piezo', name: 'Piezo', about: 'Bright under-saddle acoustic attack.' },
];

export const MOTIONS: readonly Kind<Patch['motion']>[] = [
  { value: 'none', name: 'No motion', about: 'The sound stands still.' },
  { value: 'tremolo', name: 'Tremolo', about: 'The volume pulses.' },
  { value: 'autoPan', name: 'Auto-pan', about: 'Swings from side to side.' },
  { value: 'chorus', name: 'Chorus', about: 'Wide and shimmering, like several at once.' },
  { value: 'rotary', name: 'Rotary', about: 'Speakers that turn: slow below half, fast above.' },
  { value: 'phaser', name: 'Phaser', about: 'A slow, watery swirl.' },
  { value: 'flanger', name: 'Flanger', about: 'Sweeps like a jet passing over.' },
  { value: 'wah', name: 'Wah', about: 'Opens like a vowel with every pluck. Funky.' },
  { value: 'vibrato', name: 'Vibrato', about: 'Bend the pitch gently without adding a dry copy.' },
  { value: 'microPitch', name: 'Detune', about: 'Double the part with opposite fine pitch shifts.' },
];

export const kindOf = <T>(kinds: readonly Kind<T>[], value: T): Kind<T> => kinds.find((kind) => kind.value === value) ?? kinds[0]!;
