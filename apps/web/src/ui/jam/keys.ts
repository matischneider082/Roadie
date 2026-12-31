/** What the computer's keyboard does for a guest. The whole list is in the songs sheet, which only the owner of a song has. */
import { granted, type Jam, type JamMay } from '../../core/jam';
import { SHORTCUTS } from '../frame/shortcuts';

type Obeys = (may: JamMay, isWithout: { click: boolean; inputs: boolean }) => boolean;

const everybody: Obeys = () => true;
const whoPlays: Obeys = (may) => may.play;
const whoStarts: Obeys = (may) => may.transport;
const whoChanges: Obeys = (may) => may.song;

/** Whom each key of the list obeys. One that is missing here works only in a song of one's own. */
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
};

/** The keys that somebody may use, as in the list of the songs sheet. To be muted for a while takes none of them away. */
export function keysFor({ me, settings, sound }: Pick<Jam, 'me' | 'settings' | 'sound'>): typeof SHORTCUTS {
  const may = granted(me, settings);
  const isWithout = { click: sound === 'atTheHost', inputs: globalThis.isSecureContext === false };
  return SHORTCUTS.filter(([key]) => OBEYS[key]?.(may, isWithout));
}
