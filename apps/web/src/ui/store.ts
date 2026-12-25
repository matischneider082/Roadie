import { useSyncExternalStore } from 'react';

export interface Store<T> {
  get: () => T;
  set: (value: T) => void;
  /** React hook: the current value, redrawing when it changes. */
  use: () => T;
}

/** One value of the interface that several components share, e.g. which sheet is open. */
export function createStore<T>(initial: T, changed?: (value: T) => void): Store<T> {
  let current = initial;
  const listeners = new Set<() => void>();
  const get = () => current;
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  };
  const set = (value: T) => {
    if (Object.is(value, current)) return;
    current = value;
    changed?.(value);
    for (const listener of listeners) listener();
  };
  return { get, set, use: () => useSyncExternalStore(subscribe, get) };
}

/**
 * Looked up each time, because a guest's page has a copy of its own that is forgotten with it. See
 * `core/jam/isolate.ts`.
 */
function storage(): Storage | undefined {
  try {
    return globalThis.localStorage as Storage | undefined;
  } catch {
    // Switched off in this browser: even looking throws.
    return undefined;
  }
}

/** One of a few words, remembered on this device. */
export function createSavedStore<T extends string>(key: string, allowed: readonly T[], initial: T): Store<T> {
  const saved = storage()?.getItem(key);
  return createStore(allowed.find((value) => value === saved) ?? initial, (value) => {
    try {
      storage()?.setItem(key, value);
    } catch {
      // No room, or not allowed. It lasts as long as the page.
    }
  });
}

/**
 * The "Ask for a sound" panel at the right of the Play view is open. The button next to the sound name
 * sets it, the frame draws the panel. The view beside it gets narrower: it is a size container called
 * `view`, so its styles can answer with `@container view (max-width: 1100px)`. Words that wait in its field: `wishDraft`
 * in `ai/state.ts`, with `askFocus` in `frame/state.ts` to put the cursor there.
 */
export const askPanel = createStore(false);
