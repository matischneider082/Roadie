/** The engine half of the core, through the same calls the worklet makes. */
import { describe, expect, test } from 'vitest';
import { SessionCore } from '../src/core/session';
import { coreModule, TestEngine, TestRig } from './support/core';

const freshEngine = () => {
  const engine = new TestEngine();
  engine.send(new SessionCore(coreModule).fullSync());
  return engine;
};

describe('engine', () => {
  test('is silent until touched, sounds, and rings out', () => {
    const engine = freshEngine();
    expect(engine.render(0.1).peak).toBe(0);

    engine.core.fn.rh_engine_touch_on(engine.handle, 7, 60, 100, 0);
    const held = engine.render(0.5);
    expect(held.finite).toBe(true);
    expect(held.peak).toBeGreaterThan(0.01);

    engine.core.fn.rh_engine_touch_off(engine.handle, 7);
    engine.render(12);
    expect(engine.render(0.1).peak).toBeLessThan(0.001);
  });

  test('plays guitar MIDI and forgets its notes when unplugged', () => {
    const engine = freshEngine();
    const { fn } = engine.core;
    fn.rh_engine_midi(engine.handle, 0x90, 57, 110);
    fn.rh_engine_midi(engine.handle, 0xd0, 64, 0);
    expect(engine.render(0.3).peak).toBeGreaterThan(0.01);
    engine.statusBlock();
    expect(engine.status.keys[1]! >>> (57 - 32)).toBe(1);

    fn.rh_engine_midi_disconnected(engine.handle);
    engine.render(0.1);
    engine.statusBlock();
    expect(engine.status.keys).toEqual([0, 0, 0, 0]);
  });

  test('survives memory growth between blocks', () => {
    const engine = freshEngine();
    const { fn } = engine.core;
    fn.rh_engine_touch_on(engine.handle, 1, 64, 110, 0);
    engine.render(0.1);
    const before = fn.memory.buffer;
    const addresses = () => [fn.rh_engine_left(engine.handle), fn.rh_engine_right(engine.handle)];
    const wasAt = addresses();

    fn.rh_alloc(96 << 20);
    expect(fn.memory.buffer).not.toBe(before);
    expect(before.byteLength).toBe(0);
    expect(addresses()).toEqual(wasAt);
    expect(engine.render(0.1).peak).toBeGreaterThan(0.01);
    // Input and output still arrive whole.
    engine.send([{ type: 'setTempo', bpm: 99 }]);
    expect(engine.events()).not.toBeNull();
  });

  test('says what was wrong with a command and plays on', () => {
    const engine = freshEngine();
    engine.core.fn.rh_engine_touch_on(engine.handle, 1, 64, 110, 0);
    expect(() => engine.send(new TextEncoder().encode('[{"type":"nonsense"}]'))).toThrow(/nonsense/);
    expect(engine.render(0.1).peak).toBeGreaterThan(0.01);
  });

  test('renders any block size a browser may choose', () => {
    for (const block of [1, 100, 128, 441, 1024]) {
      const engine = freshEngine();
      engine.core.fn.rh_engine_touch_on(engine.handle, 1, 64, 110, 0);
      const { peak, finite } = engine.render(0.05, block);
      expect(finite).toBe(true);
      expect(peak).toBeGreaterThan(0.005);
    }
  });
});

describe('engine and session together', () => {
  test('what is played while recording becomes a region that plays back', () => {
    const rig = new TestRig();
    rig.dispatch({ type: 'recordOnFirstNote' });
    rig.run(0.1);
    rig.engine.core.fn.rh_engine_touch_on(rig.engine.handle, 1, 60, 100, 0);
    rig.run(0.5);
    expect(rig.engine.status.state).toBe('recording');
    expect(rig.session.view.recording?.notes).toHaveLength(1);

    rig.engine.core.fn.rh_engine_touch_off(rig.engine.handle, 1);
    rig.run(0.2);
    rig.dispatch({ type: 'toggleRecord' });
    rig.run(0.1);
    const [region] = rig.session.view.project.tracks[0]!.regions;
    expect(rig.session.view.recording).toBeNull();
    expect(region?.notes.map((note) => note.key)).toEqual([60]);

    if (rig.engine.status.state !== 'stopped') rig.dispatch({ type: 'playStop' });
    rig.dispatch({ type: 'rewind' });
    rig.run(8);
    rig.dispatch({ type: 'playStop' });
    expect(rig.run(0.5)).toBeGreaterThan(0.01);
  });
});
