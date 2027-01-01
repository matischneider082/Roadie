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

/** The string that somebody holds, or 0. */
export const heldString = (choice: StringChoice): number => (typeof choice === 'object' ? choice.string : 0);

/** What was heard last came from the guitar or the microphone, whichever was used then. Now it says nothing. */
export const heardFrom = (source: TunerReading['source'], reading: TunerReading): TunerReading =>
  reading.source === source ? reading : { ...reading, state: 'waiting', turn: '', hint: '' };

/**
 * Straight after plugging in, the switch on the guitar is not known, and with it which string a note comes
 * from. A note's name could then stand under the wrong string, so nothing is shown until a few were played.
 * `held` is the string that somebody already holds, or 0.
 */
export function unlessSure(reading: TunerReading, isSure: boolean, held = 0): TunerReading {
  if (isSure) return reading;
  const then = held > 0 ? ` After that you tune string ${held}.` : '';
  return {
    ...reading,
    state: 'waiting',
    turn: '',
    string: 0,
    allInTune: false,
    // When nothing arrives at all, that is the more useful thing to say.
    hint: asksForMicrophone(reading) ? reading.hint : `Play a few notes first. They show the tuner which string is which.${then}`,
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
    // Another string than the one that is held says nothing about its peg.
    if (hint && !turn && state === 'off') return inTwo(hint);
    return { word: turn || 'Almost', detail: hint };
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

/** The headline and its sentence as one text, to be settled together, and back. */
export const inOne = ({ word, detail }: Instruction): string => (detail ? `${word}\n${detail}` : word);
export function inLines(text: string): Instruction {
  const [word = '', detail = ''] = text.split('\n');
  return { word, detail };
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

/** What is read aloud: who looks sees the note, the distance and the advice at a glance, who listens needs them in one sentence. */
function spoken(reading: TunerReading, { word, detail }: Instruction): string {
  const { state, turn, allInTune, string, note, cents, source } = reading;
  const isRight = state === 'inTune';
  if (state === 'waiting' || (isRight && allInTune) || !(isRight || turn || state === 'close')) {
    return [word, detail.replace(/\.$/, '')].filter(Boolean).map((sentence) => `${sentence}.`).join(' ');
  }
  const sharp = { '': '', '♯': ' sharp', '♭': ' flat' }[note.accidental];
  const name = string > 0 ? `String ${string}, ${note.letter}${sharp}` : `${note.letter}${sharp} ${note.octave}`;
  if (isRight) return `${name}, in tune.`;
  const { number, unit } = distance(cents, source);
  return `${name}, ${number} ${unit}, ${word.toLowerCase()}.${detail && ` ${detail}`}`;
}

/** Decides when something new is read aloud: another string and good news at once, the way of a peg only now and then. */
export class Speaker {
  #said = '';
  #saidAt = -Infinity;
  /** The last sentence was about a string. */
  #saidOfString = false;
  #about = '';
  #since = 0;

  /** What stands to be read aloud. `now` is in milliseconds. */
  say(reading: TunerReading, words: Instruction, now: number): string {
    const isWaiting = reading.state === 'waiting';
    // Between two strings there is always a pause, which is no news.
    if (isWaiting && !reading.hint && this.#saidOfString) return this.#said;
    const text = spoken(reading, words);
    const about = isWaiting ? text : `${reading.string} ${reading.state === 'inTune'}`;
    if (about !== this.#about) {
      this.#about = about;
      this.#since = now;
    }
    const isNews = this.#since > this.#saidAt;
    const isSettled = isWaiting || reading.state === 'inTune' || now - this.#since >= SETTLED_MS;
    if (text !== this.#said && isSettled && (isNews || now - this.#saidAt >= PAUSE_MS)) {
      this.#said = text;
      this.#saidAt = now;
      this.#saidOfString = !isWaiting;
    }
    return this.#said;
  }
}
/** A string that has just been plucked still wavers. */
const SETTLED_MS = 400;
/** Between two sentences about the same string, long enough to hear one of them out. */
const PAUSE_MS = 2000;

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

/** Where there is no room for the number, which stands large above. */
export const farWords = (cents: number): string => `Far too ${cents < 0 ? 'low' : 'high'}`;

/**
 * Tells a keyboard from a guitar while it is open which string a note comes from. A guitar has given itself away
 * long before more notes were played than it has open strings.
 */
export class DifferentKeys {
  #before: readonly number[] = [0, 0, 0, 0];
  #played = new Set<number>();

  /** `keys` are those that sound now, a bit for each. True once there were too many for a guitar. */
  hear(keys: readonly number[]): boolean {
    keys.forEach((word, i) => {
      for (let fresh = word & ~this.#before[i]!; fresh !== 0; fresh &= fresh - 1) this.#played.add(32 * i + 31 - Math.clz32(fresh & -fresh));
    });
    this.#before = [...keys];
    return this.#played.size > STRINGS;
  }
}
const STRINGS = 6;

/** What a button in the middle of the tuner can do about trouble. */
export type Remedy = 'start' | 'listenAgain' | 'useMicrophone' | 'useGuitar' | 'allowGuitar' | 'anyNote' | 'chooseMicrophone' | 'stopSong';

export interface Trouble {
  title: string;
  text: string;
  remedies: readonly Remedy[];
  /** Usually over in a blink, so not worth showing at once. */
  late?: boolean;
}

/** What else there is to know about whoever wants to tune. */
export interface Around {
  /** Notes arrive, but none of them belongs to a string. */
  isStringless?: boolean;
  isPlaying?: boolean;
  /** In somebody else's session only the host can stop the song. */
  mayStop?: boolean;
}

/** Why nothing can be heard yet, or null when the tuner is listening. */
export function trouble(tuner: TunerState, link: MidiLink, audio: AudioState, around: Around = {}): Trouble | null {
  return tuner.source === 'microphone' ? microphoneTrouble(tuner, around) : guitarTrouble(link, audio, around);
}

const MICROPHONE = 'Tune with a microphone';

function microphoneTrouble({ mic, message, inputs = [] }: TunerState, { isPlaying, mayStop }: Around): Trouble | null {
  if (mic === 'off') {
    return {
      title: MICROPHONE,
      text: 'It only listens while the tuner is open. The sound stays on this device and is not kept.',
      remedies: ['useMicrophone', 'useGuitar'],
    };
  }
  if (mic === 'asking') {
    return {
      title: 'Allow the microphone',
      text: 'The browser is asking at the top of the window. The sound stays on this device and is not kept.',
      remedies: ['useGuitar'],
      late: true,
    };
  }
  if (mic === 'failed') {
    return { title: 'The microphone cannot be used', text: message ?? '', remedies: ['listenAgain', 'useGuitar'] };
  }
  if (message?.includes('silent')) {
    const hasOthers = inputs.length > 1;
    return {
      title: 'This microphone is silent',
      text: `Check that it is not muted, or ${hasOthers ? 'choose' : 'plug in'} another one.`,
      remedies: hasOthers ? ['chooseMicrophone'] : [],
    };
  }
  if (isPlaying && mayStop) {
    return { title: 'Stop the song first', text: 'The microphone hears the loudspeaker as well as your guitar.', remedies: ['stopSong'] };
  }
  return null;
}

function guitarTrouble(link: MidiLink, audio: AudioState, { isStringless }: Around): Trouble | null {
  if (audio.state === 'failed') return { title: 'There is no sound', text: audio.message ?? '', remedies: ['start'] };
  if (audio.state === 'off') return { title: 'Sound is paused', text: 'The guitar is heard once it runs again.', remedies: ['start'] };
  switch (link.state) {
    case 'connected':
      if (!isStringless) return null;
      return {
        title: 'This controller has no strings to tune',
        text: 'A MIDI guitar can be tuned here if it sends each string on a channel of its own.',
        remedies: ['anyNote'],
      };
    case 'none':
      return {
        title: MICROPHONE,
        text: 'A MIDI guitar measures its own strings, and can be plugged in instead.',
        remedies: ['useMicrophone'],
      };
    case 'askPermission':
      return {
        title: MICROPHONE,
        text: 'A MIDI guitar measures its own strings. The browser asks before Roadie may hear it: choose Allow.',
        remedies: ['useMicrophone', 'allowGuitar'],
      };
    case 'busy':
      return {
        title: `${link.name ?? 'The MIDI controller'} is busy`,
        text: link.message ?? 'Another program is using it. Close that program, then try again.',
        remedies: ['start', 'useMicrophone'],
      };
    case 'denied':
    case 'unsupported':
      return {
        title: MICROPHONE,
        text: link.message ?? 'This browser does not let Roadie hear a MIDI guitar.',
        remedies: ['useMicrophone'],
      };
  }
}
