/**
 * Turns raw pointer events into tap, hold, drag and pinch, the same way for mouse, pen and fingers.
 *
 * A finger that has not moved is `pressed`. It becomes a drag when it moves past the slop, a hold when it
 * stays, or a tap when it lifts. A second finger turns a press or a pan into a pinch; when one of the two
 * lifts, the other goes on panning. Knows nothing about what is under the pointer: the handlers decide.
 */
export type PointerKind = 'mouse' | 'touch' | 'pen';

export interface Point2 {
  x: number;
  y: number;
}

export interface Press extends Point2 {
  id: number;
  kind: PointerKind;
  shift: boolean;
  /** Ctrl, or Command on a Mac. */
  ctrl: boolean;
}

export interface GestureHandlers {
  /** A finger went down. Stops anything still gliding. */
  press?(at: Press): void;
  tap(at: Press): void;
  /** Held still. Return true to take the finger as a drag that began here. */
  hold?(at: Press): boolean;
  /** `object` drags keep their finger to themselves; `pan` gives way to a pinch. */
  dragStart(at: Press, to: Point2): 'object' | 'pan';
  drag(to: Point2, from: Point2): void;
  /** `velocity` is in pixels per second. `cancelled` when the system took the finger away. */
  dragEnd(velocity: Point2, cancelled: boolean): void;
  pinchStart?(a: Point2, b: Point2): void;
  pinch?(a: Point2, b: Point2): void;
  pinchEnd?(): void;
  /** After a pinch, the finger that is still down pans on from here. */
  panStart?(at: Point2): void;
}

export const SLOP: Record<PointerKind, number> = { mouse: 4, pen: 6, touch: 10 };
export const HOLD_MS = 420;
/** A finger that rested this long before lifting does not throw. */
const REST_MS = 60;
const SAMPLE_MS = 100;

type State =
  | { name: 'idle' }
  | { name: 'pressed'; press: Press }
  | { name: 'dragging'; press: Press; what: 'object' | 'pan'; origin: Point2 }
  | { name: 'pinching'; ids: [number, number]; press: Press };

export class Gestures {
  #state: State = { name: 'idle' };
  #points = new Map<number, Point2>();
  #samples: { x: number; y: number; at: number }[] = [];
  #holdTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly on: GestureHandlers) {}

  get active(): boolean {
    return this.#state.name !== 'idle';
  }
  /** Something is being dragged, as opposed to the view being panned. */
  get dragging(): boolean {
    return this.#state.name === 'dragging' && this.#state.what === 'object';
  }

  down(press: Press, at: number): void {
    const state = this.#state;
    if (state.name === 'dragging' && state.what === 'object') return; // A resting palm.
    if (state.name === 'pinching') return;
    this.#points.set(press.id, { x: press.x, y: press.y });
    if (state.name === 'idle') {
      this.#state = { name: 'pressed', press };
      this.#samples = [{ x: press.x, y: press.y, at }];
      this.on.press?.(press);
      this.#holdTimer = setTimeout(() => this.#held(), HOLD_MS);
      return;
    }
    clearTimeout(this.#holdTimer);
    if (!this.on.pinchStart) return;
    if (state.name === 'dragging') this.on.dragEnd({ x: 0, y: 0 }, false);
    const ids: [number, number] = [state.press.id, press.id];
    this.#state = { name: 'pinching', ids, press: state.press };
    this.on.pinchStart(this.#points.get(ids[0])!, this.#points.get(ids[1])!);
  }

  move(id: number, x: number, y: number, at: number): void {
    const point = this.#points.get(id);
    if (!point) return;
    point.x = x;
    point.y = y;
    const state = this.#state;
    if (state.name === 'pinching') {
      const [a, b] = state.ids;
      this.on.pinch?.(this.#points.get(a)!, this.#points.get(b)!);
      return;
    }
    if (state.name === 'idle' || state.press.id !== id) return;
    this.#samples.push({ x, y, at });
    if (state.name === 'pressed') {
      const { press } = state;
      if (Math.hypot(x - press.x, y - press.y) < SLOP[press.kind]) return;
      clearTimeout(this.#holdTimer);
      this.#state = { name: 'dragging', press, what: this.on.dragStart(press, { x, y }), origin: press };
      this.on.drag({ x, y }, press);
      return;
    }
    this.on.drag({ x, y }, state.origin);
  }

  up(id: number, at: number, cancelled = false): void {
    const state = this.#state;
    const lifted = this.#points.get(id);
    this.#points.delete(id);
    if (state.name === 'idle' || !lifted) return;
    if (state.name === 'pinching') {
      if (!state.ids.includes(id)) return;
      this.on.pinchEnd?.();
      const other = state.ids[0] === id ? state.ids[1] : state.ids[0];
      const rest = this.#points.get(other);
      if (!rest) return this.#idle();
      const press = { ...state.press, id: other, ...rest };
      this.#samples = [{ ...rest, at }];
      this.#state = { name: 'dragging', press, what: 'pan', origin: { ...rest } };
      this.on.panStart?.({ ...rest });
      return;
    }
    if (state.press.id !== id) return;
    this.#idle();
    if (state.name === 'dragging') this.on.dragEnd(cancelled ? { x: 0, y: 0 } : this.#velocity(at), cancelled);
    else if (!cancelled) this.on.tap(state.press);
  }

  /** Forget every finger, for when the surface goes away. */
  reset(): void {
    if (this.#state.name === 'dragging') this.on.dragEnd({ x: 0, y: 0 }, true);
    if (this.#state.name === 'pinching') this.on.pinchEnd?.();
    this.#idle();
  }

  #idle(): void {
    clearTimeout(this.#holdTimer);
    this.#state = { name: 'idle' };
    this.#points.clear();
  }

  #held(): void {
    if (this.#state.name !== 'pressed') return;
    const { press } = this.#state;
    if (!this.on.hold?.(press)) return;
    this.#state = { name: 'dragging', press, what: 'object', origin: press };
  }

  #velocity(now: number): Point2 {
    const recent = this.#samples.filter((s) => now - s.at <= SAMPLE_MS);
    const first = recent[0];
    const last = recent.at(-1);
    if (!first || !last || now - last.at > REST_MS || last.at - first.at < 8) return { x: 0, y: 0 };
    const seconds = (last.at - first.at) / 1000;
    return { x: (last.x - first.x) / seconds, y: (last.y - first.y) / seconds };
  }
}
