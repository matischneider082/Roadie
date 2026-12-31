/** A practice pass owns one backing, one clock and one judge. Never opens a song in Arrange. */
import { EAR_NAME, HEARD_LEN, type FromEar } from './ear';
import earUrl from './ear.worklet.ts?worker&url';
import type { Studio, PracticeAccess } from './studio';
import { Core } from './wasm';
import type { SongRequest, SongResult } from './songPractice.worker';
import type { PracticeChart } from './types/PracticeChart';
import type { PracticeProgress } from './types/PracticeProgress';
import type { PracticeSettings } from './types/PracticeSettings';
import type { PracticeSong } from './types/PracticeSong';

export type { PracticeChart, PracticeProgress, PracticeSettings, PracticeSong };
export type { PracticeCue } from './types/PracticeCue';

const cancelled = () => new DOMException('Song preparation cancelled.', 'AbortError');
const silent: PracticeProgress = { hits: 0, total: 0, streak: 0, best: 0, accuracy: 0, weak: 1, feedback: '' };
const loaded = new WeakSet<AudioContext>();

export class SongPractice {
  readonly #studio: Studio;
  readonly #access: PracticeAccess;
  #worker?: Worker;
  #cancelRequest?: () => void;
  #file?: File;
  #preset?: string;
  #generation = 0;
  #cache?: { key: string; buffer: AudioBuffer; chart: PracticeChart };
  #core?: Core;
  #context?: AudioContext;
  #source?: AudioBufferSourceNode;
  #gain?: GainNode;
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

