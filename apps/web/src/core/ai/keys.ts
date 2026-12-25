/**
 * Keys for the services. They stay in memory, and so are gone when the page is closed, unless the player asks
 * to have one remembered on this computer. Then it is kept in the browser's own storage, where other people
 * who use this browser could find it; the page says so next to the switch.
 *
 * That storage belongs to a web address, not to a page. Where other pages may live at the same address, they
 * could read it, so there a key is never kept.
 */
import type { ProviderId } from './types';

/** `localStorage`, or anything like it. */
export type Shelf = Pick<globalThis.Storage, 'getItem' | 'setItem' | 'removeItem'>;

const PREFIX = 'roadie-ai-key-';

const HERE = /^(localhost|127(\.\d{1,3}){3}|\[::1\])$/;
/** Addresses under which many people have their pages. */
const SHARED = /(^|\.)(github|gitlab|codeberg|bitbucket|surge|netlify|vercel|pages|web|firebaseapp|onrender|glitch|neocities|trycloudflare)\.(io|page|sh|app|dev|com|me|org|net)$/;

/**
 * Whether pages of somebody else may live at the same web address as this one. A page in a folder is one of
 * several by the look of it.
 */
export function isSharedAddress(page: Pick<Location, 'hostname' | 'pathname'> | undefined = globalThis.location): boolean {
  if (!page || HERE.test(page.hostname)) return false;
  return SHARED.test(page.hostname) || /^\/.*\//.test(page.pathname);
}

export class Keys {
  readonly #inMemory = new Map<ProviderId, string>();
  readonly #shelf: Shelf | null;
  /** Keys may be kept in this browser. Otherwise what was kept is deleted. */
  readonly mayRemember: boolean;

  constructor(shelf: Shelf | null, mayRemember = true) {
    this.#shelf = shelf;
    this.mayRemember = mayRemember;
  }

  get(provider: ProviderId): string {
    return this.#inMemory.get(provider) ?? this.#read(provider) ?? '';
  }

  isRemembered(provider: ProviderId): boolean {
    return this.#read(provider) !== null;
  }

  /** Returns false when it was to be remembered but the browser does not allow that. An empty key is forgotten. */
  set(provider: ProviderId, key: string, remember: boolean): boolean {
    this.forget(provider);
    const clean = key.trim();
    if (!clean) return true;
    this.#inMemory.set(provider, clean);
    if (!remember || !this.mayRemember) return !remember;
    try {
      if (!this.#shelf) return false;
      this.#shelf.setItem(PREFIX + provider, clean);
      return true;
    } catch {
      return false;
    }
  }

  forget(provider: ProviderId): void {
    this.#inMemory.delete(provider);
    try {
      this.#shelf?.removeItem(PREFIX + provider);
    } catch {
      // Storage is switched off, so nothing was kept there either.
    }
  }

  #read(provider: ProviderId): string | null {
    if (!this.mayRemember) return null;
    try {
      return this.#shelf?.getItem(PREFIX + provider) ?? null;
    } catch {
      return null;
    }
  }
}
