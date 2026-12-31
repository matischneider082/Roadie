/** Hands what the microphone hears to the page, in blocks. Its output stays silent. */

// The worklet's global scope, which TypeScript's DOM library leaves out.
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
}
declare function registerProcessor(name: string, processor: unknown): void;

const BLOCK = 1024;
const loudness = (samples: Float32Array): number => samples.reduce((sum, sample) => sum + sample * sample, 0);

class TakeProcessor extends AudioWorkletProcessor {
  #block = new Float32Array(BLOCK);
  #filled = 0;

  process([channels]: Float32Array[][]): boolean {
    // No channels means that the microphone has not started yet, or is gone.
    if (!channels?.[0]) return true;
    // The input with the guitar in it. Mixed with the others it would have their noise too.
    const samples = channels.reduce((most, channel) => (loudness(channel) > loudness(most) ? channel : most));
    this.#block.set(samples, this.#filled);
    this.#filled += samples.length;
    if (this.#filled + samples.length > BLOCK) {
      this.port.postMessage(this.#block.slice(0, this.#filled));
      this.#filled = 0;
    }
    return true;
  }
}

registerProcessor('roadie-take', TakeProcessor);
