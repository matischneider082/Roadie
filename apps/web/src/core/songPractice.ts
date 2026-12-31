/** A practice pass owns one backing, one clock and one judge. Never opens a song in Arrange. */
import { EAR_NAME, HEARD_LEN, type FromEar } from './ear';
import earUrl from './ear.worklet.ts?worker&url';
import { SessionCore } from './session';
import type { Studio, PracticeAccess } from './studio';
import { Core } from './wasm';
import type { SongRequest, SongResult } from './songPractice.worker';
import type { PracticeChart } from './types/PracticeChart';
import type { PracticeProgress } from './types/PracticeProgress';
import type { PracticeSettings } from './types/PracticeSettings';
import type { PracticeSong } from './types/PracticeSong';

export type { PracticeChart, PracticeProgress, PracticeSettings, PracticeSong };
export type { PracticeCue } from './types/PracticeCue';

declare module './wasm' {
  interface CoreExports {
    rh_song_fit(len: number): number;
    rh_song_resume(beats: number): number;
  }
}

/** What there is to play on, as it is drawn. Which notes move, and where to, is for the core to say. */
export type Reach =
  | { keys: { count: number; low: number | null; only: boolean } }
  | { neck: { open: number[]; frets: number } };

/** The run as it is judged from now on. `octaves` is the way of the whole part; `folded`: single notes moved as well. */
export interface Fitted {
  chart: PracticeChart;
  /** The first of the keys. */
  low: number;
  octaves: number;
  folded: boolean;
}

const cancelled = () => new DOMException('Song preparation cancelled.', 'AbortError');
const silent: PracticeProgress = { hits: 0, total: 0, streak: 0, best: 0, accuracy: 0, weak: 1, feedback: '' };
const loaded = new WeakSet<AudioContext>();
const TAKE = 'You are recording. Go back and stop the recording first, then start the song.';
const MOVED = 'The sound output changed. Return to settings and try again.';
const ELSE = 'or play with MIDI or touch.';
/** So long after its time a note is hit or missed, at every level: as long as the end of a run is kept open. */
const DECIDED = 0.35;
const RATE = 24_000;
/** How late a microphone may be, in milliseconds. */
export const LATENCY = { min: -200, max: 300, step: 5 };
/** The clicks to pluck along with, in seconds. A hand has to get to the string before the first one. */
const CLICKS = { count: 8, apart: 0.6, lead: 1.2 };
/** So many plucks have to agree, as closely as a steady hand can, before they say anything about the microphone. */
const AGREE = { plucks: 4, within: 0.06 };

/** Why there is no microphone, and what to do. The browser's own words name neither. */
function noInput(error: unknown): Error {
  switch (error instanceof DOMException ? error.name : '') {
    case 'NotAllowedError':
    case 'SecurityError':
      return new Error(`The browser is blocking your microphone. Allow it beside the address and try again, ${ELSE}`);
    case 'NotFoundError':
    case 'OverconstrainedError':
      return new Error(`No microphone or audio interface was found. Connect one and try again, ${ELSE}`);
    case 'NotReadableError':
    case 'AbortError':
      return new Error(`Another program is using your microphone. Close it and try again, ${ELSE}`);
    default:
      return new Error(`Your microphone could not be opened. Connect it again, ${ELSE}`);
  }
}

/** Clicks like those of the count-in. */
function clicks(): Float32Array<ArrayBuffer> {
  const { count, apart, lead } = CLICKS;
  const pcm = new Float32Array(RATE * (lead + count * apart));
  const length = 0.055 * RATE;
  for (let click = 0; click < count; click++) {
    const start = Math.round(RATE * (lead + click * apart));
    for (let i = 0; i < length; i++) pcm[start + i] = 0.28 * (1 - i / length) ** 2 * Math.sin((2 * Math.PI * 840 * i) / RATE);
  }
  return pcm;
}

