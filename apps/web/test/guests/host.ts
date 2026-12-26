/**
 * The real host, as the desktop app runs it, for real browsers to join: the ignored test in
 * `apps/native/src/studio/jam/tests/served.rs`. Orders go in as lines, and it says ten times a second how things stand.
 */
import { spawn, type ChildProcess } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const REPOSITORY = fileURLToPath(new URL('../../../..', import.meta.url));
const TEST = 'studio::jam::tests::served::a_session_for_the_browser_tests';
const MARK = 'STATE ';

export interface Standing {
  link: string | null;
  live: boolean;
  waiting: string[];
  players: { id: number; name: string; track: number | null; away: boolean; delay: number | null; makesSound: boolean }[];
  tracks: { id: number; peak: number; keys: number[] }[];
  armed: number | null;
  song: string;
  tick: number;
}

export type Order =
  | 'let-in' | 'start' | 'stop' | 'record' | 'note-off' | 'end'
  | `note-on ${number}` | `remove ${string}` | `listen ${string}` | `play ${string}`;

export class Host {
  now!: Standing;
  #child: ChildProcess;
  #said = '';
  #ended = false;

  private constructor() {
    this.#child = spawn('cargo', ['test', '-p', 'roadie', '--lib', '--locked', '--', '--ignored', '--exact', TEST, '--nocapture'], {
      cwd: REPOSITORY,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    let rest = '';
    this.#child.stdout!.setEncoding('utf8').on('data', (text: string) => {
      const lines = (rest + text).split('\n');
      rest = lines.pop()!;
      for (const line of lines) {
        const at = line.indexOf(MARK);
        if (at >= 0) this.now = JSON.parse(line.slice(at + MARK.length)) as Standing;
        else this.#keep(line);
      }
    });
    this.#child.stderr!.setEncoding('utf8').on('data', (text: string) => this.#keep(text));
    this.#child.on('exit', () => (this.#ended = true));
  }

  #keep(text: string): void {
    this.#said = `${this.#said}${text}\n`.slice(-4000);
  }

  /** Builds it first, which takes minutes when nothing is built yet. */
  static async start(): Promise<Host> {
    const host = new Host();
    await host.until('its link', ({ link }) => link !== null, 15 * 60_000);
    return host;
  }

  tell(order: Order): void {
    this.#child.stdin!.write(`${order}\n`);
  }

  async until(what: string, isTrue: (now: Standing) => boolean, ms = 20_000): Promise<Standing> {
    const end = Date.now() + ms;
    while (!this.now || !isTrue(this.now)) {
      if (this.#ended) throw new Error(`The host ended while waiting for ${what}:\n${this.#said}`);
      if (Date.now() > end) throw new Error(`The host never came to ${what}: ${JSON.stringify(this.now)}\n${this.#said}`);
      await new Promise((resolve) => setTimeout(resolve, 30));
    }
    return this.now;
  }

  player(name: string): Standing['players'][number] {
    const found = this.now.players.find((player) => player.name === name);
    if (!found) throw new Error(`${name} is not in the session: ${JSON.stringify(this.now.players)}`);
    return found;
  }
  keysOn(track: number | null): number[] {
    return this.now.tracks.find(({ id }) => id === track)?.keys ?? [];
  }

  async stop(): Promise<void> {
    if (this.#ended) return;
    const over = new Promise((resolve) => this.#child.on('exit', resolve));
    this.#child.stdin!.end();
    await Promise.race([over, new Promise((resolve) => setTimeout(resolve, 5000))]);
    this.#child.kill();
  }
}
