/** Which notes the drawn neck shows, and where. */
import type { EngineStatus } from '../../core/model';

/** A note on the neck. `string` 0 draws it in the neutral colour at the place of `on`. */
export interface NeckNote {
  string: number;
  on: number;
  fret: number;
  bend: number;
  key: number;
  level: number;
  /** A finger hides it, so its name goes into the band above. */
  touched: boolean;
}

/** A finger on a string of the drawn neck. */
export interface NeckFinger {
  fret: number;
  bend: number;
  /** The fret where it was put down. It may have slid from there. */
  from: number;
}

export interface NeckSetup {
  tuning: readonly number[];
  transpose: number;
  /** By string number, 1 to 6. */
  fingers: readonly (NeckFinger | null)[];
  /** Where a player would look for a key that no string says it made. */
  placeOf: (key: number) => { string: number; fret: number } | null;
}

/** A difference no one can see, and which would only make the neck redraw. */
const round = (value: number) => Math.round(value * 50) / 50;

/**
 * Half a semitone and a little: the engine reports the nearest key that sounds, and it has its own idea of
 * how a string is tuned, so halfway between two keys either may be meant.
 */
const REACH = 0.65;

/** The keys that a string accounts for: the one that was struck, and those it has been bent to. */
export function* keysOf(key: number, bend: number): Generator<number> {
  yield key;
  const heard = key + bend;
  for (let one = Math.ceil(heard - REACH); one <= heard + REACH; one++) if (one !== key) yield one;
}

export function notesOnNeck(status: Pick<EngineStatus, 'strings' | 'keys'>, setup: NeckSetup): NeckNote[] {
  const { tuning, transpose, fingers, placeOf } = setup;
  const notes: NeckNote[] = [];
  const explained = new Set<number>();
  const explain = (key: number, bend: number) => {
    for (const one of keysOf(key, bend)) explained.add(one);
  };
  status.strings.forEach((live, i) => {
    const string = i + 1;
    const finger = fingers[string];
    if (finger) {
      const { fret, bend, from } = finger;
      const key = tuning[i]! + fret + transpose;
      notes.push({ string, on: string, fret, bend: round(bend), key, level: 1, touched: true });
      explain(key, bend);
      explained.add(tuning[i]! + from + transpose);
    }
    if (!live.on) return;
    explain(live.key, live.bend);
    if (!finger) {
      const { key, fret } = live;
      notes.push({ string, on: string, fret, bend: round(live.bend), key, level: round(live.level), touched: false });
    }
  });
  // Notes from a keyboard, or typed, go where a player would find them.
  for (let key = 0; key < 128; key++) {
    if (!((status.keys[key >> 5]! >>> (key & 31)) & 1) || explained.has(key)) continue;
    const place = placeOf(key);
    if (place) notes.push({ string: 0, on: place.string, fret: place.fret, bend: 0, key, level: 1, touched: false });
  }
  return notes;
}
