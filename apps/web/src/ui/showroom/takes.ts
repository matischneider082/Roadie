/**
 * One note through the microphone, for the profiler. Its three seconds begin with the note and not with the press:
 * between the two lie the browser's question and a hand on its way to the string.
 */
import { measureAudio, type SoundMeasurement } from '../../core/measureProfile';
import workletUrl from './take.worklet.ts?worker&url';

const TAKE_SECS = 3;
/** Kept from before the note, so that its attack is whole. */
const LEAD_SECS = 0.03;
/** What is heard right after the press is the press. */
const DEAF_SECS = 0.1;
/** The quietest moment in so long is the noise of the room. */
const ROOM_SECS = 0.5;
/** How far a note stands out from the room, and how loud it is at least. */
const STANDS_OUT = 4;
const LEAST = 0.003;
const PATIENCE_SECS = 15;

const joined = (blocks: readonly Float32Array[], length: number): Float32Array<ArrayBuffer> => {
  const whole = new Float32Array(length);
  let at = 0;
  for (const block of blocks) {
    whole.set(block, at);
    at += block.length;
  }
  return whole;
};

/** Finds the note in what a microphone hears. */
export class NoteCatcher {
  begun = false;
  /** Perfect zeros so far. Not even the quietest room delivers those for long. */
  isMute = true;
  #kept: Float32Array[] = [];
  #frames = 0;
  #levels: { level: number; until: number }[] = [];
  /** Seconds. */
  #heard = 0;

  constructor(readonly rate: number) {}

  /** How much of the take is still to come, in seconds. */
  get left(): number {
    return this.begun ? TAKE_SECS + LEAD_SECS - this.#frames / this.rate : TAKE_SECS;
  }
  /** Whether it knows the room, without which it would miss a note. */
  get isReady(): boolean {
    return this.#heard > DEAF_SECS && this.#room() < Infinity;
  }
  get gaveUp(): boolean {
    return !this.begun && this.#heard >= PATIENCE_SECS;
  }

  /** The next block. Returns the take as soon as it is whole. */
  hear(block: Float32Array): Float32Array<ArrayBuffer> | null {
    const level = Math.sqrt(block.reduce((sum, sample) => sum + sample * sample, 0) / block.length);
    if (level > 0) this.isMute = false;
    this.#heard += block.length / this.rate;
    if (!this.begun) {
      this.begun = this.#heard > DEAF_SECS && level > Math.max(LEAST, STANDS_OUT * this.#room());
      this.#levels.push({ level, until: this.#heard });
      const lead = LEAD_SECS * this.rate;
      while (!this.begun && this.#frames - (this.#kept[0]?.length ?? 0) >= lead) this.#frames -= this.#kept.shift()!.length;
    }
    this.#kept.push(block);
    this.#frames += block.length;
    return this.begun && this.left <= 0 ? joined(this.#kept, this.#frames) : null;
  }

  /** Zeros come from a microphone that is still waking up, unless there has been nothing else for long enough. */
  #room(): number {
    while (this.#levels[0] && this.#levels[0].until < this.#heard - ROOM_SECS) this.#levels.shift();
    const quietest = Math.min(...this.#levels.map(({ level }) => level).filter((level) => level > 0));
    return quietest === Infinity && this.#heard > ROOM_SECS ? 0 : quietest;
  }
}

/** Waiting for the browser and its question, ready for the note, or so many seconds left. */
export type TakeStage = 'asking' | 'listening' | number;

/** Already in words for the player. */
class Told extends Error {}

const NOT_HERE = 'Browsers only allow the microphone on secure pages. Choose a recording instead, or open Roadie with an https address.';
const NOTHING = 'No microphone was found. Plug one in, or connect the guitar to an audio input, then try again.';
const BLOCKED = 'The browser may not use the microphone. Click the symbol next to the address, allow the microphone, then try again.';
const BLOCKED_BY_SYSTEM = 'The system does not let this browser use the microphone. Allow it in the privacy settings of this device, then try again.';
const BUSY = 'The microphone could not be opened. Another program may be using it. Close that program, then try again.';
const GONE = 'The microphone was disconnected. Plug it in again, then try again.';
const SILENT = 'This microphone is completely silent. Check that it is not muted, then try again.';
const NO_NOTE = 'Roadie heard no note. Play closer to the microphone, or a little louder, then try again.';
const BROKEN = 'The microphone could not be opened. Try again, or choose a recording instead.';

export function whyNoTake(reason: unknown): string {
  if (reason instanceof Told) return reason.message;
  if (!(reason instanceof DOMException)) return BROKEN;
  switch (reason.name) {
    case 'NotAllowedError':
    case 'SecurityError':
      return /system/i.test(reason.message) ? BLOCKED_BY_SYSTEM : BLOCKED;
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

/** Only the measurements leave this function. The sound itself is neither kept nor sent anywhere. */
export async function recordNote(signal: AbortSignal, tell: (stage: TakeStage) => void): Promise<SoundMeasurement> {
  if (!navigator.mediaDevices?.getUserMedia) throw new Told(NOT_HERE);
  tell('asking');
  // Made before the first wait, so that it counts as part of the press.
  const context = new AudioContext();
  context.resume().catch(() => {});
  let stream: MediaStream | undefined;
  try {
    const audio = { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: { ideal: 2 } };
    stream = await navigator.mediaDevices.getUserMedia({ audio });
    signal.throwIfAborted();
    await context.audioWorklet.addModule(workletUrl);
    signal.throwIfAborted();
    return measureAudio(await listen(context, stream, signal, tell), context.sampleRate);
  } finally {
    for (const track of stream?.getTracks() ?? []) track.stop();
    context.close().catch(() => {});
  }
}

function listen(context: AudioContext, stream: MediaStream, signal: AbortSignal, tell: (stage: TakeStage) => void): Promise<Float32Array> {
  return new Promise((resolve, reject) => {
    const catcher = new NoteCatcher(context.sampleRate);
    const node = new AudioWorkletNode(context, 'roadie-take');
    let told: TakeStage = 'asking';
    node.port.onmessage = ({ data }: MessageEvent<Float32Array>) => {
      const take = catcher.hear(data);
      if (take) return resolve(take);
      if (catcher.gaveUp) return reject(new Told(catcher.isMute ? SILENT : NO_NOTE));
      const stage = catcher.begun ? Math.min(TAKE_SECS, Math.ceil(catcher.left)) : catcher.isReady ? 'listening' : told;
      if (stage !== told) tell((told = stage));
    };
    node.onprocessorerror = () => reject(new Told(BROKEN));
    signal.addEventListener('abort', () => reject(signal.reason));
    stream.getAudioTracks()[0]?.addEventListener('ended', () => reject(new Told(GONE)));
    // The microphone must never come out of the speakers, but a node that leads nowhere is not run.
    const mute = new GainNode(context, { gain: 0 });
    context.createMediaStreamSource(stream).connect(node).connect(mute).connect(context.destination);
  });
}
