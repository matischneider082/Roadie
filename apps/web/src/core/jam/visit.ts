/**
 * One guest's visit, from typing a name to leaving: the connection to the host's computer, coming back
 * when it breaks, and what time it is over there. Knows nothing about sound or the song.
 *
 *     naming --join--> waiting --the host says yes--> joined <--> reconnecting
 *                         |                              |              |
 *                         +--> refused --join--> ...     +--> ended <---+
 */
import type { JamState, JamWhy } from './index';
import { HostClock } from './clock';
import { forgetTicket, keepTicket, type Entry, type Invitation } from './address';
import {
  HOST_ID,
  PROTOCOL,
  readHostMsg,
  type Change,
  type GuestMsg,
  type HostMsg,
  type JamPlayer,
  type JamSettings,
  type JamTransport,
  type PlayedNote,
  type Welcome,
} from './messages';

export interface VisitHandlers {
  /** In, or back in. Everything known about the song before is out of date. False when it makes no sense. */
  welcome(welcome: Welcome): boolean;
  /** False when it does not fit the song, which is then fetched anew. */
  change(change: Change): boolean;
  transport(transport: JamTransport): void;
  notes(player: number, track: number, notes: readonly PlayedNote[], later: boolean): void;
  silence(player: number): void;
  answer(wish: number, refused: string | null): void;
  /** `state`, `players` or something else to be drawn is different. */
  changed(): void;
  /** What the page would like to be called with, asked for each time it introduces itself. */
  introduction(): { makesSound: boolean; controller?: boolean };
}

/** What this needs from a WebSocket. Tests bring their own. */
export type Socket = Pick<WebSocket, 'send' | 'close' | 'readyState' | 'bufferedAmount'> & {
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  onerror: ((event: Event) => void) | null;
};
export type OpenSocket = () => Socket;

const SOCKET_PATH = '/jam';
const OPEN = 1;

/** Between attempts to come back; the last one is repeated. */
const RETRY_MS = [250, 1000, 2000, 4000, 8000] as const;
/** The host keeps a place this long. */
const GIVE_UP_MS = 10 * 60_000;
/** Attempts to get to the door at all. */
const KNOCKS = 5;
/** No answer to a ping for this long: the connection is dead, whatever the browser thinks. */
const DEAD_MS = 8000;
/** The same just after the computer woke up or the page came back, when that is likely. */
const DEAD_AFTER_WAKING_MS = 2500;
/** Fetching the song anew this often in a minute does not help. */
const MOST_REPAIRS = 4;
const REPAIRS_WINDOW_MS = 60_000;
/** With this much waiting to be sent, only what matters goes out. */
const CLOGGED_BYTES = 64 * 1024;
/** The host hangs up on longer messages. Wishes are divided before they come here, see `wishes.ts`. */
const LONGEST_MESSAGE = 250 * 1024;
/** As many letters as the host lets a name have. */
export const LONGEST_NAME = 24;

const NO_SECRET = 'This page needs the whole link. Open it once more, or ask for a new one.';
const NOT_FOUND = "The host's computer cannot be reached. Ask whether the session is still on, then try again.";
const LOST = 'The connection is gone and could not be made again. Ask for the link to come back.';
const MISMATCH = 'This page and the host no longer understand each other. Reload the page, or ask for a new link.';
const LEFT = 'You have left the session.';

/** One line, without what cannot be seen, and not too long. */
const cleanName = (name: string): string => {
  const line = name.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, ' ').replace(/\s+/g, ' ').trim();
  // By whole characters: half of an emoji is something the host cannot read.
  return [...line].slice(0, LONGEST_NAME).join('').trim();
};

export function openSocket(): Socket {
  const address = new URL(SOCKET_PATH, location.href);
  address.protocol = address.protocol === 'https:' ? 'wss:' : 'ws:';
  return new WebSocket(address) as Socket;
}

export class Visit {
  state: JamState = 'naming';
  message: string | null = null;
  /** Why it is refused or over. */
  why: JamWhy | null = null;
  players: readonly JamPlayer[] = [];
  settings: JamSettings = { rights: 'play', everyoneTransport: false, timing: 'auto' };
  /** This guest's number, once there is one. */
  me: number | null = null;
  /** What the host is called, once known. */
  host: string | null = null;
  name = '';
  /** True when connecting or admitted as a companion controller. */
  controller = false;
  readonly clock = new HostClock();

  #handlers: VisitHandlers;
  #open: OpenSocket;
  #secret: string | null = null;
  #ticket: string | null = null;
  #socket: Socket | null = null;
  #retry: ReturnType<typeof setTimeout> | undefined;
  #attempts = 0;
  #lostAt = 0;
  #seq = 0;
  #repairs: number[] = [];
  #pinger: ReturnType<typeof setTimeout> | undefined;
  #pingAt = Infinity;
  #pings = 0;
  /** When the oldest ping without an answer was sent, and how long to wait for one. */
  #unanswered: number | null = null;
  #patience = DEAD_MS;