/** What most plucks agree on, by the seconds from click to pluck. A slip or a second pluck does not count. */
function lateness(plucks: readonly number[]): { latency: number; plucks: number } {
  const again = 'once with each click, and measure again.';
  if (plucks.length < AGREE.plucks) {
    const heard = plucks.length === 0 ? 'no pluck' : plucks.length === 1 ? 'only one pluck' : `only ${plucks.length} plucks`;
    throw new Error(`Roadie heard ${heard}. Play louder or closer to the microphone, ${again}`);
  }
  const middle = median(plucks);
  const agreeing = plucks.filter((late) => Math.abs(late - middle) <= AGREE.within);
  if (agreeing.length < AGREE.plucks) throw new Error(`Your plucks were too uneven to measure. Pluck ${again}`);
  const { min, max, step } = LATENCY;
  const latency = Math.round((median(agreeing) * 1000) / step) * step;
  return { latency: Math.max(min, Math.min(max, latency)), plucks: agreeing.length };
}

function median(numbers: readonly number[]): number {
  const sorted = numbers.toSorted((a, b) => a - b);
  const half = sorted.length / 2;
  return (sorted[Math.ceil(half) - 1]! + sorted[Math.floor(half)]!) / 2;
}

export class SongPractice {
  readonly #studio: Studio;
  readonly #access: PracticeAccess;
  #worker?: Worker;
  #cancelWait?: () => void;
  #file?: File;
  #preset?: string;
  #generation = 0;
  #cache?: { key: string; buffer: AudioBuffer; chart: PracticeChart };
  #core?: Core;
  #context?: AudioContext;
  #sounding?: { gain: GainNode; sources: AudioBufferSourceNode[] };
  /** The run as it is judged, and the notes of the whole part, whichever bars are played. */
  #chart?: PracticeChart;
  #part?: { notes: PracticeSong['parts'][number]['notes']; beats: number };
  #struck = new Set<string>();
  #hits = 0;
  #heard = 0;
  #judged = 0;
  #pluck = { number: -1, at: 0, hasPitch: false };
  #onPluck?: (at: number) => void;
  #setsIn = 0;
  #origin = 0;
  #position = 0;
  #elapsed = 0;
  #offset = 0;
  #leave?: () => void;
  #mic = false;
  #silent = false;
  #closeMic?: () => void;
  #error = '';

  constructor(studio: Studio) {
    this.#studio = studio;
    const access = studio.practice;
    if (!access) throw new Error('Leave the session to practise a song.');
    this.#access = access;
  }

