/** Fetches and decodes instruments away from the page, and hands them straight to the engine. */
import { deliverPack, MissingPack, receivePack } from './packs';
import { Core } from './wasm';

/** The first message brings the module; each one after that asks for an instrument. */
export type InstrumentRequest = { module: WebAssembly.Module; keep: boolean } | { id: string; engine: MessagePort };

export type InstrumentReport = { id: string } & (
  | { type: 'progress'; stage: 'fetching' | 'handingOver'; share: number }
  | { type: 'ready'; bytes: number }
  | { type: 'missing' }
  | { type: 'failed'; reason: string }
);

/** Reports closer together than this tell nobody anything new. */
const REPORT_EVERY_MS = 100;

let core: Core | null = null;
let keep = true;
/** One at a time: they share the core. */
let work = Promise.resolve();

self.onmessage = ({ data }: MessageEvent<InstrumentRequest>) => {
  if ('module' in data) {
    core = new Core(data.module);
    keep = data.keep;
  } else work = work.then(() => load(data.id, data.engine));
};

async function load(id: string, engine: MessagePort): Promise<void> {
  const report = (message: InstrumentReport) => self.postMessage(message);
  let last = 0;
  const progress = (stage: 'fetching' | 'handingOver') => (share: number) => {
    const now = performance.now();
    if (now - last < REPORT_EVERY_MS && share < 1) return;
    last = now;
    report({ id, type: 'progress', stage, share });
  };
  try {
    if (!core) throw new Error('The worker was not set up.');
    const header = await receivePack(core, id, progress('fetching'), { keep });
    const bytes = decodedBytes(header);
    await deliverPack(core, header, engine, progress('handingOver'));
    report({ id, type: 'ready', bytes });
  } catch (error) {
    if (error instanceof MissingPack) report({ id, type: 'missing' });
    else report({ id, type: 'failed', reason: String(error) });
  }
}

/** Memory the recordings take in the engine. */
function decodedBytes(header: Uint8Array): number {
  const { zones } = JSON.parse(new TextDecoder().decode(header)) as {
    zones: { count: number; channels: number }[];
  };
  return zones.reduce((sum, zone) => sum + zone.count * zone.channels * 2, 0);
}
