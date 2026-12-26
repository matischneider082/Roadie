import type { AmpKind, EngineCmd, Patch, PluckedParams, StringMaterial } from '../../core/model';
import { Core } from '../../core/wasm';

export type Archetype =
  | 'singleCut'
  | 'doubleCut'
  | 'slabSingleCut'
  | 'semiHollow'
  | 'junior'
  | 'superCut'
  | 'archtop'
  | 'dreadnought'
  | 'classical'
  | 'studioBass';
export type RGB = readonly [number, number, number];
export type Grain = 'flame' | 'spruce' | 'mahogany' | 'ash' | 'metallic' | 'solid';

export interface Finish {
  name: string;
  body: RGB;
  edge: RGB;
  neck: RGB;
  fretboard: RGB;
  pickguard: RGB;
  hardware: RGB;
  metalness: number;
  roughness: number;
  clearcoat: number;
  grain: Grain;
}

export type Pickup =
  'humbuckerBridge' | 'singleCoilQuack' | 'singleCoilBridge' | 'humbuckerNeck' | 'p90' | 'active' | 'auto' | 'piezo';

// Keep the extended voice structurally assignable to the original generated model.
export type GuitarVoice = PluckedParams & { pickup: Pickup; palmMute: number };

// Older cores reject unknown amp enum variants even when they ignore new object fields.
const legacy = {
  plexi: 'stack',
  clean: 'clean',
  tweed: 'tweed',
  boutique: 'chime',
  smallStudio: 'tweed',
  rectifier: 'modern',
  jazzSolid: 'clean',
  acoustic: 'none',
  bass: 'bass',
} as const satisfies Record<string, AmpKind>;

export interface Rig {
  amp: keyof typeof legacy;
  cab:
    | 'cab4x12Green'
    | 'combo2x12Open'
    | 'combo1x12Tweed'
    | 'cab2x12Closed'
    | 'combo1x8'
    | 'cab4x12Vintage'
    | 'direct'
    | 'cab4x10Bass';
  mic: 'blend57121' | 'dynamic57' | 'condenser87' | 'ribbon121';
}

export interface Guitar {
  id: Archetype;
  name: string;
  family: string;
  priceLabel: string;
  finishes: readonly [Finish, Finish, ...Finish[]];
  stats: { Output: number; Sustain: number; Brightness: number; Attack: number; Warmth: number };
  specs: { 'Body / top': string; 'Neck & board': string; Pickups: string; 'Scale length': string; 'Best for': string };
  voice: GuitarVoice;
  rig: Rig;
}

// Reuse real material combinations so the swatches, fallback and shader agree.
const cream: RGB = [0.94, 0.87, 0.71],
  ink: RGB = [0.065, 0.059, 0.052],
  nickel: RGB = [0.79, 0.8, 0.78];
const gold: RGB = [0.92, 0.73, 0.39],
  maple: RGB = [0.85, 0.62, 0.34],
  rose: RGB = [0.28, 0.15, 0.095];
const mahogany: RGB = [0.47, 0.22, 0.12],
  ebony: RGB = [0.13, 0.105, 0.089];

// Specify sRGB reflectances here and linearise only at the lighting boundary.
function finish(name: string, body: RGB, edge: RGB, grain: Grain, options: Partial<Finish> = {}): Finish {
  return {
    name,
    body,
    edge,
    grain,
    neck: mahogany,
    fretboard: rose,
    pickguard: cream,
    hardware: nickel,
    metalness: grain === 'metallic' ? 0.48 : 0.035,
    roughness: 0.32,
    clearcoat: 0.84,
    ...options,
  };
}

// Map the physical pick controls independently from the illustrative comparison bars.
function voice(
  pickup: Pickup,
  pickPosition: number,
  body: number,
  decaySecs: number,
  attack: number,
  material: StringMaterial = 'steel',
  palmMute = 0,
): GuitarVoice {
  return { pickup, pickPosition, body, decaySecs, attack, material, palmMute };
}

