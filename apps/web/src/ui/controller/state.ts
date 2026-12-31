/** What the controller remembers on this device, so that it is set up once and not anew for every song. */
import { MACRO_NAMES } from '../../core/music';
import { createSavedStore } from '../store';
import { XY_PRESETS, type ControllerSurface, type Knobs, type RecallKind, type XYMode } from './logic';

export const page = createSavedStore<ControllerSurface>('roadie.controller-page', ['pedals', 'shortcuts', 'xy'], 'pedals');

/** `auto` until somebody chooses: the tracks where there are several, or else sounds. */
export const recall = createSavedStore<RecallKind | 'auto'>('roadie.controller-recall', ['auto', 'tracks', 'sounds'], 'auto');

/** What the XY pad does when the finger leaves. */
export const lettingGo = createSavedStore<XYMode>('roadie.xy-mode', ['latch', 'spring'], 'latch');

const asWord = ({ x, y }: Knobs) => `${x}-${y}`;
const PAIRS = MACRO_NAMES.flatMap((_, x) => MACRO_NAMES.map((_, y) => ({ x, y })).filter(({ y }) => x !== y));
const saved = createSavedStore('roadie.xy-knobs', PAIRS.map(asWord), asWord(XY_PRESETS[0]!));

/** The two knobs of the XY pad. */
export const useKnobs = (): Knobs => {
  const word = saved.use();
  return PAIRS.find((pair) => asWord(pair) === word)!;
};
export const setKnobs = (pair: Knobs): void => saved.set(asWord(pair));
