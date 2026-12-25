/** When does something made for a moment of `AudioContext` time reach the ear, by `performance.now()`? */

/** Half a second of readings, 60 a second. */
const KEEP = 31;
/** Readings this far off, several in a row, mean another speaker or a pause, not noise. */
const MOVED_MS = 25;
const MOVED_READINGS = 6;
/** How much of the longest way seen is forgotten with each report. */
const FORGET_MS = 0.05;

export class SpeakerClock {
  #readings: number[] = [];
  /** Milliseconds from context time to the clock on the wall. */
  #offset: number | null = null;
  #latency: number | null = null;

  /** Pass on what `AudioHost.heardNow` says, about 60 times a second. */
  read(heard: { context: number; now: number } | null): void {
    if (!heard) return this.reset();
    this.#readings.push(heard.now - heard.context * 1000);
    if (this.#readings.length > KEEP) this.#readings.shift();
    const latest = this.#readings.slice(-MOVED_READINGS);
    const { min, max } = Math;
    if (this.#offset !== null && latest.length === MOVED_READINGS) {
      const off = latest.map((reading) => reading - this.#offset!);
      if (min(...off) > MOVED_MS || max(...off) < -MOVED_MS) this.#readings = latest;
    }
    // The middle one, because single readings can be off by a whole buffer of sound.
    const sorted = [...this.#readings].sort((a, b) => a - b);
    this.#offset = sorted[sorted.length >> 1]!;
  }

  /**
   * Something was played, and the engine has made the sound for `contextTime` with it. The page may hear
   * about that late, but never early, so the longest way counts.
   */
  played(contextTime: number, now: number): void {
    const heard = this.heardAt(contextTime);
    if (heard !== null) this.#latency = Math.max(0, heard - now, (this.#latency ?? 0) - FORGET_MS);
  }

  reset(): void {
    this.#readings = [];
    this.#offset = null;
    this.#latency = null;
  }

  /** Milliseconds from playing something to hearing it, or null while that is not known. */
  get latency(): number | null {
    return this.#latency;
  }

  /** Null while nothing is playing. */
  heardAt(contextTime: number): number | null {
    return this.#offset === null ? null : contextTime * 1000 + this.#offset;
  }
}