// Each instrument keeps the same woods and construction when the player changes finish.
export const GUITARS: readonly Guitar[] = [
  {
    id: 'singleCut',
    name: "'59 Flame Sunburst Single-Cut",
    family: '1959 · Carved-top electric',
    priceLabel: 'Est. $2,450',
    finishes: [
      finish('Honey burst', [1, 0.66, 0.19], [0.34, 0.085, 0.035], 'flame'),
      finish('Antique ebony', [0.16, 0.145, 0.125], ink, 'solid', { pickguard: ink, hardware: gold }),
      finish('Gold mist', [0.82, 0.63, 0.32], [0.57, 0.38, 0.16], 'metallic'),
    ],
    stats: { Output: 84, Sustain: 93, Brightness: 56, Attack: 72, Warmth: 89 },
    specs: {
      'Body / top': 'Mahogany / flame maple',
      'Neck & board': 'Mahogany / rosewood',
      Pickups: 'Twin humbuckers',
      'Scale length': '24.75 in',
      'Best for': 'Blues leads and classic rock',
    },
    voice: voice('humbuckerBridge', 0.22, 0.42, 5.8, 0.76),
    rig: { amp: 'plexi', cab: 'cab4x12Green', mic: 'blend57121' },
  },
  {
    id: 'doubleCut',
    name: "'62 Surf Double-Cut",
    family: '1962 · Contoured electric',
    priceLabel: 'Est. $1,780',
    finishes: [
      finish('Surf mist', [0.38, 0.85, 0.77], [0.22, 0.67, 0.63], 'metallic', { neck: maple }),
      finish('Three-tone burst', [0.93, 0.59, 0.22], ink, 'ash', { neck: maple }),
      finish('Porcelain', [0.94, 0.91, 0.83], [0.78, 0.72, 0.64], 'solid', { neck: maple, pickguard: ink }),
    ],
    stats: { Output: 61, Sustain: 67, Brightness: 92, Attack: 83, Warmth: 52 },
    specs: {
      'Body / top': 'Solid alder',
      'Neck & board': 'Maple / rosewood',
      Pickups: 'Three single coils',
      'Scale length': '25.5 in',
      'Best for': 'Surf and clean funk rhythms',
    },
    voice: voice('singleCoilQuack', 0.32, 0.22, 3.7, 0.81),
    rig: { amp: 'clean', cab: 'combo2x12Open', mic: 'dynamic57' },
  },
  {
    id: 'slabSingleCut',
    name: "'52 Butterscotch Slab Single-Cut",
    family: '1952 · Slab-body electric',
    priceLabel: 'Est. $1,620',
    finishes: [
      finish('Butterscotch blonde', [0.98, 0.76, 0.33], [0.83, 0.54, 0.18], 'ash', {
        neck: maple,
        fretboard: maple,
        pickguard: ink,
      }),
      finish('Lake blue', [0.2, 0.49, 0.68], [0.08, 0.27, 0.43], 'metallic', { neck: maple, fretboard: maple }),
    ],
    stats: { Output: 68, Sustain: 72, Brightness: 96, Attack: 94, Warmth: 45 },
    specs: {
      'Body / top': 'Solid ash',
      'Neck & board': 'One-piece maple',
      Pickups: 'Twin single coils',
      'Scale length': '25.5 in',
      'Best for': 'Country picking and twang',
    },
    voice: voice('singleCoilBridge', 0.13, 0.27, 3.9, 0.94),
    rig: { amp: 'tweed', cab: 'combo1x12Tweed', mic: 'dynamic57' },
  },
  {
    id: 'semiHollow',
    name: "'64 Thinline Semi-Hollow",
    family: '1964 · Centre-block electric',
    priceLabel: 'Est. $2,850',
    finishes: [
      finish('Walnut gloss', [0.69, 0.31, 0.14], [0.32, 0.12, 0.06], 'flame', { pickguard: ink }),
      finish('Amber blonde', [0.98, 0.77, 0.45], [0.63, 0.37, 0.15], 'flame', { pickguard: ink, hardware: gold }),
    ],
    stats: { Output: 74, Sustain: 82, Brightness: 63, Attack: 62, Warmth: 91 },
    specs: {
      'Body / top': 'Maple / maple laminate',
      'Neck & board': 'Mahogany / rosewood',
      Pickups: 'Twin humbuckers',
      'Scale length': '24.75 in',
      'Best for': 'Soul chords and blues',
    },
    voice: voice('humbuckerNeck', 0.47, 0.63, 4.9, 0.55),
    rig: { amp: 'boutique', cab: 'cab2x12Closed', mic: 'condenser87' },
  },
  {
    id: 'junior',
    name: "'61 Junior Soapbar",
    family: '1961 · Single-pickup electric',
    priceLabel: 'Est. $1,250',
    finishes: [
      finish('Satin nitro', [0.67, 0.35, 0.17], [0.43, 0.18, 0.08], 'mahogany', {
        roughness: 0.54,
        clearcoat: 0.26,
        pickguard: ink,
      }),
      finish('TV blonde', [0.96, 0.83, 0.5], [0.77, 0.58, 0.28], 'mahogany', { pickguard: ink }),
    ],
    stats: { Output: 78, Sustain: 74, Brightness: 75, Attack: 88, Warmth: 66 },
    specs: {
      'Body / top': 'Solid mahogany',
      'Neck & board': 'Mahogany / rosewood',
      Pickups: 'One soapbar single coil',
      'Scale length': '24.75 in',
      'Best for': 'Raw rhythm and garage rock',
    },
    voice: voice('p90', 0.19, 0.35, 4.1, 0.88),
    rig: { amp: 'smallStudio', cab: 'combo1x8', mic: 'ribbon121' },
  },
  {
    id: 'superCut',
    name: 'Modern 24-Fret Super-Cut',
    family: 'Modern · Extended-range neck',
    priceLabel: 'Est. $2,180',
    finishes: [
      finish('Midnight violet', [0.46, 0.33, 0.75], [0.09, 0.06, 0.2], 'flame', {
        neck: maple,
        fretboard: ebony,
        hardware: [0.29, 0.3, 0.33],
      }),
      finish('Graphite satin', [0.28, 0.3, 0.32], ink, 'metallic', {
        neck: maple,
        fretboard: ebony,
        roughness: 0.49,
        clearcoat: 0.21,
      }),
    ],
    stats: { Output: 98, Sustain: 96, Brightness: 81, Attack: 97, Warmth: 42 },
    specs: {
      'Body / top': 'Basswood / maple',
      'Neck & board': 'Maple / ebony',
      Pickups: 'Two active humbuckers',
      'Scale length': '25.5 in',
      'Best for': 'Tight riffs and fast leads',
    },
    voice: voice('active', 0.12, 0.17, 6.2, 0.98, 'steel', 0.12),
    rig: { amp: 'rectifier', cab: 'cab4x12Vintage', mic: 'dynamic57' },
  },
  {
    id: 'archtop',
    name: "'56 Jazz Archtop Hollowbody",
    family: '1956 · Hollow electric',
    priceLabel: 'Est. $3,200',
    finishes: [
      finish('Tobacco burst', [0.89, 0.53, 0.17], [0.14, 0.065, 0.034], 'spruce', {
        hardware: gold,
        fretboard: ebony,
        pickguard: ink,
      }),
      finish('Vintage parchment', [0.92, 0.81, 0.62], [0.74, 0.57, 0.36], 'spruce', {
        hardware: gold,
        fretboard: ebony,
        pickguard: ink,
      }),
    ],
    stats: { Output: 64, Sustain: 70, Brightness: 38, Attack: 48, Warmth: 98 },
    specs: {
      'Body / top': 'Maple / carved spruce',
      'Neck & board': 'Mahogany / ebony',
      Pickups: 'Neck humbucker',
      'Scale length': '25 in',
      'Best for': 'Jazz chords and octave lines',
    },
    voice: voice('humbuckerNeck', 0.64, 0.82, 4.2, 0.36),
    rig: { amp: 'jazzSolid', cab: 'combo2x12Open', mic: 'ribbon121' },
  },
  {
    id: 'dreadnought',
    name: 'Dreadnought Studio Steel',
    family: 'Traditional · Steel-string acoustic',
    priceLabel: 'Est. $1,980',
    finishes: [
      finish('Natural spruce', [0.96, 0.78, 0.48], [0.83, 0.6, 0.33], 'spruce', {
        pickguard: [0.25, 0.11, 0.06],
        fretboard: ebony,
      }),
      finish('Autumn burst', [0.99, 0.72, 0.29], [0.21, 0.09, 0.05], 'spruce', { pickguard: ink, fretboard: ebony }),
    ],
    stats: { Output: 70, Sustain: 77, Brightness: 86, Attack: 79, Warmth: 76 },
    specs: {
      'Body / top': 'Rosewood / solid spruce',
      'Neck & board': 'Mahogany / ebony',
      Pickups: 'None · studio mic',
      'Scale length': '25.4 in',
      'Best for': 'Open chords and folk',
    },
    voice: voice('auto', 0.36, 0.95, 4.7, 0.78),
    rig: { amp: 'acoustic', cab: 'direct', mic: 'condenser87' },
  },
  {
    id: 'classical',
    name: 'Concert Classical Nylon',
    family: 'Traditional · Nylon-string acoustic',
    priceLabel: 'Est. $1,450',
    finishes: [
      finish('Cedar satin', [0.88, 0.57, 0.28], [0.68, 0.36, 0.16], 'mahogany', {
        clearcoat: 0.3,
        roughness: 0.49,
        hardware: gold,
        fretboard: ebony,
      }),
      finish('Golden cedar', [0.98, 0.72, 0.36], [0.85, 0.53, 0.24], 'spruce', { fretboard: ebony, hardware: gold }),
    ],
    stats: { Output: 48, Sustain: 56, Brightness: 44, Attack: 36, Warmth: 96 },
    specs: {
      'Body / top': 'Rosewood / cedar',
      'Neck & board': 'Mahogany / ebony',
      Pickups: 'Under-saddle piezo',
      'Scale length': '650 mm',
      'Best for': 'Classical and fingerstyle',
    },
    voice: voice('piezo', 0.58, 0.97, 3.4, 0.23, 'nylon'),
    rig: { amp: 'acoustic', cab: 'direct', mic: 'condenser87' },
  },
  {
    id: 'studioBass',
    name: "'66 Studio 4-String Bass",
    family: '1966 · Long-scale electric bass',
    priceLabel: 'Est. $1,890',
    finishes: [
      finish('Smoked sunburst', [0.89, 0.55, 0.18], ink, 'ash', { neck: maple }),
      finish('Ocean metallic', [0.19, 0.49, 0.51], [0.09, 0.24, 0.27], 'metallic', { neck: maple }),
    ],
    stats: { Output: 82, Sustain: 88, Brightness: 32, Attack: 57, Warmth: 94 },
    specs: {
      'Body / top': 'Solid alder',
      'Neck & board': 'Maple / rosewood',
      Pickups: 'Split single coil',
      'Scale length': '34 in',
      'Best for': 'Deep soul and steady grooves',
    },
    voice: voice('auto', 0.43, 0.37, 5.6, 0.46, 'bassFlat'),
    rig: { amp: 'bass', cab: 'cab4x10Bass', mic: 'dynamic57' },
  },
];

