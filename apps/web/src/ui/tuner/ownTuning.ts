/** A tuning that somebody made string by string, kept so that a ready one can be tried without losing it. */
import { sameTuning, TUNINGS, type Tuning } from '../guitar/tunings';
import { remember, remembered } from '../store';

const KEY = 'roadie.own-tuning';

/** For a browser that remembers nothing it is at least kept until the page is closed. */
let latest: Tuning | null = null;

/** Call it with whatever the guitar is tuned to. The last one that is none of the ready ones is kept. */
export function keepOwn(tuning: readonly number[]): void {
  if (!isOwn(tuning)) return;
  latest = tuning;
  remember(KEY, JSON.stringify(tuning));
}

/** The one that was kept, or null. */
export function ownTuning(): Tuning | null {
  if (latest) return latest;
  try {
    const kept: unknown = JSON.parse(remembered(KEY) ?? 'null');
    return isOwn(kept) ? kept : null;
  } catch {
    return null;
  }
}

/** Anything can stand in what a browser remembers. */
const isOwn = (kept: unknown): kept is Tuning =>
  Array.isArray(kept) &&
  kept.length === 6 &&
  kept.every((key) => Number.isInteger(key) && key >= 0 && key <= 127) &&
  !TUNINGS.some(({ tuning }) => sameTuning(tuning, kept));
