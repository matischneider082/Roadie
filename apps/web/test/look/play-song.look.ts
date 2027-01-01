/**
 * Play a song, from the list to the result:
 *
 *     npm run test:look
 */
import { readFileSync } from 'node:fs';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, quoted, type Page } from './browser';

const LARGE: [number, number] = [1536, 864];
const PHONE: [number, number] = [390, 844];
const LANDSCAPE: [number, number] = [844, 390];
const SIZES: [string, [number, number]][] = [
  ['a computer', LARGE], ['a small computer', [1180, 720]], ['an upright tablet', [820, 1180]],
  ['a phone', PHONE], ['a phone on its side', LANDSCAPE], ['a narrow phone', [320, 640]],
];
/** With less height, on older phones and between the bars of a browser. */
const LOW_SIZES: [string, [number, number]][] = [
  ['a phone under the bars of its browser', [390, 664]], ['a small phone', [375, 553]], ['the smallest phone', [320, 568]],
  ['the smallest phone under the bars of its browser', [320, 454]], ['a small phone on its side', [667, 375]],
  ['a small phone on its side under the bars of its browser', [667, 331]], ['the smallest phone on its side', [568, 320]],
];

/** One bar of a simple tune, as a MIDI file. */
const TUNE = (() => {
  const notes = [60, 64, 67, 64].flatMap((key) => [0, 0x90, key, 90, 0x83, 0x60, 0x80, key, 0]);
  const events = [0, 0xc0, 4, ...notes, 0, 0xff, 0x2f, 0];
  return [77, 84, 104, 100, 0, 0, 0, 6, 0, 0, 0, 1, 1, 0xe0, 77, 84, 114, 107, 0, 0, 0, events.length, ...events];
})();

/**
 * In the page: `run` knows the chart and the clock of the run, `notes()` what the pause lists, `placeOf(key)` where it is
 * played on what is drawn, `keyAt(x, y)` what lies there, and `perform(notes)` touches each of them in time. `recording(name)` is a file to guess notes
 * from. After `plugIn()` there is a microphone, and `pluckAt(times, late)` plays into it, so many seconds after those times
 * of what comes out of the speakers. `clicks()` are the times at which clicks sound.
 */
