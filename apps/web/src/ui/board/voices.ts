/** The first unit of the pedalboard: what makes the sound, and what else could. */
import type { Catalog, Category, Layer, Patch, VoiceParams } from '../../core/model';

/** Instruments that a player would look for in the same place, in the order of the menu. */
const FAMILIES = [
  'Pianos', 'Organs and keys', 'Guitars', 'Basses', 'Strings', 'Winds and brass', 'Voices', 'Percussion', 'Synths', 'Others',
] as const;
export type Family = (typeof FAMILIES)[number];

/** The catalogue says only how a recording is played: a vibraphone counts as keys there, a violin as a lead, a harp as a guitar. */
const BY_NAME: readonly [RegExp, Family][] = [
  [/\b(piano|grand)\b/i, 'Pianos'],
  [/\b(violin|viola|cello|harp|string section)\b/i, 'Strings'],
  [/\b(sax|clarinet|oboe|bassoon|flute|trumpet|trombone|horn|tuba|brass)\b/i, 'Winds and brass'],
  [/\b(choir|voices?)\b/i, 'Voices'],
  [/\b(vibraphone|marimba|xylophone|timpani|bells)\b/i, 'Percussion'],
];
const BY_CATEGORY: Partial<Record<Category, Family>> = { keys: 'Organs and keys', organ: 'Organs and keys', guitar: 'Guitars', bass: 'Basses' };

/** What everybody knows stands before what is special. */
const FIRST = ['grand-piano', 'stage-piano', 'upright-piano'].map((id) => `sampled ${id}`);
const rank = ({ id }: { id: string }): number => (FIRST.includes(id) ? FIRST.indexOf(id) : FIRST.length);

export interface VoiceChoice {
  /** Two choices are the same instrument when this is the same. */
  id: string;
  name: string;
  about: string;
  family: Family;
  layer: Pick<Layer, 'voice' | 'transpose'>;
}
type Known = Omit<VoiceChoice, 'layer' | 'family'>;

type Stock = Pick<Catalog, 'patches' | 'instruments'>;

const KITS = { brushes: 'Brushes', studio: 'Clean kit', vinyl: 'Old record kit', machine: 'Drum machine' } as const;
const ABOUT_KITS = {
  brushes: 'Soft, for ballads and jazz.',
  studio: 'A clean kit in a good room.',
  vinyl: 'Dusty, as if from an old record.',
  machine: 'Dry and electronic.',
} as const;

/** So many letters stand beside each other in a menu of two columns. */
const LINE = 53;
/** Where a sentence can end earlier, without a clause of its own or in front of one. */
const ENDS = /,? (?:with|across|from|captured|recorded|joined|played|than|when|on) |, | and (?:a|the) /g;

/** What a recording is, without the story of how it was made, and no longer than a line. */
function oneLine(blurb: string): string {
  if (!blurb) return '';
  const said = blurb.split(/[:.](?: |$)/)[0]!;
  const end = [...said.matchAll(ENDS)].map(({ index }) => index).filter((index) => index < LINE - 1).at(-1);
  return `${said.length < LINE ? said : said.slice(0, end)}.`;
}

function familyOf(voice: VoiceParams, category: Category, name: string): Family {
  switch (voice.type) {
    case 'electric':
    case 'grand':
      return 'Pianos';
    case 'plucked':
      return voice.material.startsWith('bass') ? 'Basses' : 'Guitars';
    case 'synth':
      return category === 'bass' ? 'Basses' : 'Synths';
    default:
      return BY_NAME.find(([names]) => names.test(name))?.[1] ?? BY_CATEGORY[category] ?? 'Others';
  }
}

