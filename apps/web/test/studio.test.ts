/** The whole app below the interface: page, worklet, core and storage, in a fake browser. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { PREVIEW_TOUCH, SessionCore } from '../src/core/session';
import { Storage } from '../src/core/storage';
import { Studio } from '../src/core/studio';
import { TYPED_ID } from '../src/ui/frame/shortcuts';
import { FakeContext, fakeBrowser, FakeInput, FakeMidi, settle, type FakeDocument } from './support/browser';

let studio: Studio;
let page: FakeDocument;
const jamstik = () => new FakeInput('j', 'Jamstik MIDI OUT');

async function open(midi = new FakeMidi()): Promise<void> {
  page = fakeBrowser(midi).document;
  studio = await Studio.create();
  await settle();
}
const started = async (midi?: FakeMidi) => {
  await open(midi);
  await studio.start();
  await settle();
};
const firstTrack = () => studio.view.project.tracks[0]!;

beforeEach(() => vi.spyOn(console, 'error').mockImplementation(() => {}));
afterEach(async () => {
  await studio?.dispose();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('sound', () => {
  test('starts on demand and plays what is touched', async () => {
    await open();
    expect(studio.audio.state).toBe('off');
    expect(studio.catalog.patches.length).toBeGreaterThan(0);
    await studio.start();
    expect(studio.audio).toEqual({ state: 'running', latencyMs: 15 });

    studio.touchOn(1, 60, 100, 0);
    await settle(2);
    expect(await FakeContext.last.render(0.3)).toBeGreaterThan(0.01);
    expect(studio.status.voices).toBeGreaterThan(0);
    expect(Math.max(...studio.status.masterPeak)).toBeGreaterThan(0.01);
  });

  test('keys already held when the engine arrives sound too', async () => {
    await open();
    studio.touchOn(1, 60, 100);
    studio.touchOn(2, 64, 100);
    studio.touchOff(2);
    await vi.waitFor(() => expect(studio.audio.state).toBe('running'));
    await FakeContext.last.render(0.2);
    // One key, not two.
    expect(studio.status.voices).toBe(firstTrack().patch.layers.length);
  });

  test('pressing play before anything else starts the sound first', async () => {
    await open();
    studio.dispatch({ type: 'playStop' });
    await vi.waitFor(() => expect(studio.audio.state).toBe('running'));
    await settle();
    await FakeContext.last.render(0.2);
    expect(studio.status.state).toBe('playing');
    expect(studio.status.tick).toBeGreaterThan(0);
  });

  test('late practice messages never enter Capture and the next ordinary note still does', async () => {
    await open();
    await studio.start();
    const context = FakeContext.last;
    await context.render(0.1);
    const played: number[] = [];
    const leave = studio.practice!.begin(undefined, (_, key) => played.push(key), () => {});
    studio.touchOn(1, 60, 90);
    await settle(2);
    await context.render(0.1);
    expect(played).toEqual([60]);
    studio.touchOff(1);
    studio.touchOn(2, 61, 90);
    // Leave before the worklet posts its next batch of performed notes.
    leave();
    await settle(2);
    await context.render(0.1);
    expect(studio.view.canCapture).toBe(false);
    studio.touchOn(3, 64, 90);
    await settle(2);
    await context.render(0.1);
    expect(studio.view.canCapture).toBe(true);
  });

  test('notes typed on the computer keyboard can be captured, unlike what the app plays by itself', async () => {
    await open();
    await studio.start();
    const play = async (id: number) => {
      studio.touchOn(id, 60, 92);
      await settle(2);
      await FakeContext.last.render(0.1);
      studio.touchOff(id);
      await settle(2);
      await FakeContext.last.render(0.1);
    };
    await play(PREVIEW_TOUCH);
    expect(studio.view.canCapture).toBe(false);
    await play(TYPED_ID);
    expect(studio.view.canCapture).toBe(true);
  });

  test('says so when there is no output, and can be tried again', async () => {
    await open();
    FakeContext.refuse = true;
    await studio.start();
    expect(studio.audio.state).toBe('failed');
    expect(studio.audio.message).toMatch(/speakers or headphones/);
    FakeContext.refuse = false;
    await studio.start();
    expect(studio.audio.state).toBe('running');
  });

  test('a quick first tap is enough, although it ends before the engine is there', async () => {
    await open();
    FakeContext.allowed = false;
    studio.touchOn(1, 60, 100);
    studio.touchOff(1);
    FakeContext.allowed = true;
    page.dispatchEvent(new Event('pointerup'));
    await settle();
    expect(studio.audio.state).toBe('running');
  });

  test('a finger that stays down gets its note when it is lifted', async () => {
    await open();
    FakeContext.allowed = false;
    studio.touchOn(1, 60, 100);
    await settle();
    expect(studio.audio.state).toBe('starting');
    FakeContext.allowed = true;
    page.dispatchEvent(new Event('pointerup'));
    await settle();
    expect(studio.audio.state).toBe('running');
    expect(await FakeContext.last.render(0.2)).toBeGreaterThan(0.01);
  });

  test('headphones plugged in after a failure are tried at once', async () => {
    await open();
    FakeContext.refuse = true;
    await studio.start();
    FakeContext.refuse = false;
    navigator.mediaDevices.dispatchEvent(new Event('devicechange'));
    await settle();
    expect(studio.audio.state).toBe('running');
  });

  test('paused by the browser, it says so and comes back with a tap', async () => {
    await started();
    FakeContext.last.suspendedByBrowser();
    expect(studio.audio.state).toBe('off');
    expect(studio.audio.message).toMatch(/paused/);
    await studio.start();
    expect(studio.audio.state).toBe('running');
    expect(FakeContext.all).toHaveLength(1);
  });

  test('after a call on an iPhone any tap brings the sound back', async () => {
    await started();
    FakeContext.last.suspendedByBrowser('interrupted');
    expect(studio.audio.state).toBe('off');
    page.dispatchEvent(new Event('pointerup'));
    expect(studio.audio.state).toBe('running');
    expect(FakeContext.all).toHaveLength(1);
  });

  test('a crashed engine is replaced by one that knows the song', async () => {
    await started();
    studio.dispatch({ type: 'setMaster', volume: 0.5 });
    studio.touchOn(1, 60, 100);
    const [node] = FakeContext.last.nodes;
    // Broken JSON makes the core refuse the commands, which the worklet treats as fatal.
    node!.port.postMessage({ type: 'commands', json: new TextEncoder().encode('[{') });
    await vi.waitFor(() => expect(FakeContext.all).toHaveLength(2));
    await vi.waitFor(() => expect(studio.audio.state).toBe('running'));
    expect(FakeContext.all[0]!.state).toBe('closed');
    expect(await FakeContext.last.render(0.3)).toBeGreaterThan(0.005);
  });

  test('the playhead stays where it is when another engine takes over', async () => {
    await started();
    studio.dispatch({ type: 'seek', tick: 4 * 3840 });
    await FakeContext.last.render(0.1);
    expect(studio.status.tick).toBe(4 * 3840);
    FakeContext.last.nodes[0]!.port.postMessage({ type: 'commands', json: new TextEncoder().encode('[{') });
    await vi.waitFor(() => expect(FakeContext.all).toHaveLength(2));
    await vi.waitFor(() => expect(studio.audio.state).toBe('running'));
    await FakeContext.last.render(0.3);
    expect([studio.status.tick, studio.playheadTick()]).toEqual([4 * 3840, 4 * 3840]);
  });

  test('sound that keeps breaking up gets more buffering, once nothing is playing', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'performance'] });
    vi.spyOn(console, 'info').mockImplementation(() => {});
    await started();
    const tight = FakeContext.last;
    studio.touchOn(1, 60, 100);
    const badSecond = async () => {
      tight.playbackStats.underrunEvents += 3;
      await tight.render(0.05);
      vi.advanceTimersByTime(1000);
      await settle(3);
    };
    for (let i = 0; i < 8; i++) await badSecond();
    expect(FakeContext.last).toBe(tight);
    studio.touchOff(1);
    await tight.render(12);
    await badSecond();
    await settle();
    expect(tight.state).toBe('closed');
    expect(FakeContext.last.hint).toBeGreaterThan(tight.hint);
    expect(studio.audio.state).toBe('running');
  });

  test('disposing closes the output and lets go of the guitar', async () => {
    const input = jamstik();
    await started(new FakeMidi(input));
    await studio.dispose();
    expect(FakeContext.last.state).toBe('closed');
    expect(input.connection).toBe('closed');
    expect(input.onmidimessage).toBeNull();
  });
});

describe('guitar', () => {
  test('plays through to the engine, without system messages', async () => {
    const input = jamstik();
    await started(new FakeMidi(input));
    expect(studio.link).toMatchObject({ state: 'connected', name: 'Jamstik MIDI OUT', isJamstik: true });
    input.play(0xfe);
    input.play(0xf0, 1, 2, 0xf7);
    input.play(0x90, 52, 100);
    await settle(2);
    await FakeContext.last.render(0.2);
    expect(studio.status.keys[1]! >>> (52 - 32)).toBe(1);
    expect(studio.view.canCapture).toBe(true);
  });

  test('unplugged in the middle of a note, it falls silent', async () => {
    const input = jamstik();
    const midi = new FakeMidi(input);
    await started(midi);
    input.play(0x90, 52, 100);
    await settle(2);
    await FakeContext.last.render(0.1);
    midi.unplug(input);
    await settle(2);
    await FakeContext.last.render(0.1);
    expect(studio.status.keys).toEqual([0, 0, 0, 0]);
  });
});

describe('recording', () => {
  test('survives the engine going away', async () => {
    await started();
    studio.dispatch({ type: 'recordOnFirstNote' });
    await settle(2);
    studio.touchOn(1, 60, 100);
    await FakeContext.last.render(0.3);
    studio.touchOff(1);
    await FakeContext.last.render(0.2);
    expect(studio.view.recording?.notes).toHaveLength(1);
    FakeContext.last.dispatchEvent(new Event('error'));
    await settle();
    expect(studio.view.recording).toBeNull();
    expect(firstTrack().regions[0]?.notes).toHaveLength(1);
    expect(studio.status.state).toBe('stopped');
  });
});

describe('songs', () => {
  /** What reloading the page does: same database, new Studio. */
  async function reload(): Promise<void> {
    studio = await Studio.create();
    await settle();
  }

  test('an edited song and the guitar settings are there after a reload', async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Rainy day' });
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: -2 } });
    const id = studio.currentSong;
    await reload();
    expect(studio.view.project.name).toBe('Rainy day');
    expect(studio.view.input.transpose).toBe(-2);
    expect(studio.currentSong).toBe(id);
    expect((await studio.listSaved()).map((song) => song.name)).toEqual(['Rainy day']);
  });

  test('are saved shortly after a change without being asked', async () => {
    await open();
    const save = vi.spyOn(SessionCore.prototype, 'projectJson');
    studio.dispatch({ type: 'setTempo', bpm: 71 });
    studio.dispatch({ type: 'setTempo', bpm: 72 });
    expect(save).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1), { timeout: 3000 });
  });

  test('looking around leaves nothing behind', async () => {
    await open();
    studio.dispatch({ type: 'newProject', template: 'slowSoul' });
    studio.dispatch({ type: 'newProject', template: 'empty' });
    expect(await studio.listSaved()).toEqual([]);
  });

  test('a new song does not overwrite the old one, and both can be opened', async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'First' });
    const first = studio.currentSong;
    studio.dispatch({ type: 'newProject', template: 'justPlay' });
    studio.dispatch({ type: 'renameProject', name: 'Second' });
    expect(studio.currentSong).not.toBe(first);
    expect((await studio.listSaved()).map((song) => song.name).sort()).toEqual(['First', 'Second']);

    await studio.openSaved(first);
    expect(studio.view.project.name).toBe('First');
    expect(studio.currentSong).toBe(first);
    await studio.deleteSaved(first);
    expect((await studio.listSaved()).map((song) => song.name)).toEqual(['Second']);
  });

  test('go out as a file and come back the same', async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'A/B: "test"' });
    const urls = vi.spyOn(URL, 'createObjectURL');
    studio.saveFile();
    expect(page.downloads[0]?.name).toBe('A B test.roadie.json');
    const saved = studio.view.project;
    const file = new File([urls.mock.calls[0]![0] as Blob], 'x.roadie.json');

    studio.dispatch({ type: 'newProject', template: 'empty' });
    await studio.openFile(file);
    expect(studio.view.project).toEqual(saved);

    studio.exportMidi();
    const midi = new Uint8Array(await (urls.mock.calls[1]![0] as Blob).arrayBuffer());
    expect(String.fromCharCode(...midi.slice(0, 4))).toBe('MThd');
  });

  test('an empty song is not exported as a silent file', async () => {
    await open();
    await expect(studio.exportWav()).rejects.toThrow(/nothing in this song/);
    expect(page.downloads).toEqual([]);
  });

  test('an enormous file is not even read', async () => {
    await open();
    const { project } = studio.view;
    const read = vi.fn();
    const file = { size: 50 * 2 ** 20 + 1, text: read } as unknown as File;
    for (const take of ['openFile', 'importSounds'] as const) {
      await studio[take](file);
      expect(studio.view.notice).toContain('larger than 50 MB');
    }
    expect(read).not.toHaveBeenCalled();
    expect(studio.view.project).toBe(project);
  });

  test('a file that is not a song changes nothing but the notice', async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Mine' });
    const id = studio.currentSong;
    await studio.openFile(new File(['not a song'], 'holiday.jpg'));
    expect(studio.view.project.name).toBe('Mine');
    expect(studio.view.notice).toBeTruthy();
    expect(studio.currentSong).toBe(id);
  });
});

