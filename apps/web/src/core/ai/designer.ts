/**
 * Ask for a sound in words. Holds the settings, the keys and the conversation, and knows nothing about how
 * they are drawn.
 *
 *     const designer = await Designer.create(module);
 *     const stop = designer.subscribe(() => draw(designer.state));
 *     designer.choose('gemini');
 *     designer.setKey(key, false);
 *     const reply = await designer.ask('darker, like a cellar', track.patch, 1);
 *     if (reply) studio.dispatch({ type: 'setSound', track: track.id, patch: reply.sounds[0] });
 *
 * `state` is a new object after every change and works with `useSyncExternalStore`. Nothing here throws
 * because of a service: what went wrong is in `state.problem`, ready to show.
 */
import type { Patch } from '../types/Patch';
import { workerBrain, type Brain, type Progress } from './brain';
import { isSharedAddress, Keys, type Shelf } from './keys';
import { MOVED, pause, send, whyNotSend, type Moved } from './net';
import type {
  Answer,
  ClaudeCall,
  HttpRequest,
  ModelInfo,
  Problem,
  ProviderId,
  ProviderInfo,
  Reply,
  SchemaMode,
  Service,
  Turn,
} from './types';

export type Phase =
  | 'idle'
  /** The wish is on its way. */
  | 'asking'
  /** Only some services say these two. */
  | 'thinking'
  | 'writing'
  /** The service is busy; it is asked again in a moment by itself. */
  | 'waiting'
  /** The answer is here and is being tried out and levelled. */
  | 'listening';

export interface DesignerState {
  readonly phase: Phase;
  /** When the current wish was sent, on the clock of `performance.now()`. */
  readonly since: number | null;
  /** The wish being worked on, or the last one. */
  readonly wish: string;
  /** Why the last wish, test or list of models came to nothing. */
  readonly problem: Problem | null;
  /** The conversation, oldest first. The last entry holds the newest sounds. */
  readonly turns: readonly Turn[];
  readonly providers: readonly ProviderInfo[];
  readonly provider: ProviderInfo;
  readonly model: string;
  readonly address: string;
  readonly hasKey: boolean;
  /** The key is kept in this browser. */
  readonly keyRemembered: boolean;
  /** False where other pages could read what this browser keeps for this one, so nothing is offered. */
  readonly canRemember: boolean;
  /** Everything needed to ask is there. */
  readonly ready: boolean;
}

interface Settings {
  provider: ProviderId;
  /** Models and addresses that differ from the usual ones. */
  models: Partial<Record<ProviderId, string>>;
  addresses: Partial<Record<ProviderId, string>>;
  /** Answer formats that worked, by address and model. */
  modes: Record<string, SchemaMode>;
}

export interface DesignerOptions {
  /** Where the thinking happens. A worker by default. */
  brain?: Brain;
  /** Where settings and remembered keys are kept. `localStorage` by default, null for nowhere. */
  shelf?: Shelf | null;
  /** Other pages may live at this web address. Found out from the address by default. */
  shared?: boolean;
}

const SETTINGS = 'roadie-ai';
const MOST_MODES = 20;
/** How long to wait for recordings before a sound is handed over levelled by their stand-ins. */
const RECORDINGS_SECS = 8;

export class Designer {
  readonly #brain: Brain;
  readonly #shelf: Shelf | null;
  readonly #keys: Keys;
  readonly #listeners = new Set<() => void>();
  readonly #settings: Settings;
  #state: DesignerState;
  /** The wish being worked on. A new one, or `cancel`, ends it. */
  #current: AbortController | null = null;
  readonly #lookups = new Set<AbortController>();

  static async create(module: WebAssembly.Module, options: DesignerOptions = {}): Promise<Designer> {
    const brain = options.brain ?? workerBrain(module);
    const shelf = options.shelf === undefined ? browserShelf() : options.shelf;
    return new Designer(brain, await brain.catalogue(), shelf, options.shared ?? isSharedAddress());
  }

