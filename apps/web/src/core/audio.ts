/**
 * Keeps one engine playing through the browser's audio output.
 *
 * Owns the AudioContext and the worklet, and replaces both when they die: the output device
 * vanished, the engine panicked, or the sound keeps breaking up at the current latency. The engine
 * starts empty every time; `ready` is the moment to send it everything.
 */
import workletUrl from './engine.worklet.ts?worker&url';
import { Instruments } from './instruments';
import { SpeakerClock } from './jam/speaker';
import { MidiQueue } from './midiQueue';
import { fencesMidi, isDeed, PROCESSOR_NAME, type EngineOptions, type FromEngine, type ToEngine } from './protocol';
import type { Bytes } from './wasm';

export interface AudioState {
  /** `off` also covers sound the browser has paused; `start()` brings it back. */
  state: 'off' | 'starting' | 'running' | 'failed';
  /** Plain words for the user, when there is something to say. */
  message?: string;
  /** With `failed`: another try on this page cannot help. */
  isFinal?: boolean;
  /** From a note reaching the engine to the speaker, as far as the browser knows. */
  latencyMs?: number;
}

export interface AudioHandlers {
  /** A new engine is listening and knows nothing yet. */
  ready(): void;
  /** `at` is when the position in `status` is due, in `AudioContext` time. */
  tick(events: Bytes | null, status: Float64Array<ArrayBuffer> | null, at: number, origin?: number): void;
  /** The engine is gone, with its notes and transport. Another may follow. */
  lost(): void;
  change(state: AudioState): void;
  /** True when a short silence would go unnoticed. */
  idle(): boolean;
  /** The engine can play this recorded instrument from now on. Build the sounds that use it again. */
  instrumentReady?(id: string): void;
  /** `instruments.states` was replaced. */
  instrumentsChanged?(): void;
  /** False when recorded instruments are not worth keeping in this browser. */
  keepInstruments?: boolean;
  /** Commands from another computer made no sense to the engine. It plays on without them. */
  refused?(reason: string): void;
}

/** Seconds, tried in order: as low as the hardware goes, then more if the sound breaks up. */
const LATENCY_HINTS: readonly number[] = [0, 0.02, 0.04];
const LATENCY_KEY = 'roadie.latency-step';
/** Sound that broke up in this many of the last ten seconds calls for the next step. */
const TOO_MANY_BAD_SECONDS = 3;
const BAD_SECONDS_WINDOW_MS = 10_000;
/** Trouble this soon after starting is the browser warming up. */
const SETTLE_MS = 3000;

/** An event that says it happened longer ago than this is from another clock. */
const OLDEST_EVENT_MS = 1000;

/** Clocks are rounded, but no sound was heard later than now by more than this. */
const FUTURE_MS = 50;

const START_TIMEOUT_MS = 10_000;
const RESUME_TIMEOUT_MS = 3000;
const WATCH_EVERY_MS = 1000;
const STALLED_MS = 2500;
const MAX_RESTARTS = 3;
const RESTART_WINDOW_MS = 30_000;

/** What a browser counts as permission to make sound. */
const GESTURES = ['pointerup', 'keydown'] as const;

const PAUSED = 'Sound is paused. Tap to carry on.';
const NO_OUTPUT = 'Could not open the sound output. Check that speakers or headphones are connected, then try again.';
const NOT_FETCHED = 'The sound engine could not be loaded. Check your connection, then try again.';
const NOT_ABLE = 'This browser cannot run the sound engine. Update it, or open Roadie in another one.';
/** On a plain http address no browser takes code for the sound. */
const NOT_ON_THIS_LINK = 'Browsers allow no sound on this link. Open Roadie at an address that starts with https.';
const NOT_STARTED = 'The sound engine did not start. If it fails again, restart the browser.';

/** A start that failed for another reason than the output, in words for the player. */
class NoEngine extends Error {
  /** This page will never have a place for the engine. */
  readonly isFinal: boolean;
  constructor(message: string, { cause, isFinal = false }: { cause: unknown; isFinal?: boolean }) {
    super(message, { cause });
    this.isFinal = isFinal;
  }
}

const decoder = new TextDecoder();

/** How often sound was not ready in time. Chrome has this; TypeScript does not know it yet. */
type WithStats = AudioContext & { playbackStats?: { underrunEvents: number } };

/** One AudioContext and the engine in it. */
interface Live {
  context: AudioContext;
  node: AudioWorkletNode;
  midi: MidiQueue | null;
  startedAt: number;
  /** Total so far, and when it last went up. */
  underruns: number;
  badSeconds: number[];
}

export class AudioHost {
  state: AudioState = { state: 'off' };
  /** Recorded instruments. Tell it which ones are needed whenever that changes. */
  readonly instruments: Instruments;
  #module: WebAssembly.Module;
  #handlers: AudioHandlers;
  #live: Live | null = null;

