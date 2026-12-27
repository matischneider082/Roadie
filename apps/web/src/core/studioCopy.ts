import type { InputConfig, Patch } from './model';

export type Snapshot = { version: 1; input: InputConfig; sounds: Patch[] };
export const limit = 2 * 1024 * 1024;

const oneOf = (value: string, list: string[]) => list.includes(value);
const integer = (n: number, min: number, max: number) => Number.isInteger(n) && n >= min && n <= max;

export function valid({ input: i, sounds, version }: Snapshot) {
  return version === 1 && !!i && oneOf(i.mode, ['auto','mpe','single','multi']) &&
    oneOf(i.stringOrder, ['auto','lowFirst','highFirst']) &&
    oneOf(i.cleanup, ['off','light','medium','strong']) &&
    oneOf(i.feel, ['auto','soft','natural','firm','even']) &&
    integer(i.firstChannel,1,16) && (i.bendRange === null || integer(i.bendRange,0,127)) &&
    integer(i.transpose,-127,127) && Array.isArray(i.tuning) && i.tuning.length === 6 &&
    i.tuning.every(n => integer(n,0,127)) &&
    [i.sustainPedal,i.envelope,i.fretRemote].every(b => typeof b === 'boolean') &&
    Object.keys(i).length === 11 && Array.isArray(sounds) && sounds.length <= 512 &&
    sounds.every(p => p && typeof p.name === 'string' && typeof p.id === 'string' &&
      Array.isArray(p.layers) && integer(p.layers.length,1,2) &&
      Array.isArray(p.macros) && p.macros.length === 6 && p.macros.every(Number.isFinite));
}

/** The Rust importer takes at most 100 sounds at once, and calls an empty list a mistake. */
export function inParts(sounds: Patch[], size = 100): Patch[][] {
  return Array.from({ length: Math.ceil(sounds.length / size) }, (_, i) => sounds.slice(i * size, (i + 1) * size));
}

/** Strip any envelope metadata. The Rust importer checks individual sound definitions. */
export function readCopy(text: string): Snapshot {
  if (new TextEncoder().encode(text).byteLength > limit) throw Error('File exceeds 2 MiB');
  const data: Snapshot = JSON.parse(text);
  if (!data || !valid(data)) throw Error('Invalid studio copy');
  return { version: 1, input: data.input, sounds: data.sounds };
}