const HELP = `
  window.run = { chart: null, song: null, buffer: null, origin: 0, from: 0 };
  window.Worker = class extends Worker {
    constructor(...all) { super(...all); this.addEventListener('message', ({ data }) => { if (data.chart) run.chart = data.chart; if (data.song) run.song = data.song; }); }
  };
  const start = AudioBufferSourceNode.prototype.start;
  AudioBufferSourceNode.prototype.start = function (when, offset = 0, ...rest) { Object.assign(run, { origin: when - offset, from: offset, buffer: this.buffer }); return start.call(this, when, offset, ...rest); };
  window.now = () => studio.practice.time() - run.origin;
  const NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
  window.keyOf = (name) => { const [, letter, octave] = /^([A-G]#?)(-?\\d+)$/.exec(name); return NAMES.indexOf(letter) + (Number(octave) + 1) * 12; };
  window.notes = () => [...document.querySelectorAll('.stage-notes li')].flatMap((bar) =>
    [...bar.textContent.matchAll(/beat [\\d.]+((?: [A-G]#?-?\\d+)+)/g)].map(([, names]) => names.trim().split(' ').map(keyOf)));
  window.drawn = async () => {
    const [{ pianoKeys }, neck, { keysOctave, surface }] = await Promise.all(['play/keyShape', 'play/neckShape', 'frame/state'].map((name) => import('/src/ui/' + name + '.ts')));
    const canvas = document.querySelector('.stage-run canvas.neck');
    const { width, height } = canvas.getBoundingClientRect();
    if (surface.get() === 'keys') {
      const keys = pianoKeys(width, height, 26, (keysOctave.get() + 1) * 12);
      return { on: 'keys', keyAt: (x) => keys.find((one) => Math.abs(one.x + one.width / 2 - x) < 1)?.key, placeOf: (key) => { const one = keys.find((each) => each.key === key); return one && [one.x + one.width / 2, one.y + one.height * 0.9]; } };
    }
    const length = (name) => parseFloat(getComputedStyle(canvas).getPropertyValue(name));
    const shape = neck.neckShape(width, height, { nut: length('--nut'), band: 26, below: length('--numbers') });
    const { tuning, transpose } = studio.view.input;
    return { on: 'neck', keyAt: (x, y) => tuning[neck.stringAt(shape, y) - 1] + neck.fretAt(shape, x) + transpose, placeOf: (key) => {
      const string = tuning.findIndex((open) => key - open - transpose >= 0 && key - open - transpose <= shape.frets);
      return string < 0 ? undefined : [neck.fretX(shape, key - tuning[string] - transpose), neck.stringY(shape, string + 1)];
    } };
  };
  window.perform = async (keys) => {
    HTMLElement.prototype.setPointerCapture = () => {};
    const canvas = document.querySelector('.stage-run canvas.neck');
    const { left, top } = canvas.getBoundingClientRect();
    const { placeOf } = await drawn();
    const touch = (type, id, [x, y]) => canvas.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: id, button: 0, clientX: left + x, clientY: top + y }));
    for (const [i, { time }] of run.chart.cues.entries()) {
      while (now() < time) await new Promise((done) => setTimeout(done, 4));
      keys[i].forEach((key, finger) => {
        touch('pointerdown', 900 + finger, placeOf(key));
        setTimeout(() => touch('lostpointercapture', 900 + finger, placeOf(key)), 60);
      });
    }
  };
  window.recording = (name) => {
    const rate = 22050;
    const samples = new Int16Array(rate * 8);
    [45, 48, 52, 57, 45, 48, 52, 55, 43, 47, 50, 55, 45, 48, 52].forEach((key, beat) => {
      const turn = 2 * Math.PI * 440 * 2 ** ((key - 69) / 12) / rate;
      for (let i = 0; i < rate * 0.4; i++) {
        const wave = Math.sin(turn * i) + Math.sin(2 * turn * i) / 2 + Math.sin(3 * turn * i) / 3;
        samples[Math.round((0.25 + beat / 2) * rate) + i] = 12000 * Math.exp(-5 * i / rate) * wave;
      }
    });
    const bytes = samples.byteLength;
    const head = new Uint8Array(44);
    const text = (at, words) => head.set(new TextEncoder().encode(words), at);
    const number = (at, value, size) => { for (let i = 0; i < size; i++) head[at + i] = value >> (8 * i); };
    text(0, 'RIFF'); number(4, 36 + bytes, 4); text(8, 'WAVEfmt '); number(16, 16, 4); number(20, 1, 2); number(22, 1, 2);
    number(24, rate, 4); number(28, rate * 2, 4); number(32, 2, 2); number(34, 16, 2); text(36, 'data'); number(40, bytes, 4);
    return new File([head, samples], name, { type: 'audio/wav' });
  };
  window.plugIn = () => {
    window.strings = null;
    const getUserMedia = async () => {
      const context = studio.practice.context();
      strings = { context, out: context.createMediaStreamDestination() };
      return strings.out.stream;
    };
    // The browser of these tests has none, and says so for good. So the page gets another navigator.
    const real = navigator;
    const mediaDevices = Object.assign(new EventTarget(), { getUserMedia, enumerateDevices: async () => [] });
    const get = (_, name) => name === 'mediaDevices' ? mediaDevices : typeof real[name] === 'function' ? real[name].bind(real) : real[name];
    Object.defineProperty(window, 'navigator', { configurable: true, value: new Proxy({}, { get }) });
  };
  window.clicks = () => {
    const pcm = run.buffer.getChannelData(0);
    const times = [];
    for (let i = 0; i < pcm.length; i++) {
      const time = i / run.buffer.sampleRate;
      if (pcm[i] !== 0 && time > (times.at(-1) ?? -1) + 0.3) times.push(time);
    }
    return times;
  };
  window.pluckAt = async (times, late) => {
    const { context, out } = strings;
    // The clock of the sound goes in steps, and what is heard is stamped at the start of one.
    let delay = 0;
    for (let i = 0; i < 40; i++) {
      delay = Math.max(delay, context.currentTime - studio.practice.time());
      await new Promise((done) => setTimeout(done, 5));
    }
    for (const time of times) {
      const at = run.origin + time + delay + late;
      const string = context.createOscillator();
      const loud = context.createGain();
      string.type = 'sawtooth';
      string.frequency.value = 220;
      loud.gain.setValueAtTime(0, at);
      loud.gain.linearRampToValueAtTime(0.5, at + 0.002);
      loud.gain.exponentialRampToValueAtTime(0.001, at + 0.4);
      string.connect(loud).connect(out);
      string.start(at);
      string.stop(at + 0.42);
    }
  };
  window.boxOf = (selector) => { const { left, top, right, bottom } = document.querySelector(selector).getBoundingClientRect(); return { left, top, right, bottom }; };
  window.isFree = (element) => {
    const { x, y, width, height } = element.getBoundingClientRect();
    return y >= 0 && y + height <= innerHeight && element.contains(document.elementFromPoint(x + width / 2, y + height / 2));
  };
`;

