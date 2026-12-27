/** What this guest plays, on its way to the host, and what others play, on its way to the engine. */
import type { EngineCmd, EngineEvent, EngineStatus, PerfEvent } from '../model';
import { PREVIEW_TOUCH } from '../session';
import type { PlayedNote } from './messages';

/** Touch notes are numbered from here in the engine, sequenced ones from the second number on. */
const FIRST_TOUCH_NOTE = 0x8000_0000;
const FIRST_SEQUENCED_NOTE = 0xc000_0000;
/** Notes that only the editor lets be heard are nobody else's business. */
const isPreview = (note: number): boolean =>
  note >= FIRST_TOUCH_NOTE + PREVIEW_TOUCH && note < FIRST_SEQUENCED_NOTE;

/** Notes played in this browser's engine. `heardAt` says where the player heard the song at that moment. */
export function performed(events: readonly EngineEvent[], heardAt: (tick: number, ev: PerfEvent) => number): PlayedNote[] {
  const notes: PlayedNote[] = [];
  for (const event of events) {
    if (event.type !== 'performed' || isPreview(event.ev.note)) continue;
    notes.push({ tick: heardAt(event.tick, event.ev), ev: event.ev });
  }
  return notes;
}

/** Longer ago than this, what was struck has not become a note. */
const FORGOTTEN_MS = 250;

/**
 * Remembers when keys were struck and let go. The engine only knows the block of sound a note was in time
 * for, and with some speakers blocks are made many at a time.
 */
export class Strokes {
  #waiting: { key: number; on: boolean; at: number }[] = [];
  /** Which key a held note is, since its end does not say. */
  #keys = new Map<number, number>();

  /** A key went down or up at `at`, and the engine is about to hear of it. */
  add(key: number, on: boolean, at: number): void {
    this.#waiting = this.#waiting.filter((stroke) => at - stroke.at < FORGOTTEN_MS);
    this.#waiting.push({ key, on, at });
  }

  /** When this happened, or null for what was not a stroke. */
  momentOf(ev: PerfEvent, now: number): number | null {
    if (ev.type !== 'on' && ev.type !== 'off') return null;
    const on = ev.type === 'on';
    if (on) this.#keys.set(ev.note, ev.key);
    const key = this.#keys.get(ev.note);
    if (!on) this.#keys.delete(ev.note);
    const i = this.#waiting.findIndex((stroke) => stroke.key === key && stroke.on === on && now - stroke.at < FORGOTTEN_MS);
    return i < 0 ? null : this.#waiting.splice(i, 1)[0]!.at;
  }
}

/** Bends may travel together for this long. Nobody hears that, and it makes a tenth of the messages. */
const TOGETHER_MS = 12;
const MOST_AT_ONCE = 64;

/**
 * Sends what is played: beginnings and ends of notes at once, their bends a few milliseconds' worth together.
 * All notes of one message were heard in the same run of the host's transport.
 */
export class NoteSender {
  #send: (notes: PlayedNote[], run: number | undefined) => void;
  #waiting: PlayedNote[] = [];
  #run: number | undefined;
  #sentAt = -Infinity;

  constructor(send: (notes: PlayedNote[], run: number | undefined) => void) {
    this.#send = send;
  }

