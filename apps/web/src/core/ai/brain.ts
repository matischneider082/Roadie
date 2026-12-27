/**
 * The thinking part of the sound designer, which is `crates/rh-ai` in a core of its own: what to ask,
 * what an answer means, how loud a sound is.
 *
 * Measuring sounds takes a moment, so the page uses a `WorkerBrain`. A `LocalBrain` does the same on the
 * spot, for the worker itself and for tests.
 */
import type { Patch } from '../types/Patch';
import { installPack, receivePack } from '../packs';
import { Core, CoreCrash } from '../wasm';
import type { Answer, Ask, Heard, HttpRequest, ModelInfo, Problem, ProviderInfo, Reply, SchemaMode, Service, Step } from './types';

declare module '../wasm' {
  interface CoreExports {
    rh_ai_catalogue(): number;
    rh_ai_job_new(len: number): number;
    rh_ai_job_answered(job: number, len: number): number;
    rh_ai_job_waited(job: number): number;
    rh_ai_job_free(job: number): void;
    rh_ai_test_request(len: number): number;
    rh_ai_read_test(len: number): number;
    rh_ai_models_request(len: number): number;
    rh_ai_read_models(len: number): number;
    rh_ai_unreachable(len: number): number;
    rh_ai_hear(len: number): number;
    rh_ai_compare(len: number): number;
    rh_ai_level(len: number): number;
    rh_ai_read_reply(len: number): number;
    rh_ai_build_prompt(len: number): number;
    rh_samples_uninstall(len: number): number;
  }
}

export interface Progress {
  job: number;
  /** The answer format in use. Worth remembering once it has worked. */
  mode: SchemaMode;
  step: Step;
}
export interface NewJob {
  ask: Ask;
  service: Service;
  key: string;
  mode: SchemaMode | null;
}
interface Response {
  service: Service;
  key: string;
  status: number;
  body: string;
}

/** Everything a brain can do. The page's own calls are the same, only later. */
export interface Skills {
  catalogue(): ProviderInfo[];
  start(job: NewJob): Progress;
  answered(job: number, answer: Answer): Progress;
  waited(job: number): Progress;
  free(job: number): void;
  testRequest(service: Service, key: string): HttpRequest;
  readTest(response: Response): { say: string } | { problem: Problem };
  modelsRequest(service: Service, key: string): HttpRequest;
  readModels(response: Response): { models: ModelInfo[] } | { problem: Problem };
  unreachable(service: Service, timedOut: boolean): Problem;
  hear(patch: Patch): { heard: Heard; words: string };
  compare(before: Patch, after: Patch): { audible: boolean; words: string };
  level(patch: Patch): Patch;
  /** Parse, validate, and loudness-level a pasted chat-app reply JSON string. */
  readReply(text: string): { reply: Reply } | { problem: Problem };
  /** Format a complete sound-design prompt ready for Claude, ChatGPT, or Antigravity chat apps. */
  buildPrompt(ask: Ask): { prompt: string };
  /** Level a sound again with the recordings it uses, once they are here. The same sound if they cannot be had. */
  withRecordings(patch: Patch): Promise<Patch>;
}

export type Brain = {
  [K in keyof Skills]: (...args: Parameters<Skills[K]>) => Promise<Awaited<ReturnType<Skills[K]>>>;
} & { dispose(): void };

/** Recordings are large, and only needed here while a sound is measured. */
const MOST_RECORDINGS = 2;

export class LocalBrain implements Skills {
  readonly #core: Core;
  /** Installed here, oldest first. */
  readonly #recordings: string[] = [];

  constructor(module: WebAssembly.Module) {
    this.#core = new Core(module);
  }

