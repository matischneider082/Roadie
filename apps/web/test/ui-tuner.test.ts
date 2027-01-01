/** What the tuner says and draws, partly with the real tuner behind it. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AudioState } from '../src/core/audio';
import { emptyReading } from '../src/core/ear';
import type { MidiLink } from '../src/core/midi';
import { STATUS_LEN } from '../src/core/status';
import { TunerHost, type TunerReading, type TunerState } from '../src/core/tuner';
import { centsX, freshness, pictureKey, scaleShape, stringY, windings } from '../src/ui/tuner/drawScale';
import { asksForMicrophone, distance, heardFrom, instruction, SteadyWords, stringWords, trouble, unlessSure } from '../src/ui/tuner/words';
import { palette, stringColor } from '../src/ui/controls/palette';
import { drawScale, type ScalePicture } from '../src/ui/tuner/drawScale';
import { DifferentKeys, inLines, inOne, Speaker } from '../src/ui/tuner/words';
import { coreModule } from './support/core';

const reading = (change: Partial<TunerReading>): TunerReading => ({ ...emptyReading(), ...change });

describe('instructions', () => {
  const live = (count: number) => emptyReading().strings.map((s, i) => ({ ...s, live: i < count }));

  it('are a word or two for every state', () => {
    expect(instruction(reading({}), 'auto').word).toBe('Pluck a string');
    expect(instruction(reading({}), { string: 3 }).word).toBe('Pluck this string');
    expect(instruction(reading({}), 'chromatic').word).toBe('Play one note');
    expect(instruction(reading({ strings: live(6) }), 'auto').word).toBe('Let them ring');
    expect(instruction(reading({ state: 'off', turn: 'Tighten' }), 'auto').word).toBe('Tighten');
    expect(instruction(reading({ state: 'close' }), 'auto').word).toBe('Almost');
    expect(instruction(reading({ state: 'inTune' }), 'auto').word).toBe('In tune');
    expect(instruction(reading({ state: 'inTune', allInTune: true }), 'auto').word).toBe('All six are in tune');
    expect(instruction(reading({ allInTune: true }), 'auto').word).toBe('All six are in tune');
  });
  it('only suggest strumming where all strings can be told apart', () => {
    expect(instruction(reading({}), 'auto').detail).toMatch(/strum/);
    expect(instruction(reading({ source: 'microphone' }), 'auto').detail).toBe('');
  });
  it('forget what the guitar said once the microphone listens', () => {
    const old = reading({ state: 'off', turn: 'Loosen', hint: 'Use a microphone.' });
    expect(instruction(heardFrom('microphone', old), 'auto').word).toBe('Pluck a string');
    expect(heardFrom('guitar', old)).toBe(old);
  });
  it('name no string before it is known which string is which', () => {
    const wrong = reading({ state: 'off', string: 2, turn: 'Loosen', strings: live(6).map((s) => ({ ...s, known: true, inTune: true })) });
    expect(unlessSure(wrong, true)).toBe(wrong);
    const unsure = unlessSure(wrong, false);
    expect(unsure.string).toBe(0);
    expect(unsure.strings.every((s) => stringWords(s) === 'Not heard yet' && !s.live)).toBe(true);
    for (const choice of ['auto', 'chromatic', { string: 3 }] as const) {
      expect(instruction(unsure, choice)).toEqual({
        word: 'Play a few notes first',
        detail: 'They show the tuner which string is which.',
      });
    }
    // Nothing arrives at all, which is worth more words than that.
    const silent = reading({ hint: 'Nothing heard yet. Check the guitar, or use the microphone.' });
    expect(asksForMicrophone(unlessSure(silent, false))).toBe(true);
  });
  it('make a headline of a hint that starts with a short sentence', () => {
    expect(instruction(reading({ hint: 'Nothing heard yet. Tighten it a little.' }), 'auto')).toEqual({
      word: 'Nothing heard yet',
      detail: 'Tighten it a little.',
    });
    const long = 'Move the switch on the guitar to II, so that each string can be heard on its own.';
    expect(instruction(reading({ hint: long }), 'auto')).toEqual({ word: '', detail: long });
    expect(instruction(reading({ state: 'off', turn: 'Loosen', hint: long }), 'auto')).toEqual({ word: 'Loosen', detail: long });
  });
  it('do not flicker at the edge of being in tune', () => {
    const words = new SteadyWords();
    expect(words.settle('Tighten', 5, 0)).toBe('Tighten');
    for (let frame = 1; frame < 60; frame++) {
      expect(words.settle(frame % 4 === 0 ? 'Almost' : 'Tighten', 5, frame * 16)).toBe('Tighten');
    }
    words.settle('Almost', 5, 1000);
    expect(words.settle('Almost', 5, 1130)).toBe('Almost');
    expect(words.settle('In tune', 5, 1140)).toBe('In tune');
    expect(words.settle('Loosen', 4, 1150)).toBe('Loosen');
  });
  it('never put a headline over the sentence of another one', () => {
    const steady = new SteadyWords();
    const shown = (hint: string, now: number) => inLines(steady.settle(inOne(instruction(reading({ hint }), 'auto')), 0, now));
    const first = { word: 'Play a few notes first', detail: 'They show the tuner which string is which.' };
    expect(shown('Play a few notes first. They show the tuner which string is which.', 0)).toEqual(first);
    expect(shown('', 16)).toEqual(first);
    expect(shown('', 160)).toEqual({ word: 'Pluck a string', detail: 'Or strum all six to see which ones need you.' });
    // Without a sentence there is nothing to wait for.
    expect(inOne(instruction(reading({ state: 'inTune' }), 'auto'))).toBe('In tune');
  });
  it('say what comes of a string that is held before the strings are known', () => {
    expect(instruction(unlessSure(reading({}), false, 5), { string: 5 })).toEqual({
      word: 'Play a few notes first',
      detail: 'They show the tuner which string is which. After that you tune string 5.',
    });
  });
  it('name the string that was heard instead of the held one, also while that one still rings', () => {
    const hint = 'That was string 5. Pluck the chosen string, or let the tuner choose.';
    const words = { word: 'That was string 5', detail: 'Pluck the chosen string, or let the tuner choose.' };
    expect(instruction(reading({ hint }), { string: 1 })).toEqual(words);
    expect(instruction(reading({ state: 'off', string: 1, hint }), { string: 1 })).toEqual(words);
    // The core may know for a moment that it is off, but not yet which way.
    expect(instruction(reading({ state: 'off', string: 1 }), { string: 1 })).toEqual({ word: 'Almost', detail: '' });
  });
  it('are read aloud with the string and the distance: at once when that is news, otherwise now and then', () => {
    const speaker = new Speaker();
    const say = (change: Partial<TunerReading>, now: number) => speaker.say(reading(change), instruction(reading(change), 'auto'), now);
    const flat = (string: number, letter: string, cents: number) => ({ state: 'off', turn: 'Tighten', string, cents, note: { letter, accidental: '', octave: 3 } }) as const;
    expect(say({}, 0)).toBe('Pluck a string. Or strum all six to see which ones need you.');
    // A string that has just been plucked still wavers.
    expect(say(flat(5, 'A', -19), 1000)).toMatch(/^Pluck a string/);
    say(flat(5, 'A', -14), 1300);
    expect(say(flat(5, 'A', -14), 1500)).toBe('String 5, A, 14 cents low, tighten.');
    // The same advice about another string.
    say(flat(4, 'D', -31), 1600);
    expect(say(flat(4, 'D', -31), 2100)).toBe('String 4, D, 31 cents low, tighten.');
    // While somebody turns the peg, no more than can be listened to.
    expect(say(flat(4, 'D', -28), 2600)).toBe('String 4, D, 31 cents low, tighten.');
    expect(say(flat(4, 'D', -12), 4200)).toBe('String 4, D, 12 cents low, tighten.');
    expect(say({ ...flat(4, 'D', 0.4), state: 'inTune', turn: '' }, 4300)).toBe('String 4, D, in tune.');
    // A string that has died away is no news.
    expect(say({}, 9000)).toBe('String 4, D, in tune.');
    expect(say({ hint: 'Nothing heard yet. Check the cable.' }, 19_000)).toBe('Nothing heard yet. Check the cable.');
  });
  it('are read aloud without a string where any note counts, and with a reason where there is one', () => {
    const speaker = new Speaker();
    const say = (change: Partial<TunerReading>, now: number) => speaker.say(reading(change), instruction(reading(change), 'chromatic'), now);
    const sharp = { state: 'off', turn: 'Loosen', cents: 12, note: { letter: 'C', accidental: '\u266f', octave: 4 } } as const;
    say(sharp, 0);
    expect(say(sharp, 500)).toBe('C sharp 4, 12 cents high, loosen.');
    const fretted = { state: 'off', string: 3, cents: 200, hint: 'That sounds like fret 2. Pluck the open string.' } as const;
    say(fretted, 600);
    expect(say(fretted, 1100)).toBe('Pluck the open string. That sounds like fret 2.');
  });
});

describe('numbers', () => {
  it('show no more than the source can tell', () => {
    expect(distance(-13.6, 'guitar')).toEqual({ number: '14', unit: 'cents low' });
    expect(distance(3.42, 'guitar')).toEqual({ number: '3', unit: 'cents high' });
    expect(distance(3.42, 'microphone')).toEqual({ number: '3.4', unit: 'cents high' });
    expect(distance(-21.4, 'microphone')).toEqual({ number: '21', unit: 'cents low' });
    expect(distance(-1.2, 'guitar')).toEqual({ number: '1', unit: 'cent low' });
  });
  it('are neither low nor high at zero', () => {
    expect(distance(-0.3, 'guitar')).toEqual({ number: '0', unit: 'cents' });
    expect(distance(0.02, 'microphone')).toEqual({ number: '0.0', unit: 'cents' });
  });
  it('count semitones where cents would be a riddle', () => {
    expect(distance(-99, 'guitar')).toEqual({ number: '1', unit: 'semitone low' });
    expect(distance(303, 'microphone')).toEqual({ number: '3', unit: 'semitones high' });
  });
  it('fit at the end of a string', () => {
    const string = (cents: number, more = {}) => stringWords({ ...emptyReading().strings[0]!, known: true, cents, ...more });
    expect(string(0, { known: false })).toBe('Not heard yet');
    expect(string(1.4, { inTune: true })).toBe('In tune');
    expect(string(-12.4)).toBe('12 low');
    expect(string(64)).toBe('64 high');
    expect(string(0.3)).toBe('1 high');
    expect(string(-104)).toBe('1 semitone low');
    expect(string(303)).toBe('3 semitones high');
  });
});

describe('the scale', () => {
  const place = { nut: 100, letters: 50, margin: 40, words: 128, size: 22 };
  const shape = scaleShape({ width: 1536, height: 344 }, place);

  it('has the target in the middle of the window, under the note, and keeps far readings at its ends', () => {
    expect(centsX(shape, 0)).toBe(768);
    expect(centsX(shape, 25) - 768).toBeCloseTo(768 - centsX(shape, -25));
    expect(centsX(shape, 300)).toBe(centsX(shape, 50));
    expect(centsX(shape, -300)).toBeGreaterThan(shape.nut + 30);
    expect(centsX(shape, 300)).toBeLessThan(shape.end - 30);
  });
  it('is the six strings, the high e at the top, each with room for a finger, also in the smallest window', () => {
    for (const [width, height] of [[1536, 344], [1180, 334]] as const) {
      const one = scaleShape({ width, height }, place);
      const ys = [1, 2, 3, 4, 5, 6].map((string) => stringY(one, string));
      ys.slice(1).forEach((y, i) => expect(y - ys[i]!).toBeGreaterThanOrEqual(48));
      expect(ys[0]).toBeGreaterThan(one.top);
      expect(ys[5]! + 16).toBeLessThan(one.bottom);
      // The marks of two strings never meet, and the words at the end have their room.
      expect(one.end + place.words).toBeLessThan(width - place.margin);
    }
  });
  it('has windings that move right as the strobe rises, without a jump at a full turn', () => {
    const [first, second] = windings(shape, 0) as [number, number];
    const step = second - first;
    // Windings are alike, so only their place within one of them can be seen.
    const phase = (turns: number) => ((((windings(shape, turns)[0]! - first) / step) % 1) + 1) % 1;
    const small = 0.02;
    expect(phase(small)).toBeGreaterThan(0.05);
    // With every picture at the fastest that the core lets it turn, 6 times a second, they move less than half a winding. More would look like going back.
    expect(phase(6 / 60)).toBeLessThanOrEqual(0.5 + 1e-9);
    for (const turns of [0, 0.2, 0.7]) expect(Math.cos(2 * Math.PI * phase(turns + 1))).toBeCloseTo(Math.cos(2 * Math.PI * phase(turns)), 5);
    for (const turns of [0, 0.03, 0.1, 0.17]) {
      const all = windings(shape, turns);
      expect(all[0]!).toBeLessThanOrEqual(shape.nut);
      expect(all.at(-1)! + step).toBeGreaterThanOrEqual(shape.end);
    }
  });
  it('is drawn again when something of it changed, and with less movement the strobe is nothing of it', () => {
    const key = (change: Partial<TunerReading>, calm = false) => pictureKey({ reading: reading(change), held: 0, anyNote: false, calm });
    const off = { state: 'off', string: 5, cents: -8 } as const;
    expect(key({ strobe: 0.4 })).toBe(key({}));
    expect(key({ ...off, strobe: 0.4 })).not.toBe(key(off));
    expect(key({ ...off, strobe: 0.4 }, true)).toBe(key(off, true));
    expect(key({ ...off, state: 'inTune' })).not.toBe(key(off));
    expect(pictureKey({ reading: reading(off), held: 5, anyNote: false, calm: false })).not.toBe(key(off));
  });
  it('fades with the string, but never quite away', () => {
    expect(freshness(0)).toBe(1);
    expect(freshness(2)).toBeLessThan(0.8);
    expect(freshness(60)).toBeCloseTo(0.3);
  });

  describe('on a phone', () => {
    /** Notes down what is drawn. Letters are as wide as those of the app are on average. */
    const draw = (width: number, height: number, change: Partial<ScalePicture>, onPhone = { nut: 46, letters: 18, margin: 16, words: 82, size: 15 }) => {
      const drawn: { does: string; values: number[]; text: string; color: string }[] = [];
      const own: Record<string, unknown> = { font: '', fillStyle: '', globalAlpha: 1, textAlign: '', textBaseline: '' };
      const widthOf = (text: string) => text.length * parseFloat(String(own.font).split(' ')[1]!) * (String(own.font).includes('Condensed') ? 0.365 : 0.5);
      const g = new Proxy(own, {
        get: (_, name: string) => {
          if (name in own) return own[name];
          if (name === 'measureText') return (text: string) => ({ width: widthOf(text) });
          return (...values: unknown[]) => {
            const text = name === 'fillText' ? String(values.shift()) : '';
            drawn.push({ does: name, values: [...(values as number[]), ...(text ? [widthOf(text)] : [])], text, color: String(own.fillStyle) });
          };
        },
      });
      vi.stubGlobal('devicePixelRatio', 1);
      drawScale(g as unknown as CanvasRenderingContext2D, scaleShape({ width, height }, onPhone), { reading: reading({}), held: 0, anyNote: false, calm: false, ...change });
      vi.unstubAllGlobals();
      return drawn;
    };
    const known = (cents: Record<number, number>) => emptyReading().strings.map((s, i) => ({ ...s, known: i + 1 in cents, cents: cents[i + 1] ?? 0 }));
    const SCALES: [number, number][] = [[374, 200], [304, 150], [612, 170], [436, 160]];

    it.each(SCALES)('gives the string that is tuned the largest mark, on clear ground, on a scale of %i x %i', (width, height) => {
      for (const cents of [-31, -8, 0, 22]) {
        const drawn = draw(width, height, { reading: reading({ state: 'off', string: 4, cents, strings: known({ 4: cents, 5: 18, 2: -40 }) }) });
        const marks = drawn.filter(({ does, color }) => does === 'arc' && color !== palette.ground);
        const mark = marks.find(({ color }) => color === stringColor(4))!;
        expect(mark.values[2], `${cents} cents`).toBeGreaterThanOrEqual(12);
        for (const other of marks) if (other !== mark) expect(other.values[2]).toBeLessThan(mark.values[2]!);
        // Neither the string nor its windings come nearer than 8 px.
        const [x, y, radius] = mark.values as [number, number, number];
        const string = drawn.filter(({ does, values: [, top, , tall] }) => (does === 'fillRect' || does === 'rect') && Math.abs(top! + tall! / 2 - y) < 1);
        expect(string.length).toBeGreaterThan(1);
        for (const { values: [left, , wide] } of string) expect(Math.max(left! - x, x - left! - wide!), `${cents} cents`).toBeGreaterThanOrEqual(radius + 7.5);
      }
    });
    it.each(SCALES)('keeps the arrow of a string that is far off clear of the string, on a scale of %i x %i', (width, height) => {
      const drawn = draw(width, height, { reading: reading({ state: 'off', string: 5, cents: -1100, strings: known({ 5: -1100 }) }) });
      const arrow = drawn.filter(({ does, color }) => (does === 'moveTo' || does === 'lineTo') && color === stringColor(5));
      const xs = arrow.map(({ values }) => values[0]!);
      expect(arrow.length).toBeGreaterThanOrEqual(3);
      expect(Math.max(...xs) - Math.min(...xs)).toBeGreaterThanOrEqual(20);
      const y = arrow[0]!.values[1]!;
      const string = drawn.filter(({ does, values: [, top, , tall], color }) => does === 'fillRect' && color === stringColor(5) && Math.abs(top! + tall! / 2 - y) < 1);
      for (const { values: [left, , wide] } of string) expect(left! > Math.max(...xs) + 7 || left! + wide! < Math.min(...xs) - 7).toBe(true);
    });
    it('ends its words where the others end, also after changing strings', () => {
      const words = (cents: Record<number, number>) =>
        draw(374, 200, { reading: reading({ strings: known(cents) }) }).filter(({ does, text, values: [x] }) => does === 'fillText' && x! > 250 && text !== 'High');
      expect(words({ 1: -200, 2: 5, 3: -1100, 4: 1200 }).map(({ text }) => text)).toEqual(['2 semitones low', '5 high', 'Far too low', 'Far too high', 'Not heard yet', 'Not heard yet']);
      for (const { text, values: [x, , wide] } of words({ 1: -200, 3: -1100, 4: 1200 })) expect(x! + wide!, text).toBeLessThanOrEqual(374 - 16 + 2);
    });
  });
});

