/** Level meters: how they move, and the scale they share with the faders. */
import { gainDb } from '../../core/music';

/** Fader position of a level: the inverse of `faderGain`, so that meter and fader use one scale. */
export function dbPosition(db: number): number {
  if (db === -Infinity) return 0;
  if (db >= 0) return Math.min(1, 0.8 + (db / 6) * 0.2);
  return 0.8 * 10 ** (db / 60);
}

/** The marks beside every fader, in decibels. */
export const SCALE = [0, -6, -12, -24, -48] as const;

const FALL_DB_PER_SEC = 26;
const HOLD_SECS = 1.3;
export const FLOOR_DB = -72;

/** Jumps up at once, falls slowly, and remembers the peak for a moment. */
export class MeterLevel {
  db = FLOOR_DB;
  peak = FLOOR_DB;
  #held = 0;

  /** `gain` is linear, `dt` in seconds. Returns whether anything visible moved. */
  update(gain: number, dt: number): boolean {
    const { db, peak } = this;
    const now = gain > 0 ? Math.max(FLOOR_DB, gainDb(gain)) : FLOOR_DB;
    this.db = Math.max(now, this.db - FALL_DB_PER_SEC * dt);
    if (now >= this.peak) {
      this.peak = now;
      this.#held = 0;
    } else {
      this.#held += dt;
      if (this.#held > HOLD_SECS) this.peak = Math.max(this.db, this.peak - FALL_DB_PER_SEC * dt);
    }
    return Math.abs(db - this.db) > 0.01 || Math.abs(peak - this.peak) > 0.01;
  }
}
