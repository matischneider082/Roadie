/** Scrolling that goes on after the finger lifts, and scrolling that eases to a place. */

const FRICTION_PER_SEC = 4.2;
const STOP_PX_PER_SEC = 12;
const EASE_MS = 220;

const wantsLessMotion = (): boolean =>
  globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;

export class Glide {
  #velocity = 0;
  #ease: { from: number; to: number; began: number } | null = null;

  get active(): boolean {
    return this.#velocity !== 0 || this.#ease !== null;
  }
  throw(pxPerSecond: number): void {
    this.#ease = null;
    this.#velocity = Math.abs(pxPerSecond) > STOP_PX_PER_SEC * 4 ? pxPerSecond : 0;
  }
  easeTo(from: number, to: number, now: number): void {
    this.#velocity = 0;
    const began = wantsLessMotion() ? now - EASE_MS : now;
    this.#ease = Math.abs(to - from) > 0.5 ? { from, to, began } : null;
  }
  stop(): void {
    this.#velocity = 0;
    this.#ease = null;
  }

  /** The next position, `dt` seconds after the last one. */
  step(position: number, now: number, dt: number): number {
    if (this.#ease) {
      const { from, to, began } = this.#ease;
      // The first frame can carry a time from before the tap, and must not go the other way.
      const t = Math.min(1, Math.max(0, now - began) / EASE_MS);
      if (t >= 1) this.#ease = null;
      return from + (to - from) * (1 - (1 - t) ** 3);
    }
    if (this.#velocity === 0) return position;
    const next = position + this.#velocity * dt;
    this.#velocity *= Math.exp(-FRICTION_PER_SEC * dt);
    if (Math.abs(this.#velocity) < STOP_PX_PER_SEC) this.#velocity = 0;
    return next;
  }
}
