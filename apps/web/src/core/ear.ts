/**
 * What the page and the tuner's AudioWorklet share: messages, and how to read the core's answers.
 * The layouts are documented in `crates/rh-wasm/src/tuner.rs`.
 *
 * Runs in the worklet too, so nothing here may rely on anything a worklet lacks.
 */
import type { CoreExports } from './wasm';

/** The part of the core that `crates/rh-wasm/src/tuner.rs` adds. */
export interface TunerExports extends CoreExports {
  rh_finder_new(sampleRate: number): number;
  rh_finder_free(finder: number): void;
  rh_finder_range(finder: number, lowest: number, highest: number): void;
  rh_finder_input(finder: number): number;
  rh_finder_feed(finder: number, frames: number): number;
  rh_finder_heard(finder: number): number;

  rh_tuner_new(): number;
  rh_tuner_free(tuner: number): void;
  rh_tuner_configure(tuner: number, len: number): number;
  rh_tuner_forget(tuner: number): void;
  rh_tuner_hear_guitar(tuner: number, len: number, now: number): number;
  rh_tuner_hear_sound(
    tuner: number,
    level: number,
    pluck: number,
    hz: number,
    clarity: number,
    now: number,
  ): void;
  rh_tuner_reading(tuner: number, now: number): number;
  rh_tuner_reading_len(): number;
  rh_tuner_hint(tuner: number): number;
  rh_tuner_lowest(tuner: number): number;
  rh_tuner_highest(tuner: number): number;
  rh_tuner_facts(): number;
}

export const EAR_NAME = 'roadie-ear';
/** Longest block `rh_finder_feed` takes. */
export const MAX_FRAMES = 1024;
/** Level, pluck, hertz, clarity. */
export const HEARD_LEN = 4;

export interface EarOptions {
  timed?: boolean;
  module: WebAssembly.Module;
  lowest: number;
  highest: number;
}

export type ToEar = { type: 'range'; lowest: number; highest: number } | { type: 'close' };

export type FromEar =
  | { type: 'ready' }
  /** What was heard, 50 times a second. */
  | Float64Array<ArrayBuffer>
  /** The microphone delivers nothing but zeros, or does so no longer. */
  | { type: 'silent'; silent: boolean }
  /** The core panicked and will not hear anything more. UTF-8. */
  | { type: 'crash'; reason: Uint8Array<ArrayBuffer> };

export type Accidental = '' | '♯' | '♭';

/** How a note is written, in parts, so that the letter can be drawn large. */
export interface NoteName {
  /** Empty when there is no note. */
  letter: string;
  accidental: Accidental;
  /** The low E of a guitar is E2. */
  octave: number;
}

export interface StringReading {
  /** The note of the open string. */
  note: NoteName;
  /** False until this string has been heard. */
  known: boolean;
  /** Sounding right now. */
  live: boolean;
  inTune: boolean;
  /** Distance from its target when last heard. */
  cents: number;
}

export interface TunerReading {
  source: 'guitar' | 'microphone';
  /**
   * `waiting`: nothing to show yet. `off`: not where it should be. `close`: right, but not yet for
   * long enough, see `hold`.
   */
  state: 'waiting' | 'off' | 'close' | 'inTune';
  /** 1 to 6, or 0 when there is none or it does not matter. */
  string: number;
  /** The note to reach. */
  note: NoteName;
  /** Measured frequency; 0 when nothing has been heard. */
  hz: number;
  targetHz: number;
  /** Distance from the target, eased like a needle. Beyond 100 it is off by whole semitones. */
  cents: number;
  /** Strobe position in turns, 0 to 1: still when in tune, rising while sharp. */
  strobe: number;
  /** What to do, in a word: "Tighten", "Loosen" or nothing. */
  turn: string;
  /** How much of the time needed at the right pitch has passed, 0 to 1. */
  hold: number;
  /** For a meter, 0 to 1. */
  level: number;
  /** Seconds since the string was last heard, for fading the needle. */
  age: number;
  /** A sentence for the player, or nothing. */
  hint: string;
  /** The whole guitar at a glance; index 0 is string 1, the high e. */
  strings: StringReading[];
  allInTune: boolean;
}

/** Texts and numbers from the core that never change. */
export interface TunerFacts {
  /** What to do, by number. */
  turns: string[];
  reference: [number, number];
  /** Cents for each string, string 1 first. */
  sweetened: number[];
}

const STRINGS_AT = 17;
const STRING_LEN = 7;
export const READING_LEN = STRINGS_AT + 6 * STRING_LEN;

const STATES: readonly TunerReading['state'][] = ['waiting', 'off', 'close', 'inTune'];
const ACCIDENTALS: readonly Accidental[] = ['', '♯', '♭'];

const noName = (): NoteName => ({ letter: '', accidental: '', octave: 0 });

export function emptyReading(): TunerReading {
  const string = (): StringReading => ({ note: noName(), known: false, live: false, inTune: false, cents: 0 });
  return {
    source: 'guitar',
    state: 'waiting',
    string: 0,
    note: noName(),
    hz: 0,
    targetHz: 0,
    cents: 0,
    strobe: 0,
    turn: '',
    hold: 0,
    level: 0,
    age: 0,
    hint: '',
    strings: Array.from({ length: 6 }, string),
    allInTune: false,
  };
}

/** Two numbers that say which hint it is. The text only has to be fetched when they change. */
export const hintKey = (block: Float64Array): number => (block[14] ?? 0) * 1000 + (block[15] ?? 0);

/** Overwrites `into` except for `hint`, creating nothing: this runs 60 times a second. */
export function readReading(block: Float64Array, facts: TunerFacts, into: TunerReading): void {
  const at = (i: number) => block[i] ?? 0;
  into.source = at(0) === 1 ? 'microphone' : 'guitar';
  into.state = STATES[at(1)] ?? 'waiting';
  into.string = at(2);
  readName(block, 3, into.note);
  into.hz = at(6);
  into.targetHz = at(7);
  into.cents = at(8);
  into.strobe = at(9);
  into.turn = facts.turns[at(10)] ?? '';
  into.hold = at(11);
  into.level = at(12);
  into.age = at(13);
  into.allInTune = at(16) !== 0;
  for (let i = 0; i < into.strings.length; i++) {
    const string = into.strings[i]!;
    const from = STRINGS_AT + i * STRING_LEN;
    readName(block, from, string.note);
    string.known = at(from + 3) !== 0;
    string.live = at(from + 4) !== 0;
    string.inTune = at(from + 5) !== 0;
    string.cents = at(from + 6);
  }
}

function readName(block: Float64Array, from: number, into: NoteName): void {
  const letter = block[from] ?? 0;
  into.letter = letter === 0 ? '' : String.fromCharCode(letter);
  into.accidental = ACCIDENTALS[block[from + 1] ?? 0] ?? '';
  into.octave = block[from + 2] ?? 0;
}
