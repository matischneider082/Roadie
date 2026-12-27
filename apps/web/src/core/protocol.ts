/** Messages between the page and the AudioWorklet that runs the engine. */
import type { Bytes } from './wasm';

/** One MIDI message travels as a plain number, the cheapest thing a port can carry. */
export const packMidi = (status: number, data1: number, data2: number): number =>
  status | (data1 << 8) | (data2 << 16);

export type ToEngine =
  | number
  /** A JSON array of `EngineCmd`, as the session wrote it. */
  | { type: 'commands'; json: Bytes }
  /**
   * What the player did when they heard the sound that was made for this moment of `AudioContext` time.
   * Notes are recorded where they were heard, which is a while before the place the engine is at.
   */
  | { type: 'answer'; heard: number; what: Deed }
  /** The same from somebody else's computer. Any the engine cannot read are answered with `refused`. */
  | { type: 'foreignCommands'; json: Bytes }
  /** Go to where a position that moves by itself is by now, and play from there. */
  | { type: 'follow'; moving: MovingPosition }
  /** Stop there, and follow no longer. */
  | { type: 'standStill'; tick: number }
  /**
   * Play faster by this share of the tempo, or slower if it is negative, until the `AudioContext` says
   * `until`. Then the tempo is `bpm` again.
   */
  | { type: 'lean'; bpm: number; by: number; until: number }
  /**
   * Report events as soon as they happen, not 60 times a second, and at the place the engine is at. Whoever
   * asks for this works out by themselves what was heard.
   */
  | { type: 'eager' }
  /** Fence practice events off from ordinary recording and Capture. */
  | { type: 'practice'; active: boolean }
  | Touch
  | { type: 'midiLost' }
  /** An instrument is about to arrive through this port, as `InstrumentPiece`s. */
  | { type: 'instrument'; port: MessagePort }
  /** Free an instrument's memory. `id` is UTF-8, as worklets cannot encode text. */
  | { type: 'forgetInstrument'; id: Bytes }
  /** Hands a status buffer back for reuse. The engine sends no status while the page holds all. */
  | { type: 'recycle'; status: Float64Array<ArrayBuffer> }
  | { type: 'close' };

/** All port traffic except empty status buffers must stay in order with live MIDI. */
export const fencesMidi = (message: ToEngine): boolean => typeof message === 'number' || message.type !== 'recycle';

export type Touch =
  | { type: 'touchOn'; id: number; key: number; vel: number; string: number }
  | { type: 'touchBend'; id: number; semis: number }
  | { type: 'touchOff'; id: number };

/** Something the player does: a MIDI message, a touch, or a button. */
export type Deed = number | Touch | { type: 'commands'; json: Bytes };

export const isDeed = (message: ToEngine): message is Deed =>
  typeof message === 'number' || message.type === 'commands' || message.type.startsWith('touch');

export type FromEngine =
  | { type: 'ready' }
  /** About 60 times a second. `events` is a JSON array of `EngineEvent`, or null if there are none. */
  | {
      type: 'tick';
      events: Bytes | null;
      status: Float64Array<ArrayBuffer> | null;
      /** The `AudioContext` time at which the position in `status` is due. */
      at: number;
      /** Only for practice batches. Context time corresponding to engine frame zero. */
      origin?: number;
    }
  /** Foreign commands were not understood, and none of them was carried out. UTF-8. */
  | { type: 'refused'; reason: Bytes }
  /** The engine panicked and will stay silent. UTF-8. */
  | { type: 'crash'; reason: Bytes };

/** At `tick` when the `AudioContext` says `at`, going on from there. Times are in seconds. */
export interface MovingPosition {
  tick: number;
  at: number;
  ticksPerSecond: number;
  /** The stretch that repeats, for a position that starts inside or before it. */
  loop: { start: number; end: number } | null;
}

/** From a worker to the engine: a pack's header, then its samples cut into pieces, then null. */
export type InstrumentPiece = Bytes | null;
/** The engine's answers: one `next` for each piece it has taken in, and how it ended. */
export type InstrumentAnswer = 'next' | 'installed' | { refused: Bytes };

export interface EngineOptions {
  module: WebAssembly.Module;
  midi?: SharedArrayBuffer;
}

export const PROCESSOR_NAME = 'roadie-engine';
