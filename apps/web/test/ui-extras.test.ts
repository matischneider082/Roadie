/** What can be switched on and off as a whole: the graphite look and the band. */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, beforeAll, describe, expect, test, vi } from 'vitest';
import type { Patch } from '../src/core/model';
import { Studio } from '../src/core/studio';
import { Figure } from '../src/ui/band/Figure';
import { INSTRUMENTS, instrumentFor, type InstrumentName } from '../src/ui/band/instruments';
import { castOf, CUTS, DYES, FACES, HAIR, plainLook, SKINS, STARTS } from '../src/ui/band/looks';
import { AT_REST, palette, PALETTES, paintWith, STRING_COLORS } from '../src/ui/controls/palette';
import { FakeMidi, fakeBrowser, settle } from './support/browser';

const ui = join(import.meta.dirname, '../src/ui');
const tokens = readFileSync(join(ui, 'tokens.css'), 'utf8');

/** The device's memory, with what was kept there before. */
function remember(...kept: [string, string][]): Map<string, string> {
  const map = new Map(kept);
  vi.stubGlobal('localStorage', { getItem: (key: string) => map.get(key) ?? null, setItem: (key: string, value: string) => map.set(key, value) });
  vi.resetModules();
  return map;
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
  paintWith('slate');
});

describe('the switches', () => {
  test('are all off until somebody turns one on, and are remembered one by one', async () => {
    const kept = remember(['roadie.extra-band', 'perhaps']);
    const { EXTRAS, isOn, switchExtra } = await import('../src/ui/extras/extras');
    const names = Object.keys(EXTRAS) as (keyof typeof EXTRAS)[];
    expect(names.map(isOn)).toEqual(names.map(() => false));
    switchExtra('band', true);
    expect([isOn('band'), isOn('graphite')]).toEqual([true, false]);
    expect([...kept].filter(([, value]) => value === 'on')).toEqual([['roadie.extra-band', 'on']]);
    switchExtra('band', false);
    expect([isOn('band'), kept.get('roadie.extra-band')]).toEqual([false, 'off']);
  });

  test('have a name and one short line each', async () => {
    const { EXTRAS } = await import('../src/ui/extras/extras');
    for (const { label, blurb } of Object.values(EXTRAS)) {
      expect(label).toMatch(/^[A-Z][a-z ]+$/);
      expect(blurb.length).toBeLessThan(70);
    }
  });

  test('put the look on when the app opens, and take it off again without a trace', async () => {
    remember(['roadie.extra-graphite', 'on']);
    const page = { documentElement: { toggleAttribute: vi.fn() } };
    vi.stubGlobal('document', page);
    const { switchExtra } = await import('../src/ui/extras/extras');
    const fresh = await import('../src/ui/controls/palette');
    expect(page.documentElement.toggleAttribute).toHaveBeenLastCalledWith('data-graphite', true);
    expect(fresh.palette.ground).toBe(fresh.PALETTES.graphite.ground);
    switchExtra('graphite', false);
    expect(page.documentElement.toggleAttribute).toHaveBeenLastCalledWith('data-graphite', false);
    expect(fresh.palette).toEqual(fresh.PALETTES.slate);
  });
});

describe('the graphite look', () => {
  test('is the same in styles and on a canvas', () => {
    const block = /:root\[data-graphite\] \{([^}]*)\}/.exec(tokens)?.[1] ?? '';
    for (const [name, value] of Object.entries(PALETTES.graphite)) {
      if (value !== PALETTES.slate[name as keyof typeof PALETTES.slate]) expect(block, name).toContain(`--${name}: ${value};`);
    }
  });

  test('changes what was mixed from it, and hands back the same colours afterwards', () => {
    const [rest, quiet] = [AT_REST[6], STRING_COLORS[0]];
    paintWith('graphite');
    expect(AT_REST[6]).not.toBe(rest);
    expect(STRING_COLORS[0]).toBe(palette.quiet);
    expect(STRING_COLORS[6]).toBe('#f0685b');
    paintWith('slate');
    expect([AT_REST[6], STRING_COLORS[0]]).toEqual([rest, quiet]);
  });

  test('can be read as well as the usual one', () => {
    const light = (hex: string) =>
      [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
        .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i]!, 0);
    const contrast = (a: string, b: string) => {
      const [low, high] = [light(a), light(b)].sort((x, y) => x - y) as [number, number];
      return (high + 0.05) / (low + 0.05);
    };
    const { top, ground, low, ivory, choice, quiet, touch, engraved, lamp } = PALETTES.graphite;
    for (const under of [top, ground, low]) {
      expect(contrast(ivory, under)).toBeGreaterThan(12);
      expect(contrast(choice, under)).toBeGreaterThan(8.5);
      expect(contrast(quiet, under)).toBeGreaterThan(5.5);
      expect(contrast(lamp, under)).toBeGreaterThan(8);
    }
    expect(contrast(choice, touch)).toBeGreaterThan(5.5);
    expect(contrast(quiet, touch)).toBeGreaterThan(4.4);
    expect(contrast(engraved, ground)).toBeGreaterThan(3);
    paintWith('graphite');
    for (const string of [1, 2, 3, 4, 5, 6]) expect(contrast(AT_REST[string]!, ground), `string ${string}`).toBeGreaterThan(2.6);
  });
});

