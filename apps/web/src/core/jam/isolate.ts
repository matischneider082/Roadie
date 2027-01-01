/**
 * Keeps a guest session out of what this browser remembers.
 *
 * The host's page usually has an address of its own, but it may also be the one where this person's own
 * songs and settings live. Saved songs are simply never opened. The small settings, which several parts
 * of the app keep in `localStorage`, go into a copy that is forgotten with the page.
 */
import { PageStorage } from '../siteData';

export function borrowStorage(): () => void {
  const real = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  let copy: PageStorage;
  try {
    copy = new PageStorage(globalThis.localStorage);
    Object.defineProperty(globalThis, 'localStorage', { value: copy, configurable: true, writable: true });
  } catch {
    // A browser that does not allow this, or has no storage to protect.
    return () => {};
  }
  return () => {
    // Given back already, or replaced by somebody else.
    if (globalThis.localStorage !== copy) return;
    if (real) Object.defineProperty(globalThis, 'localStorage', real);
    else delete (globalThis as { localStorage?: Storage }).localStorage;
  };
}