  /** Roadie's own example, from a session of its own: the song that is open stays as it is. */
  example() {
    const session = new SessionCore(this.#access.module);
    session.dispatch({ type: 'newProject', template: 'slowSoul' });
    return this.open(new File([session.projectJson()], 'example.roadie.json'));
  }

  current() {
    return this.open(new File([JSON.stringify(this.#studio.view.project)], 'current.roadie.json'));
  }

  async saved(id: string) {
    const turn = this.#generation;
    const json = await this.#access.file(id);
    if (turn !== this.#generation) throw cancelled();
    if (!json) throw new Error('That song is no longer on this device.');
    return this.open(new File([json], 'saved.roadie.json'));
  }

  /** Open a local song file, to be played with the sound of a suggested hit: its tuned variation or base preset. */
  async open(file: File, suggestion?: string): Promise<PracticeSong> {
    this.dispose();
    this.#file = file;
    const song = await this.#load(file);
    const part = suggestion ? this.#studio.catalog.songs.find(s => s.title === suggestion)?.parts[0] : undefined;
    this.#preset = part ? (part.tone ?? part.preset) : undefined;
    return song;
  }

  async #load(file: File) {
    this.#worker = new Worker(new URL('./songPractice.worker.ts', import.meta.url), { type: 'module' });
    const result = await this.#request({ type: 'open', module: this.#access.module, file });
    if (!('song' in result)) throw new Error('Could not read this song.');
    return result.song;
  }

  #request(message: SongRequest): Promise<SongResult> {
    const worker = this.#worker;
    if (!worker) return Promise.reject(cancelled());
    return new Promise((resolve, reject) => {
      const finish = () => {
        clearTimeout(timer);
        this.#cancelWait = undefined;
        worker.onmessage = worker.onerror = null;
      };
      const fail = (error: Error) => {
        finish();
        worker.terminate();
        if (worker === this.#worker) this.#worker = undefined;
        reject(error);
      };
      const timer = setTimeout(() => fail(new Error('Preparation took too long. Try a shorter section.')), 120_000);
      this.#cancelWait = () => fail(cancelled());
      worker.onmessage = ({ data }: MessageEvent<SongResult | { error: string }>) => {
        finish();
        if ('error' in data) reject(new Error(data.error));
        else resolve(data);
      };
      worker.onerror = () => fail(new Error('Could not prepare the song. Try a smaller file.'));
      try { worker.postMessage(message); }
      catch { fail(new Error('Could not read this file.')); }
    });
  }

  /**
   * Whoever starts a run wants the song that is playing to end, and is done tuning. A take, or the count-in to one, is
   * not ours to end.
   */
  async #endSong() {
    const studio = this.#studio;
    if (studio.view.tuner) studio.closeTuner();
    if (studio.status.state !== 'playing') return;
    studio.dispatch({ type: 'playStop' });
    await new Promise<void>(resolve => {
      const done = () => { clearTimeout(timer); leave(); resolve(); };
      const leave = studio.subscribe(() => { if (studio.status.state === 'stopped') done(); });
      const timer = setTimeout(done, 1000);
    });
  }

  /** Sound is on, and nothing else of ours or of the song makes any. */
  async #takeOver() {
    const { status: { state }, view } = this.#studio;
    if (view.recording || (state !== 'stopped' && state !== 'playing')) throw new Error(TAKE);
    this.stop();
    const turn = this.#generation;
    await this.#access.startAudio();
    if (turn !== this.#generation) throw cancelled();
    const context = this.#access.context();
    if (!context || context.state !== 'running') throw new Error('Start sound and try again.');
    await this.#endSong();
    if (turn !== this.#generation) throw cancelled();
    this.#context = context;
    return { context, turn };
  }

  /** The backing of these bars. A worker makes it at one rate, and Web Audio resamples it for the output device. */
  async #prepare(context: AudioContext, turn: number, song: PracticeSong, settings: PracticeSettings) {
    const edits = song.estimated ? { bpm: song.bpm, offset: song.offset, notes: song.parts[0]!.notes } : undefined;
    const key = JSON.stringify([song.id, settings, edits]);
    if (key !== this.#cache?.key) {
      this.#cache = undefined;
      if (!this.#worker && this.#file) await this.#load(this.#file);
      if (turn !== this.#generation) throw cancelled();
      const result = await this.#request({ type: 'render', settings, edits, rate: RATE });
      if (turn !== this.#generation || !('chart' in result)) throw cancelled();
      const buffer = context.createBuffer(1, result.pcm.length, RATE);
      buffer.copyToChannel(result.pcm, 0);
      this.#cache = { key, buffer, chart: result.chart };
    }
    this.#ensureOutput(context, turn);
    return this.#cache;
  }

  async start(song: PracticeSong, settings: PracticeSettings, mic: boolean, latencyMs: number) {
    const { context, turn } = await this.#takeOver();
    this.#mic = mic;
    this.#offset = mic ? Math.max(LATENCY.min, Math.min(LATENCY.max, latencyMs)) / 1000 : 0;
    const { chart } = await this.#prepare(context, turn, song, settings);
    this.#part = { notes: song.parts[settings.part]?.notes ?? [], beats: song.beats };
    this.#core = new Core(this.#access.module);
    this.#judge();
    if (mic) await this.#listen(context, turn);
    this.#ensureOutput(context, turn);
    this.#leave = this.#access.begin(this.#preset, mic ? null : (at, key) => {
      if (this.#sounding) this.#strike(at, key);
    }, () => { this.#error = MOVED; });
    this.#play(0);
    return chart;
  }

  /** Plays these bars once, to listen to, with the notes over them as loud as the guide is. */
  async hear(song: PracticeSong, settings: PracticeSettings) {
    const { context, turn } = await this.#takeOver();
    try {
      const { buffer, chart } = await this.#prepare(context, turn, song, settings);
      this.#sound(buffer, chart.countIn, [[chart.countIn]]);
      await this.#until(chart.duration);
    } finally { if (turn === this.#generation) this.stop(); }
  }

  /**
   * How late plucks arrive here, in milliseconds, from plucking along with eight clicks. It is told of each click that
   * was met. The judge takes the same times, so what is measured is what it has to allow for.
   */
  async measure(onHeard: (plucks: number) => void) {
    const { context, turn } = await this.#takeOver();
    try {
      this.#mic = true;
      this.#offset = 0;
      const { count, apart, lead } = CLICKS;
      const late = new Map<number, number>();
      this.#onPluck = (at) => {
        const click = Math.floor((at - LATENCY.min / 1000 + 0.05) / apart);
        if (click < 0 || click >= count || late.has(click)) return;
        late.set(click, at - click * apart);
        onHeard(late.size);
      };
      await this.#listen(context, turn);
      this.#ensureOutput(context, turn);
      const pcm = clicks();
      const buffer = context.createBuffer(1, pcm.length, RATE);
      buffer.copyToChannel(pcm, 0);
      this.#sound(buffer, -lead, [[0]]);
      await this.#until(count * apart);
      if (this.#error) throw new Error(this.#error);
      this.#ensureOutput(context, turn);
      return lateness([...late.values()]);
    } finally { if (turn === this.#generation) this.stop(); }
  }

  /** Until what sounds has come this far. To stop it, or to start something else, rejects it. */
  #until(time: number) {
    return new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.#cancelWait = undefined;
        resolve();
      }, 1000 * (time - this.time()));
      this.#cancelWait = () => {
        clearTimeout(timer);
        this.#cancelWait = undefined;
        reject(cancelled());
      };
    });
  }

  /** The same bars once more, at once: counted in and judged anew, while the input stays open. */
  again() {
    this.#silence();
    this.#judge();
    this.#play(0);
  }

  #judge() {
    const core = this.#core!;
    const { chart } = this.#cache!;
    core.data(fn => fn.rh_song_judge(core.inputJson(chart)));
    this.#chart = chart;
    this.#struck = new Set();
    this.#hits = this.#heard = this.#judged = 0;
  }

  /** Brings what is still to come within reach. Rhythm asks for no pitch, so nothing has to move. */
  fit(reach: Reach): Fitted | null {
    const core = this.#core;
    if (!core || !this.#chart?.level) return null;
    const request = { notes: this.#part!.notes, level: this.#chart.level, reach };
    const fitted = core.json<Fitted>(fn => fn.rh_song_fit(core.inputJson(request)));
    this.#chart = fitted.chart;
    return fitted;
  }

  #ensureOutput(context: AudioContext, turn: number) {
    if (turn !== this.#generation) throw cancelled();
    if (context !== this.#access.context() || context.state !== 'running') {
      this.#closeMic?.();
      this.#closeMic = undefined;
      throw new Error(MOVED);
    }
  }

  /** From the first count-in, or from `goesOn` after a bar of it. */
  #play(goesOn: number) {
    const { buffer, chart: { countIn } } = this.#cache!;
    this.#setsIn = Math.max(countIn, goesOn);
    const from = this.#setsIn - countIn;
    this.#sound(buffer, from, from === 0 ? [[0]] : [[0, countIn], [this.#setsIn]]);
  }

  /** Pieces of a buffer on end, each from a place in it and as long as it says, while the clock goes on from `from`. */
  #sound(buffer: AudioBuffer, from: number, pieces: [at: number, length?: number][]) {
    const context = this.#context!;
    const gain = context.createGain();
    gain.connect(context.destination);
    let when = context.currentTime + 0.04;
    this.#position = this.#elapsed = from;
    this.#origin = when - from;
    const sources = pieces.map((piece) => {
      const source = context.createBufferSource();
      source.buffer = buffer;
      source.connect(gain);
      source.start(when, ...piece);
      gain.gain.setValueAtTime(0, when);
      gain.gain.linearRampToValueAtTime(1, when + 0.005);
      when += piece[1] ?? 0;
      return source;
    });
    this.#sounding = { gain, sources };
  }

  time() {
    if (!this.#sounding) return this.#position;
    const elapsed = this.#access.time() - this.#origin;
    if (Number.isFinite(elapsed) && this.#context === this.#access.context()) {
      this.#elapsed = Math.max(this.#elapsed, elapsed);
    }
    return this.#elapsed;
  }

  progress(): PracticeProgress {
    const now = this.time();
    // Positive microphone compensation also delays when an unplayed cue expires.
    const judging = now >= (this.#cache?.chart.duration ?? 0) ? now : now - Math.max(0, this.#offset);
    this.#judged = Math.max(this.#judged, judging);
    return this.#core?.json<PracticeProgress>(fn => fn.rh_song_progress(judging)) ?? silent;
  }

  /** When the music sets in, at first or after a pause. Until then it is counted in. */
  get setsIn() { return this.#setsIn; }
  /** The notes that were hit, by cue and key: `3/60`, or `3/` for a beat. */
  get struck(): ReadonlySet<string> { return this.#struck; }
  /** How many notes came in, right or wrong. */
  get heard() { return this.#heard; }
  /** Whether a note of this time that was not hit is missed. A pause that goes back before it opens it no more. */
  isOver(time: number) { return time + DECIDED < this.#judged; }

  #strike(at: number, key: number) {
    const when = at - this.#origin;
    if (when < this.#position) return;
    this.#heard++;
    this.#core?.fn.rh_song_hit(when - this.#offset, key);
    this.#mark(when - this.#offset, key);
  }

  /** The judge says that a note was hit, not which: it is the nearest of this key that is still open. */
  #mark(time: number, key: number) {
    const { hits } = this.progress();
    if (hits === this.#hits) return;
    this.#hits = hits;
    const { cues, level } = this.#chart!;
    let nearest = '';
    let away = Infinity;
    cues.forEach((cue, i) => {
      const id = `${i}/${level ? key : ''}`;
      const apart = Math.abs(cue.time - time);
      if (apart >= away || (level > 0 && !cue.keys.includes(key)) || this.#struck.has(id)) return;
      nearest = id;
      away = apart;
    });
    if (nearest) this.#struck.add(nearest);
  }

  tap() {
    if (this.#sounding && this.#chart?.level === 0) this.#strike(this.#access.time(), 60);
  }

  get inputHint() {
    return this.#mic && this.#silent ? 'No input signal' : '';
  }

  get error() {
    if (this.#sounding && this.#context?.state !== 'running') return 'Sound paused. Resume when your device is ready.';
    return this.#error;
  }

  pause() {
    this.#silence();
    this.#closeMic?.();
    this.#closeMic = undefined;
  }

  #silence() {
    this.#position = this.time();
    const sounding = this.#sounding;
    this.#sounding = undefined;
    if (sounding) {
      const { gain, sources } = sounding;
      const { context } = sources[0]!;
      const end = () => { for (const node of [...sources, gain]) node.disconnect(); };
      if (context.state === 'running') {
        const now = context.currentTime;
        gain.gain.cancelScheduledValues(now);
        gain.gain.setTargetAtTime(0, now, 0.001);
        sources.at(-1)!.onended = end;
        for (const source of sources) source.stop(now + 0.006);
      } else {
        end();
        for (const source of sources) source.stop();
      }
    }
  }

  /** Goes on after a bar of count-in, so that a hand gets from the screen to the instrument. */
  async resume() {
    const context = this.#context;
    const turn = this.#generation;
    if (!context || context !== this.#access.context()) throw new Error('Return to settings to reconnect sound.');
    await context.resume();
    this.#ensureOutput(context, turn);
    this.#error = '';
    if (this.#mic) await this.#listen(context, turn);
    this.#ensureOutput(context, turn);
    this.#play(this.#core!.fn.rh_song_resume(this.#part!.beats));
  }

  async #listen(context: AudioContext, turn: number) {
    const devices = navigator.mediaDevices;
    if (!devices?.getUserMedia) throw new Error('Audio input needs a secure browser connection.');
    const device = this.#studio.tuner.state.input;
    const stream = await devices.getUserMedia({ audio: {
      echoCancellation: false, noiseSuppression: false, autoGainControl: false,
      ...(device ? { deviceId: { ideal: device } } : {}),
    } }).catch((error: unknown) => { throw noInput(error); });
    const release = () => stream.getTracks().forEach(track => track.stop());
    if (turn !== this.#generation) { release(); throw cancelled(); }
    this.#silent = false;
    this.#closeMic = release;
    try {
      if (!loaded.has(context)) {
        await context.audioWorklet.addModule(earUrl);
        loaded.add(context);
      }
      this.#ensureOutput(context, turn);
      this.#core?.fn.rh_song_reset_mic();
      const input = context.createMediaStreamSource(stream);
      const ear = new AudioWorkletNode(context, EAR_NAME, {
        processorOptions: { module: this.#access.module, lowest: 27, highest: 1500, timed: true },
      });
      const mute = context.createGain();
      mute.gain.value = 0;
      input.connect(ear).connect(mute).connect(context.destination);
      const lost = () => { this.#error = 'The microphone stopped. Reconnect it or choose another input.'; };
      for (const track of stream.getTracks()) track.onended = lost;
      ear.onprocessorerror = lost;
      ear.port.onmessage = ({ data }: MessageEvent<FromEar>) => {
        if (turn !== this.#generation || !this.#sounding) return;
        if (data instanceof Float64Array) {
          const delay = context.currentTime - this.#access.time();
          const time = data[HEARD_LEN]! - delay - this.#origin;
          if (time < this.#position) return;
          const [, pluck, hz, clarity] = data as unknown as [number, number, number, number];
          if (pluck !== this.#pluck.number) this.#pluck = { number: pluck, at: time - this.#offset, hasPitch: false };
          this.#core?.fn.rh_song_hear(time - this.#offset, pluck, hz, clarity);
          if (hz <= 0) return;
          if (!this.#pluck.hasPitch) this.#onPluck?.(this.#pluck.at);
          this.#pluck.hasPitch = true;
          this.#heard++;
          this.#mark(this.#pluck.at, Math.round(69 + 12 * Math.log2(hz / 440)));
        } else if (data.type === 'crash') lost();
        // A gated interface may deliver exact zeros during the count-in or a rest.
        else if (data.type === 'silent') this.#silent = data.silent;
      };
      this.#closeMic = () => {
        for (const track of stream.getTracks()) track.onended = null;
        ear.onprocessorerror = null;
        ear.port.onmessage = null;
        ear.port.postMessage({ type: 'close' });
        ear.port.close();
        input.disconnect();
        ear.disconnect();
        mute.disconnect();
        release();
      };
    } catch (error) { release(); throw error; }
  }

  stop() {
    ++this.#generation;
    this.#cancelWait?.();
    this.pause();
    this.#leave?.();
    this.#leave = undefined;
    this.#core = this.#context = this.#chart = this.#part = undefined;
    this.#position = this.#elapsed = this.#setsIn = this.#hits = this.#heard = this.#judged = 0;
    this.#struck = new Set();
    this.#pluck = { number: -1, at: 0, hasPitch: false };
    this.#onPluck = undefined;
    this.#error = '';
  }
  cancel() { this.stop(); }
  dispose() {
    this.stop();
    this.#worker?.terminate();
    this.#worker = this.#file = this.#cache = undefined;
  }
}
