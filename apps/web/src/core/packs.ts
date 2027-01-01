/**
 * Instrument packs in the browser: fetched once and kept, decoded in a worker, handed to the engine
 * in pieces small enough to be copied between two blocks of sound. For workers only.
 *
 *     network or Cache Storage --receivePack--> a Core in the worker --deliverPack--> the engine
 *                                                                    --installPack--> the same Core
 *
 * The core's side of this is `crates/rh-wasm/src/samples.rs`.
 */
import type { InstrumentAnswer, InstrumentPiece } from './protocol';
import { decode, type Bytes, type Core, type CoreExports } from './wasm';

/** What the core offers for instruments, in workers. */
interface PackExports {
  rh_pack_room(len: number): number;
  rh_pack_open(): number;
  rh_pack_recordings(): number;
  rh_pack_decode(index: number): number;
  rh_pack_samples(): number;
  rh_pack_samples_len(): number;
  rh_pack_install(): number;
  rh_pack_close(): void;
}
const packs = (fn: CoreExports): PackExports => fn as unknown as PackExports;

/** The service worker tidies up caches that start with `roadie-`; this one is not its business. */
const CACHE = 'rh-instruments';
/**
 * Copying one piece takes the engine around a tenth of a millisecond, a small part of the 2.7 ms
 * between two blocks, even when two arrive at once.
 */
const PIECE_BYTES = 128 * 1024;

/** The built app has its workers in `assets/`; while developing they are wherever their source is. */
const folder = (): string =>
  new URL(import.meta.env.PROD ? '../instruments/' : '/instruments/', self.location.href).href;

/** Thrown for an instrument that is not installed, which is nothing to worry about. */
export class MissingPack extends Error {
  override name = 'MissingPack';
}

type Progress = (share: number) => void;
const ignore: Progress = () => {};

// ------------------------------------------------------------------------------------ receiving

export interface PackSource {
  /** The folder with the packs. */
  from?: string;
  /** Keep it in this browser for next time. */
  keep?: boolean;
}

/** Bring a pack into the core's memory and open it. Returns its header. */
export async function receivePack(
  core: Core,
  id: string,
  progress: Progress = ignore,
  { from = folder(), keep = true }: PackSource = {},
): Promise<Bytes> {
  // Ids come out of songs, which come from anywhere.
  if (!/^[a-z0-9-]{1,64}$/.test(id)) throw new MissingPack(id);
  const url = `${from}${id}.rhpack`;
  const { response, kept } = keep ? await find(url, id) : { response: await fetchPack(url, id, 'no-cache') };
  await read(core, response, progress);
  const header = core.data((fn) => packs(fn).rh_pack_open());
  await kept;
  return header;
}

interface Found {
  response: Response;
  /** Resolves once a new pack has been stored, or could not be. */
  kept?: Promise<void>;
}

/** The kept pack if it is still the current one, or if there is no connection; else a fresh one. */
async function find(url: string, id: string): Promise<Found> {
  const cache = await openCache();
  // Not the pack's own address, or the service worker would find it there and never ask again.
  const key = `${url}?kept`;
  const kept = await cache?.match(key);
  const now = await fetch(url, { method: 'HEAD', cache: 'no-store' }).catch(() => null);
  if (kept && (!now || now.status >= 500 || sameFile(kept, now))) return { response: kept };
  if (!now) throw new Error('There is no connection.');
  if (now.status >= 500) throw new Error('The server did not answer.');
  if (!isPack(now)) {
    await cache?.delete(key);
    throw new MissingPack(id);
  }
  const response = await fetchPack(url, id, 'no-store');
  // A browser that is out of space does without; the pack is fetched again next time.
  const storing = cache?.put(key, response.clone()).catch(() => {});
  return { response, kept: storing };
}

async function fetchPack(url: string, id: string, cache: RequestCache): Promise<Response> {
  const response = await fetch(url, { cache });
  if (!isPack(response)) throw new MissingPack(id);
  return response;
}

/** Without a secure page, or in some private windows, there is no storage. */
const openCache = (): Promise<Cache | undefined> =>
  typeof caches === 'undefined' ? Promise.resolve(undefined) : caches.open(CACHE).catch(() => undefined);

/** Servers that answer everything with their start page have no pack either. */
const isPack = (response: Response): boolean =>
  response.ok && !response.headers.get('content-type')?.includes('text/html');

