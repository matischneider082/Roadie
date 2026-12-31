/** Beats per minute, as the song takes them. */
export const SLOWEST = 30;
export const FASTEST = 300;
export const clampTempo = (bpm: number): number => Math.min(FASTEST, Math.max(SLOWEST, bpm));

const FORGET_AFTER_MS = 2000;
const REMEMBER = 8;

/** Finds the tempo of taps on a pad. */
export class TapTempo {
  #taps: number[] = [];

  /** Beats per minute, from the third tap on. `now` is in milliseconds. */
  tap(now: number): number | null {
    const last = this.#taps.at(-1);
    if (last !== undefined && now - last > FORGET_AFTER_MS) this.#taps = [];
    this.#taps.push(now);
    this.#taps = this.#taps.slice(-REMEMBER);
    if (this.#taps.length < 3) return null;
    // The median is not upset by one bad tap.
    const gaps = this.#taps.slice(1).map((at, i) => at - this.#taps[i]!);
    const middle = gaps.toSorted((a, b) => a - b)[Math.floor(gaps.length / 2)]!;
    const close = gaps.filter((gap) => Math.abs(gap - middle) < middle * 0.2);
    const mean = close.reduce((sum, gap) => sum + gap, 0) / close.length;
    return clampTempo(Math.round(60_000 / mean));
  }

  get count(): number {
    return this.#taps.length;
  }
}

/** The number that someone typed as a tempo, with or without "bpm" after it, or null if it is not one. */
export function readTempo(text: string): number | null {
  const bpm = Number(text.trim().replace(/\s*bpm\.?$/i, '').replace(',', '.'));
  return Number.isFinite(bpm) && bpm > 0 ? Math.round(bpm * 10) / 10 : null;
}

/** The same, moved to the nearest tempo that there is. */
export function parseTempo(text: string): number | null {
  const bpm = readTempo(text);
  return bpm === null ? null : clampTempo(bpm);
}

export const formatTempo = (bpm: number): string => (Math.round(bpm * 10) / 10).toString();
