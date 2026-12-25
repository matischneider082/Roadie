import { useSyncExternalStore } from 'react';

const calm = globalThis.matchMedia?.('(prefers-reduced-motion: reduce)');
const watch = (changed: () => void) => {
  calm?.addEventListener('change', changed);
  return () => calm?.removeEventListener('change', changed);
};

/** The user asked the system for less movement. Styles have their own way to ask; this is for canvas code. */
export const useReducedMotion = (): boolean => useSyncExternalStore(watch, () => calm?.matches ?? false);
