/** What the Create view remembers while another view is shown, and the small decisions it makes. */
import type { Brief } from '../../core/compose';
import type { Project, SessionView, Track } from '../../core/model';
import { createSavedStore, createStore } from '../store';

export const createMode = createSavedStore('roadie.create-mode', ['simple', 'advanced'], 'simple');
/** The words in the simple form. */
export const description = createStore('');

/**
 * What the open song was written from, for another take, and the wish behind it. `song` is its id, because it may be
 * another one by now. It is null while a take follows, which is open a moment before its id is known here.
 */
export const lastMade = createStore<{ song: string | null; brief: Brief; asked: Brief } | null>(null);

/** What an empty field shows, and makes. */
export const EXAMPLE = 'Lo-fi for a rainy night with electric piano and trumpet';
/** Wishes to start from, a few at a time, so each few are of different kinds. All are understood; a test says so. */
export const IDEAS: readonly string[] = [
  'Happy country at 104 bpm with harmonica',
  'Slow jazz ballad with saxophone, no drums',
  'Neon synthwave in F minor, driving and dark',
  'Deep house for the dancefloor at 124 bpm',
  'Bossa nova on the beach with nylon guitar and flute',
  'Epic cinematic score in D minor with cello',
  'Sunny reggae loop with organ',
  'Something sad and slow with piano and strings',
  'Angry metal at 160 bpm',
];
export const IDEAS_SHOWN = 3;
/** The first idea in sight. */
export const ideasFrom = createStore(0);

/** The same wishes, other notes. */
export function nextTake(brief: Brief): Brief {
  const [, name = brief.name, take = '1'] = /^(.*), take (\d+)$/.exec(brief.name) ?? [];
  return { ...brief, seed: brief.seed + 1, name: `${name}, take ${Number(take) + 1}` };
}

/**
 * What Create writes from a wish. Whoever sends the same one once more wants to hear something else, as it would be
 * the same song, note for note. Another tempo or sound leaves the notes as they are.
 */
export function takeOf(wish: Brief): Brief {
  const made = lastMade.get();
  return made && JSON.stringify(made.asked) === JSON.stringify(wish) ? nextTake(made.brief) : wish;
}

/** Opening another song forgets the undo steps of this one. That is worth a question only if there are any. */
export const losesWork = (view: SessionView): boolean => view.canUndo;

/** The track to play along on: chords or a tune rather than the drums or the bass. */
export function trackToPlay({ tracks }: Project): number | undefined {
  const isRhythm = ({ patch }: Track) => patch.category === 'drums' || patch.category === 'bass';
  return (tracks.find((track) => !isRhythm(track)) ?? tracks[0])?.id;
}

/** `--cover-1` and on in tokens.css. */
export const COVERS = 6;

/** Which cover a song has, from 1. Its id decides, so it never changes. */
export function coverOf(id: string): number {
  let sum = 7;
  for (const letter of id) sum = (sum * 31 + letter.codePointAt(0)!) >>> 0;
  return (sum % COVERS) + 1;
}
