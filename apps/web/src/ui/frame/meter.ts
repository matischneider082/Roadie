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
