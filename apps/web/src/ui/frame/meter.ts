export const TOO_LOUD = 'Too loud';
export const ABOUT_TOO_LOUD = 'The loudest moments are held back. Turn Main down, or some of the tracks.';

/** What was held back has this peak. */
const HELD_BACK = 0.96;

/**
 * Whether the whole song is too loud, or was just now. Nothing louder than a certain peak leaves the engine: it presses
 * the loudest moments down to that, which can be heard, and nobody would look for the reason at a meter.
 */
export class Loudness {
  #until = 0;

  /** In milliseconds, long enough to be read between two strokes of a drum. */
  constructor(private readonly stays = 3000) {}

  update(peaks: readonly number[], now: number): boolean {
    if (peaks.some((peak) => peak >= HELD_BACK)) this.#until = now + this.stays;
    return now < this.#until;
  }
}

const FLOOR_DB = -54;
const FALL_PER_SECOND = 1.4;

/** A level meter's needle: up at once, down slowly. Positions are 0 to 1 on a decibel scale. */
export class Needle {
  position = 0;
  #at = 0;

  update(peak: number, now: number): number {
    const target = peak > 0 ? Math.min(1, Math.max(0, 1 - (20 * Math.log10(peak)) / FLOOR_DB)) : 0;
    const fallen = this.position - (Math.max(0, now - this.#at) / 1000) * FALL_PER_SECOND;
    this.#at = now;
    this.position = Math.max(target, fallen, 0);
    return this.position;
  }
}