function sameFile(a: Response, b: Response): boolean {
  const names = ['content-length', 'last-modified', 'etag'];
  return b.ok && names.every((name) => a.headers.get(name) === b.headers.get(name));
}

/**
 * A server may compress a file for the way, as GitHub Pages does with every one. The browser unpacks it again, and the
 * length that was announced is the one that travelled: near enough to say how far it is, and nothing to hold it to.
 */
const isCompressed = (response: Response): boolean => !/^(identity)?$/i.test(response.headers.get('content-encoding') ?? '');

/** The same response, which tells how much of what was announced has come. */
function counted(response: Response, size: number, progress: Progress): Response {
  if (!size || !response.body) return response;
  let done = 0;
  const counter = new TransformStream<Bytes, Bytes>({
    transform(piece, onwards) {
      done += piece.length;
      progress(Math.min(done / size, 1));
      onwards.enqueue(piece);
    },
    flush: () => progress(1),
  });
  return new Response(response.body.pipeThrough(counter));
}

/** Write a response straight into the core's memory, if its length is known. */
async function read(core: Core, response: Response, progress: Progress): Promise<void> {
  const size = Number(response.headers.get('content-length')) || 0;
  if (!size || !response.body || isCompressed(response)) {
    const all = new Uint8Array(await counted(response, size, progress).arrayBuffer());
    const at = core.call((fn) => packs(fn).rh_pack_room(all.length)) >>> 0;
    core.memory.set(all, at);
    return;
  }
  const at = core.call((fn) => packs(fn).rh_pack_room(size)) >>> 0;
  const reader = response.body.getReader();
  let done = 0;
  for (;;) {
    const { value } = await reader.read();
    if (!value) break;
    if (done + value.length > size) throw new Error('More arrived than was announced.');
    core.memory.set(value, at + done);
    done += value.length;
    progress(done / size);
  }
  if (done < size) throw new Error('The connection broke off.');
}

// ------------------------------------------------------------------------------------ handing on

/** Make the opened pack's instrument available in this same core. */
export function installPack(core: Core): void {
  core.data((fn) => packs(fn).rh_pack_install());
}

/** Decode the opened pack and hand it to the engine. Resolves once the engine can play it. */
export async function deliverPack(core: Core, header: Bytes, port: MessagePort, progress: Progress = ignore): Promise<void> {
  const engine = new Taker(port);
  engine.give(header);
  const count = core.call((fn) => packs(fn).rh_pack_recordings());
  for (let i = 0; i < count; i++) {
    core.data((fn) => packs(fn).rh_pack_decode(i));
    const at = core.call((fn) => packs(fn).rh_pack_samples()) >>> 0;
    const end = at + core.call((fn) => packs(fn).rh_pack_samples_len());
    for (let from = at; from < end; from += PIECE_BYTES) {
      await engine.ready();
      engine.give(core.memory.slice(from, Math.min(end, from + PIECE_BYTES)));
    }
    progress((i + 1) / count);
  }
  core.call((fn) => packs(fn).rh_pack_close());
  engine.give(null);
  await engine.installed;
  port.close();
}

/** The engine, which takes what it is given one piece at a time and says when it wants more. */
class Taker {
  readonly installed: Promise<void>;
  #port: MessagePort;
  /** Pieces the engine has not taken yet. One waits at the door, so that it never has to wait. */
  #underWay = 0;
  #wake: (() => void) | null = null;
  #refused: Error | null = null;

  constructor(port: MessagePort) {
    this.#port = port;
    this.installed = new Promise((resolve, reject) => {
      port.onmessage = ({ data }: MessageEvent<InstrumentAnswer>) => {
        if (data === 'next') this.#underWay--;
        else if (data === 'installed') resolve();
        else {
          this.#refused = new Error(decode(data.refused));
          reject(this.#refused);
        }
        this.#wake?.();
      };
    });
    // Whoever delivers finds out through `ready` or by waiting for this.
    this.installed.catch(() => {});
  }

  give(piece: InstrumentPiece): void {
    this.#underWay++;
    this.#port.postMessage(piece, piece ? [piece.buffer] : []);
  }

  async ready(): Promise<void> {
    while (this.#underWay >= 2 && !this.#refused) await new Promise<void>((wake) => (this.#wake = wake));
    if (this.#refused) throw this.#refused;
  }
}
