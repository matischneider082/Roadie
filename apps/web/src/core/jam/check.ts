/**
 * Small checks for data from the network, put together like the types they stand for:
 *
 *     const isPlayer = object({ id: whole(0, 15), name: text(40) });
 *     if (isPlayer(value)) value.name                    // typed as { id: number; name: string }
 *
 * Fields nobody asked about are let through, so that a newer host can say more than this page knows.
 */

export type Check<T> = (value: unknown) => value is T;
export type Checked<C> = C extends Check<infer T> ? T : never;

const check = <T>(test: (value: unknown) => boolean): Check<T> => test as Check<T>;

export const bool: Check<boolean> = check((value) => typeof value === 'boolean');
export const number = (min = -Infinity, max = Infinity): Check<number> =>
  check((value) => typeof value === 'number' && Number.isFinite(value) && value >= min && value <= max);
export const whole = (min = 0, max = Number.MAX_SAFE_INTEGER): Check<number> =>
  check((value) => Number.isSafeInteger(value) && (value as number) >= min && (value as number) <= max);
export const text = (longest: number): Check<string> =>
  check((value) => typeof value === 'string' && value.length <= longest);
export const oneOf = <const T extends string>(...words: readonly T[]): Check<T> =>
  check((value) => (words as readonly unknown[]).includes(value));
export const orNull = <T>(inner: Check<T>): Check<T | null> => check((value) => value === null || inner(value));
export const list = <T>(inner: Check<T>, longest: number): Check<T[]> =>
  check((value) => Array.isArray(value) && value.length <= longest && value.every(inner));
export const any = <T>(...ways: readonly Check<T>[]): Check<T> => check((value) => ways.some((way) => way(value)));

/** `inner`, or nothing at all: missing, undefined or null. */
export const maybe = <T>(inner: Check<T>): Check<T | null | undefined> =>
  check((value) => value === undefined || value === null || inner(value));

export const object = <S extends Record<string, Check<unknown>>>(shape: S): Check<{ [K in keyof S]: Checked<S[K]> }> => {
  const fields = Object.entries(shape);
  return check(
    (value) =>
      typeof value === 'object' &&
      value !== null &&
      !Array.isArray(value) &&
      fields.every(([name, inner]) => inner((value as Record<string, unknown>)[name])),
  );
};

/** One of several objects told apart by a word in `field`. Unknown words fail. */
export const tagged = <T>(field: string, kinds: Record<string, Check<unknown>>): Check<T> =>
  check((value) => {
    const kind = typeof value === 'object' && value !== null ? (value as Record<string, unknown>)[field] : undefined;
    return typeof kind === 'string' && Object.hasOwn(kinds, kind) && kinds[kind]!(value);
  });
