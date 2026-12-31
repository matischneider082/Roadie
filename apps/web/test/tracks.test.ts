/** One audio file for each track: the archive, the worker's side, and what the page makes of it. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { ExportRequest } from '../src/core/export.worker';
import { SessionCore } from '../src/core/session';
import { Studio } from '../src/core/studio';
import { gatherTracks, makeTracks, type TrackNews, type TrackNow, type TracksZip } from '../src/core/tracks';
import { crc32, LARGEST_ZIP, zip, zipSize } from '../src/core/zip';
import { fakeBrowser, settle, type FakeDocument } from './support/browser';
import { coreModule } from './support/core';

const RATE = 8_000;
const RealBlob = Blob;

/** Reads an archive from its end, as other programs do, and checks everything that is said twice. */
async function unzip(archive: Blob): Promise<Map<string, Uint8Array>> {
  const bytes = new Uint8Array(await archive.arrayBuffer());
  const view = new DataView(bytes.buffer);
  const text = (at: number, length: number) => new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(at, at + length));
  const end = bytes.length - 22;
  expect(view.getUint32(end, true)).toBe(0x06054b50);
  const files = new Map<string, Uint8Array>();
  let at = view.getUint32(end + 16, true);
  expect(at + view.getUint32(end + 12, true)).toBe(end);
  for (let i = 0; i < view.getUint16(end + 10, true); i++) {
    expect(view.getUint32(at, true)).toBe(0x02014b50);
    const [crc, size, length] = [view.getUint32(at + 16, true), view.getUint32(at + 24, true), view.getUint16(at + 28, true)];
    const name = text(at + 46, length);
    const local = view.getUint32(at + 42, true);
    expect(view.getUint32(local, true)).toBe(0x04034b50);
    // Version, flags, packing, time, checksum, sizes and length of the name are the same in both places.
    expect([...bytes.subarray(local + 4, local + 28)]).toEqual([...bytes.subarray(at + 6, at + 30)]);
    expect(view.getUint16(at + 8, true)).toBe(0x0800);
    expect(view.getUint16(at + 10, true)).toBe(0);
    expect(view.getUint32(at + 20, true)).toBe(size);
    expect(text(local + 30, length)).toBe(name);
    const data = bytes.slice(local + 30 + length, local + 30 + length + size);
    expect(crc32(data)).toBe(crc);
    files.set(name, data);
    at += 46 + length;
  }
  expect(at).toBe(end);
  return files;
}

describe('a ZIP archive', () => {
  test('has the usual checksum', () => {
    expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926);
    expect(crc32(new Uint8Array(0))).toBe(0);
  });

  test('reads back byte for byte, whatever the names', async () => {
    const files = ['01 Drums.wav', '02 Übung – 練習.wav', '03 🎸.wav', '04 Empty.wav'].map((name, i) => {
      const data = Uint8Array.from({ length: i === 3 ? 0 : 1000 + i }, (_, k) => (k * 7 + i) & 255);
      return { name, bytes: data, data: new Blob([data]), crc: crc32(data) };
    });
    const read = await unzip(zip(files));
    expect([...read.keys()]).toEqual(files.map((file) => file.name));
    for (const { name, bytes } of files) expect(read.get(name)).toEqual(bytes);
  });

  test('is as large as was foretold', () => {
    const names = ['01 Drums.wav', '02 Übung.wav'];
    const data = new Uint8Array(500);
    const files = names.map((name) => ({ name, data: new Blob([data]), crc: crc32(data) }));
    expect(zip(files).size).toBe(zipSize(names, 500));
    expect(zip([]).size).toBe(zipSize([], 500));
  });
});

/** Four tracks of a quarter note each. */
function shortSong(): SessionCore {
  const session = new SessionCore(coreModule);
  session.dispatch({ type: 'newProject', template: 'slowSoul' });
  for (const { regions } of session.view.project.tracks) {
    for (const { id } of regions) session.dispatch({ type: 'resizeRegion', region: id, len: 960 });
  }
  return session;
}
const withNotes = (session: SessionCore) => session.view.project.tracks.filter((track) => track.regions.length > 0);

async function gather(all: Iterable<TrackNews>): Promise<{ told: TrackNow[]; made: TracksZip }> {
  const told: TrackNow[] = [];
  const take = gatherTracks((now) => told.push(now));
  let made: TracksZip | null = null;
  for (const news of all) made = await take(news);
  if (!made) throw new Error('nothing came of it');
  return { told, made };
}