describe('when the core crashes', () => {
  test('the song is put back and work goes on', async () => {
    await started();
    studio.dispatch({ type: 'renameProject', name: 'Precious' });
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: 5 } });
    vi.spyOn(SessionCore.prototype, 'dispatch').mockImplementationOnce(function (this: SessionCore) {
      this.crash();
      return null;
    });
    studio.dispatch({ type: 'setTempo', bpm: 100 });
    expect(console.error).toHaveBeenCalledWith(
      expect.objectContaining({ message: expect.stringContaining('deliberate panic') }),
    );
    expect(studio.view.project.name).toBe('Precious');
    expect(studio.view.input.transpose).toBe(5);
    expect(studio.view.notice).toMatch(/put back/);

    studio.dispatch({ type: 'setTempo', bpm: 101 });
    expect(studio.view.project.tempo).toBe(101);
    expect(studio.view.notice).toBeNull();
    studio.touchOn(1, 60, 100);
    await settle(2);
    expect(await FakeContext.last.render(0.2)).toBeGreaterThan(0.005);
  });

  test('an action the core cannot read is reported and ignored', async () => {
    await open();
    const { view } = studio;
    studio.dispatch({ type: 'setTempo', bpm: NaN });
    expect(console.error).toHaveBeenCalled();
    expect(studio.view).toBe(view);
  });
});

