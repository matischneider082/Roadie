/**
 * Keeps this guest's playhead where the host's is, so that everybody hears the same beat at the same
 * moment.
 *
 * Sixty times a second the engine says which position it is making sound for. Together with when that
 * sound is heard and what the host's clock will show then, this gives the distance to the host. A large
 * one is jumped at once. A small one, such as two sound cards make that do not run equally fast, is
 * closed by playing a trace faster or slower for a second or two. Nobody hears that, no note is struck
 * twice, and what waits to sound one loop later stays: a jump, however short, would throw it away.
 */
import type { EngineStatus } from '../model';
import type { ToEngine } from '../protocol';
import type { HostClock } from './clock';
import type { JamTransport } from './messages';
import { advance, beatsLeft, loopOf, ticksBetween, ticksPerMs, type Tempo } from './position';
import type { SpeakerClock } from './speaker';

/** Closer than this nobody hears a difference, and measuring gets no better. */
const FINE_MS = 4;
/** Further apart than this it is a jump, not drift. */
const JUMP_MS = 60;
/** Just after a start, while the ear has yet to settle, less is needed for a jump. */
const FRESH_MS = 3000;
const FRESH_JUMP_MS = 12;
/** How many measurements in a row to take the middle one of: a quarter of a second. */
const MEASUREMENTS = 15;
/** For a message to have reached the audio thread, and everything made before it to be out of the way. */
const SETTLE_MS = 300;
/** A small gap is closed in about this time, but never by playing this much faster or slower. */
const LEAN_MS = 2000;
const MOST_LEAN = 0.008;
/** Then it is measured again. */
const LONGEST_LEAN_MS = 4000;

export interface FollowerPorts {
  clock: HostClock;
  speaker: SpeakerClock;
  /** The tempo that the engine here was told. */
  bpm(): number;
  send(message: ToEngine): void;
}

const isRolling = ({ state }: JamTransport): boolean => state === 'playing' || state === 'recording';
const tempoOf = ({ tempo: bpm, cycle, timeSig }: JamTransport): Tempo => ({ bpm, cycle, timeSig });

export class Follower {
  /** What the host said last. */
  transport: JamTransport | null = null;
  /** The run before that one, and when the news of its end came. */
  #before: JamTransport | null = null;
  #newsAt = 0;
  #ports: FollowerPorts;
  /** What the engine was told last. */
  #told: JamTransport | null = null;
  /** When it was told to start from somewhere else. */
  #startedAt = 0;
  /** No use in measuring before. */
  #waitUntil = 0;
  #errors: number[] = [];

  constructor(ports: FollowerPorts) {
    this.#ports = ports;
  }

  hostSays(transport: JamTransport, now = performance.now()): void {
    if (this.transport && this.transport.run !== transport.run) {
      this.#before = this.transport;
      this.#newsAt = now;
    }
    // A count-in does not begin again when the tempo changes in the middle of it.
    const isSameCount = this.transport?.state === 'countIn' && transport.state === 'countIn';
    this.transport = isSameCount ? { ...transport, at: this.transport!.at } : transport;
  }

  /**
   * The run of the song in the player's ears at a moment on this computer's clock. After the news of a
   * stop or a jump, the speaker plays the song from before it for another `latency` milliseconds.
   */
  heardIn(moment: number, latency: number): JamTransport | null {
    return this.#before && moment < this.#newsAt + latency ? this.#before : this.transport;
  }

  /** The engine is new, or was given another song, and stands still. */
  engineReset(): void {
    this.#told = null;
    this.#errors = [];
  }

  /** The engine was told another tempo, which it is to keep. */
  tempoChanged(): void {
    this.#lean(0, 0);
  }

  /** Where the host's playhead is when this computer's clock shows `now`, or would be in an earlier run. */
  positionAt(now: number, transport = this.transport): number {
    if (!transport) return 0;
    const { clock } = this.#ports;
    if (!isRolling(transport) || !clock.known) return transport.tick;
    return advance(transport.tick, clock.toHost(now) - transport.at, tempoOf(transport));
  }

  /** The beats the host still counts before recording, with so many bars of them in all. 0 when they are not counting. */
  countAt(now: number, bars: number): number {
    const { transport } = this;
    const { clock } = this.#ports;
    if (transport?.state !== 'countIn' || !clock.known) return 0;
    return beatsLeft(transport.tick, clock.toHost(now) - transport.at, bars, tempoOf(transport));
  }

  /** The engine is at `status.tick` when the `AudioContext` says `at`. */
  engineAt(status: Pick<EngineStatus, 'state' | 'tick'>, at: number, now: number): void {
    const { transport } = this;
    if (!transport) return;
    if (!isRolling(transport)) return this.#standStill(transport);
    const heard = this.#ports.speaker.heardAt(at);
    if (heard === null || !this.#ports.clock.known) return;
    if (this.#told?.run !== transport.run || !isRolling(this.#told)) {
      this.#startedAt = now;
      return this.#follow(at, heard, now);
    }
    if (now < this.#waitUntil) return;
    // Something else stopped it, such as a song that was loaded.
    if (status.state !== 'playing') return this.#follow(at, heard, now);
    this.#measure(status.tick, at, heard, now);
  }

  #standStill(transport: JamTransport): void {
    const same = this.#told && !isRolling(this.#told) && this.#told.tick === transport.tick;
    this.#told = transport;
    this.#errors = [];
    if (!same) this.#ports.send({ type: 'standStill', tick: transport.tick });
  }

  #measure(tick: number, at: number, heard: number, now: number): void {
    const tempo = tempoOf(this.transport!);
    this.#errors.push(ticksBetween(tick, this.positionAt(heard), tempo) / ticksPerMs(tempo.bpm));
    if (this.#errors.length < MEASUREMENTS) return;
    /** Milliseconds the host is ahead. */
    const error = [...this.#errors].sort((a, b) => a - b)[MEASUREMENTS >> 1]!;
    this.#errors.shift();
    const size = Math.abs(error);
    if (size <= FINE_MS) return;
    if (size > (now - this.#startedAt < FRESH_MS ? FRESH_JUMP_MS : JUMP_MS)) return this.#follow(at, heard, now);
    const by = Math.min(MOST_LEAN, Math.max(-MOST_LEAN, error / LEAN_MS));
    const ms = Math.min(LONGEST_LEAN_MS, error / by);
    this.#lean(by, at + ms / 1000);
    this.#waitUntil = now + ms + SETTLE_MS;
    this.#errors = [];
  }

  /** Play faster by this share, or slower if it is negative, until this moment of context time. */
  #lean(by: number, until: number): void {
    this.#ports.send({ type: 'lean', bpm: this.#ports.bpm(), by, until });
  }

  /** Be where the host is. */
  #follow(at: number, heard: number, now: number): void {
    const transport = this.transport!;
    const tempo = tempoOf(transport);
    const loop = loopOf(tempo);
    const moving = {
      tick: this.positionAt(heard),
      at,
      ticksPerSecond: ticksPerMs(tempo.bpm) * 1000,
      loop: loop && { start: loop.start, end: loop.end },
    };
    this.#ports.send({ type: 'follow', moving });
    this.#told = transport;
    this.#waitUntil = now + SETTLE_MS;
    this.#errors = [];
  }
}
