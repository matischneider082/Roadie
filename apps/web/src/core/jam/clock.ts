/**
 * What time it is on the host's computer. The same arithmetic as `crates/rh-jam/src/clock.rs`.
 *
 * Both sides note when a small message left and arrived. The difference between the two clocks follows
 * from the four times, and is wrong by at most half of what one way took longer than the other. So
 * quick trips count far more than slow ones. A line through all of them also takes in that one clock
 * runs a little faster.
 */

/** Milliseconds. The first and last by this computer's clock, the others by the host's. */
export interface ClockSample {
  sent: number;
  hostReceived: number;
  hostSent: number;
  received: number;
}

interface Reading {
  /** Halfway through the trip, by this computer's clock. */
  at: number;
  /** The host's clock minus this one. */
  offset: number;
  roundTrip: number;
}

/** The host's clock is ahead by `offset` at the time `at`, and gains `drift` per millisecond. */
interface Line {
  at: number;
  offset: number;
  drift: number;
  /** How wrong it can be if the quickest trip took all its time one way. */
  doubt: number;
}

/** Readings kept, about two minutes' worth. */
const KEEP = 64;
const MAX_AGE_MS = 150_000;
/** Clocks in computers differ by up to about this much, which is 6 ms a minute. */
const USUAL_DRIFT = 1e-4;
const MAX_DRIFT = 1e-3;
/** Browsers make their clocks coarse on purpose. */
const GRAIN_MS = 0.5;
/** Slower than this and it was not a round trip but a computer falling asleep. */
const SLOWEST_MS = 20_000;

export class HostClock {
  #readings: Reading[] = [];
  /** Readings in a row that cannot be true if the line is. */
  #against: Reading[] = [];
  #line: Line | null = null;
  #taken = 0;

  /** Returns false for a sample that cannot be true, which changes nothing. */
  add(sample: ClockSample): boolean {
    const reading = readingOf(sample);
    if (!reading) return false;
    if (this.#contradicts(reading)) {
      this.#against.push(reading);
      if (this.#against.length < 2) return true;
      // One of the clocks was set, or a computer slept. Start over from what is true now.
      this.#readings = this.#against;
      this.#against = [];
    } else {
      this.#against = [];
      this.#readings.push(reading);
    }
    this.#taken++;
    this.#readings = this.#readings.filter(({ at }) => at >= reading.at - MAX_AGE_MS).slice(-KEEP);
    this.#line = fit(this.#readings);
    return true;
  }

  /** This is about another computer from now on. */
  reset(): void {
    this.#readings = [];
    this.#against = [];
    this.#line = null;
    this.#taken = 0;
  }

  /** There is something to go by. */
  get known(): boolean {
    return this.#line !== null;
  }

  toHost(here: number): number {
    return this.#line ? here + offsetAt(this.#line, here) : here;
  }

  /** Milliseconds one way, as it usually is at the moment, or null. */
  get delay(): number | null {
    const trips = this.#trips();
    return trips.length === 0 ? null : trips[trips.length >> 1]! / 2;
  }
  /** How much longer than usual the way there and back sometimes takes. */
  get jitter(): number {
    const trips = this.#trips();
    const slow = trips[Math.floor(((trips.length - 1) * 9) / 10)] ?? 0;
    return slow - (trips[trips.length >> 1] ?? 0);
  }

  /** How long to wait until the next ping: often at first, then every two seconds. */
  get nextPing(): number {
    if (this.#taken < 8) return 120;
    return this.#taken < 16 ? 500 : 2000;
  }

  /**
   * The true offset lies within half a round trip of every reading, those behind the line included. If there
   * is no such place, something has changed.
   */
  #contradicts({ at, offset, roundTrip }: Reading): boolean {
    if (!this.#line) return false;
    const distance = Math.abs(offsetAt(this.#line, at) - offset);
    return distance > roundTrip / 2 + this.#line.doubt + 4 * GRAIN_MS;
  }

  /** The latest round trips, the quickest first. */
  #trips(): number[] {
    return this.#readings.slice(-15).map(({ roundTrip }) => roundTrip).sort((a, b) => a - b);
  }
}

const offsetAt = ({ at, offset, drift }: Omit<Line, 'doubt'>, here: number): number => offset + drift * (here - at);

function readingOf({ sent, hostReceived, hostSent, received }: ClockSample): Reading | null {
  const roundTrip = received - sent - (hostSent - hostReceived);
  const sane = [sent, hostReceived, hostSent, received].every((time) => Math.abs(time) < 1e13);
  const inOrder = received >= sent && hostSent >= hostReceived;
  if (!sane || !inOrder || roundTrip < -2 * GRAIN_MS || roundTrip > SLOWEST_MS) return null;
  const offset = (hostReceived - sent + (hostSent - received)) / 2;
  return { at: (sent + received) / 2, offset, roundTrip: Math.max(0, roundTrip) };
}

/**
 * Weighted least squares, with a gentle pull towards clocks that run alike, so that a few seconds of
 * readings do not invent a drift.
 */
function fit(readings: readonly Reading[]): Line {
  const quickest = Math.min(...readings.map(({ roundTrip }) => roundTrip));
  const weighed = readings.map((r) => ({ ...r, weight: ((r.roundTrip - quickest) / 2 + GRAIN_MS) ** -2 }));
  const sum = (of: (r: (typeof weighed)[number]) => number) => weighed.reduce((total, r) => total + r.weight * of(r), 0);
  const total = sum(() => 1);
  const at = sum((r) => r.at) / total;
  const offset = sum((r) => r.offset) / total;
  const spread = USUAL_DRIFT ** -2 + sum((r) => (r.at - at) ** 2);
  const slope = sum((r) => (r.at - at) * (r.offset - offset));
  const drift = Math.min(MAX_DRIFT, Math.max(-MAX_DRIFT, slope / spread));
  return { at, offset, drift, doubt: quickest / 2 };
}