  /** `now` in milliseconds. Call it often, also with nothing new. */
  add(notes: readonly PlayedNote[], now: number, run = this.#run): void {
    if (run !== this.#run) {
      this.#flush(now);
      this.#run = run;
    }
    this.#waiting.push(...notes);
    const urgent = essential(notes).length > 0 || this.#waiting.length >= MOST_AT_ONCE;
    if (urgent || now - this.#sentAt >= TOGETHER_MS) this.#flush(now);
  }

  #flush(now: number): void {
    if (this.#waiting.length === 0) return;
    const going = thinned(this.#waiting);
    this.#waiting = [];
    this.#sentAt = now;
    for (let i = 0; i < going.length; i += MOST_AT_ONCE) this.#send(going.slice(i, i + MOST_AT_ONCE), this.#run);
  }

  forget(): void {
    this.#waiting = [];
  }
}

/** Of several bends of one note in the same few milliseconds, only the last matters. The same for expression. */
function thinned(notes: readonly PlayedNote[]): PlayedNote[] {
  const kept: PlayedNote[] = [];
  const latest = new Map<string, number>();
  for (const played of notes) {
    const { ev } = played;
    if (ev.type === 'on' || ev.type === 'off') {
      // What came before the note began or ended stays before it.
      latest.clear();
    } else {
      const key = `${ev.type} ${ev.note}`;
      const at = latest.get(key);
      if (at !== undefined) {
        kept[at] = played;
        continue;
      }
      latest.set(key, kept.length);
    }
    kept.push(played);
  }
  return kept;
}

/** What still has to go out when the connection cannot take everything. */
export const essential = (notes: readonly PlayedNote[]): PlayedNote[] =>
  notes.filter(({ ev }) => ev.type === 'on' || ev.type === 'off');

/**
 * Commands for notes of another player. `age` says how many milliseconds ago somebody heard this
 * position, or null while the song stands still. After a hiccup of the connection, notes from long ago
 * would all sound at once, so they are left out.
 */
export function guestCommands(
  player: number,
  track: number,
  notes: readonly PlayedNote[],
  later: boolean,
  age: (tick: number) => number | null,
): EngineCmd[] {
  const stale = ({ tick, ev }: PlayedNote) => !later && ev.type === 'on' && (age(tick) ?? 0) > STALE_MS;
  return notes.filter((note) => !stale(note)).map(({ tick, ev }) => ({ type: 'guest', player, track, tick, later, ev }));
}
const STALE_MS = 700;

interface HeldGuestNote {
  track: number;
  tick: number;
  later: boolean;
  key: number;
  vel: number;
  string: number;
  semis: number;
  expr?: number;
}

/**
 * Remembers notes other players are still holding, so they can be played again if this browser's
 * engine restarts while they are held.
 */
export class HeldGuestNotes {
  #notes = new Map<number, Map<number, HeldGuestNote>>();

  /** Filters stale beginnings, updates held state, and returns the commands to send now. */
  hear(
    player: number,
    track: number,
    notes: readonly PlayedNote[],
    later: boolean,
    age: (tick: number) => number | null,
  ): EngineCmd[] {
    const commands = guestCommands(player, track, notes, later, age);
    for (const command of commands) {
      if (command.type !== 'guest') continue;
      const { tick, ev } = command;
      if (ev.type === 'on') {
        let held = this.#notes.get(player);
        if (!held) {
          held = new Map();
          this.#notes.set(player, held);
        }
        held.set(ev.note, { track, tick, later, key: ev.key, vel: ev.vel, string: ev.string, semis: 0 });
      } else if (ev.type === 'bend') {
        const note = this.#notes.get(player)?.get(ev.note);
        if (note) note.semis = ev.semis;
      } else if (ev.type === 'expr') {
        const note = this.#notes.get(player)?.get(ev.note);
        if (note) note.expr = ev.value;
      } else if (ev.type === 'off') {
        const held = this.#notes.get(player);
        if (held) {
          held.delete(ev.note);
          if (held.size === 0) this.#notes.delete(player);
        }
      }
    }
    return commands;
  }

  silence(player: number): void {
    this.#notes.delete(player);
  }

  keepOnly(playerIds: ReadonlySet<number>): void {
    for (const player of this.#notes.keys()) {
      if (!playerIds.has(player)) this.#notes.delete(player);
    }
  }

  clear(): void {
    this.#notes.clear();
  }

  /** Commands to bring a freshly started engine back up to every note still held. */
  commands(): EngineCmd[] {
    const out: EngineCmd[] = [];
    for (const [player, held] of this.#notes) {
      for (const [note, { track, tick, later, key, vel, string, semis, expr }] of held) {
        out.push({ type: 'guest', player, track, tick, later, ev: { type: 'on', note, key, vel, string } });
        if (semis !== 0) out.push({ type: 'guest', player, track, tick, later, ev: { type: 'bend', note, semis } });
        if (expr !== undefined) out.push({ type: 'guest', player, track, tick, later, ev: { type: 'expr', note, value: expr } });
      }
    }
    return out;
  }
}

interface Finger {
  note: number;
  key: number;
  vel: number;
  string: number;
  semis: number;
}

/**
 * The instrument of a browser that cannot make sound itself: fingers become notes here instead of in an
 * engine, and are heard from the host's speakers.
 */
export class SilentInstrument {
  #play: (ev: PerfEvent) => void;
  #fingers = new Map<number, Finger>();
  #notes = 0;

  constructor(play: (ev: PerfEvent) => void) {
    this.#play = play;
  }

  touchOn(id: number, key: number, vel: number, string: number): void {
    this.touchOff(id);
    const finger = { note: ++this.#notes, key: within(key, 0, 127), vel: within(vel, 1, 127), string: within(string, 0, 6), semis: 0 };
    this.#fingers.set(id, finger);
    const { note } = finger;
    this.#play({ type: 'on', note, key: finger.key, vel: finger.vel, string: finger.string });
  }

  touchBend(id: number, semis: number): void {
    const finger = this.#fingers.get(id);
    if (!finger || !Number.isFinite(semis)) return;
    finger.semis = Math.min(48, Math.max(-48, semis));
    this.#play({ type: 'bend', note: finger.note, semis: finger.semis });
  }

  touchOff(id: number): void {
    const finger = this.#fingers.get(id);
    if (this.#fingers.delete(id) && finger) this.#play({ type: 'off', note: finger.note });
  }

  allOff(): void {
    for (const id of [...this.#fingers.keys()]) this.touchOff(id);
  }

  /** Show the fingers the way the engine would. */
  fill(status: EngineStatus, tuning: readonly number[]): void {
    status.keys.fill(0);
    for (const string of status.strings) string.on = false;
    for (const { key, vel, string, semis } of this.#fingers.values()) {
      const nearest = within(key + semis, 0, 127);
      status.keys[nearest >> 5]! |= 1 << (nearest & 31);
      const live = status.strings[string - 1];
      if (live) Object.assign(live, { on: true, key, fret: Math.max(0, key - (tuning[string - 1] ?? key)), vel, bend: semis, level: 1 });
    }
    // As unsigned words, which is what the engine writes.
    for (let i = 0; i < status.keys.length; i++) status.keys[i]! >>>= 0;
  }
}

const within = (value: number, low: number, high: number): number =>
  Math.min(high, Math.max(low, Math.round(value) || 0));
