/**
 * Something that remembers for as long as the page is open, in the place of what a browser remembers for good.
 *
 * Browsers can be told to keep nothing for a page. There, merely looking at `localStorage` throws, or it is null, and
 * whatever reads a setting would take the whole app with it.
 */

/** For the player, before there is anything to lose. */
export const KEEPS_NOTHING = 'This browser keeps nothing for Roadie. Save your song as a file before you close this page.';

/** Puts a stand-in wherever this browser refuses. True when it did. */
export function standInForSiteData(): boolean {
  const refused = (['localStorage', 'sessionStorage'] as const).filter((name) => {
    try {
      return !globalThis[name];
    } catch {
      return true;
    }
  });
  for (const name of refused) {
    Object.defineProperty(globalThis, name, { value: new PageStorage(), configurable: true, writable: true });
  }
  return refused.length > 0;
}

/** Works like `localStorage` and is forgotten with the page. Begins with what is in `real`. */
export class PageStorage implements Storage {
  #items = new Map<string, string>();

  constructor(real?: Storage) {
    for (let i = 0; i < (real?.length ?? 0); i++) {
      const key = real!.key(i);
      const value = key === null ? null : real!.getItem(key);
      if (key !== null && value !== null) this.#items.set(key, value);
    }
  }
  get length(): number {
    return this.#items.size;
  }
  key(index: number): string | null {
    return [...this.#items.keys()][index] ?? null;
  }
  getItem(key: string): string | null {
    return this.#items.get(String(key)) ?? null;
  }
  setItem(key: string, value: string): void {
    this.#items.set(String(key), String(value));
  }
  removeItem(key: string): void {
    this.#items.delete(String(key));
  }
  clear(): void {
    this.#items.clear();
  }
}
