/**
 * A pretend host for tests: the real document core behind sockets that are only objects, with a clock of
 * its own and a network whose delays the test decides. It says what `crates/rh-jam` would say.
 */
import { vi } from 'vitest';
import type { Action, EngineCmd } from '../src/core/model';
import type { Edit, GuestMsg, JamPlayer, JamTransport } from '../src/core/jam/messages';
import { SessionCore } from '../src/core/session';
import { coreModule } from './support/core';
import { FakeContext, fakeBrowser, type FakeDocument, type FakeMidi } from './support/browser';

export const SECRET = '0123456789abcdef0123456789abcdef';
export const TICKET = 'fedcba9876543210fedcba9876543210';

/** A browser with an address, opened through a link or, with an empty hash, not. */
export function openBrowser(hash: string, { midi, silent = false }: { midi?: FakeMidi; silent?: boolean } = {}) {
  const page: FakeDocument = fakeBrowser(midi).document;
  const location = { href: 'https://band.example/', origin: 'https://band.example', hostname: 'band.example', pathname: '/', search: '', hash };
  const history = { state: null, replaceState: vi.fn((_state: unknown, _title: string, url: string) => {
    const { href, hash } = new URL(url, location.origin);
    Object.assign(location, { href, hash });
  }) };
  vi.stubGlobal('location', location);
  vi.stubGlobal('history', history);
  // What Chrome leaves out on a plain http page.
  if (silent) {
    Reflect.deleteProperty(FakeContext.prototype, 'audioWorklet');
    vi.stubGlobal('navigator', { mediaDevices: undefined });
  } else Object.assign(FakeContext.prototype, { audioWorklet: undefined });
  // Sound leaves the speaker 15 ms after it was made.
  Object.assign(FakeContext.prototype, {
    getOutputTimestamp(this: FakeContext) {
      return { contextTime: Math.max(1e-9, this.currentTime - LATENCY_SECS), performanceTime: performance.now() };
    },
  });
  return { page, location, history };
}
export const LATENCY_SECS = 0.015;

/** Both ends of one connection. */
export class Line {
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readyState = 0;
  bufferedAmount = 0;
  constructor(readonly host: PretendHost) {
    setTimeout(() => {
      if (this.readyState !== 0) return;
      if (!host.reachable) return this.cut();
      this.readyState = 1;
      this.onopen?.(new Event('open'));
    }, 0);
  }
  send(text: string): void {
    const message = JSON.parse(text) as GuestMsg;
    this.host.heard.push(message);
    this.host.travel(() => this.host.line === this && this.host.answer(message));
  }
  close(): void {
    this.readyState = 3;
    if (this.host.line === this) this.host.line = null;
  }
  /** The network gives up. */
  cut(): void {
    if (this.readyState === 3) return;
    this.readyState = 3;
    this.onclose?.(new Event('close') as CloseEvent);
  }
}

export class PretendHost {
  readonly session = new SessionCore(coreModule);
  /** Everything guests have said, oldest first. */
  readonly heard: GuestMsg[] = [];
  line: Line | null = null;
  lines = 0;
  reachable = true;
  /** Let people in without being asked. */
  welcoming = true;
  /** Says no to a wish, in these words. */
  refuse: ((action: Action) => string | null) | null = null;
  /** The host's clock against the guest's. */
  ahead = 5_000_000;
  /** Milliseconds one way, asked anew for each message. */
  delay: () => number = () => 5;
  seq = 10;
  me: JamPlayer;
  readonly host: JamPlayer;
  transport: JamTransport;
  #waiting: number[] = [];

  constructor(template: 'slowSoul' | 'justPlay' = 'slowSoul') {
    this.session.dispatch({ type: 'newProject', template });
    const tracks = this.session.view.project.tracks;
    const player = { rights: 'play', muted: false, makesSound: true, link: 'good', delayMs: 5, later: false } as const;
    this.host = { ...player, id: 1, name: 'Mira', color: '#ffc163', track: tracks[0]!.id, rights: 'change' };
    this.me = { ...player, id: 2, name: 'Ana', color: '#4fa8ea', track: tracks[1]?.id ?? tracks[0]!.id };
    this.transport = this.#transport('stopped', 0, 0);
    vi.stubGlobal('WebSocket', this.#sockets());
  }

  #sockets(): unknown {
    const host = this;
    return class extends Line {
      constructor(readonly url: URL) {
        super(host);
        host.line = this;
        host.lines++;
      }
    };
  }

