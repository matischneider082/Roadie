/**
 * Recorded instruments: which ones are needed, and how far each has got.
 *
 * The page only keeps the books. `instruments.worker.ts` fetches, keeps and decodes the packs and
 * hands them straight to the engine. Until an instrument is ready a modelled voice plays, so nothing
 * here ever has to be waited for. A new engine starts empty and is given everything again, from what
 * the browser kept.
 *
 * `AudioHost` owns the one instance and tells it about engines coming and going.
 */
import type { InstrumentReport, InstrumentRequest } from './instruments.worker';
import type { ToEngine } from './protocol';
import { encode } from './wasm';

export type InstrumentState =
  /** `share` goes from 0 to 1. */
  | { state: 'loading'; share: number }
  | { state: 'ready' }
  /** There is no pack for it. The modelled voice stays. */
  | { state: 'missing' }
  /** `isFinal` when asking again would end the same way. */
  | { state: 'failed'; reason: string; isFinal?: true };

export interface InstrumentHandlers {
  /** The engine can play it now. Sounds that use it have to be built again to do so. */
  ready(id: string): void;
  /** `states` was replaced. */
  change(): void;
  /** Keep packs for next time. Without it, only the browser's ordinary cache may. */
  keep?: boolean;
}

/** What this needs from a Worker. Tests bring their own. */
export type InstrumentWorker = Pick<Worker, 'postMessage' | 'terminate' | 'onmessage' | 'onerror'>;

type Send = (message: ToEngine, transfer: Transferable[]) => void;

/** Decoded recordings the engine may hold before unused ones are dropped. */
const KEEP_BYTES = 400 * 2 ** 20;
/** A worker's memory never shrinks, so one that has nothing to do is let go. */
const WORKER_IDLE_MS = 5000;
/** Most of the wait is the download, the first time; handing over is the rest. */
const FETCHING_SHARE = 0.7;
/** Another sound is a good moment to try again for what broke off, but not every step past it. */
const PAUSE_MS = 10_000;

const lists = new Set<Instruments>();

/** Try once more to get instruments that are missing or failed, because the player asks for it. */
export function askAgain(ids: readonly string[]): void {
  for (const list of lists) list.askAgain(ids);
}

const startWorker = (): InstrumentWorker =>
  new Worker(new URL('./instruments.worker.ts', import.meta.url), { type: 'module' });

export class Instruments {
  /** Replaced when something changes, never mutated. Only holds instruments that were asked for. */
  states: ReadonlyMap<string, InstrumentState> = new Map();

  #module: WebAssembly.Module;
  #handlers: InstrumentHandlers;
  #start: () => InstrumentWorker;
  #keepBytes: number;
  #send: Send | null = null;
  #worker: InstrumentWorker | null = null;
  #idle: ReturnType<typeof setTimeout> | undefined;
  #needed: readonly string[] = [];
  #current: { id: string; handingOver: boolean } | null = null;
  /** Size of each instrument in the engine, least recently needed first. */
  #loaded = new Map<string, number>();
  #failedAt = new Map<string, number>();

