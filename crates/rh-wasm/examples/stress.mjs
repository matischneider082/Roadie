/**
 * The browser's core under everything at once, called the way the AudioWorklet calls it: sixteen tracks with
 * full pedalboards, seven guests who strum and bend, a guitar, a knob turned sixty times a second, and
 * somebody who keeps changing tempo and cycle, stopping, recording and jumping. Without a sound.
 *
 *   node scripts/build-wasm.mjs
 *   node crates/rh-wasm/examples/stress.mjs [minutes] [seed] [file.wasm]
 *
 * `crates/rh-engine/examples/stress.rs` does the same natively and also watches the heap. Here everything
 * happens on one thread, sounds are built between two blocks, and what is watched is how much memory that
 * takes in the end.
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const [minutes = 2, seed = 1] = process.argv.slice(2, 4).map(Number);
const file = process.argv[4] ?? fileURLToPath(new URL('../../../apps/web/public/roadie.wasm', import.meta.url));

const RATE = 48_000;
/** What a worklet renders at a time, and how often it is given something to do here. */
const QUANTUM = 128;
const QUANTA_PER_STEP = 4;
const STEPS_PER_SEC = RATE / QUANTUM / QUANTA_PER_STEP;
const TRACKS = 16;
const GUESTS = 7;
const STRINGS = 6;
const PPQ = 960;
const ACT_SECS = 30;
/** Long enough for the slowest echo and hall to die away. */
const REST_SECS = 25;

// ---------------------------------------------------------------- the core

const { exports: core } = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(file)), {});
core.rh_init();
const memory = () => new Uint8Array(core.memory.buffer);
const read = (ptr, len) => new TextDecoder().decode(memory().slice(ptr >>> 0, (ptr >>> 0) + len));
const output = () => read(core.rh_out_ptr(), core.rh_out_len());

function fail(why) {
  console.error(`seed ${seed}: ${why}`);
  process.exit(1);
}
function call(what) {
  try {
    return what();
  } catch (error) {
    return fail(read(core.rh_panic_ptr(), core.rh_panic_len()) || error);
  }
}
function input(bytes) {
  const at = core.rh_alloc(bytes.length) >>> 0;
  memory().set(bytes, at);
  return bytes.length;
}

const engine = core.rh_engine_new(RATE);
function send(commands) {
  if (commands.length === 0) return;
  const bytes = new TextEncoder().encode(JSON.stringify(commands));
  if (call(() => core.rh_engine_commands(engine, input(bytes))) !== 0) fail(output());
}

// ---------------------------------------------------------------- chance

let state = seed >>> 0;
/** Mulberry32: small, and the same on every computer. */
function unit() {
  state = (state + 0x6d2b79f5) >>> 0;
  let t = state;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
}
const below = (n) => Math.floor(unit() * n);
const pick = (list) => list[below(list.length)];
/** True this many times a second, asked once per step. */
const rate = (perSec) => unit() < perSec / STEPS_PER_SEC;

// ---------------------------------------------------------------- the song

/** The sound with every part of the pedalboard switched on and turned up. */
const fullBoard = (patch, n) => ({
  ...patch,
  dirt: { kind: ['distortion', 'fuzz', 'overdrive'][n % 3], amount: 0.6, tone: 0.5 },
  shape: { amp: ['modern', 'stack', 'chime'][n % 3], low: 0.3, mid: -0.2, midHz: 900, high: 0.2, squash: 0.5, room: 0.6, width: 0.8 },
  motion: ['rotary', 'flanger', 'phaser', 'wah'][n % 4],
  bypass: {},
  macros: [0.6, 0.7, 0.7, 0.6, 0.6, 0.7],
});

/** Eight bars of chords, every note of them bent all along. */
function events(track) {
  const all = [];
  for (let beat = 0; beat < 32; beat++) {
    for (const [i, root] of [40, 47, 52, 56].entries()) {
      const note = beat * 4 + i + 1;
      const start = beat * PPQ + ((track * 60) % PPQ);
      const key = root + (track % 12) + (beat % 5);
      all.push({ tick: start, ev: { type: 'on', note, key, vel: 60 + ((beat * 7) % 60), string: i + 1 } });
      for (let step = 1; step < 24; step++) {
        all.push({ tick: start + step * 38, ev: { type: 'bend', note, semis: 0.4 * Math.sin(step * 0.7) } });
      }
      all.push({ tick: start + PPQ - 30, ev: { type: 'off', note } });
    }
  }
  const order = ({ ev }) => (ev.type === 'off' ? 0 : 1);
  return all.sort((a, b) => a.tick - b.tick || order(a) - order(b));
}

