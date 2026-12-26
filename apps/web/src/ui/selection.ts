/**
 * What the user is looking at and has selected. Belongs to the interface, not to the song, and is
 * shared by all views.
 *
 *     const region = useSelection((s) => s.region);
 *     setSelection({ region: 12, notes: [] });
 *
 * Ids can outlive what they name, because Undo or opening a song removes things. Look the region or
 * note up in the song and treat "not found" as "nothing selected".
 */
import { useMemo, useRef, useSyncExternalStore } from 'react';
import { memoizeSelector, shallowEqual } from '../core/select';

export type ViewName = 'create' | 'play' | 'arrange' | 'mix';

export interface Selection {
  view: ViewName;
  region: number | null;
  notes: readonly number[];
  /** The region open in the note editor. */
  editor: number | null;
}

const VIEW_KEY = 'roadie.view';
const VIEWS: readonly ViewName[] = ['create', 'play', 'arrange', 'mix'];

const nothing = { region: null, notes: [], editor: null };
let current: Selection = { view: VIEWS.find((v) => v === globalThis.localStorage?.getItem(VIEW_KEY)) ?? 'play', ...nothing };
const listeners = new Set<() => void>();

export const getSelection = (): Selection => current;

export function setSelection(change: Partial<Selection>): void {
  const next = { ...current, ...change };
  if (shallowEqual(next, current)) return;
  if (next.view !== current.view) globalThis.localStorage?.setItem(VIEW_KEY, next.view);
  current = next;
  for (const listener of listeners) listener();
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
