/** What the tuner says, in plain words. Decides nothing about pitch: that is all in the reading. */
import type { MidiLink } from '../../core/midi';
import type { AudioState } from '../../core/audio';
import type { StringChoice, StringReading, TunerReading, TunerState } from '../../core/tuner';

export interface Instruction {
  /** One or two words to read from across the room; empty when only a sentence will do. */
  word: string;
  /** A sentence for the player, or nothing. */
  detail: string;
}

/** What was heard last came from the guitar or the microphone, whichever was used then. Now it says nothing. */
export const heardFrom = (source: TunerReading['source'], reading: TunerReading): TunerReading =>
  reading.source === source ? reading : { ...reading, state: 'waiting', turn: '', hint: '' };

/**
 * Straight after plugging in, the switch on the guitar is not known, and with it which string a note comes
 * from. A note's name could then stand under the wrong string, so nothing is shown until a few were played.
 */
export function unlessSure(reading: TunerReading, isSure: boolean): TunerReading {
  if (isSure) return reading;
  return {
    ...reading,
    state: 'waiting',
    turn: '',
    string: 0,
    allInTune: false,
    // When nothing arrives at all, that is the more useful thing to say.
    hint: asksForMicrophone(reading) ? reading.hint : 'Play a few notes first. They show the tuner which string is which.',
    strings: reading.strings.map((string) => ({ ...string, known: false, live: false, inTune: false })),
  };
}

/** What to do now. */
export function instruction(reading: TunerReading, choice: StringChoice): Instruction {
  const { source, state, hint, turn, allInTune, strings } = reading;
  if (state === 'inTune') return { word: allInTune ? 'All six are in tune' : 'In tune', detail: '' };
  if (state !== 'waiting') {
    const fretted = /^That sounds like fret \d+\./.exec(hint);
    if (fretted) return { word: 'Pluck the open string', detail: fretted[0] };
    return { word: turn || (hint ? '' : 'Almost'), detail: hint };
  }
  if (hint) return inTwo(hint);
  if (choice === 'chromatic') return { word: 'Play one note', detail: '' };
  if (choice !== 'auto') return { word: 'Pluck this string', detail: '' };
  if (strings.filter(({ live }) => live).length >= STRUMMED) return { word: 'Let them ring', detail: '' };
  if (allInTune) return { word: 'All six are in tune', detail: '' };
  return { word: 'Pluck a string', detail: source === 'guitar' ? 'Or strum all six to see which ones need you.' : '' };
}

/** From this many strings on it was a chord, and the tuner waits until it can compare them. */
const STRUMMED = 3;
/** Longer sentences are not for reading across a room. */
const SHORT = 36;

/** A short first sentence is the headline, the rest explains it. */
function inTwo(hint: string): Instruction {
  const end = hint.indexOf('. ');
  return end < 0 || end > SHORT ? { word: '', detail: hint } : { word: hint.slice(0, end), detail: hint.slice(end + 2) };
}

/**
 * Keeps words in place that would otherwise flicker, with a string right at the edge of being in tune.
 * New ones about the same string have to hold for a moment. Good news does not wait.
 */
export class SteadyWords {
  #shown = '';
  #string = -1;
  #next = { text: '', since: 0 };

  /** `now` is in milliseconds. */
  settle(text: string, string: number, now: number): string {
    const isNews = string !== this.#string || text === 'In tune' || text === 'All six are in tune';
    if (isNews || text === this.#shown) {
      this.#shown = text;
      this.#string = string;
      this.#next.text = text;
    } else if (text !== this.#next.text) {
      this.#next = { text, since: now };
    } else if (now - this.#next.since >= PATIENCE_MS) {
      this.#shown = text;
    }
    return this.#shown;
  }
}
const PATIENCE_MS = 120;

/** Whether the hint is one that a microphone would solve, and nothing else is there to see. */
export const asksForMicrophone = ({ source, state, hint }: TunerReading): boolean =>
  source === 'guitar' && state === 'waiting' && hint.includes('use the microphone');

