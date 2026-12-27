import { Core } from './wasm';
import type { PracticeSong } from './types/PracticeSong';
import type { PracticeSettings } from './types/PracticeSettings';
import type { PracticeChart } from './types/PracticeChart';

declare module './wasm' {
  interface CoreExports {
    rh_song_open(nameBytes: number, len: number): number;
    rh_song_render(len: number, rate: number): number;
    rh_song_pcm(): number;
    rh_song_frames(): number;
    rh_song_release_pcm(): void;
    rh_song_judge(len: number): number;
    rh_song_hit(time: number, key: number): void;
    rh_song_reset_mic(): void;
    rh_song_hear(time: number, pluck: number, hz: number, clarity: number): void;
    rh_song_progress(time: number): number;
  }
}

export type SongRequest =
  | { type: 'open'; module: WebAssembly.Module; file: File }
  | { type: 'render'; settings: PracticeSettings; rate: number; edits?: Pick<PracticeSong, 'bpm' | 'offset'> & { notes: PracticeSong['parts'][number]['notes'] } };
export type SongResult = { song: PracticeSong } | { chart: PracticeChart; pcm: Float32Array<ArrayBuffer> };

let core: Core | undefined;
if (typeof window !== 'undefined') throw new Error('Song analysis requires a dedicated worker.');
self.onmessage = async (event: MessageEvent<SongRequest>) => {
  // Only browser-delivered messages on this dedicated worker's private port.
  if (event.origin !== '' || event.source !== null || !event.isTrusted || event.ports.length !== 0) return;
  try {
    const request = event.data;
    if (request.type === 'open') {
      const { file, module } = request;
      if (!(file instanceof File) || file.size > 96 * 2 ** 20 || file.name.length > 1024) {
        throw new Error('Choose a song up to 96 MB.');
      }
      const next = new Core(module);
      const name = new TextEncoder().encode(file.name);
      const len = name.length + file.size;
      const bytes = new Uint8Array(await file.arrayBuffer());
      const at = next.fn.rh_alloc(len) >>> 0;
      next.memory.set(name, at);
      next.memory.set(bytes, at + name.length);
      const song = next.json<PracticeSong>(fn => fn.rh_song_open(name.length, len));
      next.fn.rh_free();
      core = next;
      self.postMessage({ song });
    } else if (request.type === 'render' && core) {
      const current = core;
      const chart = current.json<PracticeChart>(fn => fn.rh_song_render(current.inputJson(request), request.rate));
      const pcm = new Float32Array(current.fn.memory.buffer, current.fn.rh_song_pcm() >>> 0, current.fn.rh_song_frames()).slice();
      current.fn.rh_song_release_pcm();
      self.postMessage({ chart, pcm }, { transfer: [pcm.buffer] });
    } else throw new Error('Open a song first.');
  } catch (error) {
    const message = error instanceof Error ? error.message.replace(/^The core refused a call: /, '') : 'Could not open this song.';
    self.postMessage({ error: message.slice(0, 240) });
  }
};
