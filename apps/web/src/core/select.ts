/** Comparing and remembering what a component selected, apart from React so it can be tested. */

/** Equal by identity, or plain objects or arrays whose entries are. */
export function shallowEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const keys = Object.keys(a);
  return (
    keys.length === Object.keys(b).length &&
    keys.every((key) => key in b && Object.is(a[key as keyof typeof a], b[key as keyof typeof b]))
  );
}

interface Selector<S, T> {
  select: (source: S) => T;
  isEqual: (a: T, b: T) => boolean;
}

/**
 * Returns the previous result for as long as the new one equals it, as `useSyncExternalStore`
 * demands. `current` supplies the selector to use, which may differ from call to call.
 */
export function memoizeSelector<S, T>(current: () => Selector<S, T>): (source: S) => T {
  let last: { source: S; select: (source: S) => T; result: T } | undefined;
  return (source) => {
    const { select, isEqual } = current();
    if (last && last.source === source && last.select === select) return last.result;
    const result = select(source);
    last = { source, select, result: last && isEqual(last.result, result) ? last.result : result };
    return last.result;
  };
}
