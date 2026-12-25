/** What crosses the WebAssembly border must mean the same on both sides. */
import { describe, expect, test } from 'vitest';
import type { Action, EngineStatus, Patch, SessionView } from '../src/core/model';
import { CoreCrash, PREVIEW_TOUCH, SessionCore } from '../src/core/session';
import { emptyStatus, heldKeys, readStatus, STATUS_LEN } from '../src/core/status';
import { coreModule, TestRig } from './support/core';
import { Core } from '../src/core/wasm';

test('TypeScript reads a status block exactly as Rust wrote it', () => {
  const core = new Core(coreModule);
  const block = new Float64Array(STATUS_LEN);
  block.set([3, 12345.5, 2, 0.25, 0.75, 0xffffffff, 1, 0x80000000, 5, 2, 1, 0.5, 33]);
  for (let i = 0; i < 16; i++) block.set([i + 1, i / 32], 13 + i * 2);
  for (let i = 0; i < 6; i++) block.set([i % 2, 64 - i, i, 100 + i, i / 4, i / 8], 45 + i * 6);
  block.set([48, 1], 81);

  expect(core.fn.rh_status_json(core.input(new Uint8Array(block.buffer)))).toBe(0);
  const fromRust = JSON.parse(new TextDecoder().decode(core.output())) as EngineStatus;
  const here = emptyStatus();
  readStatus(block, here);
  expect(here).toEqual(fromRust);
  expect([here.bendRange, here.highFirst]).toEqual([48, true]);
  expect(heldKeys(here).slice(-3)).toEqual([95, 96, 98]);
});

describe('view changes', () => {
  /** Repeatable "random" numbers. */
  const dice = (seed: number) => () => (seed = (seed * 16807) % 2147483647) / 2147483647;

  function randomAction(view: SessionView, sounds: Patch[], roll: () => number): Action {
    const pick = <T>(items: readonly T[]): T => items[Math.floor(roll() * items.length)]!;
    const presets = [...sounds, ...view.mySounds].map((patch) => patch.id);
    const mine = pick(view.mySounds)?.id ?? 'my-nothing';
    const sound = (): Patch => ({ ...pick(sounds), gainDb: roll() * 90 - 45, name: `Sound ${Math.floor(roll() * 5)}` });
    const track = pick(view.project.tracks)?.id ?? 1;
    const regions = view.project.tracks.flatMap((t) => t.regions);
    const region = pick(regions)?.id ?? 999;
    const bar = Math.floor(roll() * 16) * 3840;
    return pick<() => Action>([
      () => ({ type: 'setTempo', bpm: 60 + roll() * 80 }),
      () => ({ type: 'addTrack', preset: pick(presets) }),
      () => ({ type: 'deleteTrack', track }),
      () => ({ type: 'moveTrack', track, toIndex: Math.floor(roll() * 4) }),
      () => ({ type: 'setMacro', track, index: 2, value: roll() }),
      () => ({ type: 'setPreset', track, preset: pick(presets) }),
      () => ({ type: 'setSound', track, patch: sound() }),
      () => ({ type: 'saveSound', patch: roll() < 0.5 ? sound() : view.project.tracks.at(-1)?.patch ?? sound() }),
      () => ({ type: 'renameSound', id: mine, name: `Name ${Math.floor(roll() * 5)}` }),
      () => ({ type: 'deleteSound', id: mine }),
      () => ({ type: 'deleteSound', id: mine }),
      () => ({ type: 'importSounds', json: JSON.stringify([sound(), sound()]) }),
      () => ({ type: 'setTuner', open: roll() < 0.5 }),
      () => ({ type: 'armTrack', track }),
      () => ({ type: 'addRegion', track, start: bar, len: 3840 }),
      () => ({ type: 'addRegion', track, start: bar, len: 7680 }),
      () => ({ type: 'addNote', region, note: { start: roll() * 3000, len: 480, key: 60, vel: 90, string: 0 } }),
      () => ({ type: 'addNote', region, note: { start: roll() * 3000, len: 240, key: 67, vel: 90, string: 1 } }),
      () => ({ type: 'moveRegion', region, toTrack: track, start: bar }),
      () => ({ type: 'duplicateRegion', region }),
      () => ({ type: 'deleteRegion', region }),
      () => ({ type: 'transposeRegion', region, semitones: 2 }),
      () => ({ type: 'undo' }),
      () => ({ type: 'undo' }),
      () => ({ type: 'redo' }),
      () => ({ type: 'learn', command: 'record' }),
      () => ({ type: 'endGesture' }),
    ])();
  }

  // Comparing whole songs takes its time on a busy computer.
  test('add up to the whole view, whatever is done', { timeout: 60_000 }, () => {
    const { session } = new TestRig();
    const sounds = session.catalog().patches;
    const roll = dice(4711);
    const seen = new Set<number>();
    for (let step = 0; step < 600; step++) {
      const action = randomAction(session.view, sounds, roll);
      session.dispatch(action);
      expect(session.view, `after step ${step}, ${JSON.stringify(action)}`).toEqual(session.fullView());
      seen.add(session.view.revision);
    }
    // Otherwise this proves nothing.
    expect(seen.size).toBeGreaterThan(200);
    expect(session.view.mySounds.length).toBeGreaterThan(2);
  });

  test('keep the identity of what did not change', () => {
    const { session } = new TestRig();
    const [first] = session.view.project.tracks;
    session.dispatch({ type: 'addRegion', track: first!.id, start: 0, len: 3840 });
    session.dispatch({ type: 'addTrack', preset: first!.patch.id });
    const before = session.view;
    const second = before.project.tracks[1]!;
    session.dispatch({ type: 'setMix', track: second.id, mix: { ...second.mix, volume: 0.4 } });
    const { view } = session;
    expect(view.project.tracks[1]!.mix.volume).toBeCloseTo(0.4);
    expect(view.project.tracks[1]).not.toBe(second);
    expect(view.project.tracks[0]).toBe(before.project.tracks[0]);
    expect(view.input).toBe(before.input);
    expect(view.mySounds).toBe(before.mySounds);
  });

  test('follow a take while it grows', () => {
    const rig = new TestRig();
    const { fn } = rig.engine.core;
    rig.dispatch({ type: 'recordOnFirstNote' });
    for (let i = 0; i < 12; i++) {
      fn.rh_engine_touch_on(rig.engine.handle, i, 60 + i, 100, 0);
      rig.run(0.05);
      fn.rh_engine_touch_bend(rig.engine.handle, i, 0.5);
      rig.run(0.05);
      if (i % 2) fn.rh_engine_touch_off(rig.engine.handle, i);
      expect(rig.session.view).toEqual(rig.session.fullView());
    }
    expect(rig.session.view.recording?.notes.length).toBe(12);
  });
});

