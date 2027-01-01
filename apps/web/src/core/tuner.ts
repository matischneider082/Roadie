/**
 * The guitar tuner, for the Studio to own.
 *
 *     const tuner = new TunerHost(module);
 *     tuner.configure({ tuning: view.input.tuning });    // whenever the tuning changes
 *     await tuner.open('guitar');                        // or 'microphone', from a tap
 *     tuner.hearGuitar(statusBlock);                     // with every status while it is open
 *     requestAnimationFrame(() => draw(tuner.reading));  // once per frame
 *     tuner.subscribe(() => panel(tuner.state));         // opened, failed, another microphone
 *     tuner.close();                                     // lets go of the microphone
 *
 * `reading` is one object, mutated in place. `state` is replaced when it changes, never mutated.
 * The microphone is only open between `open('microphone')` and `close()`. Its sound stays in the
 * AudioWorklet and is never kept. The browser's echo cancellation, noise suppression and automatic
 * volume are switched off, because they are made for speech and spoil a ringing string.
 */
import {
  EAR_NAME,
  emptyReading,
  hintKey,
  readReading,
  READING_LEN,
  type EarOptions,
  type FromEar,
  type ToEar,
  type TunerExports,
  type TunerFacts,
  type TunerReading,
} from './ear';
import workletUrl from './ear.worklet.ts?worker&url';
import { Core } from './wasm';

export type { NoteName, StringReading, TunerFacts, TunerReading } from './ear';

export type TunerSource = 'guitar' | 'microphone';
/** Which string to listen for: any, one from 1 to 6, or none, only the nearest note. */
export type StringChoice = 'auto' | 'chromatic' | { string: number };

export interface TunerConfig {
  /** Open notes for strings 1 to 6, the high e first, as in `InputConfig.tuning`. */
  tuning: number[];
  /** What A4 should be, in hertz. */
  reference: number;
  /** Cents added to each string's target; all 0 unless asked for. See `facts.sweetened`. */
  offsets: number[];
  choice: StringChoice;
}

export interface MicInput {
  id: string;
  name: string;
}

export interface TunerState {
  open: boolean;
  source: TunerSource;
  mic: 'off' | 'asking' | 'listening' | 'failed';
  /** Plain words for the user, when there is something to say about the microphone. */
  message?: string;
  /** Known once the microphone was allowed. */
  inputs: MicInput[];
  /** The chosen one, or null for the browser's own choice. */
  input: string | null;
  config: TunerConfig;
}

/** What is remembered in this browser. The tuning belongs to the guitar settings. */
type Remembered = Partial<Pick<TunerConfig, 'reference' | 'offsets'> & Pick<TunerState, 'source' | 'input'>>;

const REMEMBER_KEY = 'roadie.tuner';

const BLOCKED =
  'The browser may not use the microphone. Click the symbol next to the address, allow the microphone, then try again.';
const BLOCKED_BY_SYSTEM =
  'The system does not let this browser use the microphone. On Windows, open Settings, Privacy & security, Microphone, and allow desktop apps to use it.';
const NOTHING = 'No microphone was found. Plug one in, or connect the guitar to an audio input, then try again.';
const BUSY = 'The microphone could not be opened. Another program may be using it. Close that program, then try again.';
const GONE = 'The microphone was disconnected. Plug it in again, or choose another one.';
const NOT_HERE = 'Browsers only allow the microphone on secure pages. Open the app from this computer, or with an https address.';
const SILENT = 'This microphone is completely silent. Check that it is not muted.';
const ALTERED = 'This browser is altering the sound, so readings may wander. Another browser may do better.';
const BROKEN = 'The microphone could not be opened. Try again, or choose another one.';

/** Everything that has to be given back when listening ends. */
interface Listening {
  stream: MediaStream;
  context: AudioContext;
  node: AudioWorkletNode;
}

const seconds = (): number => performance.now() / 1000;

export class TunerHost {
  state: TunerState;
  readonly facts: TunerFacts;

