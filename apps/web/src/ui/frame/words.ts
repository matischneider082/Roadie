/**
 * What the words in the bars and on the pages stand for, in one line each: for the help, and for the tips of the bars.
 * Only those that do not say it themselves.
 */
import { granted, isSilent, type Jam } from '../../core/jam';
import type { IconName } from '../controls';
import { keysFor } from '../jam/keys';
import type { ViewName } from '../selection';

/** A view, or what stands in its place: `listen` is what somebody has who may only listen. */
export type Page = ViewName | 'board' | 'learn' | 'listen' | 'tuner';
/** With the glyph that stands beside the word on the page, or in its place. */
export type Word = readonly [word: string, means: string, picture?: IconName];

/** What stands around every page. */
export const BARS = {
  Capture: 'Keep what you just played, even if you were not recording',
  Cycle: 'Repeat the marked part',
  Click: 'Hear a click on every beat',
  Main: 'Set how loud everything is',
  Showroom: 'See and try instruments, amps, pedals and microphones',
  Layout: 'Move the bars, the panels and the sliders',
  Tuner: 'Tune your guitar, by cable or by microphone',
  Session: 'Play together with others',
  Roadie: 'Ask how something works, or say what to do',
} as const;
const GLYPHS: Partial<Record<keyof typeof BARS, IconName>> = { Showroom: 'guitar', Tuner: 'tuningFork', Session: 'people' };

const EFFECTS: readonly Word[] = [
  ['Motion', 'Tremolo, chorus and whatever else moves in the sound'],
  ['Space', 'The room around the sound'],
  ['Echo', 'Repeats, in time with the song'],
];

interface About {
  name: string;
  words: readonly Word[];
  /** What the guide has to say about it: its page there, and the part of the page. */
  guide: { page: string; part?: string; about: string };
}

export const PAGES: Record<Page, About> = {
  create: {
    name: 'Create',
    words: [
      ['Simple', 'Say in your own words what you want to hear'],
      ['Advanced', 'Choose style, key, tempo and players yourself'],
    ],
    guide: { page: 'create-a-song', about: 'how to create a song' },
  },
  play: {
    name: 'Play',
    words: [
      ['Tone', 'From dark to bright'],
      ['Drive', 'How hard the amp is pushed'],
      ...EFFECTS,
      ['Sustain', 'How long a note rings'],
      ['My sounds', 'The sounds you have kept'],
      ['Roadie Radio', 'Sounds to play along with a station or a song you know'],
      ['Pedalboard', 'The pedals, the amp and the microphone behind the sound'],
      ['Learn', 'Chords and scales, shown on the neck'],
      ['Clip', 'A short video or GIF of what you play'],
    ],
    guide: { page: 'play-and-change-sounds', about: 'how to play and change sounds' },
  },
  board: {
    name: 'Pedalboard',
    words: [
      ['Leveller', 'Brings loud and quiet notes closer together'],
      ['Gate', 'Silences the noise between the notes'],
      ['Dirt', 'Distortion before the amp'],
      ['Cab', 'The loudspeaker of the amp'],
      ['Mic', 'The microphone before it, and where it stands'],
      ['Mod', 'A change inside the amp, for more bite'],
      ...EFFECTS,
      ['Echo and space', 'After the amp they stay clear, before it they take its colour'],
      ['Hear it', 'Plays a few notes with this sound'],
    ],
    // The website leads on from here to the page that it has now. One that was not renewed since still has it here.
    guide: { page: 'song-tones', part: 'the-pedalboard', about: 'how to use the pedalboard' },
  },
  learn: {
    name: 'Learn',
    words: [
      ['Root', 'Which note of the chord is the lowest'],
      ['Shape', 'Another place on the neck for the same notes'],
      ['Try a substitute', 'Another chord that can take its place'],
    ],
    guide: { page: 'play-and-change-sounds', part: 'learn-a-chord-or-scale', about: 'how to learn a chord or scale' },
  },
  listen: {
    name: 'Listen',
    words: [],
    guide: { page: 'live-sessions', about: 'how live sessions work' },
  },
  arrange: {
    name: 'Arrange',
    words: [
      ['Track', 'Add an instrument'],
      ['Drummer', 'Add drums that play a beat for you'],
      ['Section', 'Name a part of the song, such as a verse or a chorus'],
      ['Select', 'Choose several blocks at once'],
      ['Mute', 'Silence a track'],
      ['Solo', 'Hear a track alone'],
    ],
    guide: { page: 'arrange-and-mix', about: 'how to arrange and mix' },
  },
  mix: {
    name: 'Mix',
    words: [
      ['Pan', 'Where the track stands between left and right'],
      ['Space', 'How much of the room it gets'],
      ['Mute', 'Silence the track'],
      ['Solo', 'Hear the track alone'],
    ],
    guide: { page: 'arrange-and-mix', part: 'mix', about: 'how to mix' },
  },
  tuner: {
    name: 'Tuner',
    words: [['Settings', 'Another tuning, another pitch for A, or a microphone']],
    guide: { page: 'tune', about: 'how to tune' },
  },
};

/** What a guest has in the bars, by the key that does the same. The rest belongs to the owner of the song. */
const KEY_OF: Partial<Record<keyof typeof BARS, string>> = { Cycle: 'C', Click: 'K', Tuner: 'T' };
/** What only the owner of a song has on a page, and what else needs the right to change the song. */
const OWN = ['My sounds', 'Clip', 'Hear it', 'Section', 'Select'];
const CHANGES = ['Track', 'Drummer'];
/** What stands behind one word where Arrange has no room for all of them. */
const ADDS = ['Track', 'Drummer', 'Section'];
const ADD: Word = ['Add', 'A track, a drummer, or a name for a part of the song'];

/** What the window has room for. */
interface Room {
  isPhone?: boolean;
  /** One word for all that can be added in Arrange. */
  isNarrow?: boolean;
  /** The line at the top has Capture or the volume, but not both, see HelpSheet.tsx. */
  isTight?: boolean;
}

/** The words of a page, and those around it. A phone has most of these in its menu, which explains them itself. */
export function wordsFor(
  page: Page,
  jam: Pick<Jam, 'me' | 'settings' | 'sound'> | null,
  { isPhone = false, isNarrow = false, isTight = false }: Room = {},
): { name: string; words: readonly Word[] }[] {
  const keys = jam && keysFor(jam).map(([key]) => key);
  const has = (word: keyof typeof BARS): boolean => {
    if (isPhone) return !jam && word === 'Capture';
    // It has a frame of its own.
    if (page === 'create' && word === 'Layout') return false;
    if (isTight && !jam && word === 'Main' && page !== 'mix') return false;
    if (!keys) return true;
    return word === 'Main' ? !isSilent(jam) : keys.includes(KEY_OF[word] ?? '');
  };
  const around = (Object.keys(BARS) as (keyof typeof BARS)[]).filter(has).map((word): Word => [word, BARS[word], GLYPHS[word]]);
  const hasNot = !jam ? [] : granted(jam.me, jam.settings).song ? OWN : [...OWN, ...CHANGES];
  const hasOne = isNarrow && page === 'arrange';
  const own = PAGES[page].words.filter(([word]) => !hasNot.includes(word) && !(hasOne && ADDS.includes(word)));
  const words = hasOne ? [ADD, ...own] : own;
  return [{ name: PAGES[page].name, words }, { name: 'On every page', words: around }].filter((group) => group.words.length > 0);
}