  catalogue(): ProviderInfo[] {
    return this.#core.json((fn) => fn.rh_ai_catalogue());
  }
  start(job: NewJob): Progress {
    const progress = this.#call<Progress>('rh_ai_job_new', job);
    // The key has been in the buffers.
    this.#core.fn.rh_free();
    return progress;
  }
  answered(job: number, answer: Answer): Progress {
    return this.#core.json((fn) => fn.rh_ai_job_answered(job, this.#core.inputJson(answer)));
  }
  waited(job: number): Progress {
    return this.#core.json((fn) => fn.rh_ai_job_waited(job));
  }
  free(job: number): void {
    this.#core.fn.rh_ai_job_free(job);
    this.#core.fn.rh_free();
  }
  testRequest(service: Service, key: string): HttpRequest {
    return this.#call('rh_ai_test_request', { service, key });
  }
  readTest(response: Response): { say: string } | { problem: Problem } {
    return this.#call('rh_ai_read_test', response);
  }
  modelsRequest(service: Service, key: string): HttpRequest {
    return this.#call('rh_ai_models_request', { service, key });
  }
  readModels(response: Response): { models: ModelInfo[] } | { problem: Problem } {
    return this.#call('rh_ai_read_models', response);
  }
  unreachable(service: Service, timedOut: boolean): Problem {
    return this.#call('rh_ai_unreachable', { service, timedOut });
  }
  hear(patch: Patch): { heard: Heard; words: string } {
    return this.#call('rh_ai_hear', patch);
  }
  compare(before: Patch, after: Patch): { audible: boolean; words: string } {
    return this.#call('rh_ai_compare', { before, after });
  }
  level(patch: Patch): Patch {
    return this.#call('rh_ai_level', patch);
  }
  readReply(text: string): { reply: Reply } | { problem: Problem } {
    return this.#call('rh_ai_read_reply', { text });
  }
  buildPrompt(ask: Ask): { prompt: string } {
    return this.#call('rh_ai_build_prompt', ask);
  }
  async withRecordings(patch: Patch): Promise<Patch> {
    const ids = patch.layers.flatMap(({ voice }) => (voice.type === 'sampled' ? [voice.instrument] : []));
    if (ids.length === 0) return patch;
    try {
      for (const id of ids) await this.#install(id);
    } catch (error) {
      if (error instanceof CoreCrash) throw error;
      return patch;
    }
    return this.level(patch);
  }

  async #install(id: string): Promise<void> {
    if (this.#recordings.includes(id)) return;
    await receivePack(this.#core, id);
    installPack(this.#core);
    this.#recordings.push(id);
    if (this.#recordings.length > MOST_RECORDINGS) {
      const oldest = this.#recordings.shift()!;
      this.#core.data((fn) => fn.rh_samples_uninstall(this.#core.inputText(oldest)));
    }
  }

  #call<T>(name: JsonCall, input: unknown): T {
    return this.#core.json<T>((fn) => fn[name](this.#core.inputJson(input)));
  }
}
type JsonCall =
  | 'rh_ai_job_new'
  | 'rh_ai_test_request'
  | 'rh_ai_read_test'
  | 'rh_ai_models_request'
  | 'rh_ai_read_models'
  | 'rh_ai_unreachable'
  | 'rh_ai_hear'
  | 'rh_ai_compare'
  | 'rh_ai_level'
  | 'rh_ai_read_reply'
  | 'rh_ai_build_prompt';

// ---------------------------------------------------------------- in a worker

export type ToWorker = { module: WebAssembly.Module } | { id: number; skill: keyof Skills; args: unknown[] };
export type FromWorker = { id: number; result: unknown } | { id: number; error: string };

const SKILLS: (keyof Skills)[] = [
  'catalogue',
  'start',
  'answered',
  'waited',
  'free',
  'testRequest',
  'readTest',
  'modelsRequest',
  'readModels',
  'unreachable',
  'hear',
  'compare',
  'level',
  'readReply',
  'buildPrompt',
  'withRecordings',
];

/** Turns a way of carrying out skills into a `Brain`. */
export function brainOf(perform: (skill: keyof Skills, args: unknown[]) => Promise<unknown>, dispose: () => void): Brain {
  const skills = SKILLS.map((skill) => [skill, (...args: unknown[]) => perform(skill, args)]);
  return { ...Object.fromEntries(skills), dispose } as Brain;
}

/** A brain on this thread. */
export function localBrain(module: WebAssembly.Module): Brain {
  const brain = new LocalBrain(module);
  return brainOf(
    async (skill, args) => (brain[skill] as (...args: unknown[]) => unknown)(...args),
    () => {},
  );
}

/** A brain in a worker. Starts at once; calls made before it is ready wait. */
export function workerBrain(module: WebAssembly.Module): Brain {
  const worker = new Worker(new URL('./brain.worker.ts', import.meta.url), { type: 'module' });
  const waiting = new Map<number, { resolve: (value: unknown) => void; reject: (reason: Error) => void }>();
  let last = 0;
  let broken: Error | null = null;
  const fail = (reason: string) => {
    broken = new Error(reason);
    for (const { reject } of waiting.values()) reject(broken);
    waiting.clear();
  };
  worker.onerror = (event) => fail(`The sound designer stopped: ${event.message}`);
  worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
    const call = waiting.get(data.id);
    waiting.delete(data.id);
    if ('error' in data) call?.reject(new Error(data.error));
    else call?.resolve(data.result);
  };
  worker.postMessage({ module } satisfies ToWorker);
  return brainOf(
    (skill, args) =>
      new Promise((resolve, reject) => {
        if (broken) return reject(broken);
        waiting.set(++last, { resolve, reject });
        worker.postMessage({ id: last, skill, args } satisfies ToWorker);
      }),
    () => {
      fail('The sound designer was closed.');
      worker.terminate();
    },
  );
}
