/** The colours of docs/develop/look.md, and that styles and canvas code mean the same ones. */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { notesOf } from '../src/ui/frame/Chord';
import { AT_REST, GAUGES, mix, palette, RECORDED, STRING_COLORS } from '../src/ui/controls/palette';

const ui = join(import.meta.dirname, '../src/ui');
const tokens = readFileSync(join(ui, 'tokens.css'), 'utf8');
const token = (name: string): string | undefined => new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(tokens)?.[1];

/** How far apart two colours are to read, as the accessibility guidelines count. */
function contrast(a: string, b: string): number {
  const light = (hex: string) => {
    const [r, g, bl] = [1, 3, 5].map((at) => {
      const part = parseInt(hex.slice(at, at + 2), 16) / 255;
      return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
    }) as [number, number, number];
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [low, high] = [light(a), light(b)].sort((x, y) => x - y) as [number, number];
  return (high + 0.05) / (low + 0.05);
}

const sources = (folder: string, endings: RegExp): [string, string][] =>
  readdirSync(folder, { recursive: true, encoding: 'utf8' })
    .filter((name) => endings.test(name))
    .map((name) => [name.replaceAll('\\', '/'), readFileSync(join(folder, name), 'utf8')]);

describe('colours', () => {
  it('are the same in styles and on a canvas', () => {
    for (const [name, value] of Object.entries(palette)) expect(token(name), name).toBe(value);
    for (let string = 1; string <= 6; string++) expect(token(`string-${string}`)).toBe(STRING_COLORS[string]);
  });
  it('can be read: names, choices and second lines, on the ground, at the top and under a finger', () => {
    for (const under of [palette.top, palette.ground, palette.low]) {
      expect(contrast(palette.ivory, under)).toBeGreaterThan(12);
      expect(contrast(palette.choice, under)).toBeGreaterThan(8.5);
      expect(contrast(palette.quiet, under)).toBeGreaterThan(6);
    }
    expect(contrast(palette.choice, palette.touch)).toBeGreaterThan(5.5);
    expect(contrast(palette.quiet, palette.touch)).toBeGreaterThan(4.4);
    // Things that are only drawn need less, and strings at rest still have to be seen.
    expect(contrast(palette.engraved, palette.ground)).toBeGreaterThan(3);
    for (const string of [1, 2, 3, 4, 5, 6]) {
      expect(contrast(AT_REST[string]!, palette.ground), `string ${string}`).toBeGreaterThan(2.6);
      expect(contrast(palette.low, STRING_COLORS[string]!), `a letter on string ${string}`).toBeGreaterThan(5);
    }
  });
  it('of strings are mixed to the ground as the look says, and gauges get thicker to the low E', () => {
    expect(mix('#000000', '#ffffff', 0.5)).toBe('#808080');
    expect(AT_REST[6]).toBe(mix(STRING_COLORS[6], palette.ground, 0.42));
    expect(RECORDED[1]).toBe(mix(STRING_COLORS[1], palette.ground, 0.1));
    expect(GAUGES.slice(1)).toEqual([1.2, 1.5, 1.9, 2.4, 2.9, 3.4]);
  });
  it('of Roadie stand out from the ground, and its eyes from their window', () => {
    // Tortoiseshell is dark, so there the window, the shine and the streaks do it.
    for (const colour of ['sea', 'coral', 'violet', 'sky', 'pearl']) {
      expect(contrast(token(`pick-${colour}`)!, palette.ground), colour).toBeGreaterThan(4.5);
    }
    expect(contrast(token('pick-eyes')!, token('pick-window')!)).toBeGreaterThan(12);
  });
  it('are only written down in one place', () => {
    const allowed = /^(tokens\.css|controls\/palette\.ts|controls\/controls\.css)$/;
    const strays = sources(ui, /\.(css|tsx?)$/).flatMap(([name, text]) =>
      allowed.test(name) ? [] : (text.match(/#[0-9a-f]{6}\b/gi) ?? []).map((color) => `${name}: ${color}`),
    );
    expect(strays).toEqual([]);
  });
  it('and sizes that a style asks for exist', () => {
    const files = sources(ui, /\.css$/);
    const known = new Set(files.flatMap(([, text]) => [...text.matchAll(/(--[a-z0-9-]+)\s*:/g)].map(([, name]) => name)));
    // Set from code.
    const live = ['--at', '--own', '--share', '--heat', '--level', '--db', '--strip', '--row', '--player', '--covered', '--notice-right', '--notice-room', '--notice-y', '--beside-message', '--pick', '--nod'];
    const missing = files.flatMap(([file, text]) =>
      [...text.matchAll(/var\((--[a-z0-9-]+)/g)].map(([, name]) => name!).filter((name) => !known.has(name) && !live.includes(name)).map((name) => `${file}: ${name}`),
    );
    expect([...new Set(missing)]).toEqual([]);
  });
  it('red is for recording only', () => {
    const red = sources(ui, /\.(css|tsx?)$/).filter(([, text]) => /var\(--record\)|palette\.record\b/.test(text)).map(([name]) => name);
    expect(red.sort()).toEqual(['arrange/arrange.css', 'arrange/drawTimeline.ts', 'frame/frame.css', 'jam/jam.css', 'play/play.css']);
  });
});

describe('fingers', () => {
  it('can make the page smaller again everywhere, because no style takes two of them for itself', () => {
    // App.css says what the names mean, and that they mean something else while the page is larger.
    const taken = sources(ui, /\.css$/).flatMap(([file, text]) =>
      [...text.matchAll(/touch-action:\s*([^;{}]+);/g)].map(([, value]) => value!).filter((value) => /^(none|auto)$|^pan-(?!.*pinch-zoom)/.test(value)).map((value) => `${file}: ${value}`),
    );
    expect(taken).toEqual([]);
  });
});

describe('the notes of a chord', () => {
  it('stand from the lowest up, each once', () => {
    expect(notesOf([69, 50, 53, 60, 64, 62])).toBe('D, F, C, E, A');
    expect(notesOf([])).toBe('');
  });
});