describe('what is in the way', () => {
  const running: AudioState = { state: 'running' };
  const link = (state: MidiLink['state'], message?: string): MidiLink => ({ state, ports: [], message });
  const tuner = (change: Partial<TunerState>) => ({ source: 'guitar', mic: 'off', ...change }) as TunerState;

  it('is nothing while something can be heard', () => {
    expect(trouble(tuner({}), link('connected'), running)).toBeNull();
    expect(trouble(tuner({ source: 'microphone', mic: 'listening' }), link('none'), running)).toBeNull();
    expect(trouble(tuner({}), link('connected'), { state: 'starting' })).toBeNull();
  });
  it('without a guitar offers the microphone, never by itself', () => {
    for (const state of ['none', 'askPermission', 'busy', 'denied', 'unsupported'] as const) {
      const problem = trouble(tuner({}), link(state), running)!;
      expect(problem.remedies).toContain('useMicrophone');
      expect(problem.text).toBeTruthy();
    }
  });
  it('is a microphone that nobody has asked for yet', () => {
    const problem = trouble(tuner({ source: 'microphone', mic: 'off' }), link('none'), running)!;
    expect(problem).toMatchObject({ title: 'Tune with a microphone', remedies: ['useMicrophone', 'useGuitar'] });
    expect(problem.text).toMatch(/only listens while the tuner is open/);
  });
  it('asks for the microphone, and explains a refusal in the words of the core', () => {
    expect(trouble(tuner({ source: 'microphone', mic: 'asking' }), link('none'), running)).toMatchObject({
      title: 'Allow the microphone',
      remedies: ['useGuitar'],
    });
    expect(trouble(tuner({ source: 'microphone', mic: 'failed', message: 'Why.' }), link('none'), running)).toMatchObject({
      text: 'Why.',
      remedies: ['listenAgain', 'useGuitar'],
    });
  });
  it('is the sound, which the guitar needs and the microphone does not', () => {
    const failed: AudioState = { state: 'failed', message: 'No speakers.' };
    expect(trouble(tuner({}), link('connected'), failed)).toMatchObject({ text: 'No speakers.', remedies: ['start'] });
    expect(trouble(tuner({ source: 'microphone', mic: 'listening' }), link('connected'), failed)).toBeNull();
  });
  it('begins with what every guitar can do, and names the controller as the bar above does', () => {
    for (const state of ['none', 'askPermission', 'denied', 'unsupported'] as const) {
      expect(trouble(tuner({}), link(state), running)).toMatchObject({ title: 'Tune with a microphone' });
      expect(trouble(tuner({}), link(state), running)!.remedies[0]).toBe('useMicrophone');
    }
    expect(trouble(tuner({}), link('askPermission'), running)!.remedies).toEqual(['useMicrophone', 'allowGuitar']);
    expect(trouble(tuner({}), { ...link('busy'), name: 'Jamstik' }, running)).toMatchObject({ title: 'Jamstik is busy', remedies: ['start', 'useMicrophone'] });
    expect(trouble(tuner({}), link('busy'), running)).toMatchObject({ title: 'The MIDI controller is busy' });
    const all = (['none', 'askPermission', 'busy', 'denied', 'unsupported'] as const).map((state) => trouble(tuner({}), link(state), running)!);
    for (const { title, text } of all) expect(`${title} ${text}`).not.toMatch(/USB|your guitar/);
  });
  it('is a controller without strings, for which there is the microphone', () => {
    const problem = trouble(tuner({}), link('connected'), running, { isStringless: true })!;
    expect(problem.title).toBe('This controller has no strings to tune');
    expect(problem.remedies).toEqual(['anyNote']);
    expect(trouble(tuner({ source: 'microphone', mic: 'listening' }), link('connected'), running, { isStringless: true })).toBeNull();
  });
  it('is a microphone from which nothing comes', () => {
    const message = 'This microphone is completely silent. Check that it is not muted.';
    const inputs = [{ id: 'a', name: 'One' }, { id: 'b', name: 'Two' }];
    const silent = (more: Partial<TunerState>) => trouble(tuner({ source: 'microphone', mic: 'listening', message, ...more }), link('none'), running);
    expect(silent({ inputs })).toMatchObject({ title: 'This microphone is silent', remedies: ['chooseMicrophone'] });
    expect(silent({ inputs: [] })).toMatchObject({ title: 'This microphone is silent', remedies: [] });
    // It still hears something here, and says so in small print.
    expect(silent({ message: 'This browser is altering the sound, so readings may wander.', inputs })).toBeNull();
  });
  it('is the song, for the microphone and whoever may stop it', () => {
    const listening = tuner({ source: 'microphone', mic: 'listening' });
    expect(trouble(listening, link('none'), running, { isPlaying: true, mayStop: true })).toMatchObject({ title: 'Stop the song first', remedies: ['stopSong'] });
    expect(trouble(listening, link('none'), running, { isPlaying: true, mayStop: false })).toBeNull();
    expect(trouble(tuner({}), link('connected'), running, { isPlaying: true, mayStop: true })).toBeNull();
  });
  it('is told from a guitar by more different notes than that has strings', () => {
    const keys = new DifferentKeys();
    const down = (...held: number[]) => held.reduce((words, key) => words.map((word, i) => (i === key >> 5 ? (word | (1 << (key & 31))) >>> 0 : word)), [0, 0, 0, 0]);
    for (const open of [40, 45, 50, 55, 59, 64, 64, 64, 40, 40]) {
      keys.hear(down(open));
      expect(keys.hear(down())).toBe(false);
    }
    expect(keys.hear(down(60, 64))).toBe(true);
    expect(keys.hear(down())).toBe(true);
  });
});

