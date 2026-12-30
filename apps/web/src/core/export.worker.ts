/** Renders a song to WAV away from the page, which stays responsive meanwhile. */
import { installPack, MissingPack, receivePack } from './packs';
import { SessionCore } from './session';
import { makeTracks, type TrackNews } from './tracks';
import { CoreCrash, type Bytes, type Core } from './wasm';

export interface ExportRequest {
  module: WebAssembly.Module;
  projectJson: string;
  sampleRate: number;
  /** One file for all of it, answered with one `WavReply`; or one for each track, answered with `TrackReply`s. */
  what: 'mix' | 'tracks';
}
export type WavReply = { wav: Bytes } | { error: string };
export type TrackReply = TrackNews | { error: string };

self.onmessage = async ({ data }: MessageEvent<ExportRequest>) => {
  try {
    const session = await open(data);
    if (data.what === 'mix') {
      const wav = session.exportWav(data.sampleRate);
      reply({ wav }, wav);
      return;
    }
    for (const news of makeTracks(session, data.sampleRate)) reply(news, 'file' in news ? news.file.wav : null);
  } catch (error) {
    reply({ error: String(error) }, null);
  }
};

/** Hands the bytes over instead of copying them. */
function reply(message: WavReply | TrackReply, bytes: Bytes | null): void {
  self.postMessage(message, bytes ? { transfer: [bytes.buffer] } : {});
}

async function open({ module, projectJson }: ExportRequest): Promise<SessionCore> {
  const session = new SessionCore(module);
  session.dispatch({ type: 'loadProject', json: projectJson });
  for (const id of session.instrumentsNeeded()) await install(session.core, id);
  return session;
}

/** What cannot be had plays as it did on the page: with a modelled voice. */
async function install(core: Core, id: string): Promise<void> {
  try {
    await receivePack(core, id);
    installPack(core);
  } catch (error) {
    if (error instanceof CoreCrash) throw error;
    if (!(error instanceof MissingPack)) console.warn(`Exporting without instrument ${id}`, error);
  }
}
