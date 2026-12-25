/**
 * Notices when a song takes the page down with it, so that it is not opened again and again.
 *
 * While a song is being opened, its id stands in `localStorage`, which is written at once and outlives a
 * crash. It is taken away when the page has worked for a while, or is closed in the ordinary way. What still
 * stands there at the next start is the song the page did not survive.
 */
const KEY = 'roadie.opening';
/** Drawing the song, building its sounds and playing the first bar are over by then. */
const CALM_MS = 8000;

export class Opening {
  /** The song that was being opened when the page last stopped working. Stays until something is opened. */
  readonly suspect: string | null = read();
  #timer: ReturnType<typeof setTimeout> | undefined;
  #current: string | null = null;
  #broken = false;

  constructor() {
    window.addEventListener('pagehide', this.#survived);
  }

  /** From here on, whatever happens may be this song's fault. */
  begin(song: string): void {
    clearTimeout(this.#timer);
    this.#current = song;
    this.#broken = false;
    write(song);
    this.#timer = setTimeout(this.#survived, CALM_MS);
  }

  /** The page cannot go on. Closing it in the ordinary way changes nothing about that. */
  failed(): void {
    if (this.#current === null) return;
    clearTimeout(this.#timer);
    this.#broken = true;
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

  #survived = (): void => {
    clearTimeout(this.#timer);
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
