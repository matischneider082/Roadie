/**
 * Finding a sound by what somebody remembers of it. Pure. The songs have rules of their own, in `findSongs.ts`, which
 * the desktop app shares.
 *
 *   100  the name                       50  a word of the instrument in it, or of its kind, begins with it
 *    80  the name begins with it        30  a word of its description does
 *    60  a word of the name does        20  a word of the name or the instrument, with one slip for every five letters
 *
 * Every typed word has to be found somewhere, and the one that fits worst counts. Equals stay in the order of the shelves.
 */
import type { InstrumentInfo, Patch } from '../../core/model';
import { plain, slipsToBeginning } from './findSongs';
import { KINDS, recordingsIn, SHELF_NAMES, type Stock } from './shelves';

const LETTERS_PER_SLIP = 5;
/** Shorter ones begin like a word in nearly every description. */
const LETTERS_FOR_ABOUT = 3;

export interface SoundEntry {
  sound: Patch;
  /** What it is: the recorded instruments in it, or else its kind. */
  what: string;
  /** Where it stands. */
  shelf: string;
  name: string;
  nameWords: string[];
  whatWords: string[];
  aboutWords: string[];
}

/** All sounds in the order of the shelves, the player's own first. Once for a list of sounds, as with the songs. */
export function indexSounds({ catalog, mySounds }: Stock, instruments: readonly Pick<InstrumentInfo, 'id' | 'name'>[]): SoundEntry[] {
  const entry = (sound: Patch, shelf: string): SoundEntry => {
    const recorded = recordingsIn(sound).flatMap((id) => instruments.find((one) => one.id === id)?.name ?? []);
    const kind = SHELF_NAMES[sound.category];
    const name = plain(sound.name);
    return {
      sound,
      what: [...new Set(recorded)].join(', ') || kind,
      shelf,
      name,
      nameWords: name.split(' '),
      whatWords: plain(`${recorded.join(' ')} ${kind}`).split(' '),
      aboutWords: plain(sound.blurb).split(' '),
    };
  };
  return [
    ...mySounds.map((sound) => entry(sound, SHELF_NAMES.mine)),
    ...KINDS.flatMap((kind) => catalog.patches.filter(({ category }) => category === kind).map((sound) => entry(sound, SHELF_NAMES[kind]))),
  ];
}

/** The sounds that fit, best first, and whether the best of them does without a slip. Nothing typed finds all of them. */
export function searchSounds(index: readonly SoundEntry[], typed: string): { found: SoundEntry[]; isSure: boolean } {
  const query = plain(typed);
  if (!query) return { found: [...index], isSure: false };
  const words = query.split(' ');
  const fitting = index
    .map((entry) => ({ entry, score: scoreOf(entry, query, words) }))
    .filter(({ score }) => score > 0)
    .sort((a, b) => b.score - a.score);
  return { found: fitting.map(({ entry }) => entry), isSure: (fitting[0]?.score ?? 0) > 20 };
}

function scoreOf(entry: SoundEntry, query: string, words: readonly string[]): number {
  if (entry.name === query) return 100;
  if (entry.name.startsWith(query)) return 80;
  return Math.min(...words.map((word) => wordScore(entry, word)));
}

function wordScore({ nameWords, whatWords, aboutWords }: SoundEntry, word: string): number {
  const begins = (one: string) => one.startsWith(word);
  if (nameWords.some(begins)) return 60;
  if (whatWords.some(begins)) return 50;
  if (word.length >= LETTERS_FOR_ABOUT && aboutWords.some(begins)) return 30;
  const slips = Math.floor(word.length / LETTERS_PER_SLIP);
  return slips > 0 && [...nameWords, ...whatWords].some((one) => slipsToBeginning(word, one) <= slips) ? 20 : 0;
}

/** Whether each typed word begins one of these, letter by letter. The search for songs also finds what is only like it. */
export function isSpelled(typed: string, text: string): boolean {
  const words = plain(text).split(' ');
  return plain(typed).split(' ').every((word) => words.some((one) => one.startsWith(word)));
}