describe('making the tracks', () => {
  test('gives one file for each track that can be heard, all equally long', async () => {
    const session = shortSong();
    const { told, made } = await gather(makeTracks(session, RATE));
    const count = withNotes(session).length;
    expect(told.map((now) => now.number)).toEqual(Array.from({ length: count }, (_, i) => i + 1));
    expect(told[1]!.words).toMatch(new RegExp(`^Track 2 of ${count}: \\w`));
    expect(made.name).toBe('Slow soul tracks.zip');
    expect(made.summary).toContain(`Made ${count} audio files.`);

    const files = await unzip(made.zip);
    expect([...files.keys()]).toEqual(told.map((now) => now.file));
    expect(new Set([...files.values()].map((wav) => wav.length)).size).toBe(1);
    for (const wav of files.values()) {
      expect(String.fromCharCode(...wav.subarray(0, 4))).toBe('RIFF');
      const view = new DataView(wav.buffer);
      expect([view.getUint32(24, true), view.getUint16(34, true)]).toEqual([RATE, 24]);
      expect(wav.subarray(44).some((byte) => byte !== 0)).toBe(true);
    }
  });

  test('begins again when one is too loud, and only the second making counts', async () => {
    const session = shortSong();
    session.dispatch({ type: 'setMaster', volume: 1 });
    for (const { id, mix, patch } of session.view.project.tracks) {
      session.dispatch({ type: 'setSound', track: id, patch: { ...patch, gainDb: 24 } });
      session.dispatch({ type: 'setMix', track: id, mix: { ...mix, volume: 1 } });
    }
    const { told, made } = await gather(makeTracks(session, RATE));
    const count = withNotes(session).length;
    expect(told).toHaveLength(2 * count);
    expect(told[0]!.note).toBeNull();
    expect(told[count]).toMatchObject({ number: 1, note: expect.stringContaining('too loud') });
    expect((await unzip(made.zip)).size).toBe(count);
    expect(made.summary).toContain('turned down');
  });

  test('refuses more than a ZIP can hold before anything is rendered', () => {
    const makeTrack = vi.fn();
    const session = (fileBytes: number) =>
      ({
        trackFiles: () => ({ folder: 'Long tracks', names: ['01 A.wav', '02 B.wav'], fileBytes }),
        trackNow: () => ({ number: 1, of: 2, words: '', note: null, file: '01 A.wav' }),
        makeTrack,
      }) as unknown as SessionCore;
    const most = Math.floor((LARGEST_ZIP - zipSize(['01 A.wav', '02 B.wav'], 0)) / 2);
    const [refused, ...rest] = makeTracks(session(most + 1), RATE);
    expect(refused).toEqual({ refused: expect.stringMatching(/more than 4 GB.*Mute some of them.*desktop app\.$/) });
    expect(rest).toEqual([]);
    expect(makeTrack).not.toHaveBeenCalled();
    expect(makeTracks(session(most), RATE).next().value).toHaveProperty('now');
  });

  test('says why there is nothing to make', () => {
    const session = shortSong();
    session.dispatch({ type: 'setMaster', volume: 0 });
    expect([...makeTracks(session, RATE)]).toEqual([{ refused: expect.stringContaining('Check Mute, Solo and the faders') }]);
    session.dispatch({ type: 'newProject', template: 'empty' });
    expect([...makeTracks(session, RATE)]).toEqual([{ refused: 'There is nothing in this song to export yet.' }]);
  });
});

/** Lets the browser keep no more than `room` bytes. As in Chromium, only reading shows that something is lost. */
function littleRoom(room: number): void {
  const Real = Blob;
  const lost = new WeakSet<Blob>();
  let used = 0;
  vi.stubGlobal(
    'Blob',
    class extends Real {
      constructor(parts: BlobPart[] = [], options?: BlobPropertyBag) {
        super(parts, options);
        // Blobs in a blob are not kept twice.
        for (const part of parts) if (!(part instanceof Real)) used += (part as Uint8Array).byteLength;
        if (used > room || parts.some((part) => part instanceof Real && lost.has(part))) lost.add(this);
      }
      override slice(from?: number, to?: number): Blob {
        const part = super.slice(from, to);
        if (lost.has(this)) part.arrayBuffer = () => Promise.reject(new DOMException('lost', 'NotReadableError'));
        return part;
      }
    },
  );
}

/** Does what export.worker.ts does, on this thread and one message at a time. */
class FakeWorker {
  static all: FakeWorker[] = [];
  /** Breaks down when asked to make this one. */
  static breakAt = 0;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onerror: ((event: { message: string }) => void) | null = null;
  terminated = false;
  constructor() {
    FakeWorker.all.push(this);
  }
  postMessage({ module, projectJson, what }: ExportRequest): void {
    void (async () => {
      const session = new SessionCore(module);
      session.dispatch({ type: 'loadProject', json: projectJson });
      const news = what === 'mix' ? [{ wav: session.exportWav(RATE) }] : makeTracks(session, RATE);
      for (const data of news) {
        await new Promise((resolve) => setTimeout(resolve));
        if (this.terminated) return;
        const now = 'now' in data ? data.now.number : 0;
        this.onmessage?.({ data: now && now === FakeWorker.breakAt ? { error: 'deliberate' } : data });
      }
    })();
  }
  terminate(): void {
    this.terminated = true;
  }
}

