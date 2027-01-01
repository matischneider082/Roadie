/** Recorded instruments, from the server to the ear. The pack holds two made-up notes. */
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { gzipSync } from 'node:zlib';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { askAgain, Instruments, type InstrumentWorker } from '../src/core/instruments';
import type { InstrumentReport, InstrumentRequest } from '../src/core/instruments.worker';
import type { Patch } from '../src/core/model';
import { deliverPack, installPack, MissingPack, receivePack } from '../src/core/packs';
import type { ToEngine } from '../src/core/protocol';
import { SessionCore } from '../src/core/session';
import { Core, type Bytes } from '../src/core/wasm';
import { coreModule } from './support/core';

const TINY = new Uint8Array(readFileSync(new URL('../../../crates/rh-dsp/tests/data/tiny.rhpack', import.meta.url)));
const FROM = 'http://localhost/instruments/';
const realFetch = globalThis.fetch;

/** A sound that is nothing but this instrument. */
const soundWith = (instrument: string): Patch => {
  const [patch] = new SessionCore(coreModule).catalog().patches;
  return {
    ...patch!,
    id: 'own',
    layers: [
      {
        voice: { type: 'sampled', instrument, softness: 0, swell: 0, noise: 0.5, size: 0.5 },
        level: 1, transpose: 0, pan: 0,
      },
    ],
    shape: { amp: 'none', ampMod: 'stock', comp: 'optical', echoKind: 'tape', spaceKind: 'studio', gate: 0, preEcho: false, cab: 'matched', mic: 'dynamic57', low: 0, mid: 0, midHz: 900, high: 0, squash: 0, room: 0, width: 0.5 },
    motion: 'none',
    macros: [0.5, 0, 0, 0, 0, 0.5],
  };
};

/** Frames to look at: in a longer stretch, dying away would count as impure. */
const BRIEF = 2432;

/** How much of the sound is a pure tone at 440 Hz, 0..=1. The pack holds sines; no model does. */
function purity(all: Float32Array): number {
  // Past the attack and whatever the engine holds back for its limiter.
  const sound = all.subarray(480);
  let [re, im, power] = [0, 0, 0];
  sound.forEach((x, i) => {
    const angle = (2 * Math.PI * 440 * i) / 48_000;
    re += x * Math.cos(angle);
    im += x * Math.sin(angle);
    power += x * x;
  });
  return (2 * (re * re + im * im)) / (power * sound.length);
}

// ------------------------------------------------------------------ a small server and a cache

interface Site {
  body: Uint8Array | null;
  type: string;
  modified: string;
  online: boolean;
  gets: number;
  /** Hang up after this many bytes. */
  breakAt: number;
  /** The server is there, and cannot answer. */
  inTrouble: boolean;
}

function openSite(): Site {
  const site: Site = {
    body: TINY, type: 'application/octet-stream', modified: 'Mon', online: true, gets: 0, breakAt: Infinity, inTrouble: false,
  };
  const kept = new Map<string, Response>();
  vi.stubGlobal('fetch', async (_url: string, { method = 'GET' }: RequestInit = {}) => {
    if (!site.online) throw new TypeError('offline');
    if (method === 'GET') site.gets++;
    if (site.inTrouble) return new Response(null, { status: 503 });
    if (!site.body) return new Response('no', { status: 404 });
    const headers = {
      'content-type': site.type, 'content-length': String(site.body.length), 'last-modified': site.modified,
    };
    const body = site.body.slice(0, site.breakAt);
    return new Response(method === 'HEAD' ? null : body, { headers });
  });
  vi.stubGlobal('caches', {
    open: async () => ({
      match: async (key: string) => kept.get(key)?.clone(),
      put: async (key: string, response: Response) => {
        kept.set(key, new Response(await response.arrayBuffer(), { headers: response.headers }));
      },
      delete: async (key: string) => kept.delete(key),
    }),
  });
  return site;
}

afterEach(() => vi.unstubAllGlobals());

