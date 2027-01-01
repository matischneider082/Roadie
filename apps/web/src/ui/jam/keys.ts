/** What the computer's keyboard does for a guest: less than for the owner of a song. */
import { granted, type Jam, type JamMay } from '../../core/jam';
import { SHORTCUTS } from '../frame/shortcuts';

type Obeys = (may: JamMay, isWithout: { click: boolean; inputs: boolean }) => boolean;

const everybody: Obeys = () => true;
const whoPlays: Obeys = (may) => may.play;
const whoStarts: Obeys = (may) => may.transport;
const whoChanges: Obeys = (may) => may.song;

/** Whom each key of the list obeys, with the page where it is for one only. One that is missing here works only in a song of one's own. */
const OBEYS: Record<string, Obeys> = {
  Space: whoStarts,
  R: (may) => may.record,
  'Enter or ,': whoStarts,
  C: whoChanges,
  K: (_, isWithout) => !isWithout.click,
  'Ctrl + Z': whoChanges,
  'Ctrl + Shift + Z': whoChanges,
  '1, 2, 3': everybody,
  '1 to 6': whoPlays,
  T: (may, isWithout) => may.play && !isWithout.inputs,
  'Up, Down': everybody,
  N: whoPlays,
  '?': everybody,
  'Mix: M, Shift + M': whoChanges,
  // One block at a time, on a track of theirs. The sections and the clipboard are the owner's.
  'Arrange: Left, Right': whoPlays,
  'Arrange: Alt + Up, Down': whoChanges,
  'Arrange: Ctrl + D': whoPlays,
  'Arrange: Delete': whoPlays,
  'Arrange: Enter': whoPlays,
  'Arrange: Escape': whoPlays,
  'Arrange: Tab': (may) => may.song && may.transport,
};

/** What they lead to is not in a guest's small window, see `Pocket`. Nor is any page with keys of its own. */
const NEEDS_ROOM = ['1, 2, 3', '1 to 6', 'T'];

/** The keys that somebody may use, as in the whole list. To be muted for a while takes none of them away. */
export function keysFor({ me, settings, sound }: Pick<Jam, 'me' | 'settings' | 'sound'>, inSmallWindow = false): typeof SHORTCUTS {
  const may = granted(me, settings);
  const isWithout = { click: sound === 'atTheHost', inputs: globalThis.isSecureContext === false };
  return SHORTCUTS.filter(([key, , where]) => {
    if (inSmallWindow && (where || NEEDS_ROOM.includes(key))) return false;
    // The notes of a block are for whoever may open it.
    const obeys = where === 'Notes of a block' ? whoPlays : OBEYS[where ? `${where}: ${key}` : key];
    return obeys?.(may, isWithout);
  });
}