  now(): number {
    return performance.now() + this.ahead;
  }
  get project() {
    return this.session.view.project;
  }
  of<T extends GuestMsg['type']>(type: T): Extract<GuestMsg, { type: T }>[] {
    return this.heard.filter((message) => message.type === type) as Extract<GuestMsg, { type: T }>[];
  }

  /** In order, like a real connection. */
  travel(arrive: () => void): void {
    const now = performance.now();
    this.#waiting = this.#waiting.filter((at) => at > now);
    const at = Math.max(now + this.delay(), ...this.#waiting);
    this.#waiting.push(at);
    setTimeout(arrive, at - now);
  }

  say(message: object | string): void {
    const { line } = this;
    const data = typeof message === 'string' ? message : JSON.stringify(message);
    this.travel(() => line?.readyState === 1 && line.onmessage?.({ data } as MessageEvent));
  }

  answer(message: GuestMsg): void {
    const received = this.now();
    switch (message.type) {
      case 'hello':
        if (message.secret !== SECRET && message.ticket !== TICKET) {
          return this.say({ type: 'closed', why: 'wrongLink', text: 'This link does not work any more.', comeBack: false });
        }
        if (message.ticket !== TICKET) this.say({ type: 'waiting', host: this.host.name });
        if (this.welcoming || message.ticket === TICKET) this.letIn();
        return;
      case 'ping':
        return this.say({ type: 'pong', n: message.n, t0: message.t0, t1: received, t2: this.now() });
      case 'wish': {
        const text = this.refuse?.(message.action) ?? null;
        if (!text) this.do(message.action, 2);
        return this.say({ type: 'answer', id: message.id, refused: text && { why: 'session', text } });
      }
    }
  }

  letIn(): void {
    const { canUndo, canRedo, undoLabel, recording } = this.session.view;
    this.say({
      type: 'welcome', protocol: 1, you: 2, ticket: TICKET, players: [this.host, this.me],
      settings: { rights: 'play', everyoneTransport: false, timing: 'auto' }, seq: this.seq,
      project: this.project, view: { canUndo, canRedo, undoLabel, recording }, transport: this.transport,
    });
  }

  tellPlayers(): void {
    this.say({ type: 'players', players: [this.host, this.me], settings: { rights: 'play', everyoneTransport: false, timing: 'auto' } });
  }

  /** The host's session does something, and everybody hears about it. */
  do(action: Action, by = 1): void {
    const before = this.project;
    const commands = this.session.dispatch(action);
    const cmds = commands ? (JSON.parse(new TextDecoder().decode(commands)) as EngineCmd[]) : [];
    const { canUndo, canRedo, undoLabel } = this.session.view;
    const edits: Edit[] = [{ op: 'set', path: ['view', 'canUndo'], value: canUndo }, { op: 'set', path: ['view', 'canRedo'], value: canRedo }, { op: 'set', path: ['view', 'undoLabel'], value: undoLabel }];
    if (before !== this.project) {
      const same = before.tracks.length === this.project.tracks.length;
      if (same) {
        for (const [i, track] of this.project.tracks.entries()) {
          if (track !== before.tracks[i]) edits.push({ op: 'set', path: ['project', 'tracks', i], value: track });
        }
        const { tracks: _, ...head } = this.project;
        for (const [key, value] of Object.entries(head)) edits.push({ op: 'set', path: ['project', key], value });
      } else edits.push({ op: 'set', path: ['project'], value: this.project });
    }
    this.change(cmds, edits, by);
  }
  change(cmds: object[], edits: Edit[], by = 1): void {
    this.say({ type: 'change', seq: ++this.seq, by, cmds, edits });
  }

  play(tick = 0): void {
    this.transport = this.#transport('playing', tick, this.transport.run + 1);
    this.say({ type: 'transport', transport: this.transport });
  }
  stop(tick = 0): void {
    this.transport = this.#transport('stopped', tick, this.transport.run + 1);
    this.say({ type: 'transport', transport: this.transport });
  }
  #transport(state: JamTransport['state'], tick: number, run: number): JamTransport {
    const { tempo, timeSig, cycle } = this.project;
    return { state, tick, run, at: this.now(), tempo, timeSig, cycle };
  }
}