describe('fetching a pack', () => {
  let site: Site;
  const get = () => receivePack(new Core(coreModule), 'tiny', undefined, { from: FROM });
  beforeEach(() => void (site = openSite()));

  test('happens once, until there is a newer one', async () => {
    const shares: number[] = [];
    const core = new Core(coreModule);
    const header = await receivePack(core, 'tiny', (share) => shares.push(share), { from: FROM });
    expect(JSON.parse(new TextDecoder().decode(header)).info.name).toBe('Tiny');
    expect(shares.at(-1)).toBe(1);
    await get();
    expect(site.gets).toBe(1);
    site.online = false;
    await get();
    site.online = true;
    site.modified = 'Tue';
    await get();
    expect(site.gets).toBe(2);
  });

  test('leaves nothing behind for a guest, whose address never comes back', async () => {
    const put = vi.fn();
    vi.stubGlobal('caches', { open: put });
    await receivePack(new Core(coreModule), 'tiny', undefined, { from: FROM, keep: false });
    await receivePack(new Core(coreModule), 'tiny', undefined, { from: FROM, keep: false });
    expect(put).not.toHaveBeenCalled();
    expect(site.gets).toBe(2);
  });

  test('tells a missing pack from trouble', async () => {
    site.body = null;
    await expect(get()).rejects.toThrow(MissingPack);
    site.body = TINY;
    site.type = 'text/html; charset=utf-8';
    await expect(get()).rejects.toThrow(MissingPack);
    site.type = 'application/octet-stream';
    site.online = false;
    await expect(get()).rejects.toThrow(/connection/);
    site.online = true;
    site.inTrouble = true;
    await expect(get()).rejects.toThrow(/did not answer/);
    site.inTrouble = false;
    site.breakAt = 5000;
    await expect(get()).rejects.toThrow(/broke off/);
    await expect(receivePack(new Core(coreModule), '../secret', undefined, { from: FROM })).rejects.toThrow(MissingPack);
  });

  test('reports a damaged pack in words', async () => {
    site.body = TINY.slice(0, TINY.length - 100);
    await expect(get()).rejects.toThrow(/cut short/);
    site.body = new Uint8Array(3000);
    await expect(get()).rejects.toThrow(/not an instrument pack/);
  });

  // A real server and a real fetch, because the two lengths are the browser's doing.
  test.each([
    ['less', 9],
    ['more', 0],
  ] as const)('takes a file that was compressed on the way, where %s travels than arrives', async (_, level) => {
    const sent = gzipSync(TINY, { level });
    let gets = 0;
    const server = createServer(({ method }, response) => {
      if (method === 'GET') gets++;
      const headers = { 'content-type': site.type, 'content-encoding': 'gzip', 'content-length': sent.length };
      response.writeHead(200, headers).end(method === 'HEAD' ? undefined : sent);
    });
    await new Promise<void>((isOpen) => server.listen(0, '127.0.0.1', isOpen));
    vi.stubGlobal('fetch', realFetch);
    const from = `http://127.0.0.1:${(server.address() as AddressInfo).port}/instruments/`;
    const shares: number[] = [];
    const nameOf = async () => {
      const header = await receivePack(new Core(coreModule), 'tiny', (share) => shares.push(share), { from });
      return JSON.parse(new TextDecoder().decode(header)).info.name;
    };
    try {
      expect(await nameOf()).toBe('Tiny');
      expect(await nameOf(), 'the kept one, which was compressed too').toBe('Tiny');
      expect(gets).toBe(1);
      expect(Math.max(...shares)).toBeLessThanOrEqual(1);
      expect(shares.at(-1)).toBe(1);
    } finally {
      server.closeAllConnections();
      server.close();
    }
  });

  test('is all an export needs', async () => {
    const session = new SessionCore(coreModule);
    const { id } = session.view.project.tracks[0]!;
    session.dispatch({ type: 'setSound', track: id, patch: soundWith('tiny') });
    session.dispatch({ type: 'addRegion', track: id, start: 0, len: 3840 });
    const region = session.view.project.tracks[0]!.regions[0]!.id;
    session.dispatch({ type: 'addNote', region, note: { start: 0, len: 1920, key: 69, vel: 100, string: 0 } });
    const left = () => {
      // 24-bit stereo after a header of 44 bytes.
      const wav = new DataView(session.exportWav(48_000).buffer);
      return Float32Array.from({ length: BRIEF }, (_, i) => wav.getInt16(44 + 6 * i + 1, true));
    };
    expect(purity(left())).toBeLessThan(0.97);
    expect(session.instrumentsNeeded()).toEqual(['tiny']);
    await receivePack(session.core, 'tiny', undefined, { from: FROM });
    installPack(session.core);
    expect(purity(left())).toBeGreaterThan(0.98);
  });
});

