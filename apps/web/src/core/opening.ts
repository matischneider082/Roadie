/**
 * Notices when a song takes the page down with it, so that it is not opened again and again.
 *
 * While a song is being opened, its id stands in `localStorage`, which is written at once and outlives a
 * crash. It is taken away when the page has worked for a while, or is closed in the ordinary way. What still
 * stands there at the next start is the song the page did not survive.
 *
 * All tabs have this one place. So as long as the song stands there the page also holds a lock with its name, which
 * the browser takes back from a page that is gone. A song whose lock is held is only being opened in another tab.
 */
const KEY = 'roadie.opening';
const lockOf = (song: string) => `${KEY}.${song}`;
/** Drawing the song, building its sounds and playing the first bar are over by then. */
const CALM_MS = 8000;

export class Opening {
  /** What stood there when this page began. Another song may be opened before anybody asks. */
  #found: string | null = read();
  #letGo: () => void = () => {};
  #timer: ReturnType<typeof setTimeout> | undefined;
  #current: string | null = null;
  #broken = false;

  constructor() {
    window.addEventListener('pagehide', this.#survived);
  }

  /** The song that was being opened when the page last stopped working. */
  async suspect(): Promise<string | null> {
    const song = this.#found;
    if (song === null) return null;
    // Pages without a secure address do not have locks.
    const locks = await navigator.locks?.query().catch(() => undefined);
    return locks?.held?.some(({ name }) => name === lockOf(song)) ? null : song;
  }

  /** From here on, whatever happens may be this song's fault. */
  begin(song: string): void {
    clearTimeout(this.#timer);
    this.#current = song;
    this.#broken = false;
    this.#mark(song);
    this.#timer = setTimeout(this.#survived, CALM_MS);
  }

  /** The song `from` has the id `to` from now on. */
  moved(from: string, to: string): void {
    if (this.#current !== from) return;
    this.#current = to;
    // Only a mark of our own: other tabs have the same place for theirs.
    if (this.#timer !== undefined) this.#mark(to);
    else if (this.#broken) write(to);
  }

  /** The page cannot go on. Closing it in the ordinary way changes nothing about that. */
  failed(): void {
    if (this.#current === null) return;
    clearTimeout(this.#timer);
    this.#timer = undefined;
    this.#broken = true;
    this.#letGo();
    write(this.#current);
  }

  /** The song that failed is not wanted. */
  forget(): void {
    write(null);
  }

  dispose(): void {
    window.removeEventListener('pagehide', this.#survived);
    this.#survived();
  }

  #mark(song: string): void {
    this.#letGo();
    write(song);
    const over = new Promise<void>((done) => (this.#letGo = done));
    navigator.locks?.request(lockOf(song), { mode: 'shared' }, () => over).catch(() => {});
  }

  #survived = (): void => {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    this.#letGo();
    if (this.#current === null || this.#broken) return;
    write(null);
  };
}

function read(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null;
  }
}

function write(song: string | null): void {
  try {
    if (song === null) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, song);
  } catch {
    // Without storage no song is opened by itself either.
  }
}
