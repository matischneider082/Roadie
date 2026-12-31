/**
 * Roadie is a guitar pick. Here is what it can look like and which face it makes; Pick.tsx draws it.
 *
 * To add a shape, add its outline to `SHAPES`. To add a colour, add `--pick-<name>` to tokens.css and its name to
 * `COLOURS`.
 */
import type { RoadieEvent } from '../../core/session';
import { createSavedStore, createStore } from '../store';

/** Outlines on a field of 100 x 108, with the tip down. */
export const SHAPES = {
  classic: {
    label: 'Classic',
    outline: 'M50 5C66 5 82 8 90 14C98 21 97 34 92 46C84 66 70 86 59 98C54 103.5 46 103.5 41 98C30 86 16 66 8 46C3 34 2 21 10 14C18 8 34 5 50 5Z',
  },
  sharp: {
    label: 'Sharp',
    outline: 'M50 5C64 5 77 8 85 14C92 20 92 32 88 43C81 63 66 85 54.5 100.5C52 104 48 104 45.5 100.5C34 85 19 63 12 43C8 32 8 20 15 14C23 8 36 5 50 5Z',
  },
  wide: {
    label: 'Wide',
    outline: 'M50 7C68 7 86 7 94 14C101 21 97 35 90 48C81 64 70 80 60 91C54 98 46 98 40 91C30 80 19 64 10 48C3 35 -1 21 6 14C14 7 32 7 50 7Z',
  },
  drop: {
    label: 'Teardrop',
    outline: 'M50 5C71 5 89 15 90 35C91 57 71 82 57.5 97.5C53.5 102 46.5 102 42.5 97.5C29 82 9 57 10 35C11 15 29 5 50 5Z',
  },
} as const;
export type PickShape = keyof typeof SHAPES;

/** What it is made of. The words are for whoever chooses; the colours themselves are in tokens.css. */
export const COLOURS = {
  sea: { label: 'Sea green' },
  coral: { label: 'Coral' },
  violet: { label: 'Violet' },
  sky: { label: 'Sky blue' },
  pearl: { label: 'Pearl' },
  tortoise: { label: 'Tortoiseshell' },
} as const;
export type PickColour = keyof typeof COLOURS;

const names = <T extends string>(of: Record<T, unknown>) => Object.keys(of) as T[];

/** How it looks, remembered on this device. */
export const pickShape = createSavedStore<PickShape>('roadie.pick-shape', names(SHAPES), 'classic');
export const pickColour = createSavedStore<PickColour>('roadie.pick-colour', names(COLOURS), 'sea');

/** How it takes what was just asked: glad when something was done, speaking when there is only an answer. */
export type Mood = 'glad' | 'speaks';
export type Face = Mood | 'listens' | 'nods' | 'rests';

/** The mood of this moment. The pick in the corner and the one in the panel share it. */
export const pickMood = createStore<Mood | null>(null);
/** Somebody is writing to Roadie. */
export const pickHears = createStore(false);

/** Deeds that leave the song as it is. */
const TRANSPORT = new Set(['start_playback', 'stop_playback', 'rewind', 'seek', 'cue_backing']);

/** `changed`: the song is another one than before. Without it, a deed that was refused would look like a success. */
export function moodAfter(events: readonly RoadieEvent[], changed: boolean): Mood {
  const moved = events.some((event) => event.type === 'TOOL_CALL_START' && TRANSPORT.has(event.toolCallName));
  return changed || moved ? 'glad' : 'speaks';
}

/** Show a mood for as long as it takes to notice it. */
const MOOD_LASTS = 2200;
let ending: ReturnType<typeof setTimeout> | undefined;
export function showMood(mood: Mood): void {
  clearTimeout(ending);
  pickMood.set(mood);
  ending = setTimeout(() => pickMood.set(null), MOOD_LASTS);
}

interface Moment {
  mood: Mood | null;
  typing: boolean;
  playing: boolean;
  /** Sounds came while the panel was closed, and nobody has looked at them yet. */
  waits?: boolean;
}
/** The newest thing decides: an answer, then what somebody writes, then the music. */
export function faceFor({ mood, typing, playing, waits }: Moment): Face {
  return mood ?? (waits ? 'glad' : typing ? 'listens' : playing ? 'nods' : 'rests');
}
