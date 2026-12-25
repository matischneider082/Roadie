import type { Patch } from '../../core/model';
import type { Studio } from '../../core/studio';

export type Edit = (sound: Patch) => Patch;

/** One change per picture is all the eye and the ear can follow. */
const EVERY_MS = 16;

/**
 * Turns the movements of knobs into changes of a track's sound: no more often than makes sense, and the last
 * one always. Several knobs may move at once. All of it is one step to undo until `end`.
 */
export class SoundEdit {
  #stage: Pick<Studio, 'view' | 'dispatch'>;
  #track: number;
  #waiting: Edit[] = [];
  #timer: ReturnType<typeof setTimeout> | undefined;
  #last = -Infinity;

  constructor(stage: Pick<Studio, 'view' | 'dispatch'>, track: number) {
    this.#stage = stage;
    this.#track = track;
  }

  change(edit: Edit): void {
    this.#waiting.push(edit);
    if (this.#timer !== undefined) return;
    const wait = this.#last + EVERY_MS - performance.now();
    if (wait <= 0) this.#flush();
    else this.#timer = setTimeout(() => this.#flush(), wait);
  }

  /** The gesture is over. */
  end(): void {
    this.#flush();
    this.#stage.dispatch({ type: 'endGesture' });
  }

  /** Something else than a knob: a step of its own. */
  step(edit: Edit): void {
    this.end();
    this.change(edit);
    this.end();
  }

  #flush(): void {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    const edits = this.#waiting;
    this.#waiting = [];
    const sound = this.#stage.view.project.tracks.find(({ id }) => id === this.#track)?.patch;
    if (!sound || edits.length === 0) return;
    this.#last = performance.now();
    this.#stage.dispatch({ type: 'setSound', track: this.#track, patch: edits.reduce((so, edit) => edit(so), sound) });
  }
}