test('fractions of a tick, as dragging produces, are rounded', async () => {
  await open();
  studio.dispatch({ type: 'addRegion', track: firstTrack().id, start: 100.4, len: 3839.6 });
  expect(firstTrack().regions[0]).toMatchObject({ start: 100, len: 3840 });
});

describe('a song the page did not survive', () => {
  /** The song is saved, and the page is opened again as after a crash: nobody closed anything. */
  const crashWith = async (name: string) => {
    await open();
    studio.dispatch({ type: 'renameProject', name });
    await vi.waitFor(async () => expect(await studio.listSaved()).toHaveLength(1));
    const { currentSong } = studio;
    await studio.dispose();
    localStorage.setItem('roadie.opening', currentSong);
    studio = await Studio.create();
    return currentSong;
  };

  test('is not opened again by itself, but can be', async () => {
    const id = await crashWith('Too much');
    expect(studio.heldBack).toMatchObject({ id, name: 'Too much' });
    expect(studio.view.project.name).not.toBe('Too much');
    await studio.openSaved(id);
    expect(studio.heldBack).toBeNull();
    expect(studio.view.project.name).toBe('Too much');
    expect(localStorage.getItem('roadie.opening')).toBe(id);
    // It went well this time.
    window.dispatchEvent(new Event('pagehide'));
    expect(localStorage.getItem('roadie.opening')).toBeNull();
  });

  test('can be left alone, and is not asked about again', async () => {
    const id = await crashWith('Too much');
    studio.dropHeldBack();
    expect(studio.heldBack).toBeNull();
    await settle();
    await studio.dispose();
    studio = await Studio.create();
    expect(studio.heldBack).toBeNull();
    expect(studio.view.project.name).not.toBe('Too much');
    expect((await studio.listSaved()).map((song) => song.id)).toEqual([id]);
  });

  test('a page that was closed in the ordinary way opens its song as always', async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Fine' });
    await studio.dispose();
    studio = await Studio.create();
    window.dispatchEvent(new Event('pagehide'));
    await studio.dispose();
    studio = await Studio.create();
    expect(studio.heldBack).toBeNull();
    expect(studio.view.project.name).toBe('Fine');
  });

  test('an interface that gave up counts too, even when the page is then closed', async () => {
    const id = await crashWith('Too much');
    await studio.openSaved(id);
    studio.broke();
    window.dispatchEvent(new Event('pagehide'));
    await studio.dispose();
    studio = await Studio.create();
    expect(studio.heldBack?.name).toBe('Too much');
  });
});

