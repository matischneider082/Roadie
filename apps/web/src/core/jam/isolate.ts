/**
 * Keeps a guest session out of what this browser remembers.
 *
 * The host's page usually has an address of its own, but it may also be the one where this person's own
 * songs and settings live. Saved songs are simply never opened. The small settings, which several parts
 * of the app keep in `localStorage`, go into a copy that is forgotten with the page.
 */
export function borrowStorage(): () => void {
  const real = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  let copy: Copy;
  try {
    copy = new Copy(globalThis.localStorage);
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

class Copy implements Storage {
  #items = new Map<string, string>();

  constructor(real: Storage | undefined) {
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
