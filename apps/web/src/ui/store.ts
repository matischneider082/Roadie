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
 * What this device remembers under a name, if this browser lets it. Looked up each time, because a guest's page has a
 * copy of its own that is forgotten with it. See `core/jam/isolate.ts`.
 */
export function remembered(key: string): string | null {
  try {
    return globalThis.localStorage?.getItem(key) ?? null;
  } catch {
    // Switched off in this browser: even looking throws.
    return null;
  }
}

export function remember(key: string, value: string): void {
  try {
    globalThis.localStorage?.setItem(key, value);
  } catch {
    // No room, or not allowed. It lasts as long as the page.
  }
}

/** One of a few words, remembered on this device. */
export function createSavedStore<T extends string>(key: string, allowed: readonly T[], initial: T): Store<T> {
  const saved = remembered(key);
  return createStore(allowed.find((value) => value === saved) ?? initial, (value) => remember(key, value));
}

/** The Roadie panel beside the current view. */
export const askPanel = createStore(false);
