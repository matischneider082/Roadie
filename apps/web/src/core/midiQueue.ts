/**
 * One writer on the page, one reader on the audio thread. Only the cursors need atomics:
 * publish a complete slot before the reader takes it, release it after reading both words.
 * Neither side waits. A full queue uses the ordinary port, even for note-offs.
 */
const CAPACITY = 256;
const WRITE = 0;
const READ = 1;
const HEADER = 2;
const MASK = CAPACITY - 1;

export class MidiQueue {
  readonly #cursors: Int32Array;
  readonly #slots: Float64Array;
  // Count port messages on each side. A note must never overtake a start, stop or disconnect.
  #sequence = 0;

  static create(): SharedArrayBuffer | undefined {
    if (!globalThis.crossOriginIsolated || typeof SharedArrayBuffer === 'undefined') return;
    return new SharedArrayBuffer(HEADER * 4 + CAPACITY * 16);
  }

  constructor(buffer: SharedArrayBuffer) {
    this.#cursors = new Int32Array(buffer, 0, HEADER);
    this.#slots = new Float64Array(buffer, HEADER * 4);
  }

  portMessage(): void {
    // 24 bits of MIDI and 28 bits of sequence fit exactly in a double.
    this.#sequence = (this.#sequence + 1) & 0xfff_ffff;
  }

  push(midi: number, heard: number | null): boolean {
    const write = Atomics.load(this.#cursors, WRITE);
    const next = (write + 1) & MASK;
    if (next === Atomics.load(this.#cursors, READ)) return false;
    this.#slots[write * 2] = this.#sequence * 0x100_0000 + (midi & 0xff_ffff);
    this.#slots[write * 2 + 1] = heard ?? NaN;
    Atomics.store(this.#cursors, WRITE, next);
    return true;
  }

  drain(play: (midi: number, heard: number) => void): void {
    const start = Atomics.load(this.#cursors, READ);
    let read = start;
    // A fixed snapshot bounds work per callback even if the producer never stops.
    const end = Atomics.load(this.#cursors, WRITE);
    if (read === end) return;
    while (read !== end) {
      const packet = this.#slots[read * 2]!;
      if (Math.floor(packet / 0x100_0000) !== this.#sequence) break;
      play(packet & 0xff_ffff, this.#slots[read * 2 + 1]!);
      read = (read + 1) & MASK;
    }
    if (read !== start) Atomics.store(this.#cursors, READ, read);
  }
}