  #module: WebAssembly.Module;
  #core!: Core;
  #tuner = 0;
  #reading = emptyReading();
  #hintKey = 0;
  #readAt = -1;
  #listening: Listening | null = null;
  /** What there is to say about this microphone while it works. */
  #remark: string | undefined;
  /** Goes up whenever listening starts or ends, so that late answers can be told apart. */
  #turn = 0;
  #listeners = new Set<() => void>();

  constructor(module: WebAssembly.Module) {
    this.#module = module;
    this.#startCore();
    if (this.#fn.rh_tuner_facts() !== 0) throw new Error('The tuner did not start');
    this.facts = parse(this.#core.output()) as TunerFacts;
    const { source, input, reference, offsets } = recall();
    this.state = {
      open: false,
      source: source ?? 'guitar',
      mic: 'off',
      inputs: [],
      input: input ?? null,
      config: {
        tuning: [64, 59, 55, 50, 45, 40],
        reference: reference ?? 440,
        offsets: offsets ?? [0, 0, 0, 0, 0, 0],
        choice: 'auto',
      },
    };
    this.#configureCore();
    navigator.mediaDevices?.addEventListener?.('devicechange', this.#onDevices);
  }

  /** `listener` runs after `state` was replaced. Returns how to stop that. */
  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /**
   * What to draw now. It moves the needle and the strobe on to this moment, so read it once per
   * frame. The same object every time.
   */
  get reading(): TunerReading {
    const now = seconds();
    if (now - this.#readAt >= 0.001) {
      this.#readAt = now;
      this.#guard(() => this.#read(now));
    }
    return this.#reading;
  }

  #read(now: number): void {
    const at = this.#fn.rh_tuner_reading(this.#tuner, now) >>> 0;
    const block = new Float64Array(this.#fn.memory.buffer, at, READING_LEN);
    readReading(block, this.facts, this.#reading);
    const key = hintKey(block);
    if (key === this.#hintKey) return;
    this.#hintKey = key;
    this.#fn.rh_tuner_hint(this.#tuner);
    this.#reading.hint = new TextDecoder().decode(this.#core.output());
  }

  /**
   * Start tuning. For the microphone, call it from a tap or key press; look at `state` after. Where nobody asked for that,
   * `listen` is false: it stays off until the next call.
   */
  open(source: TunerSource, listen = true): Promise<void> {
    const { open, source: before, mic } = this.state;
    if (open && source === before && (source === 'guitar' || mic === 'asking' || mic === 'listening')) return Promise.resolve();
    this.#release();
    this.#set({ open: true, source, mic: 'off', message: undefined });
    this.#remember();
    return source === 'microphone' && listen ? this.#listen() : Promise.resolve();
  }

  /** Stop tuning and let go of the microphone. What is known about the strings is kept. */
  close(): void {
    this.#release();
    if (this.state.open) this.#set({ open: false, mic: 'off', message: undefined });
  }

  /** Change what to tune to. Unnamed settings stay as they are. */
  configure(change: Partial<TunerConfig>): void {
    const config = { ...this.state.config, ...change };
    if (JSON.stringify(config) === JSON.stringify(this.state.config)) return;
    this.#set({ config });
    this.#configureCore();
    this.#remember();
  }

  /** Forget what is known about the strings, for another guitar. */
  forget(): void {
    this.#fn.rh_tuner_forget(this.#tuner);
  }

  /** Listen to another microphone; null for the browser's choice. */
  chooseInput(input: string | null): Promise<void> {
    this.#set({ input });
    this.#remember();
    if (!this.state.open || this.state.source !== 'microphone') return Promise.resolve();
    this.#release();
    return this.#listen();
  }

  /** The engine's status block, as often as it arrives. Ignored unless tuning by the guitar. */
  hearGuitar(status: Float64Array): void {
    if (!this.state.open || this.state.source !== 'guitar') return;
    const bytes = new Uint8Array(status.buffer, status.byteOffset, status.byteLength);
    this.#guard(() => this.#fn.rh_tuner_hear_guitar(this.#tuner, this.#core.input(bytes), seconds()));
  }

  dispose(): void {
    this.close();
    this.#listeners.clear();
    navigator.mediaDevices?.removeEventListener?.('devicechange', this.#onDevices);
    this.#fn.rh_tuner_free(this.#tuner);
  }

  // ------------------------------------------------------------------ microphone

  async #listen(): Promise<void> {
    const turn = ++this.#turn;
    const late = () => turn !== this.#turn;
    this.#set({ mic: 'asking', message: undefined });
    const devices = navigator.mediaDevices;
    if (!devices?.getUserMedia) return this.#fail(NOT_HERE);
    // Made before the first wait, so that it counts as part of the tap.
    const context = new AudioContext();
    context.resume().catch(() => {});
    let stream: MediaStream | null = null;
    try {
      stream = await askFor(devices, this.state.input);
      if (!late()) await context.audioWorklet.addModule(workletUrl);
      if (late()) return giveBack({ stream, context });
      const node = this.#connect(context, stream, turn);
      this.#listening = { stream, context, node };
      this.#watch(stream, turn);
      this.#remark = isAltered(stream) ? ALTERED : undefined;
      this.#set({ mic: 'listening', message: this.#remark });
      await this.#listInputs();
    } catch (error) {
      giveBack({ stream, context });
      if (late()) return;
      console.error('The microphone could not be opened', error);
      this.#listening = null;
      this.#fail(explain(error));
    }
  }

  #connect(context: AudioContext, stream: MediaStream, turn: number): AudioWorkletNode {
    const processorOptions: EarOptions = { module: this.#module, ...this.#range() };
    const node = new AudioWorkletNode(context, EAR_NAME, {
      numberOfInputs: 1,
      numberOfOutputs: 1,
      processorOptions,
    });
    node.port.onmessage = ({ data }: MessageEvent<FromEar>) => {
      if (turn === this.#turn) this.#hear(data);
    };
    node.onprocessorerror = () => turn === this.#turn && this.#stopFor(BROKEN);
    // The microphone must never come out of the speakers, but a node that leads nowhere is not run.
    const mute = new GainNode(context, { gain: 0 });
    context.createMediaStreamSource(stream).connect(node).connect(mute).connect(context.destination);
    return node;
  }

  #hear(message: FromEar): void {
    if (message instanceof Float64Array) {
      const [level = 0, pluck = 0, hz = 0, clarity = 0] = message;
      this.#guard(() => this.#fn.rh_tuner_hear_sound(this.#tuner, level, pluck, hz, clarity, seconds()));
    } else if (message.type === 'silent') {
      this.#set({ message: message.silent ? SILENT : this.#remark });
    } else if (message.type === 'crash') {
      console.error(`The tuner stopped listening: ${new TextDecoder().decode(message.reason)}`);
      this.#stopFor(BROKEN);
    }
  }

  #watch(stream: MediaStream, turn: number): void {
    const track = stream.getAudioTracks()[0];
    track?.addEventListener('ended', () => turn === this.#turn && this.#stopFor(GONE));
  }

  /** Listening ended by itself. */
  #stopFor(message: string): void {
    this.#release();
    this.#fail(message);
  }

  #release(): void {
    this.#turn++;
    const listening = this.#listening;
    this.#listening = null;
    if (!listening) return;
    listening.node.port.onmessage = null;
    listening.node.onprocessorerror = null;
    listening.node.port.postMessage({ type: 'close' } satisfies ToEar);
    listening.node.disconnect();
    giveBack(listening);
  }

  #fail(message: string): void {
    this.#set({ mic: 'failed', message });
  }

  /** Browsers only tell names once a microphone was allowed. */
  async #listInputs(): Promise<void> {
    const all = (await navigator.mediaDevices?.enumerateDevices?.().catch(() => [])) ?? [];
    const inputs = all
      .filter((device) => device.kind === 'audioinput' && device.label !== '' && !ALIASES.has(device.deviceId))
      .map(({ deviceId, label }) => ({ id: deviceId, name: label }));
    if (JSON.stringify(inputs) !== JSON.stringify(this.state.inputs)) this.#set({ inputs });
  }

  #onDevices = (): void => {
    if (this.state.open && this.state.source === 'microphone') void this.#listInputs();
  };

