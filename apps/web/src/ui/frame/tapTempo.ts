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
    return Math.min(300, Math.max(30, Math.round(60_000 / mean)));
  }

  get count(): number {
    return this.#taps.length;
  }
}

/** What someone typed as a tempo, or null if it is not one. */
export function parseTempo(text: string): number | null {
  const bpm = Number(text.trim().replace(',', '.'));
  if (!text.trim() || !Number.isFinite(bpm) || bpm <= 0) return null;
  return Math.min(300, Math.max(30, Math.round(bpm * 10) / 10));
}

export const formatTempo = (bpm: number): string => (Math.round(bpm * 10) / 10).toString();