  private constructor(brain: Brain, providers: ProviderInfo[], shelf: Shelf | null, shared: boolean) {
    this.#brain = brain;
    this.#shelf = shelf;
    this.#keys = new Keys(shelf, !shared);
    this.#settings = readSettings(shelf, providers, shared);
    this.#state = {
      phase: 'idle',
      since: null,
      wish: '',
      problem: null,
      turns: [],
      providers,
      ...this.#facts(providers),
    };
  }

  get state(): DesignerState {
    return this.#state;
  }
  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  // ------------------------------------------------------------------ settings

  choose(provider: ProviderId): void {
    this.cancel();
    this.#settings.provider = provider;
    this.#settingsChanged();
  }
  /** Any name is allowed, also one that is not in the list. Empty goes back to the usual one. */
  setModel(model: string): void {
    set(this.#settings.models, this.#settings.provider, model.trim());
    this.#settingsChanged();
  }
  /** Empty goes back to the usual one. */
  setAddress(address: string): void {
    set(this.#settings.addresses, this.#settings.provider, address.trim());
    this.#settingsChanged();
  }
  /**
   * The key stays in memory until the page is closed, or in this browser when `remember` is set. Returns false
   * when the browser does not allow remembering; the key works all the same.
   */
  setKey(key: string, remember: boolean): boolean {
    const kept = this.#keys.set(this.#settings.provider, key, remember);
    this.#settingsChanged();
    return kept;
  }
  forgetKey(): void {
    this.#keys.forget(this.#settings.provider);
    this.#settingsChanged();
  }

  /** Whether the key and the address work. Costs nothing. Returns the sentence to show, or null. */
  async test(): Promise<string | null> {
    const { service, key } = this.#line();
    const request = await this.#brain.testRequest(service, key);
    const outcome = await this.#look(service, key, request, (r) => this.#brain.readTest(r));
    return outcome && 'say' in outcome ? outcome.say : null;
  }

  /** The models to choose from, best choices first. Empty when they cannot be listed. */
  async models(): Promise<ModelInfo[]> {
    const { service, key } = this.#line();
    const request = await this.#brain.modelsRequest(service, key);
    const outcome = await this.#look(service, key, request, (r) => this.#brain.readModels(r));
    return outcome && 'models' in outcome ? outcome.models : [];
  }

  // ------------------------------------------------------------------ asking

  /**
   * Ask for one to three sounds. `current` is the sound the player hears now, so that "darker" means something.
   * Resolves to null when it was cancelled or came to nothing; `state.problem` then says why.
   */
  async ask(wish: string, current: Patch, ideas = 1): Promise<Reply | null> {
    this.cancel();
    const mine = new AbortController();
    this.#current = mine;
    this.#change({ phase: 'asking', since: performance.now(), wish: wish.trim(), problem: null });
    const { service, key } = this.#line();
    let job: number | null = null;
    try {
      const mode = this.#settings.modes[modeName(service)] ?? null;
      const turns = [...this.#state.turns];
      const started = this.#brain.start({ ask: { wish, current, turns, ideas }, service, key, mode });
      const progress = await this.#carryOut(await started, service, key, mine.signal, (id) => (job = id));
      if (!progress || mine.signal.aborted) return null;
      if (progress.step.type === 'failed') {
        this.#finish(mine, { problem: this.#forWeb(progress.step.problem) });
        return null;
      }
      if (progress.step.type !== 'done') return null;
      const reply = await this.#withRecordings(progress.step.reply, mine.signal);
      if (mine.signal.aborted) return null;
      this.#remember(service, progress.mode);
      const turn: Turn = { wish: wish.trim(), reply, picked: reply.sounds.length === 1 ? 0 : null };
      this.#finish(mine, { turns: [...this.#state.turns, turn] });
      return reply;
    } catch (error) {
      // Not the service's fault but ours.
      console.error('The sound designer failed', error);
      this.#finish(mine, { problem: OUR_FAULT });
      return null;
    } finally {
      if (job !== null) void this.#brain.free(job).catch(() => {});
    }
  }

  /** Forget the wish being worked on. Nothing is reported. */
  cancel(): void {
    const mine = this.#current;
    if (!mine) return;
    this.#finish(mine, {});
    mine.abort();
  }

  /** Tell which of the newest sounds the player goes on with, so that "darker" is about that one. */
  pick(index: number): void {
    const last = this.#state.turns.at(-1);
    if (!last || !last.reply.sounds[index] || last.picked === index) return;
    this.#change({ turns: [...this.#state.turns.slice(0, -1), { ...last, picked: index }] });
  }

  /** Start a new conversation. */
  startOver(): void {
    this.cancel();
    this.#change({ turns: [], problem: null, wish: '' });
  }

  dismissProblem(): void {
    this.#change({ problem: null });
  }

  dispose(): void {
    this.cancel();
    for (const lookup of this.#lookups) lookup.abort();
    this.#listeners.clear();
    this.#brain.dispose();
  }

  // ------------------------------------------------------------------ listening to sounds

  /** What a sound is like, in words and numbers. */
  hear(patch: Patch) {
    return this.#brain.hear(patch);
  }
  /** What changed between two sounds, e.g. "darker, slower attack". */
  compare(before: Patch, after: Patch) {
    return this.#brain.compare(before, after);
  }

  // ------------------------------------------------------------------ inside

  /** Do what the job says until it is done. Null when cancelled. */
  async #carryOut(
    progress: Progress,
    service: Service,
    key: string,
    signal: AbortSignal,
    started: (job: number) => void,
  ): Promise<Progress | null> {
    started(progress.job);
    for (;;) {
      if (signal.aborted) return null;
      const { step, job } = progress;
      switch (step.type) {
        case 'done':
        case 'failed':
          return progress;
        case 'wait':
          this.#phase('waiting', signal);
          await pause(step.secs, signal);
          if (signal.aborted) return null;
          progress = await this.#brain.waited(job);
          break;
        case 'http':
        case 'claude': {
          const nowhere = whyNotSend(step.type === 'http' ? step.request.url : step.call.address, key !== '');
          if (nowhere) return { ...progress, step: { type: 'failed', problem: badAddress(nowhere) } };
          this.#phase('asking', signal);
          const answer =
            step.type === 'http'
              ? await send(step.request, signal)
              : await this.#askClaude(step.call, key, service, signal);
          if (signal.aborted) return null;
          if (answer.type === 'moved') return { ...progress, step: { type: 'failed', problem: badAddress(MOVED) } };
          this.#phase('listening', signal);
          progress = await this.#brain.answered(job, answer);
        }
      }
    }
  }

  /** Recordings are as loud as they are; what stands in for them until they are loaded only comes close. */
  async #withRecordings(reply: Reply, signal: AbortSignal): Promise<Reply> {
    const recorded = (patch: Patch) => patch.layers.some((layer) => layer.voice.type === 'sampled');
    if (!reply.sounds.some(recorded)) return reply;
    const enough = new AbortController();
    const levelled = (async () => {
      const sounds: Patch[] = [];
      for (const sound of reply.sounds) sounds.push(await this.#brain.withRecordings(sound));
      return { ...reply, sounds };
    })();
    const tooLong = pause(RECORDINGS_SECS, AbortSignal.any([signal, enough.signal])).then(() => reply);
    // What arrives too late, or goes wrong then, does not matter any more.
    levelled.catch(() => {});
    return Promise.race([levelled, tooLong]).finally(() => enough.abort());
  }

  async #askClaude(call: ClaudeCall, key: string, service: Service, signal: AbortSignal): Promise<Answer> {
    const { askClaude } = await import('./claude');
    return askClaude(call, key, this.#info(service.provider).defaultAddress, signal, (stage) => this.#phase(stage, signal));
  }

  /** Send one small request and read what comes back. Null when it came to nothing. */
  async #look<T extends object>(
    service: Service,
    key: string,
    request: HttpRequest,
    read: (response: { service: Service; key: string; status: number; body: string }) => Promise<T | { problem: Problem }>,
  ): Promise<T | null> {
    const lookup = new AbortController();
    this.#lookups.add(lookup);
    this.#change({ problem: null });
    try {
      const nowhere = whyNotSend(request.url, key !== '');
      const answer = nowhere === null ? await this.#reach(service, key, request, lookup.signal) : null;
      if (lookup.signal.aborted) return null;
      if (!answer || answer.type === 'moved') {
        this.#change({ problem: badAddress(nowhere ?? MOVED) });
        return null;
      }
      const outcome =
        answer.type === 'http'
          ? await read({ service, key, status: answer.status, body: answer.body })
          : { problem: await this.#brain.unreachable(service, answer.type === 'timedOut') };
      if (!('problem' in outcome)) return outcome;
      this.#change({ problem: this.#forWeb(outcome.problem) });
      return null;
    } finally {
      this.#lookups.delete(lookup);
    }
  }

  async #reach(service: Service, key: string, request: HttpRequest, signal: AbortSignal): Promise<Answer | Moved> {
    // Without a key Anthropic's library would refuse to start; the service itself says it better.
    if (service.provider !== 'claude' || !key) return send(request, signal);
    const { listClaudeModels } = await import('./claude');
    const address = service.address === this.#info('claude').defaultAddress ? '' : service.address;
    return listClaudeModels(key, address, request.timeoutSecs, signal);
  }

  /** A browser never says why it could not reach something, so mention what is special about browsers. */
  #forWeb(problem: Problem): Problem {
    const { webNote } = this.#state.provider;
    return problem.kind === 'unreachable' && webNote ? { ...problem, say: `${problem.say} ${webNote}` } : problem;
  }

  #line(): { service: Service; key: string } {
    const { provider, model, address } = this.#state;
    return { service: { provider: provider.id, model, address }, key: this.#keys.get(provider.id) };
  }

  #info(id: ProviderId, providers: readonly ProviderInfo[] = this.#state.providers): ProviderInfo {
    return providers.find((p) => p.id === id) ?? providers[0]!;
  }

  /** The part of the state that follows from settings and keys. */
  #facts(providers: readonly ProviderInfo[]) {
    const provider = this.#info(this.#settings.provider, providers);
    const model = this.#settings.models[provider.id] ?? provider.defaultModel;
    const hasKey = this.#keys.get(provider.id) !== '';
    return {
      provider,
      model,
      address: this.#settings.addresses[provider.id] ?? provider.defaultAddress,
      hasKey,
      keyRemembered: this.#keys.isRemembered(provider.id),
      canRemember: this.#keys.mayRemember,
      ready: model !== '' && (hasKey || !provider.needsKey),
    };
  }

  #settingsChanged(): void {
    this.#save();
    this.#change({ ...this.#facts(this.#state.providers), problem: null });
  }

  #remember(service: Service, mode: SchemaMode): void {
    const { modes } = this.#settings;
    const name = modeName(service);
    // The first thing to try needs no remembering.
    if (mode === 'schema') delete modes[name];
    else modes[name] = mode;
    for (const old of Object.keys(modes).slice(0, -MOST_MODES)) delete modes[old];
    this.#save();
  }

  #save(): void {
    try {
      this.#shelf?.setItem(SETTINGS, JSON.stringify(this.#settings));
    } catch {
      // Storage is full or switched off. The settings last until the page is closed.
    }
  }

  #phase(phase: Phase, signal: AbortSignal): void {
    if (!signal.aborted && this.#state.phase !== phase) this.#change({ phase });
  }

  /** End a wish, unless another one has taken its place. */
  #finish(mine: AbortController, change: Partial<DesignerState>): void {
    if (this.#current !== mine) return;
    this.#current = null;
    this.#change({ phase: 'idle', since: null, ...change });
  }

  #change(change: Partial<DesignerState>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of this.#listeners) listener();
  }
}