  // ------------------------------------------------------------------ core

  get #fn(): TunerExports {
    return this.#core.fn as TunerExports;
  }

  #startCore(): void {
    this.#core = new Core(this.#module);
    this.#tuner = this.#fn.rh_tuner_new();
  }

  /** Should the core ever break, a new one takes over. It only has to hear the strings again. */
  #guard(f: () => void): void {
    try {
      f();
    } catch (error) {
      console.error('The tuner had to start over', new TextDecoder().decode(this.#core.panicText()) || error);
      this.#startCore();
      this.#configureCore();
    }
  }

  #configureCore(): void {
    const json = new TextEncoder().encode(JSON.stringify(this.state.config));
    if (this.#fn.rh_tuner_configure(this.#tuner, this.#core.input(json)) !== 0) {
      console.error('The tuner did not accept its settings', new TextDecoder().decode(this.#core.output()));
    }
    this.#listening?.node.port.postMessage({ type: 'range', ...this.#range() } satisfies ToEar);
  }

  #range(): { lowest: number; highest: number } {
    return { lowest: this.#fn.rh_tuner_lowest(this.#tuner), highest: this.#fn.rh_tuner_highest(this.#tuner) };
  }

  #remember(): void {
    const { source, input, config } = this.state;
    const remembered: Remembered = { source, input, reference: config.reference, offsets: config.offsets };
    localStorage.setItem(REMEMBER_KEY, JSON.stringify(remembered));
  }

  #set(change: Partial<TunerState>): void {
    this.state = { ...this.state, ...change };
    for (const listener of this.#listeners) listener();
  }
}

