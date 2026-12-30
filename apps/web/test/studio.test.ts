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

  // Force a real initial panic, then fail the separate rebuild by either of its failure paths.
  test.each(['refusal', 'panic'])('a rebuild %s never saves an empty session over the song', async (failure) => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Saved take' });
    const [original] = await studio.listSaved();
    const storage = new Storage();
    const bytes = await storage.loadSong(original!.id);
    // The first panic interrupts an edit. The second call is the recovery load into a new core.
    const dispatch = SessionCore.prototype.dispatch;
    vi.spyOn(SessionCore.prototype, 'dispatch')
      .mockImplementationOnce(function (this: SessionCore) {
        this.crash();
        return null;
      })
      .mockImplementationOnce(function (this: SessionCore) {
        if (failure === 'panic') this.crash();
        return dispatch.call(this, { type: 'loadProject', json: 'damaged' });
      });
    studio.dispatch({ type: 'setTempo', bpm: 112 });
    const notice = studio.view.notice;
    studio.dispatch({ type: 'stepPreset', track: firstTrack().id, offset: 1 });
    const saved = await studio.listSaved();
    expect(await storage.loadSong(original!.id)).toBe(bytes);
    expect(saved).toContainEqual(original);
    expect(saved).toHaveLength(2);
    expect(notice).toMatch(/could not restore/);
    await studio.openSaved(original!.id);
    expect(studio.view.project.name).toBe('Saved take');
    await storage.close();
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

  // Use a real saved song so the same record can be checked after a rejected restore and a new edit.
  test.each([
    ['future version', '{"version":999999,"name":"Later"}', /newer version/],
    ['damaged file', '{"version":', /could not be read/],
  ] as const)('a %s keeps its original data when Next sound saves a fresh song', async (_, json, warning) => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Keep this take' });
    const id = studio.currentSong;
    await studio.dispose();

    // Replace only the bytes the older player cannot understand, retaining the last-song pointer.
    const storage = new Storage();
    const original = { id, name: 'Keep this take', savedAt: 123 };
    await storage.saveSong(original, json);
    studio = await Studio.create();
    expect(studio.view.notice).toMatch(warning);
    studio.dispatch({ type: 'stepPreset', track: firstTrack().id, offset: 1 });
    // Flush the edit the same way a page closing would before inspecting both records.
    const saved = await studio.listSaved();
    expect(await storage.loadSong(id)).toBe(json);
    expect(saved).toContainEqual(original);
    expect(saved).toHaveLength(2);
    expect(studio.currentSong).not.toBe(id);
    expect(await storage.getValue('last-song')).toBe(studio.currentSong);

    // Trying the rejected song explicitly must also leave the new autosave destination intact.
    const fresh = studio.currentSong;
    await studio.openSaved(id);
    expect(studio.currentSong).toBe(fresh);
    await studio.dispose();
    studio = await Studio.create();
    expect(studio.currentSong).toBe(fresh);
    expect(await storage.loadSong(id)).toBe(json);
    await storage.close();
  });

  // A recovery session has its own revision counter and must never claim the refused song.
  test('a core crash during restore also keeps the saved song separate', async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Before the crash' });
    const id = studio.currentSong;
    await studio.dispose();
    // Fail just the initial load so rebuilding the empty session can succeed.
    vi.spyOn(SessionCore.prototype, 'dispatch').mockImplementationOnce(function (this: SessionCore) {
      this.crash();
      return null;
    });
    studio = await Studio.create();
    expect(studio.currentSong).not.toBe(id);
    studio.dispatch({ type: 'stepPreset', track: firstTrack().id, offset: 1 });
    expect(await studio.listSaved()).toHaveLength(2);
    await studio.openSaved(id);
    expect(studio.view.project.name).toBe('Before the crash');
    expect(studio.currentSong).toBe(id);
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