describe.skipIf(!browserPath)('playing a song', () => {
  let look: Look;
  let page: Page;
  beforeAll(async () => {
    look = await Look.start();
  }, 120_000);
  afterAll(() => look?.stop(), 30_000);
  afterEach(async () => {
    const errors = page?.errors ?? [];
    await page?.close();
    expect(errors).toEqual([]);
  });

  /** At the list of songs. */
  const enter = async (size: [number, number], { query = '', before }: { query?: string; before?: () => Promise<unknown> } = {}) => {
    page = await look.home({ size, query });
    await page.evaluate(HELP);
    await before?.();
    await page.tap('.song-button');
    await page.tap('.song-play-entry');
    await page.until('document.querySelector("#stage-title")');
    await page.rest();
  };
  const example = async () => {
    await page.tap('[aria-labelledby=stage-ready] .row:first-child');
    await page.until('document.querySelector("#stage-song")');
    await page.rest();
  };
  const start = async () => {
    await page.press('Start playing');
    await page.until('document.querySelector(".stage-count")');
  };
  const choose = (words: string) => page.evaluate(`[...document.querySelectorAll('.stage-choices label')].find((one) => one.innerText.startsWith(${quoted(words)})).click()`).then(page.rest);
  const give = (name: string, content = TUNE) => page.evaluate(`(() => {
    const files = new DataTransfer();
    files.items.add(${name.endsWith('.wav') ? `recording(${JSON.stringify(name)})` : `new File([new Uint8Array(${JSON.stringify(content)})], ${JSON.stringify(name)}, { type: 'audio/midi' })`});
    const input = document.querySelector('[aria-label="Song file from this device"]');
    input.files = files.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  const bests = () => page.evaluate<number>(`Object.keys(localStorage).filter((key) => key.includes('play-song.v1/best/')).length`);
  const focused = () => page.evaluate<string>('document.activeElement.id || document.activeElement.innerText.trim()');
  const space = async () => {
    const event = { key: ' ', code: 'Space', windowsVirtualKeyCode: 32 };
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', text: ' ', ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
  };

  it.each(SIZES)('has something to play at once on %s, and does not offer a song without notes', async (_, size) => {
    await enter(size);
    expect(await page.text('[aria-labelledby=stage-ready] .row:first-child')).toMatch(/^Slow soul/);
    expect(await page.evaluate('isFree(document.querySelector("[aria-labelledby=stage-ready] .row:first-child"))')).toBe(true);
    const empty = `[...document.querySelectorAll('.stage-sources .row')].find((row) => /Current song/.test(row.innerText))`;
    expect(await page.evaluate(`[${empty}.disabled, /no notes yet/.test(${empty}.innerText)]`)).toEqual([true, true]);
    // Heading, picture and words have one left edge.
    const lefts = await page.evaluate<number[]>(`[...document.querySelectorAll('.stage-sources h2, .stage-sources .row > .icon, [aria-labelledby=stage-hits] .row-text')].map((one) => Math.round(one.getBoundingClientRect().left))`);
    expect(new Set(lefts).size).toBe(1);
    await example();
    expect(await page.text('#stage-song')).toBe('Slow soul');
    expect(await focused()).toBe('stage-song');
    expect(await page.evaluate('studio.view.project.name')).not.toBe('Slow soul');
  }, 60_000);

  it('shows the songs that were saved last, and when, before all others', async () => {
    await enter(PHONE, { before: async () => {
      for (const name of ['First', 'Second', 'Third', 'Fourth', 'Fifth']) {
        await page.evaluate(`studio.dispatch({ type: 'newProject', template: 'slowSoul' })`);
        await page.rest();
        await page.evaluate(`studio.dispatch({ type: 'renameProject', name: '${name}' })`);
        await page.evaluate(`(async () => { while (!(await studio.listSaved()).some((song) => song.name === '${name}')) await new Promise((done) => setTimeout(done, 20)); })()`);
      }
      await page.evaluate(`studio.dispatch({ type: 'newProject', template: 'empty' })`);
      await page.until('studio.view.project.tracks.every((track) => !track.regions.length)');
    } });
    await page.until('document.querySelectorAll("[aria-labelledby=stage-ready] .row").length > 4');
    const rows = await page.evaluate<string[]>(`[...document.querySelectorAll('[aria-labelledby=stage-ready] :is(.row, summary)')].filter((one) => one.checkVisibility()).map((one) => one.innerText.replace(/\\s+/g, ' '))`);
    expect(rows.slice(0, 4)).toEqual(['Fifth Just now', 'Fourth Just now', 'Third Just now', '2 more saved songs']);
    expect(rows[4]).toMatch(/^Slow soul/);
  }, 60_000);

  it.each(SIZES)('asks for no note that cannot be reached on %s', async (_, size) => {
    await enter(size);
    await example();
    await choose('Full part');
    await start();
    /** On which instrument, how many notes the pause does not list, and how many of the listed cannot be played there. */
    const out = async () => {
      await page.press('Pause');
      const missing = await page.evaluate<[string, number, number]>(`drawn().then(({ on, placeOf }) => [on, run.chart.cues.length - notes().length, notes().flat().filter((key) => !placeOf(key)).length])`);
      await page.press('Resume');
      return missing;
    };
    expect(await out()).toEqual(['neck', 0, 0]);
    await page.press('Pause');
    await page.tap('.stage-run [data-value=keys]');
    await page.press('Resume');
    expect(await out()).toEqual(['keys', 0, 0]);
    // Whichever octave one chooses, the notes come along.
    await page.press('Pause');
    await page.tap('.stage-run [aria-label="Octave: more"]');
    await page.tap('.stage-run [aria-label="Octave: more"]');
    await page.press('Resume');
    expect(await out()).toEqual(['keys', 0, 0]);
  }, 60_000);

  it.each([['the keys of a phone', PHONE, 'keys'], ['a neck on its side', LANDSCAPE, 'neck']] as const)('gives 100% for a run without a mistake on %s', async (_, size, on) => {
    await enter([...size], { before: () => page.evaluate(`import('/src/ui/frame/state.ts').then(({ surface }) => surface.set('${on}'))`) });
    await example();
    await page.evaluate('document.querySelector(".stage-setup details summary").click()');
    await page.evaluate(`(() => { const last = [...document.querySelectorAll('.stage-setup label')].find((one) => /^Last bar/.test(one.innerText)).querySelector('input'); last.focus(); last.select(); })()`);
    await page.type('4');
    await start();
    await page.press('Pause');
    await page.evaluate('window.score = notes()');
    await page.press('Resume');
    await page.evaluate('perform(score)');
    await page.until('document.querySelector(".stage-results-score")', 15_000);
    expect(await page.text('.stage-results-score strong')).toBe('100%');
    expect(await page.text('.stage-results-score small')).toBe('Best run so far');
    // Nothing went wrong, so there is nothing to practise.
    expect(await page.text('.stage-turn-options')).toBe('Play at 105%');
  }, 90_000);

  it.each([
    ['the keys of a computer', LARGE, 'keys'], ['the neck of a computer', LARGE, 'neck'],
    ['the keys of a phone', PHONE, 'keys'], ['the neck of a phone', PHONE, 'neck'], ['a neck on its side', LANDSCAPE, 'neck'],
  ] as const)('shows on %s what comes next a beat ahead, where it is played', async (_, size, on) => {
    await enter([...size], { before: () => page.evaluate(`import('/src/ui/frame/state.ts').then(({ surface }) => surface.set('${on}'))`) });
    await example();
    await choose('Full part');
    // The rings on the neck and the framed keys, as they were drawn last.
    await page.evaluate(`void (() => {
      window.framed = [];
      let ring;
      const { clearRect, beginPath, arc, stroke, strokeRect } = CanvasRenderingContext2D.prototype;
      const isIt = (g) => g.canvas.matches('.stage-run canvas.neck');
      Object.assign(CanvasRenderingContext2D.prototype, {
        clearRect(...box) { if (isIt(this)) framed.length = 0; clearRect.apply(this, box); },
        beginPath() { ring = undefined; beginPath.call(this); },
        arc(x, y, ...rest) { ring = [x, y]; arc.call(this, x, y, ...rest); },
        stroke(...path) { if (isIt(this) && ring) framed.push(ring); stroke.apply(this, path); },
        strokeRect(x, y, width, height) { if (isIt(this)) framed.push([x + width / 2, y + height / 2]); strokeRect.call(this, x, y, width, height); },
      });
    })()`);
    await start();
    await page.press('Pause');
    await page.evaluate('window.score = notes()');
    /** From now on `asked()` knows which keys are marked. The instrument is not as high in a pause as in a run. */
    const look = () => page.evaluate('drawn().then(({ keyAt }) => { window.asked = () => [...new Set(framed.map(([x, y]) => keyAt(x, y)))]; })');
    await look();
    // While it counts in there is time to find the first one.
    expect(await page.evaluate('asked()')).toEqual(expect.arrayContaining(await page.evaluate<number[]>('score[0]')));
    await page.press('Resume');
    await look();
    type Seen = { now: number; before: number; keys: number[] };
    const { frames, cues, beat } = await page.evaluate<{ frames: Seen[]; cues: [number, number[]][]; beat: number }>(`(async () => {
      void perform(score);
      const times = [now(), now()];
      const frames = [];
      while (now() < run.chart.countIn + 2 * run.chart.bar) {
        await new Promise(requestAnimationFrame);
        // On a busy computer a frame takes its time, and what is seen was drawn in the one before. The clock of the sound may
        // step back, and the page draws by it.
        times.push(now());
        frames.push({ now: Math.max(...times), before: Math.min(...times.slice(-3)), keys: asked() });
      }
      return { frames, cues: run.chart.cues.map(({ time }, i) => [time, score[i]]), beat: run.chart.bar / 4 };
    })()`);
    const end = frames.at(-1)!.now;
    const passed = cues.filter(([time]) => time < end);
    expect(passed.length).toBeGreaterThan(3);
    for (const [time, keys] of passed) {
      const ahead = frames.filter(({ now, before }) => before > time - beat && now < time);
      expect(ahead.length).toBeGreaterThan(0);
      expect(ahead.filter((seen) => !keys.every((key) => seen.keys.includes(key)))).toEqual([]);
    }
    // And nothing that is over, or further off. A note that was not hit can be for a third of a second.
    const wrong = frames.filter(({ now, before, keys: marked }) => {
      const near = cues.filter(([time]) => time > before - 0.4 && time < now + beat);
      const next = cues.find(([time]) => time > before);
      return marked.some((key) => ![...near, ...(next ? [next] : [])].some(([, keys]) => keys.includes(key)));
    });
    expect(wrong).toEqual([]);
  }, 60_000);

  it('leaves a guitarist the neck, and says how the part was moved to fit it', async () => {
    await enter(LARGE, { query: '?guitar=jamstik' });
    await example();
    await start();
    expect(await page.text('.stage-run-status')).toMatch(/Bass, one octave up to fit your guitar$/);
    expect(await page.evaluate('document.querySelector(".stage-run canvas.neck").ariaLabel')).toMatch(/^Guitar neck/);
  }, 60_000);

  it('pauses and goes on from the keyboard, and leaves nothing by accident', async () => {
    await enter(LARGE);
    await example();
    await start();
    expect(await page.evaluate(`[...document.querySelectorAll('.stage-run button')].some((one) => /Songs/.test(one.ariaLabel ?? one.innerText))`)).toBe(false);
    await page.until('now() > run.chart.countIn + run.chart.bar * 1.8', 15_000);
    await page.key('Escape');
    expect(await focused()).toBe('Resume');
    expect(await page.evaluate('document.querySelector(".stage-pause").ariaLabel')).toBe('Paused');
    expect(await page.evaluate(`[...document.querySelectorAll('.stage-run button')].filter((one) => one.checkVisibility({ visibilityProperty: true }) && /Resume/.test(one.ariaLabel ?? one.innerText)).length`)).toBe(1);
    expect(await page.text('.stage-pause')).toMatch(/Next, from bar 2: [A-G]/);
    await page.key('Escape');
    // A bar is counted in before the music goes on where it was.
    expect(await page.text('.stage-count')).toBe('4');
    expect(await page.text('.stage-run-position')).toBe('2.4');
    // The same button pauses again.
    expect(await focused()).toBe('Pause');
    await page.until('!document.querySelector(".stage-count")', 15_000);
    expect(await page.has('.stage-run')).toBe(true);
  }, 60_000);

  it.each(SIZES)('has Pause and Resume in one place on %s', async (_, size) => {
    await enter(size);
    await example();
    await start();
    const toggle = () => page.evaluate('boxOf(".stage-toggle")');
    const place = await toggle();
    await page.press('Pause');
    expect(await toggle()).toEqual(place);
    expect(await page.evaluate('isFree(document.querySelector(".stage-toggle"))')).toBe(true);
    await page.press('Resume');
    expect(await toggle()).toEqual(place);
  }, 60_000);

  it.each([...SIZES, ...LOW_SIZES])('shows all of a run and of its pause at once on %s', async (_, size) => {
    await enter(size);
    await example();
    /** What has to be scrolled to, or lies beyond the window. */
    const hidden = () => page.evaluate<string[]>(`[
      ...['.stage-player', '.stage-pause'].filter((one) => { const box = document.querySelector(one); return box && box.scrollHeight > box.clientHeight; }),
      ...[...document.querySelectorAll('.stage-run button')].filter((one) => { const { top, bottom } = one.getBoundingClientRect(); return top < 0 || bottom > innerHeight; }).map((one) => one.innerText),
    ]`);
    for (const level of ['Notes', 'Rhythm']) {
      await choose(level);
      await start();
      expect(await hidden(), `${level}, a run`).toEqual([]);
      await page.press('Pause');
      await page.rest();
      expect(await hidden(), `${level}, a pause`).toEqual([]);
      await page.press('Change settings and start over');
      await page.until('document.querySelector(".stage-setup")');
      await page.rest();
    }
  }, 60_000);

  it('takes the beat from the lanes and from Space, also after a pause', async () => {
    await enter(PHONE);
    await example();
    await choose('Rhythm');
    await start();
    await page.until('now() > run.chart.cues[0].time - 0.02', 15_000);
    await page.tap('.stage-highway');
    await page.until('/^1 /.test(document.querySelector(".stage-streak").innerText)', 3000);
    await page.key('Escape');
    expect(await page.evaluate('document.querySelector(".stage-tap").disabled')).toBe(true);
    await page.key('Enter');
    // Space would pause again, were the focus still there.
    expect(await focused()).toBe('Tap a beat');
    await page.until('!document.querySelector(".stage-count") && !document.querySelector(".stage-pause")', 15_000);
    const next = 'run.chart.cues.find(({ time }) => time > now() + 0.2).time';
    await page.evaluate(`(async () => { const time = ${next}; while (now() < time) await new Promise((done) => setTimeout(done, 4)); })()`);
    await space();
    await page.until('/In time|Early|Late/.test(document.querySelector(".stage-verdict").innerText)', 3000);
  }, 60_000);

  it.each(SIZES)('keeps Start playing in sight on %s', async (_, size) => {
    await enter(size);
    await example();
    expect(await page.evaluate('isFree(document.querySelector(".stage-setup [type=submit]"))')).toBe(true);
    // Whatever is folded open.
    await page.evaluate('document.querySelector(".stage-setup details summary").click()');
    await page.rest();
    expect(await page.evaluate('isFree(document.querySelector(".stage-setup [type=submit]"))')).toBe(true);
    expect(await page.evaluate('document.querySelector(".stage-player").scrollWidth <= innerWidth')).toBe(true);
  }, 60_000);

  it('plays the bars that were typed', async () => {
    await enter(LARGE);
    await example();
    await page.evaluate('document.querySelector(".stage-setup details summary").click()');
    const field = (label: string) => `[...document.querySelectorAll('.stage-setup label')].find((one) => one.innerText.startsWith('${label}')).querySelector('input')`;
    const type = async (label: string, text: string) => {
      await page.evaluate(`(() => { const field = ${field(label)}; field.focus(); field.select(); })()`);
      await page.key('Backspace');
      for (const letter of text) await page.key(letter);
    };
    const bars = () => page.evaluate(`['First bar', 'Last bar'].map((label) => [...document.querySelectorAll('.stage-setup label')].find((one) => one.innerText.startsWith(label)).querySelector('input').value)`);
    await type('First bar', '5');
    expect(await bars()).toEqual(['5', '8']);
    await type('Last bar', '6');
    expect(await bars()).toEqual(['5', '6']);
    // What was typed last holds, and the other one makes room.
    await type('Last bar', '3');
    await page.evaluate('document.activeElement.blur()');
    await page.rest();
    expect(await bars()).toEqual(['3', '3']);
    await type('Last bar', '99');
    await page.key('Enter');
    expect(await bars()).toEqual(['3', '8']);
    expect(await page.has('.stage-setup')).toBe(true);
    expect(await page.text('.stage-setup details summary')).toBe('Loop and guide · bars 3–8');
    await page.key('Enter');
    await page.until('document.querySelector(".stage-count")');
    expect(await page.text('.stage-run-options')).toBe('Notes · 100% · bars 3–8');
  }, 60_000);

  it('stays in the one bar that is played, and sums it up for whoever cannot see it', async () => {
    await enter(LARGE);
    await example();
    await page.evaluate('document.querySelector(".stage-setup details summary").click()');
    await page.evaluate(`(() => {
      const fields = [...document.querySelectorAll('.stage-setup input[type=number]')];
      fields[1].focus();
      fields[1].select();
    })()`);
    await page.type('1');
    await start();
    await page.evaluate(`(() => {
      window.seen = new Set();
      window.said = new Set();
      const look = () => {
        const run = document.querySelector('.stage-run');
        if (!run) return;
        seen.add(run.querySelector('.stage-run-position').ariaLabel);
        said.add(run.querySelector('[aria-live=polite].stage-said').innerText);
        requestAnimationFrame(look);
      };
      look();
    })()`);
    await page.until('document.querySelector(".stage-results")', 15_000);
    expect(await page.evaluate('[...seen]')).toEqual(['Bar 1, beat 1', 'Bar 1, beat 2', 'Bar 1, beat 3', 'Bar 1, beat 4']);
    const notes = await page.evaluate<number>('run.chart.cues.length');
    expect(await page.evaluate<string[]>('[...said]').then((all) => all.at(-1))).toBe(`Bar 1, 0 of ${notes}`);
  }, 60_000);

  it('leads to what the guide says about it', async () => {
    const guide = readFileSync(new URL('../../../../docs/guide/play-a-song.md', import.meta.url), 'utf8');
    const sections = [...guide.matchAll(/^## (.+)$/gm)].map(([, title]) => title!.toLowerCase().replaceAll(' ', '-'));
    const link = () => page.evaluate<string[]>(`(() => { const { href, target } = document.querySelector('.stage-guide'); return [new URL(href).pathname + new URL(href).hash, target]; })()`);
    await enter(PHONE);
    expect(await link()).toEqual([expect.stringMatching(/\/play-a-song\/$/), '_blank']);
    await example();
    await choose('Microphone');
    const [address] = await link();
    expect(sections).toContain(address!.split('/play-a-song/#')[1]);
  }, 60_000);

  it('tells the truth about a run that was stopped, and leads back to its settings', async () => {
    await enter(LARGE);
    await example();
    await page.evaluate(`(() => { const speed = [...document.querySelectorAll('.stage-setup label')].find((one) => /^Speed/.test(one.innerText)).querySelector('select'); speed.value = '70'; speed.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await start();
    await page.press('Pause');
    await page.press('Finish this run');
    expect(await page.text('.stage-results-score')).toMatch(/Stopped before the first note/);
    expect(await page.text('.stage-results')).not.toMatch(/%.*accuracy|Best run|Run complete/);
    await page.press('Song settings');
    expect(await page.evaluate(`[...document.querySelectorAll('.stage-setup select')].map((one) => one.value)`)).toContain('70');

    await start();
    await page.until('now() > run.chart.countIn + 1.5', 15_000);
    await page.press('Pause');
    await page.press('Finish this run');
    // Not one note arrived, which is another matter than playing badly.
    expect(await page.text('.stage-results')).toMatch(/Roadie heard no notes/);
    expect(await page.text('.stage-results')).toMatch(/MIDI or touch/);
    expect(await bests()).toBe(0);
  }, 60_000);

  it('counts what was played up to the stop, and keeps no best of it', async () => {
    await enter(LARGE);
    await example();
    await start();
    await page.press('Pause');
    await page.evaluate('window.score = notes()');
    await page.press('Resume');
    await page.evaluate('perform(score.slice(0, 3)).catch(() => {})');
    await page.evaluate('new Promise((done) => setTimeout(done, 100))');
    await page.press('Pause');
    await page.press('Finish this run');
    expect(await page.text('.stage-results-score strong')).toBe('100%');
    expect(await page.text('.stage-results-score small')).toMatch(/^Stopped at bar \d$/);
    expect(await bests()).toBe(0);
  }, 60_000);

  it('goes back to the whole song after a detour', async () => {
    await enter(LARGE);
    await example();
    await start();
    /** Plays one wrong note, stops, and tells what the result offers. */
    const fail = async () => {
      await page.until('now() > run.chart.countIn + 1.5', 15_000);
      const neck = await page.evaluate<{ left: number; top: number; right: number; bottom: number }>('boxOf(".stage-run canvas.neck")');
      await page.click((neck.left + neck.right) / 2, (neck.top + neck.bottom) / 2);
      await page.press('Pause');
      await page.press('Finish this run');
      return page.evaluate<string[]>(`[...document.querySelectorAll('.stage-turn-options button, .stage-actions button')].map((one) => one.innerText.trim())`);
    };
    /** Starts another run from the result, and tells which one. */
    const follow = async (offer: string) => {
      await page.press(offer);
      await page.until('document.querySelector(".stage-count")');
      return page.text('.stage-run-options');
    };
    expect(await fail()).toEqual(['Practise bars 1–4', 'Play at 80%', 'Switch to Rhythm', 'Song settings', 'Play again']);
    expect(await follow('Practise bars 1–4')).toBe('Notes · 100% · bars 1–4');
    expect(await fail()).toEqual(['Play at 80%', 'Switch to Rhythm', 'Song settings', 'Play again', 'Back to the whole song']);
    // One detour leads to the next, and the way back stays the same.
    expect(await follow('Play at 80%')).toBe('Notes · 80% · bars 1–4');
    await page.press('Pause');
    await page.press('Finish this run');
    expect(await page.text('.stage-results .button.answer')).toBe('Back to the whole song');
    expect(await follow('Back to the whole song')).toBe('Notes · 100%');
    // The whole song again, so there is nothing left to go back to.
    expect((await fail()).slice(-2)).toEqual(['Song settings', 'Play again']);
    expect(await follow('Switch to Rhythm')).toBe('Rhythm · 100%');
    await page.press('Pause');
    await page.press('Finish this run');
    expect(await page.text('.stage-results .button.answer')).toBe('Back to Notes');
    expect(await follow('Back to Notes')).toBe('Notes · 100%');
  }, 90_000);

  /** At the corrections of a recording, unfolded. */
  const correct = async (size: [number, number]) => {
    await enter(size);
    await give('Small riff.wav');
    await page.until('document.querySelector("#stage-song")', 20_000);
    await page.rest();
    await page.evaluate(`[...document.querySelectorAll('.stage-setup summary')].at(-1).click()`);
    await page.rest();
  };
  /** Scrolls there first, as one does. */
  const reach = async (words: string) => {
    await page.evaluate(`[...document.querySelectorAll('.stage-setup button')].find((one) => [one.ariaLabel, one.innerText.trim()].includes(${quoted(words)})).scrollIntoView({ block: 'center' })`);
    await page.press(words);
  };
  const fix = (selector: string, text: string) => page.evaluate(`(() => { const field = document.querySelector(${quoted(selector)}); field.focus(); field.select(); })()`)
    .then(() => page.type(text)).then(() => page.key('Enter')).then(page.rest);
  /** What is kept of the corrections on this device. */
  const kept = () => page.evaluate<{ bpm: number; offset: number; notes: Record<string, { time?: number; key?: number; removed?: boolean }> } | null>(
    `JSON.parse(localStorage.getItem('roadie.play-song.v1/chart/' + run.song.id))`);

  it('says at once that beat and notes of a recording are guessed', async () => {
    await correct(PHONE);
    expect(await page.text('.stage-results-title')).toMatch(/Beat and notes are guessed from the recording\./);
    await page.press('Songs');
    await give('Small tune.mid');
    await page.until('document.querySelector("#stage-song")?.innerText === "Small tune"');
    expect(await page.text('.stage-results-title')).not.toMatch(/guessed/);
  }, 60_000);

  it.each([['a computer', LARGE], ['a narrow phone', [320, 640] as [number, number]]] as const)('corrects a guessed song bar by bar, by ear, on %s', async (_, size) => {
    await correct([...size]);
    const { bpm, offset, parts } = await page.evaluate<{ bpm: number; offset: number; parts: { notes: { time: number }[] }[] }>('run.song');
    const bar = 240 / bpm;
    const inBar = (number: number) => parts[0]!.notes.flatMap(({ time }, i) => time >= offset + (number - 1) * bar && time < offset + number * bar ? [i] : []);
    const beats = () => page.evaluate<number[]>(`[...document.querySelectorAll('.stage-edit-row input')].map((field) => Number(field.value))`);
    expect(inBar(1).length).toBeGreaterThan(1);
    expect(await beats()).toHaveLength(inBar(1).length);
    await reach('Bar: more');
    const [first] = inBar(2);
    expect(await beats()).toHaveLength(inBar(2).length);
    for (const beat of await beats()) expect(beat >= 1 && beat < 5).toBe(true);
    expect(await page.evaluate('document.querySelector(".stage-player").scrollWidth <= innerWidth')).toBe(true);

    // One hears the bar at once, and sees which note is which.
    const playing = () => page.evaluate<string[]>(`[...document.querySelectorAll('.stage-listen .button-label')].map((one) => one.innerText)`);
    await reach('Hear the notes');
    await page.until('document.querySelector(".stage-edit-row[data-sounding]")', 10_000);
    expect(await page.evaluate('[run.chart.first, run.chart.level, run.from === run.chart.countIn]')).toEqual([2, 3, true]);
    expect(await playing()).toEqual(['Hear the beat', 'Stop']);
    await page.until(`[...document.querySelectorAll('.stage-edit-row')].at(-1).matches('[data-sounding]')`, 10_000);
    await page.until(`![...document.querySelectorAll('.stage-listen .button-label')].some((one) => one.innerText === 'Stop')`, 10_000);
    expect(await page.has('.stage-edit-row[data-sounding]')).toBe(false);
    // The beat alone, and a second press ends it.
    await reach('Hear the beat');
    await page.until('run.chart.level === 0');
    await page.press('Stop');
    expect(await playing()).toEqual(['Hear the beat', 'Hear the notes']);

    await fix('.stage-edit-row input', '2.5');
    expect((await kept())!.notes[first!]!.time).toBeCloseTo(offset + bar + (1.5 * bar) / 4, 5);
    // It stays where it was in the list, and in its bar.
    expect((await beats())[0]).toBe(2.5);
    await fix('.stage-edit-row input', '9');
    expect((await beats())[0]).toBe(4.99);
    expect(await page.text('.stage-setup details:last-of-type summary')).toBe('Put right what was misheard · 1 correction');
  }, 60_000);

  it('brings dropped corrections back, also another day', async () => {
    await correct(PHONE);
    await reach('Remove note 1');
    const removed = await kept();
    expect(Object.values(removed!.notes)).toEqual([{ removed: true }]);
    await reach('Drop 1 correction');
    expect(await kept()).toBeNull();
    expect(await page.has('[aria-label="Remove note 1"]')).toBe(true);
    await reach('Songs');
    await give('Small riff.wav');
    await page.until('document.querySelector("#stage-song")', 20_000);
    await page.evaluate(`[...document.querySelectorAll('.stage-setup summary')].at(-1).click()`);
    await page.rest();
    await reach('Bring back 1 correction');
    expect(await kept()).toEqual(removed);
    expect(await page.has('[aria-label="Restore note 1"]')).toBe(true);
  }, 60_000);

  it('measures how late the microphone is, and then takes the same playing as in time', async () => {
    await enter(PHONE);
    await example();
    await page.evaluate('plugIn()');
    await choose('Microphone');
    await page.evaluate('run.buffer = null');
    await reach('Measure with eight clicks');
    await page.until('run.buffer', 10_000);
    expect(await page.evaluate('clicks().length')).toBe(8);
    await page.evaluate('pluckAt(clicks(), 0.17)');
    // Whatever else is chosen in the meantime holds.
    await choose('Rhythm');
    await page.until('/[2-6] of 8/.test(document.querySelector(".stage-settings").innerText)', 10_000);
    await page.until('/^Set to/.test(document.querySelector(".stage-settings [role=status]").innerText)', 10_000);
    const latency = Number(await page.evaluate('document.querySelector(".stage-settings input[type=range]").value'));
    // One that a busy browser holds up is a slip, and does not count.
    expect(await page.text('.stage-settings [role=status]')).toMatch(new RegExp(`^Set to ${latency} ms, from [4-8] plucks\\.$`));
    // Late by as much as was played, give or take, and by what the way through the browser takes.
    expect(latency).toBeGreaterThanOrEqual(155);
    expect(latency).toBeLessThan(300);
    expect(await page.evaluate('strings.out.stream.getTracks().every((track) => track.readyState === "ended")')).toBe(true);
    expect(await page.evaluate(`[...document.querySelectorAll('.stage-choices :checked')].map((one) => one.parentElement.querySelector('b').innerText)`)).toEqual(['Rhythm', 'Microphone or line input']);

    await page.evaluate('run.buffer = null');
    await page.press('Start playing');
    await page.until('run.buffer && document.querySelector(".stage-count")', 10_000);
    // So late that without the measured value not one of them would count.
    await page.evaluate('pluckAt(run.chart.cues.slice(0, 5).map(({ time }) => time), 0.17)');
    await page.until('/^4 /.test(document.querySelector(".stage-streak")?.innerText)', 10_000);
  }, 60_000);

  it('says after each round of a loop how it went', async () => {
    await enter(PHONE);
    await give('Small tune.mid');
    await page.until('document.querySelector("#stage-song")');
    expect(await focused()).toBe('stage-song');
    await page.evaluate('document.querySelector(".stage-setup details summary").click()');
    await page.evaluate('document.querySelector(".stage-check input").click()');
    await start();
    expect(await page.text('.stage-run-options')).toBe('Notes · 100% · repeating');
    await page.press('Pause');
    await page.evaluate('window.score = notes()');
    await page.press('Resume');
    await page.evaluate('perform(score)');
    await page.until('/last 100%, best 100%/.test(document.querySelector(".stage-streak").innerText)', 10_000);
    expect(await page.text('.stage-count')).toBe('4');
    expect(await bests()).toBe(1);
    // Stopped in the middle of the next round, the last full one is what counts.
    await page.press('Pause');
    await page.press('Finish this run');
    expect(await page.text('.stage-results-score')).toMatch(/^100%/);
  }, 60_000);

  it('asks whether a file with another name is the song, instead of turning it down', async () => {
    await enter(PHONE);
    await page.send('Page.setInterceptFileChooserDialog', { enabled: true });
    const title = await page.text('[aria-labelledby=stage-hits] .row b');
    await page.tap('[aria-labelledby=stage-hits] .row');
    await give('track03.mid');
    await page.until('document.querySelector("[aria-labelledby=stage-hits] [role=alert]")');
    const question = await page.text('[aria-labelledby=stage-hits] [role=alert]');
    expect(question).toContain('“track03”');
    expect(question).toContain(title);
    await page.press('Use it anyway');
    await page.until('document.querySelector("#stage-song")');
    expect(await page.text('#stage-song')).toBe('track03');
  }, 60_000);

  it.each([['your-music', 'file'], ['hits', 'suggestion']])('says what became of a file in sight of whoever chose it (%s)', async (list) => {
    await enter(LANDSCAPE);
    await page.send('Page.setInterceptFileChooserDialog', { enabled: true });
    // The row stands at the lower edge of the window, and what is said about it comes below.
    const row = `[aria-labelledby=stage-${list}] .stage-source-list > .row:last-child`;
    await page.evaluate(`document.querySelector('${row}').scrollIntoView({ block: 'end' })`);
    await page.tap(row);
    await give('Broken.mid', [1, 2, 3]);
    await page.until('document.querySelector(".stage-sources .problem")');
    await page.rest();
    expect(await page.evaluate('isFree(document.querySelector(".stage-sources .problem"))')).toBe(true);
  }, 60_000);

  it('gives the lanes and the neck the room of a phone on its side', async () => {
    await enter(LANDSCAPE);
    await example();
    await start();
    const [lanes, neck] = await page.evaluate<[number, number]>(`['.stage-highway', '.stage-run canvas.neck'].map((one) => { const { top, bottom } = boxOf(one); return bottom - top; })`);
    expect(lanes).toBeGreaterThan(120);
    // About 20 px from string to string.
    expect(neck).toBeGreaterThan(160);
    await page.press('Pause');
    const tops = await page.evaluate<number[]>(`[...document.querySelectorAll('.stage-pause button')].map((one) => one.getBoundingClientRect().top)`);
    expect(new Set(tops).size).toBe(1);
    expect(await page.evaluate('boxOf(".stage-pause").top >= boxOf(".stage-run-status").bottom - 1')).toBe(true);
    expect(await page.evaluate(`[...document.querySelectorAll('.stage-pause button')].every(isFree)`)).toBe(true);
  }, 60_000);

  it.each([['phone', PHONE], ['narrow phone', [320, 640] as [number, number]]] as const)('shows a long verdict in full on a %s', async (_, size) => {
    await enter([...size]);
    await example();
    await start();
    // In the count-in the line also says how the part was moved.
    expect(await page.evaluate(`boxOf('.stage-verdict').right <= boxOf('.stage-run-status small').left && boxOf('.stage-run-status').bottom <= boxOf('.stage-highway').top + 1`)).toBe(true);
    await page.until('document.querySelector(".stage-streak")', 15_000);
    const whole = await page.evaluate<boolean[]>(`['Wrong note, G#2 was due', 'Right note, too early'].map((words) => {
      const verdict = document.querySelector('.stage-verdict');
      const before = verdict.textContent;
      verdict.firstChild.data = words;
      const { left, right } = boxOf('.stage-verdict');
      const isWhole = verdict.scrollWidth <= verdict.clientWidth + 1 && left >= boxOf('.stage-run-position').right && right <= boxOf('.stage-streak').left + 1
        && boxOf('.stage-run-status').bottom <= boxOf('.stage-highway').top + 1;
      verdict.firstChild.data = before;
      return isWhole;
    })`);
    expect(whole).toEqual([true, true]);
  }, 60_000);
});