describe('an own tuning', () => {
  const kept = new Map<string, string>();
  /** As after opening the page again. */
  const open = async () => {
    vi.resetModules();
    return import('../src/ui/tuner/ownTuning');
  };
  beforeEach(() => {
    kept.clear();
    vi.stubGlobal('localStorage', { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => kept.set(key, value) });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('is kept while a ready one is tried, and the last one counts', async () => {
    const { keepOwn, ownTuning } = await open();
    expect(ownTuning()).toBeNull();
    keepOwn([64, 59, 55, 50, 45, 36]);
    keepOwn([64, 59, 55, 50, 45, 38]);
    keepOwn([64, 59, 55, 50, 45, 40]);
    expect(ownTuning()).toEqual([64, 59, 55, 50, 45, 36]);
    keepOwn([62, 59, 55, 50, 43, 36]);
    expect(ownTuning()).toEqual([62, 59, 55, 50, 43, 36]);
    expect((await open()).ownTuning()).toEqual([62, 59, 55, 50, 43, 36]);
  });
  it('is at least kept until the page is closed where the browser remembers nothing', async () => {
    const refuse = () => {
      throw new Error('blocked');
    };
    vi.stubGlobal('localStorage', { getItem: refuse, setItem: refuse });
    const { keepOwn, ownTuning } = await open();
    keepOwn([64, 59, 55, 50, 45, 36]);
    expect(ownTuning()).toEqual([64, 59, 55, 50, 45, 36]);
    expect((await open()).ownTuning()).toBeNull();
  });
  it('is nothing if what this device remembers is no tuning', async () => {
    for (const nonsense of ['', '{', 'null', '[1, 2]', '[64, 59, 55, 50, 45, "a"]', '[64, 59, 55, 50, 45, 400]', '[64, 59, 55, 50, 45, 3.5]', '[64, 59, 55, 50, 45, 38]']) {
      (await open()).keepOwn([64, 59, 55, 50, 45, 36]);
      for (const key of kept.keys()) kept.set(key, nonsense);
      expect((await open()).ownTuning(), nonsense).toBeNull();
    }
  });
});

describe('with the real tuner', () => {
  let clock = 100;
  let tuner: TunerHost;
  beforeEach(() => {
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {} });
    vi.stubGlobal('navigator', {});
    vi.spyOn(performance, 'now').mockImplementation(() => clock * 1000);
    tuner = new TunerHost(coreModule);
  });
  afterEach(() => {
    tuner.dispose();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });
  /** The guitar with its switch on II, plucking the low E `cents` off, or silent. */
  const listen = (seconds: number, cents: number | null) => {
    for (const end = clock + seconds; clock < end; ) {
      clock += 1 / 60;
      const block = new Float64Array(STATUS_LEN);
      block[9] = 1;
      block[10] = 1;
      if (cents !== null) {
        block[5 + (40 >> 5)] = 2 ** (40 & 31);
        block.set([1, 40, 0, 30, (cents + Math.sin(clock * 50) / 5) / 100, 1], 45 + 5 * 6);
      }
      tuner.hearGuitar(block);
      tuner.reading;
    }
  };

  it('tells a flat string from a tuned one', async () => {
    await tuner.open('guitar');
    listen(1.5, -14);
    expect(instruction(tuner.reading, 'auto').word).toBe('Tighten');
    expect(distance(tuner.reading.cents, tuner.reading.source)).toEqual({ number: '14', unit: 'cents low' });
    listen(2, 0.5);
    expect(instruction(tuner.reading, 'auto').word).toBe('In tune');
    expect(stringWords(tuner.reading.strings[5]!)).toBe('In tune');
    expect(stringWords(tuner.reading.strings[0]!)).toBe('Not heard yet');
  });
  it('offers the microphone when the guitar stays silent', async () => {
    await tuner.open('guitar');
    listen(2, null);
    expect(asksForMicrophone(tuner.reading)).toBe(false);
    listen(10, null);
    expect(tuner.reading.hint).toMatch(/microphone/);
    expect(asksForMicrophone(tuner.reading)).toBe(true);
    expect(instruction(tuner.reading, 'auto').word).toBe('Nothing heard yet');
  });
});
