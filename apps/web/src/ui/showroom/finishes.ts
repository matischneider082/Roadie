/** What the gear of the catalogue is made of, from the one colour each entry has. Guitars bring finishes of their own. */
import type { InstrumentEntry } from './catalog';
import type { Finish, RGB } from './guitars';

export const neutralTrim: RGB = [0.76, 0.77, 0.75];
const darkTrim: RGB = [0.14, 0.13, 0.12];
const ebony: RGB = [0.12, 0.105, 0.095];
const warmWood: RGB = [0.46, 0.25, 0.13];
const times = (color: RGB, by: number): RGB => [color[0] * by, color[1] * by, color[2] * by];

/** Paint, tolex or bare metal. */
export function tintFinish(name: string, color: RGB, metal = false): Finish {
  return {
    name,
    body: color,
    edge: times(color, 0.45),
    neck: warmWood,
    fretboard: darkTrim,
    pickguard: darkTrim,
    hardware: metal ? color : neutralTrim,
    metalness: metal ? 0.85 : 0.18,
    roughness: metal ? 0.26 : 0.42,
    clearcoat: metal ? 0.35 : 0.65,
    grain: metal ? 'metallic' : 'solid',
  };
}

/** Oil varnish over straight-grained spruce, with ebony for all that a hand or a string wears down. */
const varnish = (name: string, color: RGB): Finish => ({
  ...tintFinish(name, color),
  edge: times(color, 0.42),
  neck: times(color, 0.88),
  fretboard: ebony,
  metalness: 0.03,
  roughness: 0.3,
  clearcoat: 0.8,
  grain: 'spruce',
});

const METAL: ReadonlySet<InstrumentEntry['model']> = new Set(['trumpet', 'mutedTrumpet', 'saxophone', 'flute', 'vibraphone']);

export const finishOf = ({ name, color, family, model }: Pick<InstrumentEntry, 'name' | 'color' | 'family' | 'model'>): Finish =>
  family === 'strings' || model === 'uprightBass' ? varnish(name, color) : tintFinish(name, color, METAL.has(model));