describe('a saved song the core does not open', () => {
  const NEWER = /newer version/;
  const UNREADABLE = /could not be read/;
  const newer = (json: string) => JSON.stringify({ ...JSON.parse(json), version: 2 });
  const refused = [
    ['from a newer version', newer, NEWER],
    ['that is damaged', (json: string) => json.slice(0, -20), UNREADABLE],
  ] as const;

  async function inStorage<T>(use: (storage: Storage) => Promise<T>): Promise<T> {
    const storage = new Storage();
    const result = await use(storage);
    await storage.close();
    return result;
  }
  const stored = (id: string) => inStorage((storage) => storage.loadSong(id));

  /** A song with a few blocks is the last one that was open. Nothing is open afterwards. */
  async function lastSong(change = (json: string) => json): Promise<{ id: string; json: string }> {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Rainy day' });
    for (const start of [0, 3840, 7680]) studio.dispatch({ type: 'addRegion', track: firstTrack().id, start, len: 3840 });
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: -2 } });
    const id = studio.currentSong;
    await studio.dispose();
    const json = change((await stored(id))!);
    await inStorage((storage) => storage.saveSong({ id, name: 'Rainy day', savedAt: 1 }, json));
    return { id, json };
  }

  /** What is open now is another song, which a change saves under an id of its own. */
  async function expectUntouched({ id, json }: { id: string; json: string }, name = 'Untitled'): Promise<void> {
    expect(studio.view.project.name).toBe(name);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    const songs = await studio.listSaved();
    expect(await stored(id)).toBe(json);
    expect(studio.currentSong).not.toBe(id);
    expect(songs.map((song) => song.id).sort()).toEqual([id, studio.currentSong].sort());
    expect(JSON.parse((await stored(studio.currentSong))!)).toMatchObject({ name, tempo: 77 });
  }

  /** The core crashes over this song, wherever it meets it. `over` is the call it does that in. */
  function crashOver(name: string, over: 'dispatch' | 'instrumentsNeeded' = 'dispatch') {
    const real = SessionCore.prototype[over] as (this: SessionCore, ...rest: unknown[]) => unknown;
    return vi.spyOn(SessionCore.prototype, over).mockImplementation(function (this: SessionCore, ...rest: unknown[]) {
      const [action] = rest as [{ type: string; json: string }?];
      if (action ? action.type === 'loadProject' && action.json.includes(name) : this.view.project.name === name) this.crash();
      return real.apply(this, rest) as never;
    });
  }

  test.each(refused)('%s stays as it is, listed, and the player hears why', async (_what, change, why) => {
    const song = await lastSong(change);
    studio = await Studio.create();
    expect(studio.view.notice).toMatch(why);
    await studio.start();
    await settle();
    expect(studio.view.notice).toMatch(why);
    expect(studio.view.input.transpose).toBe(-2);
    await expectUntouched(song);
  });

  test('does not leave a song behind when nothing is changed, and is tried again next time', async () => {
    const { id, json } = await lastSong(newer);
    for (let i = 0; i < 2; i++) {
      studio = await Studio.create();
      expect(studio.view.notice).toMatch(NEWER);
      expect((await studio.listSaved()).map((song) => song.id)).toEqual([id]);
      await studio.dispose();
    }
    // As after an update that can read it.
    const readable = json.replace('"version":2', '"version":1');
    await inStorage((storage) => storage.saveSong({ id, name: 'Rainy day', savedAt: 1 }, readable));
    studio = await Studio.create();
    expect(studio.currentSong).toBe(id);
    expect(firstTrack().regions).toHaveLength(3);
  });

  test('is mentioned beside what else there is to say at the start', async () => {
    await lastSong(newer);
    studio = await Studio.create('Something from before.');
    expect(studio.view.notice).toMatch(/^Something from before\. .*newer version/);
  });

  test('is not blamed when the interface gives up afterwards', async () => {
    const { id } = await lastSong(newer);
    studio = await Studio.create();
    studio.broke();
    expect(localStorage.getItem('roadie.opening')).not.toBe(id);
  });

  test.each(refused)('%s and was held back after a crash is safe before and after trying it', async (_what, change, why) => {
    const song = await lastSong(change);
    localStorage.setItem('roadie.opening', song.id);
    studio = await Studio.create();
    expect(studio.heldBack?.id).toBe(song.id);
    await studio.openSaved(song.id);
    expect(studio.view.notice).toMatch(why);
    expect(studio.heldBack?.id).toBe(song.id);
    await expectUntouched(song);
  });

  test.each(refused)('%s leaves the open one alone when it is chosen from the list', async (_what, change, why) => {
    const song = await lastSong(change);
    await inStorage((storage) => storage.setValue('last-song', ''));
    studio = await Studio.create();
    studio.dispatch({ type: 'renameProject', name: 'Mine' });
    const mine = studio.currentSong;
    await studio.openSaved(song.id);
    expect(studio.view.notice).toMatch(why);
    expect(studio.currentSong).toBe(mine);
    expect(localStorage.getItem('roadie.opening')).toBe(mine);
    await expectUntouched(song, 'Mine');
  });

  test('because it crashes over it costs neither the song nor the settings', async () => {
    const song = await lastSong();
    crashOver('Rainy day');
    studio = await Studio.create();
    expect(studio.view.notice).toMatch(/still under Your songs/);
    expect(studio.view.input.transpose).toBe(-2);
    await expectUntouched(song);
  });

  test('because it crashes over it leaves the open one alone when it is chosen from the list', async () => {
    const song = await lastSong();
    await inStorage((storage) => storage.setValue('last-song', ''));
    studio = await Studio.create();
    studio.dispatch({ type: 'renameProject', name: 'Mine' });
    // The session that takes over counts from the start, so its revision is another one although no song was opened.
    studio.dispatch({ type: 'setTempo', bpm: 70 });
    crashOver('Rainy day');
    await studio.openSaved(song.id);
    expect(studio.view.notice).toMatch(/put back/);
    await expectUntouched(song, 'Mine');
  });

  test('is not overwritten when a crash cannot put it back', async () => {
    const song = await lastSong();
    studio = await Studio.create();
    expect(studio.currentSong).toBe(song.id);
    crashOver('Rainy day');
    vi.spyOn(SessionCore.prototype, 'styles').mockImplementationOnce(function (this: SessionCore) {
      this.crash();
      return [];
    });
    studio.styles();
    expect(studio.view.notice).toMatch(/still under Your songs/);
    expect(studio.view.input.transpose).toBe(-2);
    await expectUntouched(song);
  });

  test('is not overwritten when the core takes it and crashes right after', async () => {
    const song = await lastSong();
    await inStorage((storage) => storage.setValue('last-song', ''));
    studio = await Studio.create();
    // It opens once, and cannot be put back.
    crashOver('Rainy day', 'instrumentsNeeded');
    const load = SessionCore.prototype.dispatch;
    let loads = 0;
    vi.spyOn(SessionCore.prototype, 'dispatch').mockImplementation(function (this: SessionCore, action) {
      if (action.type === 'loadProject' && ++loads > 1) this.crash();
      return load.call(this, action);
    });
    await studio.openSaved(song.id);
    expect(studio.view.notice).toMatch(/still under Your songs/);
    await expectUntouched(song);
  });
});

