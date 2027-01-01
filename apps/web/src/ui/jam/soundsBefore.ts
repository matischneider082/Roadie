/** The sounds a guest has had, for the way back on a page without Undo. */
import { isSame } from '../../core/jam/player';
import type { Patch } from '../../core/model';

export interface Sounds {
  readonly now: Patch;
  /** Since when, in milliseconds. */
  readonly since: number;
  /** Those before it that were more than tried, the last one at the end. */
  readonly before: readonly Patch[];
}

/** Whoever keeps a sound for so long plays with it. */
const USED_MS = 60_000;
const MOST = 8;

/** `next` is the sound on the track now: another one, or the same after a knob was turned. */
export function withSound(sounds: Sounds, next: Patch, at: number): Sounds {
  const { now, since, before } = sounds;
  if (next === now) return sounds;
  if (next.id === now.id && next.name === now.name) return { ...sounds, now: next };
  const had = before.length === 0 || at - since >= USED_MS ? [...before, now].slice(-MOST) : before;
  // Whoever is back at one of them has been on the way back.
  const here = had.findLastIndex((sound) => isSame(sound, next));
  return { now: next, since: at, before: here < 0 ? had : had.slice(0, here) };
}
