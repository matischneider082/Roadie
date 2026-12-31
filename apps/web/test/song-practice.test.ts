/** Verify Play-a-song resolves tuned `song-*` variations through `SongPractice` and `Studio.#beginPractice`. */
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { SessionCore } from '../src/core/session';
import { SongPractice, type PracticeChart, type PracticeSettings, type PracticeSong } from '../src/core/songPractice';
import { Studio } from '../src/core/studio';
import { Core } from '../src/core/wasm';
import { FakeContext, fakeBrowser, settle } from './support/browser';
import { coreModule } from './support/core';

let studio: Studio;

/** Four beats counted in, then a note on every beat of two bars at 120 BPM. */
const cues = Array.from({ length: 8 }, (_, i) => ({ time: 2 + i / 2, duration: 0.25, keys: [60 + i] }));
const steady: PracticeChart = { cues, countIn: 2, bar: 2, duration: 6.35, first: 1, level: 1 };
const settings: PracticeSettings = { part: 0, level: 1, speed: 100, guide: 0.65, first: 1, last: 0 };

/** Minimal fake Worker returning a synthetic PracticeSong and PracticeChart without spawning a browser Worker. */
class PracticeWorker {
  static chart: PracticeChart | undefined;
  static opened: File[] = [];
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;

  postMessage(message: { type: string; file?: File }) {
    if (message.file) PracticeWorker.opened.push(message.file);
    queueMicrotask(() => {
      if (message.type === 'open') {
        const song: PracticeSong = {
          id: 'blinding-lights',
          name: 'Blinding Lights',
          bpm: 171,
          beats: 4,
          offset: 0,
          duration: 2.0,
          estimated: false,
          parts: [{ name: 'Lead', notes: [{ time: 0, duration: 0.5, keys: [65] }] }],
        };
        this.onmessage?.({ data: { song } } as MessageEvent);
      } else if (message.type === 'render') {
        const chart: PracticeChart = PracticeWorker.chart ?? {
          cues: [],
          countIn: 0.5,
          bar: 1.4,
          duration: 2.0,
          first: 1,
          level: 1,
        };
        const pcm = new Float32Array(24_000);
        this.onmessage?.({ data: { chart, pcm } } as MessageEvent);
      }
    });
  }
  terminate() {}
}

beforeEach(async () => {
  PracticeWorker.chart = undefined;
  PracticeWorker.opened = [];
  fakeBrowser();
  studio = await Studio.create();
  await settle();
});

