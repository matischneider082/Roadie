/** Who fits into the line of people, and with how much of them. */

export interface Room {
  /** So many of the first have their words beside the ring. */
  named: number;
  /** So many are there at all. The others are counted. */
  shown: number;
}

/** As in jam.css. */
const RING = 30;
const BESIDE_RING = 10;
const AFTER_WORDS = 18;
const AFTER_RING = 8;
/** "+7" */
const MORE = 22;

/** With less room than this the own words say nothing. */
const LEAST_WORDS = 56;

/**
 * `words` is how wide the words of each are: first this guest, then the host, then the others. They all have their names
 * where there is room. Where there is not, the others are rings with a letter first, then the host is one too, and then
 * the own words become shorter and go: the host and the number of those who are left out are the last to disappear.
 */
export function roomFor(width: number, words: readonly number[]): Room {
  const count = words.length;
  const until = (named: number, shown: number, own = words[0]!): number => {
    let end = 0;
    for (let i = 0; i < shown; i++) {
      if (i > 0) end += i <= named ? AFTER_WORDS : AFTER_RING;
      end += RING + (i < named ? BESIDE_RING + (i === 0 ? own : words[i]!) : 0);
    }
    if (shown < count) end += (shown <= named ? AFTER_WORDS : AFTER_RING) + MORE;
    return end;
  };
  /** As many as fit, but this guest and the host at least. */
  const most = (named: number, own?: number): Room | null => {
    for (let shown = count; shown >= Math.min(2, count); shown--) {
      if (until(named, shown, own) <= width) return { named, shown };
    }
    return null;
  };
  if (until(count, count) <= width) return { named: count, shown: count };
  const shortened = Math.min(LEAST_WORDS, words[0] ?? 0);
  return (count >= 2 ? most(2) : null) ?? most(1) ?? most(1, shortened) ?? most(0) ?? { named: 0, shown: Math.min(1, count) };
}
