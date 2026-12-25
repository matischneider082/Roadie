/**
 * The horizontal half of a canvas that shows time: scrolling with inertia, zooming, and following the
 * playhead without fighting whoever is scrolling. The timeline and the note editor each have one.
 */
import { clamp, tickAt, xOf, zoomAround, type TimeAxis } from './axis';
import { Glide } from './glide';

/** After this long without touching anything, a visible playhead is followed again. */
const RESUME_MS = 2500;
/** Where the playhead lands when the view turns the page, and where it leaves the page. */
const PAGE_START = 0.12;
const PAGE_END = 0.94;

export type Side = 'left' | 'right';

export class TimeScroll {
  axis: TimeAxis = { scroll: 0, zoom: 0 };
  width = 0;
  following = true;
  #glide = new Glide();
  #touchedAt = 0;
  #rolling = false;

  /** `limits` gives the lowest and highest tick that may stand at the left edge. */
  constructor(private readonly limits: (axis: TimeAxis, width: number) => { min: number; max: number }) {}

  get gliding(): boolean {
    return this.#glide.active;
  }

  set(axis: TimeAxis): void {
    this.axis = axis;
    this.limit();
  }
  limit(): void {
    const { zoom, scroll } = this.axis;
    if (zoom === 0) return;
    const { min, max } = this.limits(this.axis, this.width);
    const limited = clamp(scroll, min, Math.max(min, max));
    if (limited === scroll) return;
    this.axis = { zoom, scroll: limited };
    this.#glide.stop();
  }

  /** The user moves the view, so it stops following until that makes sense again. */
  panTo(axis: TimeAxis, now: number): void {
    this.set(axis);
    this.interrupt(now);
  }
  scrollBy(px: number, now: number): void {
    if (px === 0) return;
    this.#glide.stop();
    this.panTo({ ...this.axis, scroll: this.axis.scroll + px / this.axis.zoom }, now);
  }
  zoomBy(factor: number, x: number, now: number): void {
    this.#glide.stop();
    this.panTo(zoomAround(this.axis, x, factor), now);
  }
  interrupt(now: number): void {
    this.#touchedAt = now;
    if (this.#rolling) this.following = false;
  }

  stop(): void {
    this.#glide.stop();
  }
  throw(pxPerSecond: number): void {
    this.#glide.throw(pxPerSecond);
  }
  easeBy(px: number, now: number): void {
    const from = this.axis.scroll * this.axis.zoom;
    this.#glide.easeTo(from, from + px, now);
  }
  pageTo(tick: number, now: number): void {
    this.easeBy(xOf(this.axis, tick) - this.width * PAGE_START, now);
  }

  /** Every frame. `busy` while a finger is on the view. Returns whether the view moved. */
  frame(playhead: number, rolling: boolean, busy: boolean, now: number, dt: number): boolean {
    const before = this.axis;
    if (this.#glide.active) {
      const { zoom, scroll } = this.axis;
      this.set({ zoom, scroll: this.#glide.step(scroll * zoom, now, dt) / zoom });
    }
    if (rolling !== this.#rolling) this.following = true;
    this.#rolling = rolling;
    if (rolling && !busy) this.#keepUp(playhead, now);
    return before.scroll !== this.axis.scroll;
  }

  #keepUp(playhead: number, now: number): void {
    const x = xOf(this.axis, playhead);
    const visible = x >= 0 && x <= this.width;
    if (!this.following && visible && now - this.#touchedAt > RESUME_MS) this.following = true;
    if (!this.following || this.#glide.active) return;
    if (x < 0 || x > this.width * PAGE_END) this.pageTo(playhead, now);
  }

  /** Where the playhead went while the view does not follow it, or null when nobody needs to know. */
  lost(playhead: number): Side | null {
    if (!this.#rolling || this.following) return null;
    const x = xOf(this.axis, playhead);
    return x < 0 ? 'left' : x > this.width ? 'right' : null;
  }

  tickAt(x: number): number {
    return tickAt(this.axis, x);
  }
}