call(() => core.rh_catalog());
const sounds = JSON.parse(output()).patches.filter(({ category }) => category !== 'drums');
if (sounds.length < TRACKS) fail('not enough sounds');
const patches = Array.from({ length: TRACKS }, (_, i) => fullBoard(sounds[Math.floor((i * sounds.length) / TRACKS)], i));
const mix = (volume, pan = 0, mute = false) => ({ volume, pan, mute, solo: false });

send([
  ...patches.map((patch, i) => ({ type: 'putTrack', track: { id: i + 1, patch, mix: mix(0.4), events: events(i) } })),
  { type: 'setArmed', id: 1 },
  { type: 'setCycle', cycle: { on: true, start: 0, end: 32 * PPQ } },
  { type: 'play' },
]);

// ---------------------------------------------------------------- everybody

const held = Array.from({ length: GUESTS }, () => Array(STRINGS).fill(null));
const guitar = Array(STRINGS).fill(false);
let ids = 0;
let knob = 0;

function guest(player, tick, ev) {
  const chance = below(200);
  const hearing = chance === 0 ? 'before' : chance === 1 ? 'apart' : undefined;
  // A connection of its own for each: from next door to around the world.
  const late = player * 40 + 60 * unit();
  return { type: 'guest', player: player + 2, track: 2 + player * 2, tick: Math.max(0, tick - late), later: player >= 3, hearing, ev };
}

/** Six strings, struck about twice a second and bent some forty times a second each. */
function strum(player, step, tick, doing) {
  const strikes = (step + player * 9) % 45 === 0;
  for (let string = 0; string < STRINGS; string++) {
    if (held[player][string] !== null && (strikes || rate(0.3))) {
      doing.push(guest(player, tick, { type: 'off', note: held[player][string] }));
      held[player][string] = null;
    }
    if (strikes) {
      held[player][string] = ++ids;
      doing.push(guest(player, tick, { type: 'on', note: ids, key: 40 + string * 5 + below(8), vel: 40 + below(80), string: string + 1 }));
    }
    if (held[player][string] !== null && (step + string) % 2 === 0) {
      doing.push(guest(player, tick, { type: 'bend', note: held[player][string], semis: 2 * unit() - 1 }));
    }
  }
  if (rate(1 / 40)) {
    held[player].fill(null);
    doing.push({ type: 'guestLeft', player: player + 2 });
  }
}

/** Sixty times a second, a drag along one knob after another. Now and then another sound. */
function turnAKnob(step, doing) {
  const turnsBy = (at) => Math.floor((at * 60) / STEPS_PER_SEC);
  if (turnsBy(step) !== turnsBy(step + 1)) {
    knob++;
    const i = Math.floor(knob / 90) % TRACKS;
    const to = (knob % 90) / 90;
    const patch = patches[i];
    const kind = Math.floor(knob / 90 / TRACKS) % 3;
    if (kind === 0) patch.macros[1] = to;
    else if (kind === 1) patch.shape.mid = 2 * to - 1;
    else patch.bypass = { amp: to > 0.5 };
    doing.push({ type: 'setPatch', id: i + 1, patch });
  }
  if (rate(0.2)) {
    const [i, j] = [below(TRACKS), below(TRACKS)];
    [patches[i], patches[j]] = [patches[j], patches[i]];
    for (const at of [i, j]) doing.push({ type: 'setPatch', id: at + 1, patch: patches[at] });
  }
}

function changeTheSong(rolling, doing) {
  if (rate(0.5)) doing.push({ type: 'setTempo', bpm: 60 + below(140) });
  if (rate(0.2)) {
    const start = below(16) * PPQ;
    doing.push({ type: 'setCycle', cycle: { on: below(5) > 0, start, end: start + (1 + below(16)) * PPQ } });
  }
  if (rate(0.1)) doing.push({ type: 'seek', tick: below(32) * PPQ });
  if (rate(0.15)) doing.push({ type: pick(['record', 'record', 'punchOut', 'stop']) });
  else if (!rolling && rate(2)) doing.push({ type: 'play' });
  if (rate(1)) doing.push({ type: 'setMix', id: 1 + below(TRACKS), mix: mix(0.3 + 0.2 * unit(), unit() - 0.5, below(20) === 0) });
}