/** Which instrument a voice is, whatever its settings. Null for the guitar's own sound. */
export function identify(voice: VoiceParams, { instruments }: Pick<Stock, 'instruments'>): Known | null {
  switch (voice.type) {
    case 'sampled': {
      const info = instruments.find(({ id }) => id === voice.instrument);
      return { id: `sampled ${voice.instrument}`, name: info?.name ?? 'Recorded instrument', about: oneLine(info?.blurb ?? '') };
    }
    case 'electric':
      return voice.reed >= 0.5
        ? { id: 'reed', name: 'Reed piano', about: 'Woody and biting.' }
        : { id: 'electric', name: 'Electric piano', about: 'Bells on top, warm below.' };
    case 'grand':
      return voice.felt >= 0.6
        ? { id: 'felt', name: 'Felt piano', about: 'Close and hushed.' }
        : { id: 'grand', name: 'Piano', about: 'Open and clear.' };
    case 'organ':
      return { id: 'organ', name: 'Organ', about: 'Holds for as long as you do.' };
    case 'plucked':
      switch (voice.material) {
        case 'nylon':
          return { id: 'nylon', name: 'Nylon strings', about: 'A soft classical guitar.' };
        case 'steel':
          return { id: 'steel', name: 'Steel strings', about: 'A bright guitar.' };
        case 'bassFlat':
          return { id: 'bassFlat', name: 'Round bass', about: 'Flat strings, deep and mellow.' };
        case 'bassRound':
          return { id: 'bassRound', name: 'Bright bass', about: 'Wound strings with some growl.' };
      }
    case 'synth':
      return { id: 'synth', name: 'Synth', about: '' };
    case 'drums':
      return { id: `kit ${voice.kit}`, name: KITS[voice.kit], about: ABOUT_KITS[voice.kit] };
    case 'live':
      return null;
  }
}

/** Synths differ in what they are for, so there is one of each. */
const SYNTHS: Partial<Record<Patch['category'], [name: string, about: string]>> = {
  keys: ['Synth keys', 'Short and bright.'],
  pads: ['Synth pad', 'Swells in and stays.'],
  leads: ['Synth lead', 'Sings above the rest.'],
  bass: ['Synth bass', 'Deep and firm.'],
};

/**
 * Everything that could take the place of the instrument, one family after the other: first its recordings, then
 * what is played by a model.
 */
export function voiceChoices({ patches, instruments }: Stock, isDrums: boolean): VoiceChoice[] {
  const recorded: VoiceChoice[] = instruments
    .filter(({ category }) => (category === 'drums') === isDrums)
    .map(({ id, name, blurb, category }) => {
      const voice = { type: 'sampled', instrument: id, softness: 0, swell: 0, noise: 0.5, size: 0.5 } as const;
      return {
        id: `sampled ${id}`,
        name,
        about: oneLine(blurb),
        family: familyOf(voice, category, name),
        // A guitar's low E is an octave above that of a bass.
        layer: { voice, transpose: category === 'bass' ? -12 : 0 },
      };
    });
  const modelled = new Map<string, VoiceChoice>();
  for (const { category, layers } of patches) {
    const { voice, transpose } = layers[0]!;
    if (voice.type === 'sampled' || voice.type === 'live' || (category === 'drums') !== isDrums) continue;
    const known = identify(voice, { instruments });
    const synth = voice.type === 'synth' && SYNTHS[category];
    if (!known || (voice.type === 'synth' && !synth)) continue;
    const choice = synth ? { id: `synth ${category}`, name: synth[0], about: synth[1] } : known;
    if (modelled.has(choice.id)) continue;
    modelled.set(choice.id, { ...choice, family: familyOf(voice, category, choice.name), layer: { voice, transpose } });
  }
  const all = [...recorded, ...modelled.values()].sort((one, other) => rank(one) - rank(other));
  return FAMILIES.flatMap((family) => all.filter((choice) => choice.family === family));
}

/** Whether this choice is what makes the sound now. Synths are told apart by their settings. */
export function isPlaying({ id, layer }: VoiceChoice, voice: VoiceParams, stock: Pick<Stock, 'instruments'>): boolean {
  if (voice.type === 'synth') return JSON.stringify(layer.voice) === JSON.stringify(voice);
  return identify(voice, stock)?.id === id;
}

/** The same sound with another instrument at its start. A second layer stays. */
export const withVoice = (sound: Patch, { layer }: Pick<VoiceChoice, 'layer'>): Patch => ({
  ...sound,
  layers: [{ ...sound.layers[0]!, ...layer }, ...sound.layers.slice(1)],
});