// Change only the first instrument, preserving the second layer, mix, pedal settings and preset identity.
export function guitarPatch(patch: Patch, guitar: Guitar, matched = false): Patch {
  // The original core ignores the extra pickup and mute keys when decoding a plucked voice.
  const first = patch.layers[0] ?? { level: 1, transpose: 0, pan: 0 };
  const layers = [{ ...first, voice: { type: 'plucked' as const, ...guitar.voice } }, ...patch.layers.slice(1)];
  if (!matched) return { ...patch, layers };

  // The presence of cabinet controls distinguishes an extended shape from a legacy one on the wire.
  const { amp, cab, mic } = guitar.rig;
  const supported = 'cab' in patch.shape && 'mic' in patch.shape;
  const shape = { ...patch.shape, amp: supported ? amp : legacy[amp], cab, mic };
  return { ...patch, layers, shape: shape as Patch['shape'], bypass: { ...patch.bypass, amp: false } };
}

// Render a short audition through a private Roadie engine so the song, capture buffer and undo stack stay untouched.
export function previewStrum(
  module: WebAssembly.Module,
  source: Patch,
  guitar: Guitar,
  rate: number,
): Float32Array<ArrayBuffer> {
  // Use just the modelled instrument, even if the reference patch layers in a sampled voice.
  const patch = guitarPatch(source, guitar, true);
  patch.layers = [{ ...patch.layers[0]!, level: 0.82, transpose: 0, pan: 0 }];
  patch.play = { ...patch.play, mono: false };
  // Give the isolated preview a consistent level independent of the track fader.
  const mix = { volume: 0.74, pan: 0, mute: false, solo: false };
  const commands: EngineCmd[] = [
    { type: 'putTrack', track: { id: 1, patch, mix, events: [] } },
    { type: 'setArmed', id: 1 },
  ];
  // A spread E minor voicing lets the gauges ring together without transposing the bass up an octave.
  const notes = guitar.id === 'studioBass' ? [28, 35, 40, 43] : [40, 47, 52, 55, 59, 64];
  const core = new Core(module),
    fn = core.fn,
    handle = fn.rh_engine_new(rate);
  const samples = new Float32Array(Math.round(rate * 2.7));
  try {
    core.data((engine) => engine.rh_engine_commands(handle, core.inputJson(commands)));
    // Trigger each string only once as the strum crosses it.
    let next = 0;
    for (let offset = 0; offset < samples.length; offset += 256) {
      // Align the string offsets with the same delay used in the deformation shader.
      if (next < notes.length && offset >= rate * next * 0.036) {
        fn.rh_engine_touch_on(handle, next + 1, notes[next]!, 78 - next * 2, notes.length - next);
        next++;
      }
      // Read both channels before the next render can grow the engine memory.
      const block = fn.rh_engine_process(handle, Math.min(256, samples.length - offset));
      const left = new Float32Array(fn.memory.buffer, fn.rh_engine_left(handle), block);
      const right = new Float32Array(fn.memory.buffer, fn.rh_engine_right(handle), block);
      for (let i = 0; i < block; i++) {
        // A short fade removes any click at the end of a sustaining note.
        const fade = Math.min(1, (samples.length - offset - i) / (rate * 0.38));
        samples[offset + i] = (left[i]! + right[i]!) * 0.42 * fade;
      }
    }
    return samples;
  } finally {
    fn.rh_engine_free(handle);
  }
}