/** Chrome lists the preferred device a second time under these names. */
const ALIASES = new Set(['default', 'communications']);

async function askFor(devices: MediaDevices, input: string | null): Promise<MediaStream> {
  const audio: MediaTrackConstraints = {
    echoCancellation: false,
    noiseSuppression: false,
    autoGainControl: false,
    channelCount: { ideal: 2 },
  };
  if (input === null) return devices.getUserMedia({ audio });
  try {
    return await devices.getUserMedia({ audio: { ...audio, deviceId: { exact: input } } });
  } catch (error) {
    // The microphone chosen last time is not here today.
    if (!(error instanceof DOMException) || error.name !== 'OverconstrainedError') throw error;
    return devices.getUserMedia({ audio });
  }
}

/** Some browsers clean the sound up even when asked not to. */
function isAltered(stream: MediaStream): boolean {
  const { echoCancellation, noiseSuppression, autoGainControl } = stream.getAudioTracks()[0]?.getSettings() ?? {};
  return [echoCancellation, noiseSuppression, autoGainControl].some((setting) => setting === true);
}

function giveBack({ stream, context }: { stream: MediaStream | null; context: AudioContext }): void {
  for (const track of stream?.getTracks() ?? []) track.stop();
  if (context.state !== 'closed') context.close().catch(() => {});
}

function explain(error: unknown): string {
  if (!(error instanceof DOMException)) return BROKEN;
  switch (error.name) {
    case 'NotAllowedError':
    case 'SecurityError':
      return /system/i.test(error.message) ? BLOCKED_BY_SYSTEM : BLOCKED;
    case 'NotFoundError':
    case 'OverconstrainedError':
      return NOTHING;
    case 'NotReadableError':
    case 'AbortError':
      return BUSY;
    default:
      return BROKEN;
  }
}

const parse = (bytes: Uint8Array): unknown => JSON.parse(new TextDecoder().decode(bytes));

/** Settings from last time, ignoring whatever does not make sense. */
function recall(): Remembered {
  try {
    const saved = JSON.parse(localStorage.getItem(REMEMBER_KEY) ?? '{}') as Record<string, unknown>;
    const { source, input, reference, offsets } = saved;
    const isOffsets = Array.isArray(offsets) && offsets.length === 6 && offsets.every(Number.isFinite);
    return {
      source: source === 'microphone' ? 'microphone' : 'guitar',
      input: typeof input === 'string' ? input : null,
      reference: typeof reference === 'number' && Number.isFinite(reference) ? reference : undefined,
      offsets: isOffsets ? (offsets as number[]) : undefined,
    };
  } catch {
    return {};
  }
}
