/** What every drawn neck has in common, the large one and the strip: it follows the guitar and draws only what changed. */
import type { EngineStatus } from '../../core/model';
import { drawNeck, type NeckPicture } from './drawNeck';
import { notesOnNeck, type NeckSetup } from './neckNotes';
import { neckShape, type NeckPlace, type NeckShape } from './neckShape';
import { Swing } from './swing';

/** With less movement every string that sounds keeps this width. */
const STILL = 0.55;

export class NeckPainter {
  shape: NeckShape | null = null;
  #letters: number | undefined;
  #swing = new Swing();
  #drawn = '';

  /** `letters` as in `NeckPicture`. */
  place(width: number, height: number, place: NeckPlace, letters?: number): void {
    this.shape = neckShape(width, height, place);
    this.#letters = letters;
    this.#drawn = '';
  }

  /** Before every refresh of the screen. `more` is what else is written on the neck. */
  frame(
    g: CanvasRenderingContext2D, status: Pick<EngineStatus, 'strings' | 'keys'>, setup: NeckSetup, now: number, isCalm: boolean,
    more: Pick<NeckPicture, 'typed' | 'marked' | 'tip' | 'hasAllNumbers' | 'due'> = {},
  ): void {
    const { shape } = this;
    if (!shape) return;
    const notes = notesOnNeck(status, setup);
    this.#swing.update(status.strings, now);
    // In quarters of a pixel: nobody sees less.
    const steps = shape.spacing * 1.4;
    const swing = this.#swing.width.map((width) => (isCalm ? (width > 0 ? STILL : 0) : Math.round(width * steps) / steps));
    const picture = JSON.stringify([notes, setup.tuning, swing, more]);
    if (picture === this.#drawn) return;
    this.#drawn = picture;
    drawNeck(g, { shape, tuning: setup.tuning, notes, swing, letters: this.#letters, ...more });
  }
}