  constructor(module: WebAssembly.Module, handlers: InstrumentHandlers, start = startWorker, keepBytes = KEEP_BYTES) {
    this.#module = module;
    this.#handlers = handlers;
    this.#start = start;
    this.#keepBytes = keepBytes;
    lists.add(this);
    globalThis.window?.addEventListener('online', this.#onOnline);
  }

  /**
   * Say which instruments are needed, most urgent first: those that sound, then any that are likely
   * to come next. Replaces what was asked for before. Cheap when nothing changed.
   */
  need(ids: readonly string[]): void {
    if (ids.length === this.#needed.length && ids.every((id, i) => id === this.#needed[i])) return;
    this.#needed = [...ids];
    this.#forget((state, id) => state === 'failed' && Date.now() - this.#failedAt.get(id)! >= PAUSE_MS);
    for (const id of ids) {
      const bytes = this.#loaded.get(id);
      // Used again, so among the last to be dropped.
      if (bytes !== undefined && this.#loaded.delete(id)) this.#loaded.set(id, bytes);
    }
    this.#next();
  }

  askAgain(ids: readonly string[]): void {
    this.#forget((state, id) => ids.includes(id) && (state === 'missing' || state === 'failed'));
    this.#next();
  }

  /** A new engine is listening and has no instruments. */
  engineStarted(send: Send): void {
    this.#send = send;
    this.#next();
  }

  /** The engine panicked. If that was while taking an instrument, there was no room for it. */
  engineCrashed(): void {
    if (!this.#current?.handingOver) return;
    this.#set(this.#current.id, { state: 'failed', reason: 'The browser has no room for it.', isFinal: true });
    this.#current = null;
  }

  engineGone(): void {
    this.#send = null;
    this.#dismiss();
    this.#loaded.clear();
    const lasting = [...this.states].filter(([, { state }]) => state === 'failed' || state === 'missing');
    if (lasting.length < this.states.size) this.#replace(new Map(lasting));
  }

  dispose(): void {
    lists.delete(this);
    globalThis.window?.removeEventListener('online', this.#onOnline);
    this.#send = null;
    this.#dismiss();
  }

  #onOnline = (): void => {
    this.#forget((state) => state === 'failed');
    this.#next();
  };

  /** What has no state is asked for as soon as it is needed. */
  #forget(which: (state: InstrumentState['state'], id: string) => boolean): void {
    const states = [...this.states].filter(([id, one]) => 'isFinal' in one || !which(one.state, id));
    if (states.length < this.states.size) this.#replace(new Map(states));
  }

  /** Start on the most urgent instrument that is not there yet, if nothing else is under way. */
  #next(): void {
    if (!this.#send || this.#current) return;
    const id = this.#needed.find((needed) => !this.states.has(needed));
    if (id === undefined) return;
    clearTimeout(this.#idle);
    const { port1, port2 } = new MessageChannel();
    try {
      this.#worker ??= this.#hire();
    } catch (error) {
      return this.#set(id, { state: 'failed', reason: String(error) });
    }
    this.#current = { id, handingOver: false };
    this.#send({ type: 'instrument', port: port2 }, [port2]);
    this.#worker.postMessage({ id, engine: port1 } satisfies InstrumentRequest, [port1]);
    this.#set(id, { state: 'loading', share: 0 });
  }

  #hire(): InstrumentWorker {
    const worker = this.#start();
    worker.onmessage = ({ data }: MessageEvent<InstrumentReport>) => {
      if (this.#worker === worker) this.#hear(data);
    };
    worker.onerror = (event) => {
      if (this.#worker !== worker || !this.#current) return;
      const { id } = this.#current;
      this.#dismiss();
      this.#finish(id, { state: 'failed', reason: event.message || 'The worker stopped.' });
    };
    worker.postMessage({ module: this.#module, keep: this.#handlers.keep ?? true } satisfies InstrumentRequest);
    return worker;
  }

  #dismiss(): void {
    clearTimeout(this.#idle);
    this.#worker?.terminate();
    this.#worker = null;
    this.#current = null;
  }

  #hear(report: InstrumentReport): void {
    const { id } = report;
    switch (report.type) {
      case 'progress': {
        const handingOver = report.stage === 'handingOver';
        if (this.#current) this.#current.handingOver = handingOver;
        const share = handingOver
          ? FETCHING_SHARE + (1 - FETCHING_SHARE) * report.share
          : FETCHING_SHARE * report.share;
        return this.#set(id, { state: 'loading', share });
      }
      case 'ready':
        this.#loaded.set(id, report.bytes);
        this.#finish(id, { state: 'ready' });
        return this.#handlers.ready(id);
      case 'missing':
        return this.#finish(id, { state: 'missing' });
      case 'failed':
        console.error(`Instrument ${id}: ${report.reason}`);
        return this.#finish(id, { state: 'failed', reason: report.reason });
    }
  }

  #finish(id: string, state: InstrumentState): void {
    this.#current = null;
    this.#set(id, state);
    this.#dropSurplus();
    this.#next();
    if (!this.#current) this.#idle = setTimeout(() => this.#dismiss(), WORKER_IDLE_MS);
  }

  /** Forget instruments nobody needs until the rest fits. Sounds that ring on with one keep it. */
  #dropSurplus(): void {
    let total = [...this.#loaded.values()].reduce((sum, bytes) => sum + bytes, 0);
    const states = new Map(this.states);
    for (const [id, bytes] of this.#loaded) {
      if (total <= this.#keepBytes) break;
      if (this.#needed.includes(id)) continue;
      const name = encode(id);
      this.#send?.({ type: 'forgetInstrument', id: name }, [name.buffer]);
      this.#loaded.delete(id);
      states.delete(id);
      total -= bytes;
    }
    if (states.size < this.states.size) this.#replace(states);
  }

  #set(id: string, state: InstrumentState): void {
    if (state.state === 'failed') this.#failedAt.set(id, Date.now());
    this.#replace(new Map(this.states).set(id, state));
  }

  #replace(states: ReadonlyMap<string, InstrumentState>): void {
    this.states = states;
    this.#handlers.change();
  }
}