afterEach(async () => {
  await studio?.dispose();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

test('SessionCore.sound resolves factory and song-* variations and returns null when unknown', () => {
  const session = new SessionCore(coreModule);
  const tuned = session.sound('song-394-1');
  const base = session.catalog().patches.find((p) => p.id === 'neon-lift');
  expect(tuned?.id).toBe('song-394-1');
  expect(base).toBeDefined();
  expect(tuned?.macros).not.toEqual(base!.macros);
  expect(session.catalog().patches.some((p) => p.id === 'song-394-1')).toBe(false);
  expect(session.sound('soft-electric')?.id).toBe('soft-electric');
  expect(session.sound('does-not-exist')).toBeNull();
});

/** Sound is on, and what the backing starts is kept: the moment, the place in it, and for how long. */
async function withBacking() {
  await studio.start();
  await settle();
  const started: number[][] = [];
  const context = FakeContext.last as FakeContext & {
    createBuffer: (channels: number, length: number, sampleRate: number) => { copyToChannel: () => void };
    createGain: () => { gain: { value: number; setValueAtTime: () => void; linearRampToValueAtTime: () => void; cancelScheduledValues: () => void; setTargetAtTime: () => void }; connect: () => object; disconnect: () => void };
    createBufferSource: () => { buffer: unknown; connect: (dest: unknown) => unknown; start: (...at: number[]) => void; stop: () => void; disconnect: () => void; context: FakeContext };
  };
  const gain = {
    gain: { value: 1, setValueAtTime: () => {}, linearRampToValueAtTime: () => {}, cancelScheduledValues: () => {}, setTargetAtTime: () => {} },
    connect: () => ({}),
    disconnect: () => {},
  };
  context.createBuffer = () => ({ copyToChannel: () => {} });
  context.createGain = () => gain;
  context.createBufferSource = () => ({ buffer: null, connect: (dest) => dest, start: (...at) => void started.push(at), stop: () => {}, disconnect: () => {}, context });
  vi.stubGlobal('Worker', PracticeWorker);
  const access = studio.practice!;
  vi.spyOn(studio, 'practice', 'get').mockReturnValue(access);
  return { context, access, started, practice: new SongPractice(studio) };
}

/** A run of the steady chart on a clock that only the test moves, in run time. */
async function steadyRun() {
  PracticeWorker.chart = steady;
  const { access, practice, started, context } = await withBacking();
  let now = 0;
  vi.spyOn(access, 'time').mockImplementation(() => now);
  const begin = vi.spyOn(access, 'begin');
  const song = await practice.open(new File(['{}'], 'steady.roadie.json'));
  await practice.start(song, settings, false, 0);
  const strike = begin.mock.calls[0]![1]!;
  let origin = context.currentTime + 0.04;
  return {
    practice, started,
    /** Goes there, as the page does it, 24 times a second. */
    to(time: number) {
      for (let at = practice.time(); at < time; at += 0.04) {
        now = origin + at;
        practice.progress();
      }
      now = origin + time;
      return practice.progress();
    },
    play(key: number) { strike(now, key); },
    async resume() {
      await practice.resume();
      now = context.currentTime;
      origin = context.currentTime + 0.04 - practice.time();
    },
    again() {
      now = context.currentTime;
      practice.again();
      origin = context.currentTime + 0.04;
    },
    begun: () => begin.mock.calls.length,
  };
}

test('SongPractice prefers part.tone and Studio.#beginPractice loads the tuned song-* patch', async () => {
  const { access, practice } = await withBacking();
  const port = FakeContext.last.nodes[0]!.port;
  const posted: unknown[] = [];
  const origPost = port.postMessage.bind(port);
  vi.spyOn(port, 'postMessage').mockImplementation((message: unknown, transfer?: Transferable[]) => {
    const inner = message && typeof message === 'object' && 'type' in message && message.type === 'answer' && 'what' in message
      ? message.what : message;
    if (inner && typeof inner === 'object' && 'type' in inner && inner.type === 'commands' && 'json' in inner) {
      const json = (inner as { json: Uint8Array }).json;
      posted.push(JSON.parse(new TextDecoder().decode(json.slice())));
    }
    origPost(message, transfer);
  });

  const beginSpy = vi.spyOn(access, 'begin');
  const song = await practice.open(new File(['{}'], 'blinding-lights.roadie.json'), 'Blinding Lights');
  await practice.start(song, { part: 0, level: 1, speed: 100, guide: 0.65, first: 1, last: 0 }, false, 0);

  expect(beginSpy).toHaveBeenCalledWith('song-394-1', expect.any(Function), expect.any(Function));
  const loadCmd = posted.flat().find((cmd): cmd is { type: string; project: { tracks: { patch: { id: string } }[] } } =>
    Boolean(cmd && typeof cmd === 'object' && 'type' in cmd && cmd.type === 'load'),
  );
  expect(loadCmd?.project.tracks[0]?.patch.id).toBe('song-394-1');
  practice.dispose();
});

test('a run ends the song that is playing', async () => {
  const { context, practice } = await withBacking();
  const song = await practice.open(new File(['{}'], 'any.roadie.json'));
  studio.dispatch({ type: 'playStop' });
  await context.render(0.1);
  expect(studio.status.state).toBe('playing');

  await Promise.all([practice.start(song, settings, false, 0), context.render(0.3)]);
  expect(studio.status.state).toBe('stopped');
  expect(practice.time()).toBeDefined();
  practice.dispose();
});

test('a run puts the tuner away, which would refuse it', async () => {
  const { practice } = await withBacking();
  const song = await practice.open(new File(['{}'], 'any.roadie.json'));
  studio.openTuner('guitar');
  expect(studio.view.tuner).toBe(true);
  await practice.start(song, settings, false, 0);
  expect(studio.view.tuner).toBe(false);
  practice.dispose();
});

test('a run ends neither a take nor the count-in to one, and says what to do', async () => {
  const { context, practice } = await withBacking();
  const song = await practice.open(new File(['{}'], 'any.roadie.json'));
  const refused = () => expect(practice.start(song, settings, false, 0)).rejects.toThrow(/stop the recording first/);
  const dispatched = vi.spyOn(studio, 'dispatch');
  studio.dispatch({ type: 'toggleRecord' });
  await context.render(0.1);
  expect(studio.status.state).toBe('countIn');
  await refused();
  expect(studio.status.state).toBe('countIn');

  for (let i = 0; i < 80 && studio.status.state === 'countIn'; i++) await context.render(0.1);
  expect(studio.status.state).toBe('recording');
  studio.touchOn(1, 60, 100);
  await context.render(0.3);
  await refused();
  await context.render(0.3);
  expect(studio.status.state).toBe('recording');
  studio.touchOff(1);
  await context.render(0.2);
  expect(dispatched).toHaveBeenCalledTimes(1);

  studio.dispatch({ type: 'toggleRecord' });
  await context.render(0.3);
  expect(studio.view.project.tracks.flatMap((track) => track.regions)).toHaveLength(1);
  practice.dispose();
});

test('a take that waits for its first note is left waiting', async () => {
  const { context, practice } = await withBacking();
  const song = await practice.open(new File(['{}'], 'any.roadie.json'));
  studio.dispatch({ type: 'recordOnFirstNote' });
  await context.render(0.1);
  expect(studio.status.state).toBe('waiting');
  await expect(practice.start(song, settings, false, 0)).rejects.toThrow(/stop the recording first/);
  expect(studio.status.state).toBe('waiting');
  practice.dispose();
});

test('after a pause a bar is counted in, and the note that was next is still to come', async () => {
  const run = await steadyRun();
  expect(run.started).toHaveLength(1);
  run.to(2);
  run.play(60);
  run.to(2.5);
  run.play(61);
  run.to(2.8);
  run.practice.pause();
  expect(run.practice.time()).toBeCloseTo(2.8);

  await run.resume();
  // The count-in of the backing, then the music from the beat before the open note.
  expect(run.practice.setsIn).toBeCloseTo(2.5);
  expect(run.practice.time()).toBeCloseTo(0.5);
  expect(run.started.slice(1).map((at) => at.slice(1))).toEqual([[0, 2], [2.5]]);

  run.to(1.4);
  run.play(40);
  run.to(3);
  run.play(62);
  const progress = run.to(3.4);
  expect(progress).toMatchObject({ hits: 3, streak: 3, accuracy: 100 });
  run.practice.dispose();
});

test('it is known which notes were hit, and whether any came in at all', async () => {
  const run = await steadyRun();
  expect(run.practice.heard).toBe(0);
  run.to(2);
  run.play(60);
  run.to(2.52);
  run.play(40);
  run.to(3.02);
  run.play(62);
  expect(run.practice.heard).toBe(3);
  expect([...run.practice.struck]).toEqual(['0/60', '2/62']);
  run.practice.dispose();
});

test('a note is over once nobody waits for it any more, and stays so when a pause goes back before it', async () => {
  const run = await steadyRun();
  run.to(2.2);
  expect(run.practice.isOver(2)).toBe(false);
  run.to(2.4);
  expect(run.practice.isOver(2)).toBe(true);
  expect(run.practice.isOver(2.5)).toBe(false);
  run.to(2.9);
  run.practice.pause();
  await run.resume();
  expect(run.practice.time()).toBeCloseTo(0.5);
  expect(run.practice.isOver(2.5)).toBe(true);
  expect(run.practice.isOver(3)).toBe(false);
  run.practice.dispose();
});

test('bars that repeat are counted in and judged anew, without starting anything again', async () => {
  const run = await steadyRun();
  run.to(2);
  run.play(60);
  expect(run.to(6.4)).toMatchObject({ hits: 1, accuracy: 13 });

  run.again();
  expect(run.practice.time()).toBe(0);
  expect(run.practice.setsIn).toBe(2);
  expect(run.practice.heard).toBe(0);
  expect(run.practice.struck.size).toBe(0);
  expect(run.practice.isOver(2)).toBe(false);
  expect(run.started.map((at) => at.slice(1))).toEqual([[0], [0]]);
  expect(run.begun()).toBe(1);
  run.to(2);
  run.play(60);
  expect(run.to(2.1)).toMatchObject({ hits: 1, streak: 1, accuracy: 100 });
  run.practice.dispose();
});

test('the example is played without opening it', async () => {
  const { practice } = await withBacking();
  const { project } = studio.view;
  await practice.example();
  const [file] = PracticeWorker.opened;
  expect(JSON.parse(await file!.text())).toMatchObject({ name: 'Slow soul' });
  expect(studio.view.project).toBe(project);
  practice.dispose();
});

test.each([
  ['NotAllowedError', /The browser is blocking your microphone\. Allow it beside the address/],
  ['NotFoundError', /No microphone or audio interface was found/],
  ['NotReadableError', /Another program is using your microphone/],
  ['OtherError', /Your microphone could not be opened/],
])('a microphone that answers %s is explained', async (name, words) => {
  PracticeWorker.chart = steady;
  const { practice } = await withBacking();
  const getUserMedia = () => Promise.reject(new DOMException('Permission denied', name));
  Object.assign(navigator.mediaDevices, { getUserMedia });
  const song = await practice.open(new File(['{}'], 'any.roadie.json'));
  const start = practice.start(song, settings, true, 0);
  await expect(start).rejects.toThrow(words);
  await expect(start).rejects.toThrow(/MIDI or touch/);
  practice.dispose();
});

test('some bars can be heard on their own, once and without a count-in', async () => {
  PracticeWorker.chart = steady;
  const { context, access, practice, started } = await withBacking();
  let now = context.currentTime;
  vi.spyOn(access, 'time').mockImplementation(() => now);
  const begin = vi.spyOn(access, 'begin');
  const song = await practice.open(new File(['{}'], 'steady.roadie.json'));
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  let isOver = false;
  const heard = practice.hear(song, settings).then(() => { isOver = true; });
  await settle();
  expect(started.map((at) => at.slice(1))).toEqual([[2]]);
  now += 1.04;
  expect(practice.time()).toBeCloseTo(3);
  await vi.advanceTimersByTimeAsync(4000);
  expect(isOver).toBe(false);
  await vi.advanceTimersByTimeAsync(500);
  await heard;
  expect(practice.time()).toBe(0);
  // What the player holds is left to the studio.
  expect(begin).not.toHaveBeenCalled();

  // Another one takes its place, and the run after it is counted in as ever.
  const first = practice.hear(song, settings);
  first.catch(() => {});
  await settle();
  const second = practice.hear(song, settings);
  second.catch(() => {});
  await settle();
  await expect(first).rejects.toThrow(/cancelled/);
  expect(practice.time()).toBeGreaterThanOrEqual(2);
  await practice.start(song, settings, false, 0);
  await expect(second).rejects.toThrow(/cancelled/);
  expect(started.at(-1)!.slice(1)).toEqual([0]);
  expect(begin).toHaveBeenCalledTimes(1);
  practice.dispose();
});

test('neither listening nor measuring ends a take', async () => {
  const { context, practice } = await withBacking();
  const song = await practice.open(new File(['{}'], 'any.roadie.json'));
  studio.dispatch({ type: 'toggleRecord' });
  await context.render(0.1);
  expect(studio.status.state).toBe('countIn');
  await expect(practice.hear(song, settings)).rejects.toThrow(/stop the recording first/);
  await expect(practice.measure(() => {})).rejects.toThrow(/stop the recording first/);
  expect(studio.status.state).toBe('countIn');
  practice.dispose();
});

/** Eight clicks to pluck along with. `click(i)` is when one is heard, and `end` what comes of it. */
async function measuring() {
  const { context, access, practice, started } = await withBacking();
  const track = { onended: null as (() => void) | null, stop: vi.fn() };
  const port = { onmessage: null as ((event: { data: unknown }) => void) | null, postMessage() {}, close() {} };
  Object.assign(navigator.mediaDevices, { getUserMedia: async () => ({ getTracks: () => [track] }) });
  vi.stubGlobal('AudioWorkletNode', class { port = port; onprocessorerror = null; connect(to: unknown) { return to; } disconnect() {} });
  const clicks: number[] = [];
  Object.assign(context, {
    createMediaStreamSource: () => ({ connect: (to: unknown) => to, disconnect() {} }),
    createBuffer: (_: number, __: number, rate: number) => ({ copyToChannel: (pcm: Float32Array) => {
      pcm.forEach((sample, i) => { if (sample !== 0 && i / rate > (clicks.at(-1) ?? -1) + 0.2) clicks.push(i / rate); });
    } }),
  });
  // The speakers are 30 ms behind the clock.
  vi.spyOn(access, 'time').mockImplementation(() => context.currentTime - 0.03);
  const heard: number[] = [];
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  const answer = practice.measure((plucks) => heard.push(plucks));
  answer.catch(() => {});
  await settle();
  let number = 0;
  const hear = (time: number, pluck: number, hz: number) => {
    port.onmessage?.({ data: Float64Array.of(0.5, pluck, hz, 0.95, time) });
  };
  return {
    answer, clicks, heard, track, practice,
    /** So many seconds after this click left the speakers. The pitch is only known a little later, and then rings on. */
    pluck(click: number, late: number) {
      const at = started.at(-1)![0]! + clicks[click]! + 0.03 + late;
      hear(at, ++number, 0);
      for (const later of [0.06, 0.08, 0.1]) hear(at + later, number, 220);
    },
    /** A knock, without a pitch. */
    knock(click: number, late: number) { hear(started.at(-1)![0]! + clicks[click]! + 0.03 + late, ++number, 0); },
    async end() {
      await vi.advanceTimersByTimeAsync(10_000);
      return answer;
    },
  };
}

test('how late an input is comes from plucking along with eight clicks', async () => {
  const run = await measuring();
  expect(run.clicks).toHaveLength(8);
  for (const [click, late] of [0.081, 0.09, 0.084, 0.079, 0.085, 0.088, 0.083, 0.086].entries()) run.pluck(click, late);
  expect(run.heard).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
  expect(run.track.stop).not.toHaveBeenCalled();
  expect(await run.end()).toEqual({ latency: 85, plucks: 8 });
  expect(run.track.stop).toHaveBeenCalled();
  run.practice.dispose();
});

test('a slip, a knock or a late start does not spoil the measurement', async () => {
  const run = await measuring();
  // The hand comes too late for the first two, one click is hit twice, and one far off: five are left that agree.
  run.pluck(2, 0.12);
  run.knock(3, 0.02);
  run.pluck(3, 0.125);
  run.pluck(3, 0.3);
  run.pluck(4, -0.19);
  run.pluck(5, 0.118);
  run.pluck(6, 0.122);
  run.pluck(7, 0.13);
  expect(await run.end()).toEqual({ latency: 120, plucks: 5 });
  run.practice.dispose();
});

test('an input that is early, or very late, is set as far as it can be', async () => {
  for (const [late, latency] of [[-0.1, -100], [-0.24, -200], [0.32, 300]] as const) {
    const run = await measuring();
    for (let click = 0; click < 8; click++) run.pluck(click, late);
    expect(await run.end()).toEqual({ latency, plucks: 8 });
    run.practice.dispose();
    vi.useRealTimers();
  }
});

test('too few or too uneven plucks set nothing, and it says what to do', async () => {
  const few = await measuring();
  for (const click of [1, 4, 6]) few.pluck(click, 0.08);
  await expect(few.end()).rejects.toThrow('Roadie heard only 3 plucks. Play louder or closer to the microphone, once with each click, and measure again.');
  expect(few.track.stop).toHaveBeenCalled();
  few.practice.dispose();
  vi.useRealTimers();

  const uneven = await measuring();
  for (const [click, late] of [-0.2, 0.31, 0.02, 0.2, -0.1, 0.12, 0.27, -0.02].entries()) uneven.pluck(click, late);
  await expect(uneven.end()).rejects.toThrow('Your plucks were too uneven to measure. Pluck once with each click, and measure again.');
  uneven.practice.dispose();
});

test('a measurement can be stopped, and gives the microphone back', async () => {
  const run = await measuring();
  run.pluck(1, 0.08);
  run.practice.stop();
  await expect(run.answer).rejects.toThrow(/cancelled/);
  expect(run.track.stop).toHaveBeenCalled();
  run.practice.dispose();
});

test('a microphone that goes away while it is measured is named', async () => {
  const run = await measuring();
  for (let click = 0; click < 8; click++) run.pluck(click, 0.08);
  run.track.onended?.();
  await expect(run.end()).rejects.toThrow('The microphone stopped. Reconnect it or choose another input.');
  run.practice.dispose();
});

test('the core brings a part within reach, and answers nonsense without harm', () => {
  const core = new Core(coreModule);
  const fit = (request: unknown) => core.json<{ chart: PracticeChart; low: number }>((fn) => fn.rh_song_fit(core.inputJson(request)));
  const keys = { count: 13, low: null, only: true };
  const request = { notes: cues, level: 1, reach: { keys } };
  expect(() => fit(request)).toThrow('Start a song first.');
  expect(core.fn.rh_song_resume(4)).toBe(0);

  core.data((fn) => fn.rh_song_judge(core.inputJson({ ...steady, cues: [...cues, { time: 6, duration: 0.25, keys: [30] }] })));
  const { chart, low } = fit(request);
  expect(low).toBe(60);
  expect(chart.cues.at(-1)!.keys).toEqual([66]);
  for (const reach of [
    { keys: { ...keys, count: 0 } }, { keys: { ...keys, count: 129 } }, { keys: { ...keys, count: 2.5 } },
    { keys: { ...keys, low: 128 } }, { keys: { ...keys, low: -12 } }, { keys: {} }, {}, null,
    { neck: { open: [64, 59, 55, 50, 45], frets: 12 } }, { neck: { open: [64, 59, 55, 50, 45, 400], frets: 12 } },
    { neck: { open: [64, 59, 55, 50, 45, 128], frets: 12 } }, { neck: { open: [64, 59, 55, 50, 45, 40], frets: 200 } },
  ]) expect(() => fit({ ...request, reach })).toThrow();
  expect(() => fit({ ...request, level: 9 })).toThrow('This part cannot be read.');
  expect(() => fit({ ...request, notes: [{ time: 0, duration: 1, keys: [200] }] })).toThrow('This part cannot be read.');
  for (const beats of [0, -1, 1e9, NaN]) expect(core.fn.rh_song_resume(beats)).toBe(0);
  expect(core.json<{ hits: number }>((fn) => fn.rh_song_progress(3)).hits).toBe(0);
});
