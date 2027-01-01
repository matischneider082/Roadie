/** What a finger can do here besides tapping. It is told on the instrument itself after the first notes, each thing once. */
import { createStore, remember, remembered, type Store } from '../store';

/** Each stays for so many notes, and so many come before the first. */
const NOTES = 3;

class Tips {
  #notes: Store<number>;
  constructor(key: string, readonly words: readonly string[]) {
    this.#notes = createStore(Number(remembered(key)) || 0, (notes) => remember(key, String(notes)));
  }
  /** Another note was touched. */
  count(): void {
    if (this.#notes.get() < (this.words.length + 1) * NOTES) this.#notes.set(this.#notes.get() + 1);
  }
  /** What to say now, if anything. */
  now = (): string | undefined => this.words[Math.floor(this.#notes.get() / NOTES) - 1];
}

export const neckTips = new Tips('roadie.neck-tips', [
  'Slide along a string to other frets.', 'Pull across a string to bend it.', 'Sweep over all six to strum.',
]);
export const keysTips = new Tips('roadie.keys-tips', ['Nearer the front edge is louder.']);
