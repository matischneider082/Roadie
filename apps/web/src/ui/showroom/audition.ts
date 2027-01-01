/**
 * A few notes of a sound, from an engine of their own, so that the song, what was captured and Undo stay as they
 * are. The sound is exactly the one a track would get: only what is played on it is chosen here.
 */
import type { EngineCmd, Patch } from '../../core/model';
import type { Core } from '../../core/wasm';
import { GUITARS } from './guitars';

const SECONDS = 3;
const FADE = 0.38;
/** The space between two strings, the same as in the model that swings with them. */
const STROKE = 0.036;
const BLOCK = 256;

/** Seconds from the start, seconds held, key, velocity, and the string from 6 to 1, or 0. */
type Note = readonly [at: number, held: number, key: number, vel: number, string: number];

const strum = (keys: readonly number[]): Note[] =>
  keys.map((key, i) => [i * STROKE, SECONDS, key, 78 - i * 2, keys.length - i]);
const inTurn = (keys: readonly number[], step: number): Note[] =>
  keys.map((key, i) => [i * step, i === keys.length - 1 ? 1.1 : step - 0.02, key, 74, 0]);

/** A spread E minor, so that the thick and the thin strings are heard together. */
const GUITAR = strum([40, 47, 52, 55, 59, 64]);
const OPEN_BASS = strum([28, 35, 40, 43]);
const BASS = inTurn([28, 35, 40, 43], 0.5);
/** Every wind instrument and every bow in Roadie reaches these. */
const MELODY = inTurn([60, 64, 67, 72], 0.5);
/** The chord and the two notes above it that Play has for hearing a sound. */
const KEYS: readonly Note[] = [
  [0, 1.9, 45, 62, 0],
  [0.12, 1.8, 52, 54, 0],
  [0.24, 1.7, 60, 58, 0],
  [0.36, 1.6, 64, 62, 0],
  [0.95, 0.4, 67, 70, 0],
  [1.4, 1.2, 69, 76, 0],
];
/** One bar: kick, snare and hi-hat. */
const DRUMS: readonly Note[] = [
  ...[0, 1, 2, 3, 4, 5, 6, 7].map((eighth): Note => [eighth * 0.3, 0.1, 42, eighth % 2 ? 52 : 70, 0]),
  ...[0, 3, 4].map((eighth): Note => [eighth * 0.3, 0.1, 36, 92, 0]),
  ...[2, 6].map((eighth): Note => [eighth * 0.3, 0.1, 38, 88, 0]),
];

function phrase({ category, layers, play }: Patch): readonly Note[] {
  if (category === 'drums') return DRUMS;
  if (category === 'guitar') return GUITAR;
  if (category === 'bass') return layers[0]?.voice.type === 'plucked' && !play.mono ? OPEN_BASS : BASS;
  return category === 'leads' || play.mono ? MELODY : KEYS;
}

/** Left and right, faded out at the end. */
export function renderAudition(core: Core, patch: Patch, rate: number, bpm: number): [Float32Array<ArrayBuffer>, Float32Array<ArrayBuffer>] {
  // A sound that waits for the player's own guitar would be silent here.
  const layers = patch.layers.map((layer) =>
    layer.voice.type === 'live' ? { ...layer, voice: { type: 'plucked' as const, ...GUITARS[0]!.voice } } : layer,
  );
  const commands: EngineCmd[] = [
    { type: 'setTempo', bpm },
    { type: 'putTrack', track: { id: 1, patch: { ...patch, layers }, mix: { volume: 0.74, pan: 0, mute: false, solo: false }, events: [] } },
    { type: 'setArmed', id: 1 },
  ];
  const { fn } = core;
  const handle = fn.rh_engine_new(rate);
  const sides: [Float32Array<ArrayBuffer>, Float32Array<ArrayBuffer>] = [new Float32Array(rate * SECONDS), new Float32Array(rate * SECONDS)];
  const total = sides[0].length;
  const due = phrase({ ...patch, layers })
    .flatMap(([at, held, key, vel, string], i) => [
      { at, act: () => fn.rh_engine_touch_on(handle, i + 1, key, vel, string) },
      { at: at + held, act: () => fn.rh_engine_touch_off(handle, i + 1) },
    ])
    .sort((a, b) => a.at - b.at);
  try {
    core.data((engine) => engine.rh_engine_commands(handle, core.inputJson(commands)));
    for (let done = 0; done < total; done += BLOCK) {
      while (due.length > 0 && done >= due[0]!.at * rate) due.shift()!.act();
      const block = fn.rh_engine_process(handle, Math.min(BLOCK, total - done));
      // Read both before the next block can grow the memory they are in.
      [fn.rh_engine_left(handle), fn.rh_engine_right(handle)].forEach((at, side) => {
        const samples = new Float32Array(fn.memory.buffer, at, block);
        for (let i = 0; i < block; i++) {
          sides[side]![done + i] = samples[i]! * 0.84 * Math.min(1, (total - done - i) / (rate * FADE));
        }
      });
    }
    return sides;
  } finally {
    fn.rh_engine_free(handle);
  }
}