describe('sounds', () => {
  const sampled = (patch: Patch, instrument: string): Patch => ({
    ...patch,
    id: '',
    layers: [
      {
        voice: { type: 'sampled', instrument, softness: 0, swell: 0, noise: 0.5, size: 0.5 },
        level: 1,
        // As a slider may leave it.
        transpose: 11.6,
        pan: 0,
      },
    ],
  });

  test('of the player move to another device', () => {
    const { session } = new TestRig();
    const [patch] = session.catalog().patches;
    session.dispatch({ type: 'saveSound', patch: { ...patch!, name: 'Attic' } });
    session.dispatch({ type: 'saveSound', patch: { ...patch!, name: 'Cellar' } });
    const { mySounds } = session.view;
    expect(mySounds.map((sound) => sound.name)).toEqual(['Attic', 'Cellar']);
    const other = new SessionCore(coreModule);
    other.dispatch({ type: 'importSounds', json: session.soundsJson([mySounds[1]!.id]) });
    expect(other.view.mySounds).toEqual([mySounds[1]]);
    other.loadSettings(session.settingsJson());
    expect(other.view.mySounds).toEqual(mySounds);
  });

  test('are brought into range', () => {
    const { session } = new TestRig();
    const organ = session.catalog().patches.find((patch) => patch.layers[0]?.voice.type === 'organ')!;
    const [layer] = organ.layers;
    const drawbars = [8.4, 0.6, 3, 3, 3, 3, 3, 3, 9] as never;
    const wild: Patch = { ...organ, gainDb: 500, layers: [{ ...layer!, voice: { ...layer!.voice, drawbars } as never }] };
    const tame = session.sanitize(wild);
    expect(tame.gainDb).toBe(24);
    expect(tame.layers[0]!.voice).toMatchObject({ drawbars: [8, 1, 3, 3, 3, 3, 3, 3, 8] });
    expect(session.sanitize(organ)).toEqual(organ);
  });

  test('say which recordings they need', () => {
    const { session } = new TestRig();
    const [track] = session.view.project.tracks;
    session.dispatch({ type: 'setSound', track: track!.id, patch: sampled(track!.patch, 'upright') });
    expect(session.view.project.tracks[0]!.patch.layers[0]!.transpose).toBe(12);
    expect(session.instrumentsNeeded()).toEqual(['upright']);
    const commands = JSON.parse(new TextDecoder().decode(session.refreshInstrument('upright')!)) as { type: string }[];
    expect(commands.map((command) => command.type)).toEqual(['setPatch']);
    expect(session.refreshInstrument('harp')).toBeNull();
  });
});

describe('calling the core', () => {
  test('reports refusals and crashes in words', () => {
    const core = new Core(coreModule);
    expect(() => core.json((fn) => fn.rh_sanitize_sound(core.inputText('{')))).toThrow(/refused.*EOF/);
    expect(core.json<string[]>((fn) => fn.rh_catalog())).toHaveProperty('patches');
    expect(() => core.call((fn) => fn.rh_debug_panic())).toThrow(CoreCrash);
  });

  test('both sides agree on what a preview is', () => {
    expect(new Core(coreModule).fn.rh_preview_touch()).toBe(PREVIEW_TOUCH);
  });
});
