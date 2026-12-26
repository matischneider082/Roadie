/**
 * What the band plays: the pictures, how each is held, and which one belongs to a sound.
 *
 * To add an instrument, put a picture of it lying down (1014 x 357, clear around it) into pictures/ and add it to
 * `INSTRUMENTS`. The instrument comes first: `place` makes it fill the field of 200 x 176, and `seat` puts whoever
 * plays it behind it, so that the window with the eyes stays free. If it is held in a new way, Hands.tsx needs to know.
 */
import type { Patch } from '../../core/model';
import doublecut from './pictures/doublecut.webp';
import hollow from './pictures/hollow.webp';
import longhorn from './pictures/longhorn.webp';
import mic from './pictures/mic.webp';
import offset from './pictures/offset.webp';
import organ from './pictures/organ.webp';
import pads from './pictures/pads.webp';
import singlecut from './pictures/singlecut.webp';
import snare from './pictures/snare.webp';
import star from './pictures/star.webp';
import synth from './pictures/synth.webp';
import trumpet from './pictures/trumpet.webp';
import wedge from './pictures/wedge.webp';

/** Where something is, how far it is turned in degrees, and how large it is. */
export interface Place {
  x: number;
  y: number;
  turn: number;
  size: number;
}
type Spot = readonly [x: number, y: number];

export interface Instrument {
  label: string;
  /** How it is held. Everything with a neck is `strings`. */
  held: 'strings' | 'keys' | 'pads' | 'sticks' | 'valves' | 'mic' | 'nothing';
  picture?: string;
  place: Place;
  seat: { x: number; y: number; size: number };
  /** For `strings`: where a hand is on the neck, and where the other one picks. */
  fret?: Spot;
  pick?: Spot;
}

const HANGING = -31;
/** Everything on a strap hangs at the same angle, before somebody in the same place. */
const strung = (label: string, picture: string, [x, y, size]: [number, number, number], seat: number, fret: Spot, pick: Spot): Instrument => ({
  label, held: 'strings', picture, place: { x, y, turn: HANGING, size }, seat: { x: 42.4, y: seat, size: 0.76 }, fret, pick,
});

const all = {
  singlecut: strung('Single cut', singlecut, [0.4, 112.2, 0.31], 16, [137.4, 70], [71.1, 109.8]),
  doublecut: strung('Double cut', doublecut, [3.1, 111.2, 0.3144], 14.3, [131.6, 74.7], [62.3, 116.4]),
  hollow: strung('Hollow', hollow, [-0.5, 108.2, 0.3307], 12.6, [136.6, 68.7], [75.1, 105.6]),
  star: strung('Star', star, [1.9, 114.6, 0.3502], 24.9, [140.4, 76.7], [79.7, 113.2]),
  wedge: strung('Wedge', wedge, [6.7, 109.1, 0.2916], 14.6, [140, 66.8], [77.7, 104.3]),
  offset: strung('Offset bass', offset, [1.3, 111.8, 0.3095], 16.4, [130.9, 74], [50.5, 122.3]),
  longhorn: strung('Long bass', longhorn, [3.2, 112.5, 0.3006], 14.9, [133.1, 73.4], [52.6, 121.7]),
  synth: { label: 'Synth', held: 'keys', picture: synth, place: { x: 4.4, y: 102.9, turn: -5, size: 0.2884 }, seat: { x: 52, y: 31.7, size: 0.8 } },
  organ: { label: 'Organ', held: 'keys', picture: organ, place: { x: 4.4, y: 102.9, turn: -5, size: 0.2884 }, seat: { x: 52, y: 31.7, size: 0.8 } },
  pads: { label: 'Pads', held: 'pads', picture: pads, place: { x: -21.6, y: 83.7, turn: -4, size: 0.3679 }, seat: { x: 52, y: 5.1, size: 0.8 } },
  snare: { label: 'Snare', held: 'sticks', picture: snare, place: { x: 6.9, y: 97, turn: 0, size: 0.2877 }, seat: { x: 52, y: 29.5, size: 0.8 } },
  trumpet: { label: 'Trumpet', held: 'valves', picture: trumpet, place: { x: 42.4, y: 89, turn: -10, size: 0.2365 }, seat: { x: 1.6, y: 44.4, size: 0.84 } },
  mic: { label: 'Microphone', held: 'mic', picture: mic, place: { x: 63.6, y: 151.3, turn: -62, size: 0.2271 }, seat: { x: 21.2, y: 8.8, size: 0.88 } },
  none: { label: 'Nothing', held: 'nothing', place: { x: 0, y: 0, turn: 0, size: 1 }, seat: { x: 42, y: 30, size: 0.96 } },
} satisfies Record<string, Instrument>;
export type InstrumentName = keyof typeof all;
export const INSTRUMENTS: Record<InstrumentName, Instrument> = all;

/** A point of the picture, on the field. */
export function on({ x, y, turn, size }: Place, u: number, v: number): Spot {
  const [cos, sin] = [Math.cos((turn * Math.PI) / 180), Math.sin((turn * Math.PI) / 180)];
  return [x + (u * cos - v * sin) * size, y + (u * sin + v * cos) * size];
}

/** One of several, always the same one for the same name. */
function always<T>(name: string, of: readonly T[]): T {
  let sum = 0;
  for (const letter of name) sum = (sum * 31 + letter.codePointAt(0)!) % 9973;
  return of[sum % of.length]!;
}

/** Which instrument a sound is played on: by what makes the sound, so that a name can be anything. */
export function instrumentFor(patch: Pick<Patch, 'id' | 'category' | 'layers'>): InstrumentName {
  const voice = patch.layers[0]?.voice;
  const recorded = voice?.type === 'sampled' ? voice.instrument : '';
  if (recorded.includes('trumpet')) return 'trumpet';
  if (patch.category === 'drums') return voice?.type === 'drums' && voice.kit === 'machine' ? 'pads' : 'snare';
  if (patch.category === 'organ') return 'organ';
  // Everything else that has no strings to pluck is played on keys.
  if (voice?.type !== 'plucked' && !/guitar|bass/.test(recorded)) return 'synth';
  if (patch.category === 'bass') return always(patch.id, ['offset', 'longhorn']);
  if (patch.category !== 'guitar') return 'synth';
  if (/nylon|steel/.test(recorded)) return 'hollow';
  const pickup = voice?.type === 'plucked' ? voice.pickup : 'auto';
  if (pickup === 'piezo' || pickup === 'p90') return 'hollow';
  if (pickup.startsWith('singleCoil')) return 'doublecut';
  if (pickup === 'active') return always(patch.id, ['wedge', 'star']);
  if (pickup.startsWith('humbucker')) return always(patch.id, ['singlecut', 'singlecut', 'wedge', 'star']);
  return always(patch.id, ['singlecut', 'doublecut', 'hollow']);
}
