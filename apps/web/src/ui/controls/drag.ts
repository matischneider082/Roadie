/** How a finger on a fader turns into a value. Apart from React so that it can be tested. */

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/** Sideways distance in pixels up to which a drag has full speed. */
const FULL_SPEED_WITHIN = 56;
const SLOWEST = 0.1;

export interface FaderTravel {
  min: number;
  max: number;
  /** Pixels that cover the whole range at full speed. */
  length: number;
  orientation: 'vertical' | 'horizontal';
}

/**
 * Relative: the value moves by as much as the finger does and never jumps to where it landed.
 * Moving away from the fader sideways slows it down, for fine control.
 */
export class FaderDrag {
  value: number;
  #travel: FaderTravel;
  #from: { x: number; y: number };
  #last: { x: number; y: number };

  constructor(value: number, x: number, y: number, travel: FaderTravel) {
    this.value = value;
    this.#travel = travel;
    this.#from = { x, y };
    this.#last = { x, y };
  }

  move(x: number, y: number): number {
    const { min, max, length, orientation } = this.#travel;
    const vertical = orientation === 'vertical';
    const along = vertical ? this.#last.y - y : x - this.#last.x;
    const aside = Math.abs(vertical ? x - this.#from.x : y - this.#from.y);
    const speed = aside <= FULL_SPEED_WITHIN ? 1 : Math.max(SLOWEST, FULL_SPEED_WITHIN / aside / 2);
    this.#last = { x, y };
    // Clamped at every step, so that turning round at the end responds at once.
    this.value = clamp(this.value + (along / Math.max(1, length)) * (max - min) * speed, min, max);
    return this.value;
  }
}

/** Recognises two quick taps in the same place. */
export class DoubleTap {
  #at = -Infinity;
  #x = 0;
  #y = 0;

  /** Call for every tap; true for the second of two. */
  tap(x: number, y: number, now: number): boolean {
    const isSecond = now - this.#at < 350 && Math.hypot(x - this.#x, y - this.#y) < 24;
    this.#at = isSecond ? -Infinity : now;
    this.#x = x;
    this.#y = y;
    return isSecond;
  }
}

export function snap(value: number, step: number | undefined, min: number, max: number): number {
  if (!step) return clamp(value, min, max);
  // Rounded once more because 0.1 * 3 is not 0.3.
  return clamp(Number((min + Math.round((value - min) / step) * step).toFixed(6)), min, max);
}