  constructor(entry: Entry, handlers: VisitHandlers, open: OpenSocket = openSocket) {
    this.#handlers = handlers;
    this.#open = open;
    if ('ticket' in entry) {
      this.#ticket = entry.ticket;
      this.name = entry.name;
      this.host = entry.host ?? null;
      this.controller = Boolean(entry.controller);
      this.state = 'reconnecting';
    } else this.#take(entry);
  }

  /** Come back after a reload; without a ticket there is a name to be typed first. */
  begin(): void {
    document.addEventListener('visibilitychange', this.#wake);
    window.addEventListener('online', this.#wake);
    window.addEventListener('pageshow', this.#wake);
    if (this.#ticket === null) return;
    this.#lostAt = performance.now();
    this.#connect();
  }

  /** Another link was opened in this tab. */
  startOver(invitation: Invitation): void {
    this.#hangUp();
    this.clock.reset();
    this.#ticket = null;
    this.me = null;
    this.players = [];
    this.#take(invitation);
    this.#handlers.changed();
  }

  #take({ secret, from = '', controller = false }: Invitation): void {
    this.host = cleanName(from) || null;
    this.#secret = secret;
    this.controller = controller;
    this.state = secret === null ? 'refused' : 'naming';
    this.message = secret === null ? NO_SECRET : null;
    this.why = secret === null ? 'noSecret' : null;
  }

  /** `join` would ask the host. */
  get canAsk(): boolean {
    return this.#secret !== null && ['naming', 'refused', 'ended'].includes(this.state);
  }

  join(name: string, options?: { controller?: boolean }): void {
    if (!this.canAsk) return;
    if (options?.controller !== undefined) this.controller = options.controller;
    this.name = cleanName(name) || 'Guest';
    this.#attempts = 0;
    this.#become('waiting', null);
    this.#connect();
  }

  /** Out of the session, or away from its door. */
  leave(): void {
    this.send({ type: 'leave' });
    if (this.state === 'waiting' && this.#secret !== null) {
      this.#hangUp();
      return this.#become('naming', null);
    }
    this.#end('ended', LEFT, 'left');
  }

  dispose(): void {
    this.#hangUp();
    document.removeEventListener('visibilitychange', this.#wake);
    window.removeEventListener('online', this.#wake);
    window.removeEventListener('pageshow', this.#wake);
  }

  /** False when there is no connection. */
  send(message: GuestMsg): boolean {
    if (this.#socket?.readyState !== OPEN) return false;
    const text = JSON.stringify(message);
    if (text.length > LONGEST_MESSAGE) {
      console.error(`A message of type ${message.type} is too long to send`);
      return false;
    }
    this.#socket.send(text);
    return true;
  }
  /** More is waiting to be sent than the connection can take. */
  get clogged(): boolean {
    return (this.#socket?.bufferedAmount ?? 0) > CLOGGED_BYTES;
  }

  // ------------------------------------------------------------------ the connection

  #connect(): void {
    this.#hangUp();
    let socket: Socket;
    try {
      socket = this.#open();
    } catch (error) {
      console.error('The connection could not be opened', error);
      return this.#end('refused', NOT_FOUND, 'unreachable');
    }
    this.#socket = socket;
    socket.onopen = () => this.#sayHello();
    socket.onmessage = ({ data }) => {
      if (this.#socket === socket) this.#hear(data);
    };
    socket.onclose = () => {
      if (this.#socket === socket) this.#lost();
    };
  }

  #hangUp(): void {
    clearTimeout(this.#retry);
    clearTimeout(this.#pinger);
    this.#pingAt = Infinity;
    this.#unanswered = null;
    const socket = this.#socket;
    this.#socket = null;
    if (!socket) return;
    socket.onopen = socket.onmessage = socket.onclose = null;
    socket.close();
  }

  #sayHello(): void {
    const intro = this.#handlers.introduction();
    this.send({
      type: 'hello',
      protocol: PROTOCOL,
      // After a reload only the ticket is left, on purpose.
      secret: this.#secret ?? '',
      name: this.name,
      sound: null,
      app: import.meta.env.PROD ? `web ${__CORE_VERSION__}` : 'web, development',
      ticket: this.#ticket,
      makesSound: intro.makesSound,
      ...(intro.controller && { controller: true }),
    });
  }

  /** The connection broke. */
  #lost(): void {
    this.#hangUp();
    const now = performance.now();
    if (this.state === 'joined') {
      this.#attempts = 0;
      this.#lostAt = now;
      this.#become('reconnecting', null);
    }
    if (this.state === 'reconnecting' ? now - this.#lostAt > GIVE_UP_MS : this.#attempts >= KNOCKS - 1) {
      return this.state === 'reconnecting' ? this.#end('ended', LOST, 'lost') : this.#end('refused', NOT_FOUND, 'unreachable');
    }
    const pause = RETRY_MS[Math.min(this.#attempts++, RETRY_MS.length - 1)]!;
    // Not everybody at the same moment when it was the host's connection that broke.
    this.#retry = setTimeout(() => this.#connect(), pause * (0.75 + Math.random() / 2));
  }

  /** Fetch everything anew, because this page's idea of the song is wrong. */
  repair(reason: string): void {
    console.warn(`Fetching the song anew: ${reason}`);
    const now = performance.now();
    this.#repairs = this.#repairs.filter((at) => now - at < REPAIRS_WINDOW_MS);
    this.#repairs.push(now);
    if (this.#repairs.length > MOST_REPAIRS || !this.#ticket) return this.#end('ended', MISMATCH, 'mismatch');
    this.#lost();
  }

  #end(state: 'refused' | 'ended', message: string, why: JamWhy): void {
    this.#hangUp();
    this.#ticket = null;
    forgetTicket();
    this.#become(state, message, why);
  }

  /** The page is looked at again, or the network is back. Do not wait for timers that slept. */
  #wake = (): void => {
    if (document.visibilityState === 'hidden') return;
    if (this.state === 'reconnecting' && !this.#socket) return this.#connect();
    if (this.state !== 'joined') return;
    this.#patience = DEAD_AFTER_WAKING_MS;
    this.#unanswered = null;
    this.#ping();
  };

  // ------------------------------------------------------------------ the clock

  #ping = (): void => {
    clearTimeout(this.#pinger);
    const now = performance.now();
    if (this.#unanswered !== null && now - this.#unanswered > this.#patience) return this.#lost();
    const { delay, jitter, nextPing } = this.clock;
    const link = delay === null ? null : { delayMs: delay, jitterMs: jitter };
    if (this.send({ type: 'ping', n: ++this.#pings, t0: now, link })) this.#unanswered ??= now;
    const pause = Math.min(nextPing, this.#patience / 2);
    this.#pingAt = now + pause;
    this.#pinger = setTimeout(this.#ping, pause);
  };

  /**
   * Browsers let the timers of a hidden page run once a minute at most, but not what arrives from the
   * network or from the engine. Call this whenever something does.
   */
  beat(): void {
    if (performance.now() >= this.#pingAt) this.#ping();
  }

  // ------------------------------------------------------------------ what the host says

  #hear(data: unknown): void {
    const message = readHostMsg(data);
    if (message === 'unknown') return;
    if (message === null) return this.#garbled();
    // Before the host's yes there is nothing else to be said, and nothing else is listened to.
    if (this.state !== 'joined' && !['waiting', 'welcome', 'closed', 'pong'].includes(message.type)) return;
    this.#understand(message);
    this.beat();
  }

  #garbled(): void {
    if (this.state === 'joined') this.repair('a message could not be read');
    else this.#end(this.#ticket ? 'ended' : 'refused', MISMATCH, 'mismatch');
  }

  #understand(message: HostMsg): void {
    const handlers = this.#handlers;
    switch (message.type) {
      case 'waiting':
        this.host = message.host;
        this.#attempts = 0;
        return this.#become('waiting', null);
      case 'welcome':
        return this.#welcome(message);
      case 'players': {
        this.players = message.players;
        this.settings = message.settings;
        const me = this.players.find(({ id }) => id === this.me);
        if (me) this.controller = me.rights === 'control';
        return handlers.changed();
      }
      case 'answer':
        return handlers.answer(message.id, message.refused?.text ?? null);
      case 'change':
        if (message.seq !== this.#seq + 1) return this.repair(`change ${message.seq} came after ${this.#seq}`);
        this.#seq = message.seq;
        if (!handlers.change(message)) this.repair('a change did not fit');
        return;
      case 'transport':
        return handlers.transport(message.transport);
      case 'notes':
        return handlers.notes(message.player, message.track, message.notes, message.later);
      case 'silence':
        return handlers.silence(message.player);
      case 'pong': {
        const { t0: sent, t1: hostReceived, t2: hostSent } = message;
        this.#unanswered = null;
        this.#patience = DEAD_MS;
        this.clock.add({ sent, hostReceived, hostSent, received: performance.now() });
        return;
      }
      case 'closed':
        return this.#closed(message);
    }
  }

  #welcome(welcome: Welcome): void {
    if (welcome.protocol !== PROTOCOL) return this.#end('refused', MISMATCH, 'mismatch');
    this.#ticket = welcome.ticket;
    this.me = welcome.you;
    this.players = welcome.players;
    this.settings = welcome.settings;
    this.host = welcome.players.find(({ id }) => id === HOST_ID)?.name ?? this.host;
    const isController = welcome.players.find(({ id }) => id === welcome.you)?.rights === 'control';
    this.controller = isController;
    keepTicket(welcome.ticket, this.name, this.host, undefined, isController);
    this.#seq = welcome.seq;
    this.#attempts = 0;
    if (!this.#handlers.welcome(welcome)) return this.#end('ended', MISMATCH, 'mismatch');
    this.#become('joined', null);
    this.#ping();
  }

  #closed({ why, text, comeBack }: Extract<HostMsg, { type: 'closed' }>): void {
    if (comeBack && this.#ticket) return this.#lost();
    this.#end(this.#ticket || this.state === 'joined' ? 'ended' : 'refused', text, why as JamWhy);
  }

  #become(state: JamState, message: string | null, why: JamWhy | null = null): void {
    this.why = why;
    this.state = state;
    this.message = message;
    this.#handlers.changed();
  }
}
