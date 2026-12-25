/** Renders a song to WAV away from the page, which stays responsive meanwhile. */
import { installPack, MissingPack, receivePack } from './packs';
import { SessionCore } from './session';
import { CoreCrash, type Bytes, type Core } from './wasm';

export interface WavRequest {
  module: WebAssembly.Module;
  projectJson: string;
  sampleRate: number;
}
export type WavReply = { wav: Bytes } | { error: string };

self.onmessage = async ({ data }: MessageEvent<WavRequest>) => {
  let reply: WavReply;
  try {
    reply = { wav: await render(data) };
  } catch (error) {
    reply = { error: String(error) };
  }
  self.postMessage(reply, 'wav' in reply ? { transfer: [reply.wav.buffer] } : {});
};

async function render({ module, projectJson, sampleRate }: WavRequest): Promise<Bytes> {
  const session = new SessionCore(module);
  session.dispatch({ type: 'loadProject', json: projectJson });
  for (const id of session.instrumentsNeeded()) await install(session.core, id);
  return session.exportWav(sampleRate);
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
