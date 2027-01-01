/**
 * Playing the drawn neck with fingers.
 *
 *   touch            plucks a string at a fret
 *   along a string   slides, fret by fret
 *   across a little  bends, once the finger has rested on the string for a moment
 *   across strings   strums: each string sounds as the finger passes over it, and rings on
 *   lift             ends everything that finger plays
 *
 * A string plays one note at a time. A second finger on it hammers on, and lifting it pulls off
 * back to the first.
 */
import { fretAt, stringAt, stringY, wireOf, type NeckShape } from './neckShape';

export interface TouchSound {
  on(id: number, key: number, vel: number, string: number): void;
  bend(id: number, semis: number): void;
  off(id: number): void;
}

/** A string sounding under a finger. */
export interface Voice {
  finger: number;
  id: number;
  /** Where it was plucked, and where the finger is now. */
  from: number;
  fret: number;
  /** Semitones on top of `fret`. */
  bend: number;
}

interface Finger {
  x: number;
  y: number;
  time: number;
  /** The string it is on, and since when. */
  string: number;
  since: number;
  /** Bends are measured from here, once it is known. */
  bendFrom: number | null;
}

const TAP_VELOCITY = 92;
const PULL_OFF_VELOCITY = 70;
/** A finger that strums never rests on a string this long. */
const REST_MS = 120;
/** Sideways wobble that is no bend, in pixels. */
const BEND_AFTER = 9;
const MOST_BEND = 1.5;
/** How far beyond a wire a slide has to go before the next fret counts. */
const WIRE_MARGIN = 5;

export class NeckTouch {
  /** By string number, 1 to 6. */
  readonly voices: (Voice | null)[] = Array.from({ length: 7 }, () => null);
  #fingers = new Map<number, Finger>();
  #sound: TouchSound;
  #keyAt: (string: number, fret: number) => number;

  constructor(sound: TouchSound, keyAt: (string: number, fret: number) => number) {
    this.#sound = sound;
    this.#keyAt = keyAt;
  }

  /** `time` is in milliseconds. */
  down(finger: number, x: number, y: number, time: number, shape: NeckShape): void {
    const string = stringAt(shape, y);
    this.#fingers.set(finger, { x, y, time, string, since: time, bendFrom: null });
    this.#pluck(finger, string, fretAt(shape, x), TAP_VELOCITY);
  }

  move(finger: number, x: number, y: number, time: number, shape: NeckShape): void {
    const f = this.#fingers.get(finger);
    if (!f) return;
    this.#strum(finger, f, x, y, time, shape);
    this.#slideAndBend(finger, f, x, y, time, shape);
    f.x = x;
    f.y = y;
    f.time = time;
  }

  up(finger: number): void {
    if (!this.#fingers.delete(finger)) return;
    this.voices.forEach((voice, string) => {
      if (voice?.finger !== finger) return;
      this.#end(string);
      const waiting = [...this.#fingers].findLast(([, other]) => other.string === string);
      if (waiting) this.#pluck(waiting[0], string, this.#rested.get(waiting[0]) ?? 0, PULL_OFF_VELOCITY);
    });
    this.#rested.delete(finger);
  }

  allUp(): void {
    this.#rested.clear();
    for (const finger of [...this.#fingers.keys()]) this.up(finger);
  }

  /** The fret each finger is on, for pulling off to it. */
  #rested = new Map<number, number>();

  #strum(finger: number, f: Finger, x: number, y: number, time: number, shape: NeckShape): void {
    const direction = Math.sign(y - f.y);
    if (direction === 0) return;
    const speed = Math.abs(y - f.y) / Math.max(1, time - f.time);
    for (let string = f.string + direction; string >= 1 && string <= 6; string += direction) {
      const line = stringY(shape, string);
      const passed = direction > 0 ? f.y < line && y >= line : f.y > line && y <= line;
      if (!passed) {
        if (direction > 0 ? line > y : line < y) break;
        continue;
      }
      const old = this.voices[f.string];
      if (old?.finger === finger && old.bend !== 0) this.#shape(old, old.fret, 0);
      const crossingX = f.x + ((x - f.x) * (line - f.y)) / (y - f.y);
      f.string = string;
      f.since = time;
      f.bendFrom = null;
      this.#pluck(finger, string, fretAt(shape, crossingX), Math.round(Math.min(120, 56 + speed * 42)));
    }
  }

  #slideAndBend(finger: number, f: Finger, x: number, y: number, time: number, shape: NeckShape): void {
    const voice = this.voices[f.string];
    if (voice?.finger !== finger) return;
    if (f.bendFrom === null && time - f.since >= REST_MS) f.bendFrom = f.y;
    const across = f.bendFrom === null ? 0 : Math.abs(y - f.bendFrom) - BEND_AFTER;
    const bend = Math.min(1, Math.max(0, across) / (shape.spacing - BEND_AFTER)) * MOST_BEND;

    const fret = fretAt(shape, x);
    const wire = wireOf(shape, Math.min(fret, voice.fret));
    const slid = fret !== voice.fret && (Math.abs(fret - voice.fret) > 1 || Math.abs(x - wire) > WIRE_MARGIN);
    this.#shape(voice, slid ? fret : voice.fret, bend);
    this.#rested.set(finger, voice.fret);
  }

  #shape(voice: Voice, fret: number, bend: number): void {
    if (voice.fret === fret && voice.bend === bend) return;
    voice.fret = fret;
    voice.bend = bend;
    this.#sound.bend(voice.id, fret - voice.from + bend);
  }

  #pluck(finger: number, string: number, fret: number, velocity: number): void {
    this.#end(string);
    const id = finger * 8 + string;
    this.voices[string] = { finger, id, from: fret, fret, bend: 0 };
    this.#rested.set(finger, fret);
    this.#sound.on(id, this.#keyAt(string, fret), velocity, string);
  }

  #end(string: number): void {
    const voice = this.voices[string];
    if (!voice) return;
    this.voices[string] = null;
    this.#sound.off(voice.id);
  }
}