/** The host's own guitar, one channel for each string. */
function pluck(step) {
  for (let string = 0; string < STRINGS; string++) {
    const [channel, key] = [1 + string, 64 - 5 * string];
    if ((step + 7 * string) % 29 === 0) {
      guitar[string] = !guitar[string];
      call(() => core.rh_engine_midi(engine, (guitar[string] ? 0x90 : 0x80) | channel, key, 30));
    }
    if (guitar[string]) call(() => core.rh_engine_midi(engine, 0xe0 | channel, below(128), 64));
  }
}

/** Everybody lets go, or walks out, and the host presses Stop. */
function letGo() {
  const doing = [{ type: 'stop' }];
  for (const [player, notes] of held.entries()) {
    if (player % 2 === 1) doing.push({ type: 'guestLeft', player: player + 2 });
    else for (const note of notes) if (note !== null) doing.push(guest(player, 0, { type: 'off', note }));
    notes.fill(null);
  }
  for (const [string, down] of guitar.entries()) {
    if (down) call(() => core.rh_engine_midi(engine, 0x81 + string, 64 - 5 * string, 0));
    guitar[string] = false;
  }
  return doing;
}

// ---------------------------------------------------------------- the worklet

let reports = 0;
/** One step of sound with what belongs to it. Returns how many milliseconds it took and the loudest sample. */
function render(commands) {
  let ms = -performance.now();
  send(commands);
  let peak = 0;
  for (let i = 0; i < QUANTA_PER_STEP; i++) {
    call(() => core.rh_engine_process(engine, QUANTUM));
    // Listening is not the core's work.
    ms += performance.now();
    for (const side of [core.rh_engine_left(engine), core.rh_engine_right(engine)]) {
      for (const x of new Float32Array(core.memory.buffer, side, QUANTUM)) {
        if (!(Math.abs(x) <= 1)) fail(`a sample of ${x}`);
        peak = Math.max(peak, Math.abs(x));
      }
    }
    ms -= performance.now();
  }
  if (call(() => core.rh_engine_events(engine)) !== 0) fail(output());
  if (core.rh_out_len() > 0) reports++;
  return { ms: ms + performance.now(), peak };
}
function status() {
  const at = call(() => core.rh_engine_status(engine)) >>> 0;
  const block = memory().slice(at, at + core.rh_status_len() * 8);
  if (call(() => core.rh_status_json(input(block))) !== 0) fail(output());
  return JSON.parse(output());
}

const costs = [];
const sizes = [];
let most = 0;
let step = 0;
const stepMs = 1000 / STEPS_PER_SEC;
for (let secs = 0; secs < minutes * 60; secs += ACT_SECS + REST_SECS) {
  for (let i = 0; i < ACT_SECS * STEPS_PER_SEC; i++, step++) {
    const now = status();
    most = Math.max(most, now.voices);
    const doing = [];
    for (let player = 0; player < GUESTS; player++) strum(player, step, now.tick, doing);
    turnAKnob(step, doing);
    changeTheSong(now.state !== 'stopped', doing);
    pluck(step);
    costs.push(render(doing).ms / stepMs);
  }
  sizes.push(core.memory.buffer.byteLength / 2 ** 20);
  render(letGo());
  let peak = 0;
  for (let i = 0; i < REST_SECS * STEPS_PER_SEC; i++) ({ peak } = render([]));
  if (status().voices !== 0) fail('a note goes on after everybody has let go');
  if (peak > 1e-3) fail(`it is not quiet: ${peak}`);
  send([{ type: 'play' }]);
}

costs.sort((a, b) => a - b);
const at = (share) => `${(100 * costs[Math.floor((costs.length - 1) * share)]).toFixed(0)} %`;
const average = (100 * costs.reduce((a, b) => a + b, 0)) / costs.length;
console.log(`seed ${seed}: no panic, no note left after ${sizes.length} silences`);
console.log(`  ${ids} notes of guests, ${reports} batches of events, ${most} voices at most`);
console.log(`  share of a core while playing: average ${average.toFixed(0)} %, median ${at(0.5)}, 99 of 100 steps ${at(0.99)}, worst ${at(1)}`);
console.log(`  memory after each act: ${sizes.map((mb) => mb.toFixed(0)).join(', ')} MB`);
