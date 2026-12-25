/**
 * Finding a song by what somebody types from memory. Pure, and the same rules as in the desktop app:
 *
 *   100  the title                       50  the artist begins with it
 *    80  the title begins with it        40  a word of the artist begins with it
 *    60  a word of the title does        30  it is somewhere inside
 *                                        20  as above, with one slip for every five letters
 *
 * Every typed word has to be found somewhere, and the one that fits worst counts. Equals stay in the order
 * of the catalogue. When that finds nothing, it looks once more and forgives a slip for every three letters. What
 * is shorter than five letters begins like too many other words, so it has to be like the whole of one.
 */

export interface Named {
  title: string;
  artist: string;
}

export const MOST_RESULTS = 40;
/** So many letters may have one slip among them, and so many when the first look has found nothing. */
const [STRICT, LENIENT] = [5, 3];

/** Letters that are no accented form of a plain one, and signs that stand for a word or a letter. */
const PLAIN: Record<string, string> = { ø: 'o', æ: 'ae', œ: 'oe', ß: 'ss', ł: 'l', đ: 'd', ð: 'd', þ: 'th', ı: 'i', '&': ' and ' };

/** Lower case, no accents, no punctuation, single spaces. */
export function plain(text: string): string {
  return (
    text
      .toLowerCase()
      .normalize('NFD')
      .replace(/\p{M}/gu, '')
      // An exclamation mark inside a word is a letter that dressed up.
      .replace(/(?<=\p{L})!(?=\p{L})/gu, 'i')
      .replace(/[øæœßłđðþı&]/g, (sign) => PLAIN[sign]!)
      // These join what is on both sides, everything else keeps it apart.
      .replace(/['’‘`´.!?"“”]|(?<=\d):(?=\d)/g, '')
      .replace(/[^\p{L}\p{N}]+/gu, ' ')
      .trim()
  );
}

/** Nobody is sure whether a name starts with "The". */
const withoutThe = (text: string): string => text.replace(/^the (?=.)/, '');

interface Entry<T> {
  song: T;
  title: string;
  artist: string;
  titleWords: string[];
  artistWords: string[];
  /** Title and artist without any spaces, so that "tshirt" finds "T-Shirt". */
  dense: readonly [string, string];
}

export type SongIndex<T> = readonly Entry<T>[];

/** Once for a list of songs; searching is then quick enough for every letter. */
export function indexSongs<T extends Named>(songs: readonly T[]): SongIndex<T> {
  return songs.map((song) => {
    const [title, artist] = [plain(song.title), plain(song.artist)];
    return {
      song,
      title: withoutThe(title),
      artist: withoutThe(artist),
      titleWords: title.split(' '),
      artistWords: artist.split(' '),
      dense: [title.replaceAll(' ', ''), artist.replaceAll(' ', '')],
    };
  });
}

/** The songs that fit, best first. Nothing typed finds nothing. */
export function searchSongs<T>(index: SongIndex<T>, typed: string, most = MOST_RESULTS): T[] {
  const query = withoutThe(plain(typed));
  if (!query) return [];
  const words = query.split(' ');
  const look = (lettersPerSlip: number) =>
    index
      .map((entry) => ({ song: entry.song, score: scoreOf(entry, query, words, lettersPerSlip) }))
      .filter(({ score }) => score > 0);
  const strict = look(STRICT);
  return (strict.length > 0 ? strict : look(LENIENT))
    .sort((a, b) => b.score - a.score)
    .slice(0, most)
    .map(({ song }) => song);
}

function scoreOf(entry: Entry<unknown>, query: string, words: readonly string[], lettersPerSlip: number): number {
  if (entry.title === query) return 100;
  if (entry.title.startsWith(query)) return 80;
  const worst = Math.min(...words.map((word) => wordScore(entry, word, lettersPerSlip)));
  return entry.artist.startsWith(query) ? Math.max(worst, 50) : worst;
}

function wordScore({ titleWords, artistWords, dense }: Entry<unknown>, word: string, lettersPerSlip: number): number {
  const begins = (one: string) => one.startsWith(word);
  if (titleWords.some(begins)) return 60;
  if (artistWords.some(begins)) return 40;
  if (dense.some((text) => text.includes(word))) return 30;
  const slips = Math.floor(word.length / lettersPerSlip);
  if (slips === 0) return 0;
  const slipsTo = word.length < STRICT ? slipsToWhole : slipsToBeginning;
  const isClose = (one: string) => slipsTo(word, one) <= slips;
  return titleWords.some(isClose) || artistWords.some(isClose) ? 20 : 0;
}

/** The result below or above `at`, where `count` of them stand in rows of `columns`. Without one it stays. */
export function nextRow(at: number, columns: number, count: number, down: boolean): number {
  if (!down) return at >= columns ? at - columns : at;
  if (at + columns < count) return at + columns;
  // The last row may be shorter than the others.
  const isLastRow = Math.floor(at / columns) === Math.floor((count - 1) / columns);
  return isLastRow ? at : count - 1;
}

/**
 * How many slips lie between what was typed and the best beginning of a word: a letter wrong, missing, too
 * many, or two swapped.
 */
export const slipsToBeginning = (typed: string, word: string): number => Math.min(...lastRow(typed, word));

/** The same to all of the word. */
const slipsToWhole = (typed: string, word: string): number => lastRow(typed, word)[word.length]!;

function lastRow(typed: string, word: string): number[] {
  let before: number[] = [];
  let last = Array.from({ length: word.length + 1 }, (_, i) => i);
  for (let i = 1; i <= typed.length; i++) {
    const row = [i];
    for (let k = 1; k <= word.length; k++) {
      const same = typed[i - 1] === word[k - 1] ? 0 : 1;
      let best = Math.min(last[k]! + 1, row[k - 1]! + 1, last[k - 1]! + same);
      const isSwap = i > 1 && k > 1 && typed[i - 1] === word[k - 2] && typed[i - 2] === word[k - 1];
      if (isSwap) best = Math.min(best, before[k - 2]! + 1);
      row.push(best);
    }
    [before, last] = [last, row];
  }
  return last;
}