/** Below this a tenth of a cent can be followed; above, the digit would only flicker. */
const FINE_BELOW = 10;

/**
 * The distance as a number and what it counts, "8" and "cents low". The guitar itself measures no finer than about half a
 * cent, so tenths are only for the microphone. Nearly a semitone away and further, cents would be a riddle.
 */
export function distance(cents: number, source: TunerReading['source']): { number: string; unit: string } {
  const far = Math.abs(cents);
  const side = cents < 0 ? 'low' : 'high';
  if (far >= A_SEMITONE) return { number: String(semitones(far)), unit: `${semitoneWord(far)} ${side}` };
  const number = far.toFixed(source === 'microphone' && far < FINE_BELOW ? 1 : 0);
  if (Number(number) === 0) return { number, unit: 'cents' };
  return { number, unit: `${number === '1' ? 'cent' : 'cents'} ${side}` };
}

const A_SEMITONE = 95;
const semitones = (cents: number) => Math.max(1, Math.round(cents / 100));
const semitoneWord = (cents: number) => (semitones(cents) === 1 ? 'semitone' : 'semitones');

/** The last thing known about a string, short enough for its end. */
export function stringWords({ known, inTune, cents }: Pick<StringReading, 'known' | 'inTune' | 'cents'>): string {
  if (!known) return 'Not heard yet';
  if (inTune) return 'In tune';
  const side = cents < 0 ? 'low' : 'high';
  const far = Math.abs(cents);
  if (far >= A_SEMITONE) return `${semitones(far)} ${semitoneWord(far)} ${side}`;
  return `${Math.max(1, Math.round(far))} ${side}`;
}

/** What a button in the middle of the tuner can do about trouble. */
export type Remedy = 'start' | 'listenAgain' | 'useMicrophone' | 'useGuitar';

export interface Trouble {
  title: string;
  text: string;
  remedies: readonly Remedy[];
  /** Usually over in a blink, so not worth showing at once. */
  late?: boolean;
}

/** Why nothing can be heard yet, or null when the tuner is listening. */
export function trouble(tuner: TunerState, link: MidiLink, audio: AudioState): Trouble | null {
  return tuner.source === 'microphone' ? microphoneTrouble(tuner) : guitarTrouble(link, audio);
}

function microphoneTrouble({ mic, message }: TunerState): Trouble | null {
  if (mic === 'asking') {
    return {
      title: 'Allow the microphone',
      text: 'The browser is asking at the top of the window. The sound stays on this computer and is not kept.',
      remedies: ['useGuitar'],
      late: true,
    };
  }
  if (mic === 'failed') {
    return { title: 'The microphone cannot be used', text: message ?? '', remedies: ['listenAgain', 'useGuitar'] };
  }
  return null;
}

function guitarTrouble(link: MidiLink, audio: AudioState): Trouble | null {
  if (audio.state === 'failed') return { title: 'There is no sound', text: audio.message ?? '', remedies: ['start'] };
  if (audio.state === 'off') return { title: 'Sound is paused', text: 'The guitar is heard once it runs again.', remedies: ['start'] };
  switch (link.state) {
    case 'connected':
      return null;
    case 'none':
      return {
        title: 'Plug in your guitar',
        text: 'Connect the USB-C cable, or let the tuner listen through a microphone.',
        remedies: ['useMicrophone'],
      };
    case 'askPermission':
      return {
        title: 'Allow your guitar',
        text: 'The browser will ask about MIDI devices. Choose Allow.',
        remedies: ['start', 'useMicrophone'],
      };
    case 'busy':
      return {
        title: 'The guitar is busy',
        text: link.message ?? 'Another program is using it. Close that program, then try again.',
        remedies: ['start', 'useMicrophone'],
      };
    case 'denied':
    case 'unsupported':
      return {
        title: 'The browser cannot reach your guitar',
        text: link.message ?? 'Tune by microphone instead.',
        remedies: ['useMicrophone'],
      };
  }
}