describe('local Roadie', () => {
  test('fixes loose playing without losing it, and builds an effect from words', async () => {
    await started();
    const track = firstTrack().id;
    studio.dispatch({ type: 'addRegion', track, start: 0, len: 15_360 });
    const region = firstTrack().regions[0]!.id;
    const loose = [0, 55, -48, 20, 61, -35, 44, -52];
    for (let i = 0; i < 32; i++) {
      const start = Math.max(0, i * 480 + loose[i % 8]!);
      studio.dispatch({ type: 'addNote', region, note: { key: 60, vel: 90, start, len: 200, string: 0 } });
    }
    const played = firstTrack().regions[0]!.notes;
    const say = (run: number, request: string) => studio.roadie(run, request).flatMap((e) => (e.type === 'TOOL_CALL_RESULT' ? [e.content] : [])).join();
    expect(say(1, 'Fix my timing')).toContain('eighths in 1 block');
    expect(firstTrack().regions[0]).toMatchObject({ quantize: { grid: 480, swing: 0 }, notes: played });
    // What the button in Tidy timing sends.
    studio.dispatch({ type: 'fixTiming', track, region, strength: 0 });
    expect(firstTrack().regions[0]!.quantize.grid).toBe(0);

    expect(say(2, 'Build an effect: reverse echo and heavy fuzz')).toContain('Reverse echo');
    expect(firstTrack().patch).toMatchObject({ dirt: { kind: 'fuzz' }, shape: { echoKind: 'reverse' } });
    await settle();
    studio.dispatch({ type: 'playStop' });
    await settle();
    expect(await FakeContext.last.render(1)).toBeGreaterThan(0.01);
  });
  test('runs without a designer and reports tool results from the actual engine path', async () => {
    await started();
    const before = studio.view;
    const answer = studio.roadie(1, 'How do I loop?');
    expect(answer.map((e) => e.type)).toEqual([
      'RUN_STARTED', 'TEXT_MESSAGE_START', 'TEXT_MESSAGE_CONTENT', 'TEXT_MESSAGE_END', 'RUN_FINISHED',
    ]);
    expect(answer[2]).toMatchObject({ delta: expect.stringContaining('Switch Cycle on') });
    expect(studio.view).toBe(before);
    const events = studio.roadie(2, 'Play blues backing at 96 bpm');
    expect(events[0]).toMatchObject({ threadId: 'roadie', runId: '2' });
    expect(events.filter((e) => e.type === 'TOOL_CALL_START').map((e) => e.toolCallName))
      .toEqual(['add_drummer', 'set_tempo', 'cue_backing', 'start_playback']);
    expect(events[2]).toMatchObject({ toolCallId: '2-0', delta: expect.stringContaining('blues-shuffle') });
    expect(events[4]).toMatchObject({ type: 'TOOL_CALL_RESULT', toolCallId: '2-0', role: 'tool' });
    expect(studio.view.project.tempo).toBe(96);
    expect(studio.view.project.tracks).toHaveLength(2);
    await settle();
    expect(await FakeContext.last.render(0.4)).toBeGreaterThan(0.01);
    expect(studio.status.state).toBe('playing');
    studio.roadie(3, 'Stop');
    studio.roadie(4, 'Stop');
    await settle();
    await FakeContext.last.render(0.1);
    expect(studio.status.state).toBe('stopped');
    studio.roadie(5, 'Volume 64');
    expect(firstTrack().mix.volume).toBeCloseTo(0.64);
    studio.roadie(6, 'Undo');
    expect(firstTrack().mix.volume).toBeCloseTo(before.project.tracks[0]!.mix.volume);
    expect(studio.ai.designer).toBeNull();
  });
});