// ------------------------------------------------------------------ handing it to the engine

/** The real worklet processor, run by hand. */
async function startWorklet() {
  const posted: unknown[] = [];
  const port = {
    onmessage: null as ((event: { data: ToEngine }) => void) | null,
    postMessage: (message: unknown) => void posted.push(message),
  };
  let Processor: (new (options: unknown) => { process(i: unknown, o: Float32Array[][]): boolean }) | undefined;
  vi.stubGlobal('sampleRate', 48_000);
  vi.stubGlobal('AudioWorkletProcessor', class { port = port; });
  vi.stubGlobal('registerProcessor', (_: string, it: typeof Processor) => (Processor = it));
  vi.resetModules();
  await import('../src/core/engine.worklet');
  const processor = new Processor!({ processorOptions: { module: coreModule } });
  return {
    posted,
    send: (data: ToEngine) => port.onmessage!({ data }),
    /** Left side of the next blocks. */
    render(blocks: number): Float32Array {
      const sound = new Float32Array(blocks * 128);
      for (let i = 0; i < blocks; i++) {
        const [left, right] = [new Float32Array(128), new Float32Array(128)];
        if (!processor.process([], [[left, right]])) throw new Error('the engine stopped');
        sound.set(left, i * 128);
      }
      return sound;
    },
  };
}

describe('handing an instrument to the engine', () => {
  const open = (core: Core): Bytes => {
    const at = (core.fn as unknown as { rh_pack_room(len: number): number }).rh_pack_room(TINY.length);
    core.memory.set(TINY, at);
    return core.data((fn) => (fn as unknown as { rh_pack_open(): number }).rh_pack_open());
  };

  test('makes the sound that uses it the real thing', async () => {
    const engine = await startWorklet();
    const session = new SessionCore(coreModule);
    const commands = (json: Bytes | null) => json && engine.send({ type: 'commands', json });
    commands(session.fullSync());
    commands(session.dispatch({ type: 'setSound', track: session.view.armed!, patch: soundWith('tiny') }));
    const play = () => {
      engine.send({ type: 'touchOn', id: 1, key: 69, vel: 100, string: 0 });
      const sound = engine.render(BRIEF / 128);
      engine.send({ type: 'touchOff', id: 1 });
      engine.render(400);
      return sound;
    };
    expect(purity(play()), 'the modelled voice').toBeLessThan(0.97);

    const worker = new Core(coreModule);
    const { port1, port2 } = new MessageChannel();
    engine.send({ type: 'instrument', port: port2 as unknown as MessagePort });
    // It keeps playing while the pieces come in.
    const blocks = setInterval(() => engine.render(1), 1);
    await deliverPack(worker, open(worker), port1 as unknown as MessagePort);
    clearInterval(blocks);
    commands(session.refreshInstrument('tiny'));
    expect(purity(play()), 'the recording').toBeGreaterThan(0.98);
    expect(engine.posted.filter((m) => (m as { type: string }).type === 'crash')).toEqual([]);
    port2.close();
  });

  test('something that is no instrument is refused, and the engine plays on', async () => {
    const engine = await startWorklet();
    const { port1, port2 } = new MessageChannel();
    engine.send({ type: 'instrument', port: port2 as unknown as MessagePort });
    const worker = new Core(coreModule);
    open(worker);
    const nonsense = new TextEncoder().encode('{"zones":7}');
    await expect(deliverPack(worker, nonsense, port1 as unknown as MessagePort)).rejects.toThrow();
    engine.send({ type: 'touchOn', id: 1, key: 69, vel: 100, string: 0 });
    engine.render(100);
    port1.close();
  });

});

