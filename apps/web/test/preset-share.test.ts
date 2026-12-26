import { describe, expect, it } from 'vitest';
import { presetJson, presetLink, readPresetLink } from '../src/core/presetShare';
import type { Patch } from '../src/core/model';

const sound = { id: 'example', name: 'Écho', layers: [{ voice: { type: 'electric' } }], project: 'never share' } as unknown as Patch;
describe('settings-only preset sharing', () => {
  it('strips outside fields and query parameters, round trips Unicode', () => {
    const url = new URL(presetLink(sound, 'https://example.com/app/?session=secret#old'));
    expect(url.search).toBe('');
    expect(readPresetLink(url.hash).name).toBe('Écho');
    expect(readPresetLink(url.hash).json).toBe(presetJson(sound));
    expect(presetJson(sound)).not.toContain('never share');
  });
  it('rejects invalid envelopes, extra content and excessive size', () => {
    for (const input of [{ version: 2, sounds: [sound] }, { version: 1, sounds: [sound], project: {} }, { version: 1, sounds: [sound] }]) {
      expect(() => readPresetLink('#preset=' + encodeURIComponent(JSON.stringify(input)))).toThrow();
    }
    expect(() => readPresetLink('#preset=' + 'x'.repeat(9000))).toThrow();
    expect(() => readPresetLink('#preset=%')).toThrow();
  });
});
