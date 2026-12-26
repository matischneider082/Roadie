/** What the Create view remembers while another view is shown, and the small decisions it makes. */
import type { Brief, StyleInfo } from '../../core/compose';
import type { Project, SessionView, Track } from '../../core/model';
import { createSavedStore, createStore } from '../store';

export const createMode = createSavedStore('roadie.create-mode', ['simple', 'advanced'], 'simple');
/** The words in the simple form. */
export const description = createStore('');
/** The fields of the advanced form. Null until it is opened, when it takes over what the words mean by then. */
export const fields = createStore<Brief | null>(null);
/** Other words mean other fields, so what was chosen for the last ones goes. */
export function describe(words: string): void {
  description.set(words);
  fields.set(null);
}

/** What the open song was written from, for another take. `song` is its id, because it may be another one by now. */
export const lastMade = createStore<{ song: string; brief: Brief } | null>(null);

/** Wishes to start from. All of them have to be understood; a test says so. */
export const IDEAS = [
  'Lo-fi for a rainy night with electric piano and trumpet',
  'Happy country at 104 bpm with harmonica',
  'Neon synthwave in F minor, driving and dark',
  'Slow jazz ballad with saxophone, no drums',
  'Deep house for the dancefloor at 124 bpm',
  'Bossa nova on the beach with nylon guitar and flute',
  'Epic cinematic score in D minor with cello',
  'Sunny reggae loop with organ',
] as const;

/** Another kind of music starts from what is usual in it. The name and the key are the player's own. */
export function withStyle(brief: Brief, { id, tempo: [slow, fast], minor, parts }: StyleInfo): Brief {
  return { ...brief, style: id, minor, tempo: Math.round((slow + fast) / 2), parts: [...parts], sounds: {} };
}

/** The same wishes, other notes. */
export function nextTake(brief: Brief): Brief {
  const [, name = brief.name, take = '1'] = /^(.*), take (\d+)$/.exec(brief.name) ?? [];
  return { ...brief, seed: brief.seed + 1, name: `${name}, take ${Number(take) + 1}` };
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
