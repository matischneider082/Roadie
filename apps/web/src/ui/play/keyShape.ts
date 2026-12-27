/** Where the piano keys lie, and playing them with fingers. */
import type { TouchSound } from './neckTouch';

export interface PianoKey {
  key: number;
  black: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
}

const WHITE = [0, 2, 4, 5, 7, 9, 11];
const BLACK_LENGTH = 0.62;
/** Black keys sit slightly off the middle, as on a piano. */
const BLACK_SHIFT: Record<number, number> = { 1: -0.08, 3: 0.08, 6: -0.1, 8: 0, 10: 0.1 };

/** White keys first, so that drawing in order puts the black ones on top; portrait phones get one wide playable octave. */
export function pianoKeys(width: number, canvasHeight: number, band: number, lowest: number): PianoKey[] {
  const octaves = width >= 1300 ? 3 : width < 560 ? 1 : 2;
  const whites = octaves * 7 + 1;
  const wide = width / whites;
  const height = canvasHeight - band;
  const white: PianoKey[] = [];
  const black: PianoKey[] = [];
  for (let i = 0; i < whites; i++) {
    const pitch = WHITE[i % 7]!;
    const key = lowest + Math.floor(i / 7) * 12 + pitch;
    white.push({ key, black: false, x: i * wide, y: band, width: wide, height });
    const sharp = BLACK_SHIFT[pitch + 1];
    if (sharp === undefined || i === whites - 1) continue;
    const narrow = wide * 0.6;
    const x = (i + 1) * wide - narrow / 2 + sharp * wide;
    black.push({ key: key + 1, black: true, x, y: band, width: narrow, height: height * BLACK_LENGTH });
  }
  return [...white, ...black];
}

export function keyAt(keys: readonly PianoKey[], x: number, y: number): PianoKey | undefined {
  return keys.findLast((k) => x >= k.x && x < k.x + k.width && y >= k.y && y <= k.y + k.height);
}

/** Louder towards the front edge of the key. */
export function touchVelocity(key: PianoKey, y: number): number {
  const depth = Math.min(1, Math.max(0, (y - key.y) / key.height));
  return Math.round(28 + 99 * depth);
}

/** One key per finger; dragging plays every key on the way. */
export class KeysTouch {
  /** Finger to key. */
  readonly held = new Map<number, number>();
  #sound: TouchSound;

  constructor(sound: TouchSound) {
    this.#sound = sound;
  }

  down(finger: number, x: number, y: number, keys: readonly PianoKey[]): void {
    const hit = keyAt(keys, x, y);
    if (!hit) return;
    this.held.set(finger, hit.key);
    this.#sound.on(finger * 8, hit.key, touchVelocity(hit, y), 0);
  }
  move(finger: number, x: number, y: number, keys: readonly PianoKey[]): void {
    if (!this.held.has(finger)) return;
    const hit = keyAt(keys, x, y);
    if (!hit || hit.key === this.held.get(finger)) return;
    this.#sound.off(finger * 8);
    this.down(finger, x, y, keys);
  }
  up(finger: number): void {
    if (this.held.delete(finger)) this.#sound.off(finger * 8);
  }
  allUp(): void {
    for (const finger of [...this.held.keys()]) this.up(finger);
  }
}