describe('on the page', () => {
  let studio: Studio;
  let page: FakeDocument;
  let blobs: Blob[];

  beforeEach(async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    page = fakeBrowser().document;
    FakeWorker.all = [];
    FakeWorker.breakAt = 0;
    vi.stubGlobal('Worker', FakeWorker);
    blobs = [];
    vi.spyOn(URL, 'createObjectURL').mockImplementation((blob) => `blob:${blobs.push(blob as Blob)}`);
    studio = await Studio.create();
    await settle();
    studio.dispatch({ type: 'loadProject', json: shortSong().projectJson() });
  });
  afterEach(async () => {
    await studio.dispose();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  test('all tracks come down as one ZIP, counted on the way', async () => {
    const seen: string[] = [];
    studio.subscribe(() => {
      const { exporting } = studio;
      const words = exporting?.what === 'tracks' ? (exporting.now?.words ?? 'ready') : 'nothing';
      if (seen.at(-1) !== words) seen.push(words);
    });
    const making = studio.exportTracks();
    await expect(studio.exportWav()).rejects.toThrow(/One export at a time/);
    const summary = await making;
    expect(summary).toMatch(/^Made \d audio files\./);
    expect(seen[0]).toBe('ready');
    expect(seen[1]).toMatch(/^Track 1 of /);
    expect(seen.at(-1)).toBe('nothing');
    expect(page.downloads.map((file) => file.name)).toEqual(['Slow soul tracks.zip']);
    expect((await unzip(blobs[0]!)).size).toBe(seen.filter((words) => words.startsWith('Track')).length);
    expect(studio.view.notice).toBe(`Exported "Slow soul tracks.zip". ${summary}`);
    expect(FakeWorker.all.every((worker) => worker.terminated)).toBe(true);
  });

  test('Cancel ends the worker, leaves nothing and allows another go', async () => {
    const making = studio.exportTracks();
    // Told by the page itself, because looking now and then may miss it.
    await new Promise<void>((resolve) => {
      studio.subscribe(() => studio.exporting?.what === 'tracks' && studio.exporting.now && resolve());
    });
    expect(studio.exporting).toMatchObject({ now: { number: 1 } });
    studio.cancelExport();
    expect(await making).toBeNull();
    expect(studio.exporting).toBeNull();
    expect(FakeWorker.all[0]!.terminated).toBe(true);
    expect(page.downloads).toEqual([]);
    expect(await studio.exportTracks()).toMatch(/^Made /);
    expect(page.downloads).toHaveLength(1);
    studio.cancelExport();
  });

  test('one that fails is named, and no file is kept', async () => {
    FakeWorker.breakAt = 2;
    await expect(studio.exportTracks()).rejects.toThrow(/^"0\d \w.*\.wav" could not be made, so nothing was saved\.$/);
    expect(studio.view.notice).toContain('nothing was saved');
    expect(page.downloads).toEqual([]);
    expect(studio.exporting).toBeNull();
  });

  test('a browser without room for the files says so instead of beginning a download', async () => {
    const song = shortSong().trackFiles(RATE);
    if ('refused' in song) throw new Error(song.refused);
    const all = song.names.length * song.fileBytes;
    const told = vi.fn();
    studio.subscribe(() => studio.exporting?.what === 'tracks' && studio.exporting.now && told(studio.exporting.now.number));
    // Room for one track, and then for all of them but not for what joins them.
    for (const room of [1.5 * song.fileBytes, all + 10]) {
      littleRoom(room);
      await expect(studio.exportTracks()).rejects.toThrow(/no room for that much audio, so nothing was saved.*private window/);
      expect(studio.view.notice).toContain('nothing was saved');
      expect(page.downloads).toEqual([]);
      expect(studio.exporting).toBeNull();
      expect(FakeWorker.all.at(-1)!.terminated).toBe(true);
      if (room < all) expect(told).not.toHaveBeenCalledWith(song.names.length);
      vi.stubGlobal('Blob', RealBlob);
    }
    expect(told).toHaveBeenCalledWith(song.names.length);
    littleRoom(2 * all);
    expect(await studio.exportTracks()).toMatch(/^Made /);
    expect(page.downloads).toHaveLength(1);
  });

  test('a song without a note to hear gives no files at all', async () => {
    const nothing = 'There is nothing in this song to export yet.';
    // Another song is open only once this one is saved.
    expect(await studio.replaceSong({ type: 'newProject', template: 'justPlay' })).toBe(true);
    await expect(studio.exportTracks()).rejects.toThrow(nothing);
    expect(FakeWorker.all).toEqual([]);
    // Only the core knows that a block is empty.
    const track = studio.view.project.tracks[0]!.id;
    studio.dispatch({ type: 'addRegion', track, start: 0, len: 3840 });
    await expect(studio.exportTracks()).rejects.toThrow(nothing);
    await expect(studio.exportWav()).rejects.toThrow(nothing);
    expect(FakeWorker.all).toHaveLength(2);
    expect(page.downloads).toEqual([]);
  });

  test('the mix still comes down as one file', async () => {
    await studio.exportWav();
    expect(page.downloads.map((file) => file.name)).toEqual(['Slow soul.wav']);
  });
});