const OUR_FAULT: Problem = {
  kind: 'other',
  say: 'Something went wrong in the sound designer. Reload the page and try again.',
  link: '',
  detail: '',
  retryAfterSecs: null,
};

const badAddress = (say: string): Problem => ({ kind: 'badAddress', say, link: '', detail: '', retryAfterSecs: null });

const modeName = (service: Service): string => `${service.address} ${service.model}`;

function set(record: Partial<Record<ProviderId, string>>, provider: ProviderId, value: string): void {
  if (value) record[provider] = value;
  else delete record[provider];
}

/** Reading the property alone can throw when storage is switched off. */
function browserShelf(): Shelf | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

/**
 * What was saved, as far as it still makes sense. An address is where a key goes, so it only counts for
 * services that let the player type one, and not where another page may have written it.
 */
function readSettings(shelf: Shelf | null, providers: ProviderInfo[], shared: boolean): Settings {
  const fresh: Settings = { provider: providers[0]!.id, models: {}, addresses: {}, modes: {} };
  try {
    const saved = JSON.parse(shelf?.getItem(SETTINGS) ?? 'null') as Partial<Settings> | null;
    if (!saved || typeof saved !== 'object') return fresh;
    const known = (id: string | undefined): id is ProviderId => providers.some((p) => p.id === id);
    const texts = (value: unknown): Record<string, string> =>
      Object.fromEntries(Object.entries(value ?? {}).filter((entry) => typeof entry[1] === 'string'));
    return {
      provider: known(saved.provider) ? saved.provider : fresh.provider,
      models: texts(saved.models),
      addresses: Object.fromEntries(
        Object.entries(texts(saved.addresses)).filter(([id]) => !shared && providers.some((p) => p.id === id && p.editAddress)),
      ),
      modes: Object.fromEntries(
        Object.entries(texts(saved.modes)).filter(([, mode]) => mode === 'json' || mode === 'words'),
      ) as Record<string, SchemaMode>,
    };
  } catch {
    return fresh;
  }
}
