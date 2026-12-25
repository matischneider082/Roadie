import { afterEach, describe, expect, test, vi } from 'vitest';
import { MidiQueue } from '../src/core/midiQueue';
import { packMidi } from '../src/core/protocol';

function pair() {
  vi.stubGlobal('crossOriginIsolated', true);
  const buffer = MidiQueue.create()!;
  return [new MidiQueue(buffer), new MidiQueue(buffer)] as const;
}

describe('immediate worklet MIDI', () => {
  afterEach(() => vi.unstubAllGlobals());

  test('uses the message port on ordinary hosts', () => {
    vi.stubGlobal('crossOriginIsolated', false);
    expect(MidiQueue.create()).toBeUndefined();
  });

  test('events follow recording commands and disconnects even across ring wraps', () => {
    const [page, engine] = pair();
    const on = packMidi(0x92, 72, 110);
    const off = packMidi(0x82, 72, 0);
    const played: number[] = [];
    const play = (message: number, heard: number) => {
      expect(heard).toBe(message === on ? 3.14159 : NaN);
      played.push(message);
    };
    for (let i = 0; i < 300; i++) {
      played.length = 0;
      expect(page.push(on, 3.14159)).toBe(true);
      page.portMessage();
      expect(page.push(off, null)).toBe(true);
      engine.drain(play);
      engine.drain(play);
      expect(played).toEqual([on]);
      engine.portMessage();
      engine.drain(play);
      expect(played).toEqual([on, off]);
    }
  });

  test('overflow travels via the port without dropping, duplicating or reordering a release', () => {
    const [page, engine] = pair();
    const played: number[] = [];
    const play = (m: number) => played.push(m);
    let count = 0;
    while (count < 1024 && page.push(count, null)) count++;
    expect(count).toBe(255);
    page.portMessage();
    engine.drain(play);
    expect(page.push(count + 1, null)).toBe(true);
    engine.drain(play);
    expect(played.length).toBe(count);
    engine.portMessage();
    play(count);
    engine.drain(play);
    expect(played).toEqual(Array.from({ length: count + 2 }, (_, i) => i));
  });
});
