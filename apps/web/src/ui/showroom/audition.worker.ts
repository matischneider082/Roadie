/** Plays a few notes of a sound away from the page, with the recordings it needs. One worker for each sound. */
import { installPack, MissingPack, receivePack } from '../../core/packs';
import type { Patch } from '../../core/model';
import { Core, CoreCrash } from '../../core/wasm';
import { recordingsIn } from '../play/shelves';
import { renderAudition } from './audition';

export interface AuditionRequest {
  module: WebAssembly.Module;
  sound: Patch;
  sampleRate: number;
  bpm: number;
}
export type AuditionReply =
  /** How much of its recordings has arrived, 0 to 1. */
  | { share: number }
  /** Left and right. A recording that could not be had is played by a modelled voice, as on a track. */
  | { sides: [Float32Array<ArrayBuffer>, Float32Array<ArrayBuffer>]; isStandIn: boolean }
  | { error: string };

const answer = (reply: AuditionReply, transfer: Transferable[] = []): void => self.postMessage(reply, { transfer });

self.onmessage = async ({ data: { module, sound, sampleRate, bpm } }: MessageEvent<AuditionRequest>) => {
  try {
    const core = new Core(module);
    const recordings = recordingsIn(sound);
    let isStandIn = false;
    for (const [i, id] of recordings.entries()) {
      try {
        await receivePack(core, id, (share) => answer({ share: (i + share) / recordings.length }));
        installPack(core);
      } catch (error) {
        if (error instanceof CoreCrash) throw error;
        if (!(error instanceof MissingPack)) console.warn('Playing a stand-in for a recording:', id, error);
        isStandIn = true;
      }
    }
    const sides = renderAudition(core, sound, sampleRate, bpm);
    answer({ sides, isStandIn }, sides.map(({ buffer }) => buffer));
  } catch (error) {
    answer({ error: String(error) });
  }
};