// ------------------------------------------------------------------ keeping the books

class FakeWorker implements InstrumentWorker {
  static all: FakeWorker[] = [];
  onmessage: InstrumentWorker['onmessage'] = null;
  onerror: InstrumentWorker['onerror'] = null;
  asked: string[] = [];
  alive = true;
  constructor() {
    FakeWorker.all.push(this);
  }
  postMessage(message: unknown): void {
    const request = message as InstrumentRequest;
    if ('id' in request) {
      this.asked.push(request.id);
      request.engine.close();
    }
  }
  terminate(): void {
    this.alive = false;
  }
  say(report: InstrumentReport): void {
    this.onmessage!.call(this as unknown as Worker, { data: report } as MessageEvent);
  }
  ready(id: string, bytes = 100): void {
    this.say({ id, type: 'ready', bytes });
  }
}

describe('the list of instruments', () => {
  const start = (keepBytes?: number) => {
    FakeWorker.all = [];
    const sent: string[] = [];
    const ready: string[] = [];
    const list = new Instruments(
      coreModule, { ready: (id) => ready.push(id), change: () => {} }, () => new FakeWorker(), keepBytes,
    );
    const engine = (message: ToEngine) => {
      if (typeof message === 'number') return;
      if (message.type === 'instrument') message.port.close();
      sent.push(message.type === 'forgetInstrument' ? `forget ${new TextDecoder().decode(message.id)}` : message.type);
    };
    return { list, sent, ready, connect: () => list.engineStarted(engine) };
  };
  const last = () => FakeWorker.all.at(-1)!;
  const state = (list: Instruments, id: string) => list.states.get(id)?.state;

  test('waits for an engine, then takes one after the other, most urgent first', () => {
    const { list, ready, connect } = start();
    list.need(['b', 'a']);
    expect(FakeWorker.all).toEqual([]);
    connect();
    expect(last().asked).toEqual(['b']);
    last().say({ id: 'b', type: 'progress', stage: 'fetching', share: 0.5 });
    expect(list.states.get('b')).toEqual({ state: 'loading', share: 0.35 });
    // Something more urgent comes up.
    list.need(['c', 'b', 'a']);
    last().ready('b');
    expect(last().asked).toEqual(['b', 'c']);
    last().say({ id: 'c', type: 'missing' });
    last().ready('a');
    expect(ready).toEqual(['b', 'a']);
    expect([state(list, 'a'), state(list, 'b'), state(list, 'c')]).toEqual(['ready', 'ready', 'missing']);
    expect(last().asked).toEqual(['b', 'c', 'a']);
    list.dispose();
    expect(last().alive).toBe(false);
  });

  test('gives a new engine everything again', () => {
    const { list, ready, connect } = start();
    list.need(['a', 'b']);
    connect();
    last().ready('a');
    list.engineGone();
    expect(list.states.size).toBe(0);
    connect();
    expect(FakeWorker.all.length).toBe(2);
    last().ready('a');
    last().ready('b');
    expect(ready).toEqual(['a', 'a', 'b']);
    list.dispose();
  });

  test('does not try again what the engine had no room for', () => {
    const { list, connect } = start();
    list.need(['huge', 'small']);
    connect();
    last().say({ id: 'huge', type: 'progress', stage: 'handingOver', share: 0.9 });
    list.engineCrashed();
    list.engineGone();
    connect();
    expect(last().asked).toEqual(['small']);
    expect(state(list, 'huge')).toBe('failed');
    list.dispose();
  });

  test('forgets what is not needed once there is too much', () => {
    const { list, sent, connect } = start(250);
    connect();
    for (const id of ['a', 'b']) {
      list.need([id]);
      last().ready(id);
    }
    list.need(['a']);
    list.need(['c']);
    last().ready('c');
    // `a` was used again after `b`.
    expect(sent.filter((s) => s.startsWith('forget'))).toEqual(['forget b']);
    expect([state(list, 'a'), state(list, 'b'), state(list, 'c')]).toEqual(['ready', undefined, 'ready']);
    list.need(['a', 'b', 'c']);
    last().ready('b');
    expect(state(list, 'a')).toBe('ready');
    list.dispose();
  });

  test('a worker that stops is replaced', () => {
    const { list, connect } = start();
    list.need(['a', 'b']);
    connect();
    last().onerror!.call(last() as unknown as Worker, { message: 'out of memory' } as ErrorEvent);
    expect(list.states.get('a')).toEqual({ state: 'failed', reason: 'out of memory' });
    expect(FakeWorker.all.length).toBe(2);
    expect(last().asked).toEqual(['b']);
    list.dispose();
  });

  describe('a recording that did not come', () => {
    beforeEach(() => {
      vi.useFakeTimers();
      vi.stubGlobal('window', new EventTarget());
      vi.spyOn(console, 'error').mockImplementation(() => {});
    });
    afterEach(() => {
      vi.useRealTimers();
      vi.unstubAllGlobals();
      vi.restoreAllMocks();
    });
    const brokeOff = (id: string) => last().say({ id, type: 'failed', reason: 'The connection broke off.' });
    const backOnline = () => window.dispatchEvent(new Event('online'));

    test('is asked for again when the player says so', () => {
      const { list, ready, connect } = start();
      list.need(['a', 'b', 'c']);
      connect();
      last().say({ id: 'a', type: 'missing' });
      brokeOff('b');
      last().ready('c');
      askAgain(['a', 'b', 'c']);
      expect(last().asked).toEqual(['a', 'b', 'c', 'a']);
      expect([state(list, 'a'), state(list, 'b'), state(list, 'c')]).toEqual(['loading', undefined, 'ready']);
      last().ready('a');
      last().ready('b');
      expect(ready).toEqual(['c', 'a', 'b']);
      list.dispose();
    });

    test('is asked for again once the connection is back, unless there is none of it', () => {
      const { list, connect } = start();
      list.need(['gone', 'a', 'b']);
      connect();
      last().say({ id: 'gone', type: 'missing' });
      brokeOff('a');
      last().ready('b');
      backOnline();
      expect(last().asked).toEqual(['gone', 'a', 'b', 'a']);
      last().ready('a');
      backOnline();
      expect(last().asked).toEqual(['gone', 'a', 'b', 'a']);
      expect(state(list, 'gone')).toBe('missing');
      list.dispose();
    });

    test('is asked for again when another sound is chosen, but not at every step', () => {
      const { list, connect } = start();
      connect();
      // The first is on, and `a` belongs to the one after it.
      list.need(['first', 'a']);
      last().ready('first');
      brokeOff('a');
      list.need(['a', 'first', 'third']);
      last().ready('third');
      list.need(['first', 'a']);
      expect(last().asked.filter((id) => id === 'a')).toEqual(['a']);
      vi.advanceTimersByTime(20_000);
      // A sound that stays on does not start over by itself.
      list.need(['first', 'a']);
      expect(state(list, 'a')).toBe('failed');
      list.need(['a', 'first', 'third']);
      expect(state(list, 'a')).toBe('loading');
      list.dispose();
    });

    test('is let be when the browser has no room for it', () => {
      const { list, connect } = start();
      list.need(['huge']);
      connect();
      last().say({ id: 'huge', type: 'progress', stage: 'handingOver', share: 0.9 });
      list.engineCrashed();
      list.engineGone();
      connect();
      vi.advanceTimersByTime(60_000);
      askAgain(['huge']);
      backOnline();
      list.need([]);
      list.need(['huge']);
      expect(state(list, 'huge')).toBe('failed');
      expect(FakeWorker.all.flatMap(({ asked }) => asked)).toEqual(['huge']);
      list.dispose();
    });

    test('is no matter for a list that is done with', () => {
      const { list, connect } = start();
      list.need(['a']);
      connect();
      brokeOff('a');
      list.dispose();
      askAgain(['a']);
      backOnline();
      expect(FakeWorker.all.flatMap(({ asked }) => asked)).toEqual(['a']);
      expect(state(list, 'a')).toBe('failed');
    });
  });
});
