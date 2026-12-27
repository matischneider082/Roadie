/**
 * Listens to the microphone for the tuner, on the browser's audio thread.
 *
 * Every block goes straight into the core's `PitchFinder`, which looks at the last third of a second
 * and forgets the rest. Only its answers, four numbers 50 times a second, leave this file. The one
 * output stays silent; it exists because browsers only run what is connected to something.
 */
import {
  EAR_NAME,
  HEARD_LEN,
  MAX_FRAMES,
  type EarOptions,
  type FromEar,
  type ToEar,
  type TunerExports,
} from './ear';
import { Core } from './wasm';

// The worklet's global scope, which TypeScript's DOM library leaves out.
declare const sampleRate: number;
declare const currentTime: number;
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
}
declare function registerProcessor(name: string, processor: unknown): void;

const DEAD_SILENCE_SECS = 1.5;

class EarProcessor extends AudioWorkletProcessor {
  #core: Core | null = null;
  #finder = 0;
  #input = new Float32Array(0);
  #heardView = new Float64Array(0);
  #heard = new Float64Array(HEARD_LEN);
  #picker = new ChannelPicker();
  #zeros = 0;

  constructor(options: { processorOptions: EarOptions }) {
    super();
    if (options.processorOptions.timed) this.#heard = new Float64Array(HEARD_LEN + 1);
    this.port.onmessage = ({ data }: MessageEvent<ToEar>) => this.#guard(() => this.#receive(data));
    this.#guard(() => {
      const { module, lowest, highest } = options.processorOptions;
      this.#core = new Core(module);
      this.#finder = this.#fn(this.#core).rh_finder_new(sampleRate);
      this.#fn(this.#core).rh_finder_range(this.#finder, lowest, highest);
      this.#post({ type: 'ready' });
    });
  }

  process(inputs: Float32Array[][]): boolean {
    const core = this.#core;
    const channels = inputs[0];
    // No channels means that the microphone has not started yet, or is gone.
    if (core && channels?.[0]) this.#guard(() => this.#listen(core, this.#picker.pick(channels)));
    return this.#core !== null;
  }

  #listen(core: Core, samples: Float32Array): void {
    const fn = this.#fn(core);
    const frames = Math.min(samples.length, MAX_FRAMES);
    // Growing memory detaches the view; the address stays the same.
    if (this.#input.buffer !== fn.memory.buffer) {
      this.#input = new Float32Array(fn.memory.buffer, fn.rh_finder_input(this.#finder) >>> 0, MAX_FRAMES);
    }
    this.#input.set(samples.length > frames ? samples.subarray(0, frames) : samples);
    this.#watchSilence(samples);
    if (fn.rh_finder_feed(this.#finder, frames) === 0) return;
    if (this.#heardView.buffer !== fn.memory.buffer) {
      this.#heardView = new Float64Array(fn.memory.buffer, fn.rh_finder_heard(this.#finder) >>> 0, HEARD_LEN);
    }
    this.#heard.set(this.#heardView);
    if (this.#heard.length > HEARD_LEN) this.#heard[HEARD_LEN] = currentTime;
    this.#post(this.#heard);
  }

  /** Not even the quietest room delivers perfect zeros for long. */
  #watchSilence(samples: Float32Array): void {
    const enough = DEAD_SILENCE_SECS * sampleRate;
    const before = this.#zeros;
    this.#zeros = power(samples) === 0 ? before + samples.length : 0;
    if (before < enough && this.#zeros >= enough) this.#post({ type: 'silent', silent: true });
    if (before >= enough && this.#zeros === 0) this.#post({ type: 'silent', silent: false });
  }

  #receive(message: ToEar): void {
    if (!this.#core) return;
    if (message.type === 'close') this.#core = null;
    else this.#fn(this.#core).rh_finder_range(this.#finder, message.lowest, message.highest);
  }

  #fn(core: Core): TunerExports {
    return core.fn as TunerExports;
  }

  #guard(f: () => void): void {
    try {
      f();
    } catch (error) {
      const text = this.#core?.panicText();
      this.#core = null;
      // No TextEncoder in here. Error texts are ASCII.
      const reason = text?.length ? text : Uint8Array.from(String(error), (c) => c.charCodeAt(0));
      this.#post({ type: 'crash', reason });
    }
  }

  #post(message: FromEar, transfer: Transferable[] = []): void {
    this.port.postMessage(message, transfer);
  }
}

/**
 * Picks the channel with the guitar in it. An audio interface has several inputs, and mixing them
 * would add the noise of the others, or cancel two microphones against each other.
 */
class ChannelPicker {
  #chosen = 0;
  #power: number[] = [];

  pick(channels: Float32Array[]): Float32Array {
    for (let i = 0; i < channels.length; i++) {
      // Remembers for about a second, longer than the gap between two plucks.
      this.#power[i] = Math.max(power(channels[i]!), (this.#power[i] ?? 0) * 0.997);
    }
    if (this.#chosen >= channels.length) this.#chosen = 0;
    for (let i = 0; i < channels.length; i++) {
      // Clearly louder, so that two microphones hearing the same do not take turns.
      if (this.#power[i]! > 4 * this.#power[this.#chosen]!) this.#chosen = i;
    }
    return channels[this.#chosen]!;
  }
}

function power(samples: Float32Array): number {
  let sum = 0;
  for (let i = 0; i < samples.length; i++) sum += samples[i]! * samples[i]!;
  return sum;
}

registerProcessor(EAR_NAME, EarProcessor);