  /** Use the same clock for a practice backing and notes played in the worklet. */
  get playbackContext(): AudioContext | null { return this.#live?.context ?? null; }

  /** A parallel output tap. Never opens an input device or disturbs the speakers. */
  captureMix() {
    const live = this.#live;
    if (!live || live.context.state !== 'running') throw new Error('Start sound before recording a video.');
    const tap = live.context.createMediaStreamDestination();
    live.node.connect(tap);
    return {
      stream: tap.stream,
      close: () => {
        if (this.#live === live) live.node.disconnect(tap);
        tap.stream.getTracks().forEach((track) => track.stop());
      },
    };
  }
  #opening: Promise<void> | null = null;
  #restarts: number[] = [];
  #latencyStep = Number(sessionStorage.getItem(LATENCY_KEY)) || 0;
  #progress = { time: 0, at: 0 };
  /** When the sound made for a moment is heard. */
  #speaker = new SpeakerClock();
  #watch: ReturnType<typeof setInterval>;
  #disposed = false;

  constructor(module: WebAssembly.Module, handlers: AudioHandlers) {
    this.#module = module;
    this.#handlers = handlers;
    this.instruments = new Instruments(module, {
      ready: (id) => handlers.instrumentReady?.(id),
      change: () => handlers.instrumentsChanged?.(),
      keep: handlers.keepInstruments ?? true,
    });
    this.#watch = setInterval(() => this.#check(), WATCH_EVERY_MS);
    document.addEventListener('visibilitychange', this.#onVisible);
    for (const type of GESTURES) document.addEventListener(type, this.#onGesture, { capture: true });
    navigator.mediaDevices?.addEventListener('devicechange', this.#onDevices);
  }

  /** Call from a tap or key press. Never rejects: look at `state` for the outcome. */
  start(): Promise<void> {
    if (this.#opening) return this.#opening;
    this.#restarts = [];
    return this.#live ? this.#resume(this.#live) : this.#open();
  }

  /**
   * Dropped while no engine is running; `ready` brings a new one up to date. What the player does goes
   * together with what they were hearing.
   */
  send(message: ToEngine, transfer?: Transferable[], timeStamp?: number): void {
    if (!this.#live) return;
    const { node, midi } = this.#live;
    const heard = isDeed(message) ? this.#heardAt(momentOfEvent(timeStamp)) : null;
    if (typeof message === 'number' && midi?.push(message, heard)) return;
    const answer = heard !== null && isDeed(message) ? ({ type: 'answer', heard, what: message } satisfies ToEngine) : message;
    if (transfer) node.port.postMessage(answer, transfer);
    else node.port.postMessage(answer);
    if (fencesMidi(answer)) midi?.portMessage();
  }

  /** Use the same smoothed speaker clock for moving practice cues and timestamping input. */
  practiceTime(): number {
    return this.#live?.context.state === 'running' ? (this.#heardAt(performance.now()) ?? 0) : 0;
  }

  /** The `AudioContext` time whose sound left the speaker at this moment by `performance.now()`. */
  #heardAt(moment: number): number | null {
    const start = this.#speaker.heardAt(0);
    return start === null ? null : (moment - start) / 1000;
  }

  /**
   * The moment of `AudioContext` time that leaves the speaker now, with now by `performance.now()`, or
   * null while there is no sound. Read it again and again: the two clocks drift apart.
   */
  heardNow(): { context: number; now: number } | null {
    const context = this.#live?.context;
    if (context?.state !== 'running') return null;
    const now = performance.now();
    if (!avoidsPulseOutputQuery()) {
      const { contextTime, performanceTime } = context.getOutputTimestamp?.() ?? {};
      // It is about sound that has been heard. In WebKit on Linux it lies in the future, by more every second.
      const canBe = performanceTime && performanceTime - now < FUTURE_MS;
      if (contextTime && canBe) return { context: contextTime, now: performanceTime };
    }
    return { context: context.currentTime - latencyOf(context) / 1000, now };
  }

  dispose(): void {
    this.#disposed = true;
    this.instruments.dispose();
    clearInterval(this.#watch);
    document.removeEventListener('visibilitychange', this.#onVisible);
    for (const type of GESTURES) document.removeEventListener(type, this.#onGesture, { capture: true });
    navigator.mediaDevices?.removeEventListener('devicechange', this.#onDevices);
    this.#close();
  }

  #open(): Promise<void> {
    this.#set({ state: 'starting' });
    const opening = this.#launch()
      .catch((error: unknown) => {
        const isEngine = error instanceof NoEngine;
        console.error('Audio could not start', isEngine ? error.cause : error);
        this.#close();
        this.#set({ state: 'failed', message: isEngine ? error.message : NO_OUTPUT, isFinal: isEngine && error.isFinal });
      })
      .finally(() => {
        // An engine that dies this early has already been followed by another attempt.
        if (this.#opening === opening) this.#opening = null;
      });
    this.#opening = opening;
    return opening;
  }

  async #launch(): Promise<void> {
    // Creating and resuming must happen before the first await to count as part of the tap.
    const context = new AudioContext({ latencyHint: LATENCY_HINTS[this.#latencyStep] });
    context.resume().catch(() => {});
    try {
      if (!context.audioWorklet) {
        const words = globalThis.isSecureContext === false ? NOT_ON_THIS_LINK : NOT_ABLE;
        throw new NoEngine(words, { cause: 'There is no AudioWorklet.', isFinal: true });
      }
      await within(START_TIMEOUT_MS, context.audioWorklet.addModule(workletUrl)).catch((cause: unknown) => {
        throw new NoEngine(NOT_FETCHED, { cause });
      });
      let buffer = MidiQueue.create();
      let node: AudioWorkletNode;
      try {
        node = this.#createNode(context, buffer);
      } catch (error) {
        if (!buffer || !(error instanceof DOMException) || error.name !== 'DataCloneError') throw error;
        buffer = undefined;
        node = this.#createNode(context);
      }
      const midi = buffer ? new MidiQueue(buffer) : null;
      this.#live = { context, node, midi, startedAt: performance.now(), underruns: 0, badSeconds: [] };
      await within(START_TIMEOUT_MS, this.#engineReady(node));
    } catch (error) {
      if (this.#live?.context !== context) void context.close();
      throw error instanceof NoEngine ? error : new NoEngine(NOT_STARTED, { cause: error });
    }
    if (this.#disposed) return this.#close();
    this.#listen(this.#live);
    this.#handlers.ready();
    this.instruments.engineStarted((message, transfer) => this.send(message, transfer));
    // Asked again, because a quick tap is over by now. It allows sound, but only from its end on.
    await this.#resume(this.#live);
  }

  #createNode(context: AudioContext, midi?: SharedArrayBuffer): AudioWorkletNode {
    const processorOptions: EngineOptions = { module: this.#module, midi };
    const node = new AudioWorkletNode(context, PROCESSOR_NAME, {
      numberOfInputs: 0,
      numberOfOutputs: 1,
      outputChannelCount: [2],
      processorOptions,
    });
    node.connect(context.destination);
    return node;
  }

  #engineReady(node: AudioWorkletNode): Promise<void> {
    return new Promise((resolve, reject) => {
      node.onprocessorerror = () => reject(new Error('The audio worklet failed'));
      node.port.onmessage = ({ data }: MessageEvent<FromEngine>) => {
        if (data.type === 'ready') resolve();
        if (data.type === 'crash') reject(new Error(decoder.decode(data.reason)));
      };
    });
  }

  #listen(live: Live): void {
    const { context, node } = live;
    this.#progress = { time: context.currentTime, at: performance.now() };
    node.onprocessorerror = () => this.#restart('the audio worklet failed');
    node.port.onmessage = ({ data }: MessageEvent<FromEngine>) => {
      if (this.#live !== live) return;
      if (data.type === 'crash') {
        this.instruments.engineCrashed();
        this.#restart(decoder.decode(data.reason));
      }
      if (data.type === 'tick') this.#tick(data);
      if (data.type === 'refused') this.#handlers.refused?.(decoder.decode(data.reason));
    };
    context.addEventListener('statechange', () => this.#live === live && this.#follow(live));
    context.addEventListener('error', () => this.#live === live && this.#restart('the output device failed'));
  }

  #tick(tick: Extract<FromEngine, { type: 'tick' }>): void {
    this.#speaker.read(this.heardNow());
    this.#handlers.tick(tick.events, tick.status, tick.at, tick.origin);
    if (tick.status) this.send({ type: 'recycle', status: tick.status }, [tick.status.buffer]);
  }

  async #resume(live: Live): Promise<void> {
    // Without a tap, Chrome leaves this pending until there is one.
    await within(RESUME_TIMEOUT_MS, live.context.resume()).catch(() => {});
    if (this.#live === live) this.#follow(live);
  }

  /** Show what the context is doing. */
  #follow(live: Live): void {
    this.#speaker.read(this.heardNow());
    if (live.context.state === 'running') {
      this.#progress = { time: live.context.currentTime, at: performance.now() };
      this.#set({ state: 'running', latencyMs: latencyOf(live.context) });
    } else if (live.context.state === 'closed') {
      this.#restart('the browser closed the sound output');
    } else {
      this.#set({ state: 'off', message: PAUSED });
    }
  }

  /** Once a second: is sound still coming out, how late is it, and is it whole? */
  #check(): void {
    const live = this.#live;
    if (!live || this.#opening || live.context.state !== 'running') return;
    const now = performance.now();
    if (live.context.currentTime !== this.#progress.time) {
      this.#progress = { time: live.context.currentTime, at: now };
      const latencyMs = latencyOf(live.context);
      if (Math.abs(latencyMs - (this.state.latencyMs ?? 0)) >= 0.5) this.#set({ ...this.state, latencyMs });
      this.#checkUnderruns(live, now);
    } else if (now - this.#progress.at > STALLED_MS) {
      this.#restart('the output device stopped');
    }
  }

  #onVisible = (): void => {
    const live = this.#live;
    if (document.visibilityState !== 'visible' || !live || this.#opening) return;
    if (live.context.state !== 'running') void this.#resume(live);
    this.#progress = { time: -1, at: performance.now() };
  };

  /**
   * Browsers allow sound from the moment a finger leaves the screen, not when it lands. When that
   * landing is what started the audio, this is where it gets going. An iPhone calls it interrupted and not
   * suspended after a call.
   */
  #onGesture = (): void => {
    const live = this.#live;
    if (live && !['running', 'closed'].includes(live.context.state)) live.context.resume().catch(() => {});
  };

  /** The headphones we asked for may just have been plugged in. The browser moves a living context itself. */
  #onDevices = (): void => {
    if (this.state.state === 'failed') void this.start();
  };

  /** Buffer more when the computer cannot keep up, for as long as this tab lives. */
  #checkUnderruns(live: Live, now: number): void {
    const underruns = (live.context as WithStats).playbackStats?.underrunEvents ?? 0;
    if (underruns === live.underruns) return;
    live.underruns = underruns;
    if (now - live.startedAt < SETTLE_MS) return;
    live.badSeconds = live.badSeconds.filter((at) => now - at < BAD_SECONDS_WINDOW_MS);
    live.badSeconds.push(now);
    const isLastStep = this.#latencyStep === LATENCY_HINTS.length - 1;
    if (live.badSeconds.length < TOO_MANY_BAD_SECONDS || isLastStep || !this.#handlers.idle()) return;
    this.#latencyStep++;
    sessionStorage.setItem(LATENCY_KEY, String(this.#latencyStep));
    console.info(`Sound was breaking up; buffering ${LATENCY_HINTS[this.#latencyStep]} s from now on`);
    this.#close();
    void this.#open();
  }

  #restart(reason: string): void {
    console.error(`Audio engine restarting: ${reason}`);
    this.#close();
    const now = performance.now();
    this.#restarts = this.#restarts.filter((at) => now - at < RESTART_WINDOW_MS);
    this.#restarts.push(now);
    if (this.#restarts.length > MAX_RESTARTS) {
      this.#set({ state: 'failed', message: 'The sound engine keeps stopping. Tap to try again.' });
    } else {
      void this.#open();
    }
  }

  #close(): void {
    const live = this.#live;
    if (!live) return;
    this.#live = null;
    this.#speaker.reset();
    live.node.onprocessorerror = null;
    live.node.port.onmessage = null;
    live.node.port.postMessage({ type: 'close' } satisfies ToEngine);
    live.node.disconnect();
    if (live.context.state !== 'closed') void live.context.close();
    this.instruments.engineGone();
    this.#handlers.lost();
  }

  #set(state: AudioState): void {
    if (this.#disposed) return;
    this.state = state;
    this.#handlers.change(state);
  }
}

/**
 * When the key, tap or MIDI message happened that is being dealt with, by `performance.now()`. The page may
 * have been busy since. Without an event it is now.
 */
export function momentOfEvent(timeStamp?: number): number {
  const now = performance.now();
  // The one the browser is telling the page about at this moment, wherever that led to this call.
  const at = timeStamp ?? (globalThis as { event?: Event }).event?.timeStamp ?? now;
  return at > 0 && at <= now && now - at < OLDEST_EVENT_MS ? at : now;
}

/**
 * In Firefox on Linux, asking PulseAudio when sound leaves the speaker (`getOutputTimestamp` or
 * `outputLatency`) can deadlock its AudioIPC and mainloop threads and freeze the tab.
 */
function avoidsPulseOutputQuery(): boolean {
  const agent = typeof navigator === 'object' ? navigator.userAgent : '';
  return /\bLinux\b/i.test(agent) && !/\bAndroid\b/i.test(agent) && /\bFirefox\//i.test(agent);
}

function latencyOf(context: AudioContext): number {
  const output = avoidsPulseOutputQuery() ? 0 : context.outputLatency || 0;
  return ((context.baseLatency || 0) + output) * 1000;
}

function within<T>(ms: number, promise: Promise<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`No answer within ${ms} ms`)), ms);
    promise.then(resolve, reject).finally(() => clearTimeout(timer));
  });
}
