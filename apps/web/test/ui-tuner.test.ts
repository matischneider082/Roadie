/** What the tuner says and draws, partly with the real tuner behind it. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AudioState } from '../src/core/audio';
import { emptyReading } from '../src/core/ear';
import type { MidiLink } from '../src/core/midi';
import { STATUS_LEN } from '../src/core/status';
import { TunerHost, type TunerReading, type TunerState } from '../src/core/tuner';
import { centsX, freshness, pictureKey, scaleShape, stringY, windings } from '../src/ui/tuner/drawScale';
import { asksForMicrophone, distance, heardFrom, instruction, SteadyWords, stringWords, trouble, unlessSure } from '../src/ui/tuner/words';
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
