/** What the mixer makes of its values, and how it says them. */
import { describe, expect, it } from 'vitest';
import { panNumber, panText, settle, volumeText, whySilent } from '../src/ui/mix/values';

/** One step after the other, as somebody does who holds the key down. */
const steps = (from: number, step: number, count: number, at = 0.8, within = 0.012): number[] => {
  const seen = [from];
  for (let i = 0; i < count; i++) seen.push(settle(seen.at(-1)! + step, { at, within, from: seen.at(-1)!, byKey: true }));
  return seen.slice(1).map((value) => Math.round(value * 1000) / 1000);
};

describe('a value that matters', () => {
  it('holds a finger that passes over it', () => {
    const finger = (next: number) => settle(next, { at: 0.8, within: 0.012, from: 0.7, byKey: false });
    expect([0.787, 0.789, 0.8, 0.811, 0.813].map(finger)).toEqual([0.787, 0.8, 0.8, 0.8, 0.813]);
  });
  it('lets go of a key at once, in both directions', () => {
    expect(steps(0.8, 0.01, 3)).toEqual([0.81, 0.82, 0.83]);
    expect(steps(0.8, -0.01, 3)).toEqual([0.79, 0.78, 0.77]);
    expect(steps(0, 0.02, 3, 0, 0.05)).toEqual([0.02, 0.04, 0.06]);
    expect(steps(0, -0.02, 3, 0, 0.05)).toEqual([-0.02, -0.04, -0.06]);
  });
  it('is met once by a key that would jump across it', () => {
    expect(steps(0.785, 0.01, 4)).toEqual([0.795, 0.8, 0.81, 0.82]);
    expect(steps(0.03, -0.02, 4, 0, 0.05)).toEqual([0.01, 0, -0.02, -0.04]);
    expect(steps(0.75, 0.1, 2)).toEqual([0.8, 0.9]);
  });
  it('never swallows a key press because of a rounding error', () => {
    // Ten steps of a hundredth do not add up to exactly a tenth.
    const up = steps(0.7, 0.01, 12);
    expect(up.at(-1)).toBe(0.82);
    expect(new Set(up).size).toBe(12);
  });
  it('does not stand in the way to either end', () => {
    const key = (next: number, from: number, at: number) => settle(next, { at, within: 0.05, from, byKey: true });
    expect([key(1, 0.5, 0.8), key(0, 0.9, 0.8), key(1, -0.4, 0), key(-1, 0.4, 0)]).toEqual([1, 0, 1, -1]);
  });
});

describe('the words in the mixer', () => {
  it('say where a track stands between left and right', () => {
    expect([-1, -0.32, 0, 0.004, 0.07].map(panText)).toEqual(['100 left', '32 left', 'Centre', 'Centre', '7 right']);
    expect([-1, -0.32, 0, 0.004, 0.07].map(panNumber)).toEqual(['100 L', '32 L', '0', '0', '7 R']);
  });
  it('say how loud it is, with a minus as wide as the plus', () => {
    expect([0, 0.05, 0.4, 0.8, 0.801, 0.9, 1].map(volumeText)).toEqual(['Silent', 'Silent', '−18.1 dB', '0 dB', '0 dB', '+3.0 dB', '+6.0 dB']);
  });
  it('say why a track is silent that is not muted', () => {
    const track = (name: string, solo = false, mute = false) => ({ name, mix: { volume: 0.8, pan: 0, mute, solo } });
    const [bass, keys, drums] = [track('Bass'), track('Keys'), track('Drums')];
    expect(whySilent([bass, keys, drums], keys)).toBeNull();
    const alone = track('Bass', true);
    expect(whySilent([alone, keys, drums], keys)).toBe('Bass is on solo');
    expect(whySilent([alone, keys, drums], alone)).toBeNull();
    expect(whySilent([alone, keys, track('Drums', true)], keys)).toBe('2 tracks are on solo');
    // Its own lamp says that it is muted. That is not all that keeps it silent.
    expect(whySilent([alone, track('Keys', false, true)], track('Keys', false, true))).toBe('Bass is on solo');
  });
});
