/** How far each string swings, from 0 to 1: with how hard it was struck, and dying away with it. */
import type { StringLive } from '../../core/types/StringLive';

/** A swing opens this fast. */
const OPENS_MS = 40;
/** A string whose guitar does not tell how it rings dies away by itself, to a third in this time. */
const FADES_MS = 2600;
/** The level is 1 where there is none; below this it is one. */
const TELLS = 0.995;

/** Guitars are picked softly, and what is soft can be heard well enough. */
const loudness = ({ vel, level }: StringLive): number => Math.sqrt((Math.min(127, vel) / 127) * Math.min(1, Math.max(0, level)));

export class Swing {
  /** By string number, 1 to 6. */
  readonly width: number[] = [0, 0, 0, 0, 0, 0, 0];
  #since: number[] = [];
  #key: number[] = [];
  #tells = false;
  #last = 0;

  /** `now` is in milliseconds. */
  update(strings: readonly StringLive[], now: number): void {
    const step = Math.min(1, (now - this.#last) / OPENS_MS);
    this.#last = now;
    strings.forEach((live, i) => {
      const string = i + 1;
      if (!live.on) {
        this.width[string] = 0;
        this.#key[string] = -1;
        return;
      }
      const struck = live.key * 128 + live.vel;
      if (this.#key[string] !== struck) {
        this.#key[string] = struck;
        this.#since[string] = now;
      }
      if (live.level < TELLS) this.#tells = true;
      const fade = this.#tells ? 1 : Math.exp((this.#since[string]! - now) / FADES_MS);
      const aim = loudness(live) * fade;
      const at = this.width[string]!;
      this.width[string] = aim > at ? at + (aim - at) * step : aim;
    });
  }
}
