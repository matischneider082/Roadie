/**
 * What the user is looking at and has selected. Belongs to the interface, not to the song, and is
 * shared by all views.
 *
 *     const regions = useSelection((s) => s.regions);
 *     setSelection({ region: 12, notes: [] });      one region, and nothing else
 *     setSelection({ regions: [12, 15] });          several
 *     setSelection({ section: 3 });                 a section of the song
 *
 * Regions and a section are never selected together: whoever sets one lets go of the other. Ids can outlive
 * what they name, because Undo or opening a song removes things. Look them up in the song and treat "not
 * found" as "not selected".
 */
import { useMemo, useRef, useSyncExternalStore } from 'react';
import { memoizeSelector, shallowEqual } from '../core/select';
import { remember, remembered } from './store';

export type ViewName = 'create' | 'play' | 'arrange' | 'mix';

export interface Selection {
  view: ViewName;
  /** In the order they were chosen. */
  regions: readonly number[];
  /** The only one of `regions`, or null when there are none or several. Setting it sets `regions`. */
  region: number | null;
  section: number | null;
  /** The switch `Select` of the timeline: a tap adds or removes, and a drag draws a box. */
  selecting: boolean;
  notes: readonly number[];
  /** The region open in the note editor. */
  editor: number | null;
}

const VIEW_KEY = 'roadie.view';
const VIEWS: readonly ViewName[] = ['create', 'play', 'arrange', 'mix'];

const nothing = { regions: [], region: null, section: null, selecting: false, notes: [], editor: null };
const last = remembered(VIEW_KEY);
let current: Selection = { view: VIEWS.find((view) => view === last) ?? 'play', ...nothing };
const listeners = new Set<() => void>();

export const getSelection = (): Selection => current;

export function setSelection(change: Partial<Selection>): void {
  const next = { ...current, ...change, ...chosenBy(change) };
  if (shallowEqual(next, current)) return;
  if (next.view !== current.view) remember(VIEW_KEY, next.view);
  current = next;
  for (const listener of listeners) listener();
}

/** What is selected after a change, with regions and a section kept apart. */
function chosenBy({ regions, region, section, editor }: Partial<Selection>): Partial<Selection> {
  // The notes of one region are open then, so nobody goes on selecting others.
  const done = editor === undefined || editor === null ? {} : { selecting: false };
  if (section !== undefined && section !== null) return { regions: [], region: null, ...done };
  const wanted = regions ?? (region === undefined ? null : region === null ? [] : [region]);
  if (wanted === null) return done;
  const ids = [...new Set(wanted)];
  // The same ones stay the same list, so that nobody draws again.
  const next = shallowEqual(ids, current.regions) ? current.regions : ids;
  return { regions: next, region: next.length === 1 ? next[0]! : null, section: null, ...done };
}

/** For when another song opens: its ids mean something else. */
export const clearSelection = (): void => setSelection(nothing);

export function subscribeSelection(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Redraws only when the selected value changes; objects are compared one level deep. */
export function useSelection<T>(select: (selection: Selection) => T): T {
  const latest = useRef(select);
  latest.current = select;
  const read = useMemo(
    () => memoizeSelector<Selection, T>(() => ({ select: latest.current, isEqual: shallowEqual })),
    [],
  );
  return useSyncExternalStore(subscribeSelection, () => read(current));
}
