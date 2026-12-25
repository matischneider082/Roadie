/** Lets edited notes be heard: short ones for editing, held ones for the keys on the left. */
import { PREVIEW_TOUCH } from '../../core/session';
import type { Studio } from '../../core/studio';

/** Heard, but neither recorded nor offered by Capture. Fingers on the screen use smaller ids. */
const FIRST_ID = PREVIEW_TOUCH;
const SHORT_MS = 260;

export type SoundHost = Pick<Studio, 'touchOn' | 'touchOff' | 'status'>;

export class Sounder {
  readonly keys = new Set<number>();
  #held = new Map<number, { id: number; timer: ReturnType<typeof setTimeout> | undefined }>();
  #next = 0;

  constructor(
    private readonly host: SoundHost,
    private readonly changed: () => void,
  ) {}

  /** Whatever sounds during a take would be recorded. */
  get #allowed(): boolean {
    const { state } = this.host.status;
    return state !== 'recording' && state !== 'waiting' && state !== 'countIn';
  }

  press(key: number, vel = 90): void {
    if (!this.#allowed || this.keys.has(key)) return;
    const id = FIRST_ID + (this.#next++ % 64);
    this.#held.set(key, { id, timer: undefined });
    this.keys.add(key);
    this.host.touchOn(id, key, vel, 0);
    this.changed();
  }
  release(key: number): void {
    const held = this.#held.get(key);
    if (!held) return;
    clearTimeout(held.timer);
    this.#held.delete(key);
    this.keys.delete(key);
    this.host.touchOff(held.id);
    this.changed();
  }
  /** A handful of notes at most: more would be noise. */
  tap(notes: readonly { key: number; vel: number }[]): void {
    this.silence();
    for (const { key, vel } of notes.slice(0, 6)) {
      this.press(key, vel);
      const held = this.#held.get(key);
      if (held) held.timer = setTimeout(() => this.release(key), SHORT_MS);
    }
  }
  silence(): void {
    for (const key of [...this.#held.keys()]) this.release(key);
  }
}