  /** Open a local song file and match any suggested hit to its tuned variation or base preset. */
  async open(file: File, suggestion?: string): Promise<PracticeSong> {
    this.dispose();
    this.#file = file;
    const song = await this.#load(file);
    const plain = (value: string) => value.toLowerCase().replace(/[^a-z0-9]/g, '');
    const part = suggestion && plain(song.name).includes(plain(suggestion))
      ? this.#studio.catalog.songs.find(s => s.title === suggestion)?.parts[0]
      : undefined;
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
        this.#cancelRequest = undefined;
        worker.onmessage = worker.onerror = null;
      };
      const fail = (error: Error) => {
        finish();
        worker.terminate();
        if (worker === this.#worker) this.#worker = undefined;
        reject(error);
      };
      const timer = setTimeout(() => fail(new Error('Preparation took too long. Try a shorter section.')), 120_000);
      this.#cancelRequest = () => fail(cancelled());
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

  async start(song: PracticeSong, settings: PracticeSettings, mic: boolean, latencyMs: number) {
    this.stop();
    const turn = this.#generation;
    await this.#access.startAudio();
    if (turn !== this.#generation) throw cancelled();
    const context = this.#access.context();
    if (!context || context.state !== 'running') throw new Error('Start sound and try again.');
    this.#context = context;
    this.#mic = mic;
    this.#offset = mic ? Math.max(-200, Math.min(300, latencyMs)) / 1000 : 0;
    // A worker produces a rate-independent backing. Web Audio resamples it for the output device.
    const rate = 24_000;
    const edits = song.estimated ? { bpm: song.bpm, offset: song.offset, notes: song.parts[0]!.notes } : undefined;
    const key = JSON.stringify([song.id, settings, edits]);
    if (key !== this.#cache?.key) {
      this.#cache = undefined;
      if (!this.#worker && this.#file) await this.#load(this.#file);
      if (turn !== this.#generation) throw cancelled();
      const result = await this.#request({ type: 'render', settings, edits, rate });
      if (turn !== this.#generation || !('chart' in result)) throw cancelled();
      const buffer = context.createBuffer(1, result.pcm.length, rate);
      buffer.copyToChannel(result.pcm, 0);
      this.#cache = { key, buffer, chart: result.chart };
    }
    const { chart } = this.#cache;
    const core = this.#core = new Core(this.#access.module);
    core.data(fn => fn.rh_song_judge(core.inputJson(chart)));
    this.#ensureOutput(context, turn);
    if (mic) await this.#listen(context, turn);
    this.#ensureOutput(context, turn);
    this.#leave = this.#access.begin(this.#preset, mic ? null : (at, key) => {
      if (this.#source) this.#hit(at, key);
    }, () => { this.#error = 'The sound output changed. Return to settings and try again.'; });
    this.#play();
    return chart;
  }

  #ensureOutput(context: AudioContext, turn: number) {
    if (turn !== this.#generation) throw cancelled();
    if (context !== this.#access.context() || context.state !== 'running') {
      this.#closeMic?.();
      this.#closeMic = undefined;
      throw new Error('The sound output changed. Return to settings and try again.');
    }
  }

  #play() {
    const context = this.#context!;
    const source = this.#source = context.createBufferSource();
    source.buffer = this.#cache!.buffer;
    const gain = this.#gain = context.createGain();
    source.connect(gain).connect(context.destination);
    const when = context.currentTime + 0.04;
    this.#origin = when - this.#position;
    gain.gain.setValueAtTime(0, when);
    gain.gain.linearRampToValueAtTime(1, when + 0.005);
    source.start(when, this.#position);
  }

  time() {
    if (!this.#source) return this.#position;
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
    return this.#core?.json<PracticeProgress>(fn => fn.rh_song_progress(judging)) ?? silent;
  }

  #hit(at: number, key: number) {
    const when = at - this.#origin;
    if (when >= this.#position) this.#core?.fn.rh_song_hit(when - this.#offset, key);
  }

  tap() {
    if (this.#source && this.#cache?.chart.level === 0) this.#hit(this.#access.time(), 60);
  }

  get inputHint() {
    return this.#mic && this.#silent ? 'No input signal' : '';
  }

  get error() {
    if (this.#source && this.#context?.state !== 'running') return 'Sound paused. Resume when your device is ready.';
    return this.#error;
  }

  pause() {
    this.#position = this.time();
    const source = this.#source;
    const gain = this.#gain;
    this.#source = this.#gain = undefined;
    if (source && gain && source.context.state !== 'running') {
      source.disconnect();
      gain.disconnect();
      source.stop();
    } else if (source && gain) {
      const now = source.context.currentTime;
      gain.gain.cancelScheduledValues(now);
      gain.gain.setTargetAtTime(0, now, 0.001);
      source.onended = () => { source.disconnect(); gain.disconnect(); };
      source.stop(now + 0.006);
    }
    this.#closeMic?.();
    this.#closeMic = undefined;
  }

  async resume() {
    const context = this.#context;
    const turn = this.#generation;
    if (!context || context !== this.#access.context()) throw new Error('Return to settings to reconnect sound.');
    await context.resume();
    this.#ensureOutput(context, turn);
    this.#error = '';
    if (this.#mic) await this.#listen(context, turn);
    this.#ensureOutput(context, turn);
    this.#play();
  }

  async #listen(context: AudioContext, turn: number) {
    const devices = navigator.mediaDevices;
    if (!devices?.getUserMedia) throw new Error('Audio input needs a secure browser connection.');
    const device = this.#studio.tuner.state.input;
    const stream = await devices.getUserMedia({ audio: {
      echoCancellation: false, noiseSuppression: false, autoGainControl: false,
      ...(device ? { deviceId: { ideal: device } } : {}),
    } });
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
        if (turn !== this.#generation || !this.#source) return;
        if (data instanceof Float64Array) {
          const delay = context.currentTime - this.#access.time();
          const time = data[HEARD_LEN]! - delay - this.#origin;
          if (time < this.#position) return;
          this.#core?.fn.rh_song_hear(time - this.#offset, data[1]!, data[2]!, data[3]!);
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
    this.#cancelRequest?.();
    this.pause();
    this.#leave?.();
    this.#leave = undefined;
    this.#core = this.#context = undefined;
    this.#position = this.#elapsed = 0;
    this.#error = '';
  }
  cancel() { this.stop(); }
  dispose() {
    this.stop();
    this.#worker?.terminate();
    this.#worker = this.#file = this.#cache = undefined;
  }
}