describe('who plays what', () => {
  let patches: readonly Patch[];
  const plays = (id: string): InstrumentName => instrumentFor(patches.find((patch) => patch.id === id)!);
  beforeAll(async () => {
    fakeBrowser(new FakeMidi());
    const studio = await Studio.create();
    await settle();
    patches = studio.catalog.patches;
    await studio.dispose();
  });

  test('every sound of the app has an instrument, always the same one', () => {
    expect(patches.length).toBeGreaterThan(100);
    for (const patch of patches) {
      expect(INSTRUMENTS, patch.id).toHaveProperty(instrumentFor(patch));
      expect(instrumentFor(patch)).toBe(instrumentFor({ ...patch, name: 'Another name' } as Patch));
    }
  });

  test('goes by what makes the sound, not by its name', () => {
    const kinds = (category: string, type: string) =>
      new Set(patches.filter((p) => p.category === category && p.layers[0]!.voice.type === type).map(instrumentFor));
    expect([...kinds('organ', 'organ')]).toEqual(['organ']);
    // A bass that is played on keys is not a bass guitar.
    expect([...kinds('bass', 'synth')]).toEqual(['synth']);
    for (const bass of kinds('bass', 'plucked')) expect(['offset', 'longhorn']).toContain(bass);
    for (const guitar of kinds('guitar', 'plucked')) expect(['singlecut', 'doublecut', 'hollow', 'star', 'wedge']).toContain(guitar);
    expect(kinds('guitar', 'plucked').size).toBeGreaterThan(2);
    const drums = patches.filter((p) => p.layers[0]!.voice.type === 'drums');
    for (const patch of drums) {
      const { voice } = patch.layers[0]!;
      expect(instrumentFor(patch), patch.id).toBe(voice.type === 'drums' && voice.kit === 'machine' ? 'pads' : 'snare');
    }
    const trumpet = patches.find((p) => p.layers.some(({ voice }) => voice.type === 'sampled' && voice.instrument === 'muted-trumpet'))!;
    expect(plays(trumpet.id)).toBe('trumpet');
  });
});

describe('a roadie', () => {
  test('is drawn with its instrument in front of it and its fingers in front of that', () => {
    for (const instrument of Object.keys(INSTRUMENTS) as InstrumentName[]) {
      const { picture } = INSTRUMENTS[instrument];
      const drawn = renderToStaticMarkup(createElement(Figure, { look: plainLook, instrument }));
      const [face, image, hand] = ['band-window', '<image', 'data-hand="front"'].map((part) => drawn.indexOf(part));
      expect(face, instrument).toBeGreaterThan(0);
      if (picture) expect([face! < image!, image! < drawn.lastIndexOf('data-hand="front"')], instrument).toEqual([true, true]);
      expect(hand, instrument).toBeGreaterThan(0);
      expect(drawn).not.toContain('NaN');
    }
  });

  test('can wear every hair in every shape, and make every face', () => {
    for (const cut of Object.keys(CUTS) as (keyof typeof CUTS)[]) {
      for (const hair of Object.keys(HAIR) as (keyof typeof HAIR)[]) {
        for (const face of Object.keys(FACES) as (keyof typeof FACES)[]) {
          expect(renderToStaticMarkup(createElement(Figure, { look: { ...plainLook, cut, hair, face }, instrument: 'none' }))).not.toMatch(/NaN|undefined/);
        }
      }
    }
  });

  test('of a track stays who it is when others come, and has a colour of its own while there are enough', () => {
    // Songs that Roadie writes leave numbers out, and these would all like the same colour.
    const few = castOf([3, 10, 17, 24], 'orange');
    expect(new Set([...few.values()].map((look) => look.skin)).size).toBe(4);
    const more = castOf([3, 10, 17, 24, 31, 38], 'orange');
    for (const [track, look] of few) expect(more.get(track)).toEqual(look);
    // Nobody wears yours.
    for (const skin of ['orange', 'teal', 'slate'] as const) {
      expect([...castOf([1, 2, 3, 4, 5, 6, 7], skin).values()].map((look) => look.skin)).not.toContain(skin);
    }
    expect(castOf(Array.from({ length: 16 }, (_, i) => i), 'blue').size).toBe(16);
  });

  test('takes its colours from the tokens, and all of them are there', () => {
    for (const skin of Object.keys(SKINS)) expect(tokens).toContain(`--band-${skin}: `);
    for (const dye of Object.keys(DYES)) expect(tokens).toContain(`--dye-${dye}: `);
    for (const { look } of STARTS) expect([SKINS, DYES, CUTS, HAIR, FACES].map((of, i) => [look.skin, look.dye, look.cut, look.hair, look.face][i]! in of)).toEqual([true, true, true, true, true]);
  });

  test('of yours is remembered on this device, piece by piece', async () => {
    const kept = remember(['roadie.band-hair', 'curls'], ['roadie.band-skin', 'plaid']);
    const looks = await import('../src/ui/band/looks');
    expect([looks.mine.hair.get(), looks.mine.skin.get()]).toEqual(['curls', looks.plainLook.skin]);
    looks.wear(looks.STARTS[1]!.look);
    expect(kept.get('roadie.band-hair')).toBe(looks.STARTS[1]!.look.hair);
  });
});

test('no picture is missing, and none lies around unused', () => {
  for (const [name, { picture }] of Object.entries(INSTRUMENTS)) {
    expect(Boolean(picture), name).toBe(name !== 'none');
    if (picture) expect(existsSync(join(ui, 'band/pictures', `${name}.webp`)), name).toBe(true);
  }
});
