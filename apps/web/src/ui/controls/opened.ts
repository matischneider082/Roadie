/**
 * Tells that a sheet, a menu or a small panel was opened. What was said before that would be read as what it is about.
 */
const listeners = new Set<() => void>();

/** Returns what ends it. */
export function whenOpened(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** For whatever lies over the view, once it is there. */
export function tellOpened(): void {
  for (const listener of listeners) listener();
}
