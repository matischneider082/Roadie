/** The theme of the design system: made from the app's colours, built, and readable by day and on stage. */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { themeStyles } from '../build/theme-styles';
import { roadieTheme } from '../src/design/theme/roadieTheme';
import { palette, STRING_COLORS } from '../src/ui/controls/palette';

const web = join(import.meta.dirname, '..');
const read = (path: string) => readFileSync(join(web, path), 'utf8');
const built = read('src/design/theme/roadie.css');

/** Both values of a token in the style sheet that pages load. */
function valuesOf(token: string): [day: string, stage: string] {
  const value = new RegExp(`\\s${token}: ([^;]+);`).exec(built)?.[1] ?? '';
  const [, day, stage] = /^light-dark\((#[0-9a-f]{6}), (#[0-9a-f]{6})\)$/i.exec(value) ?? [, value, value];
  return [day!, stage!];
}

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

describe('the theme', () => {
  it('has been built since it was last changed', () => {
    expect(built, 'Run "npm run theme" in apps/web.').toBe(themeStyles());
  });

  it('means the same colours as the app', () => {
    const tokens = read('src/ui/tokens.css');
    const ofTheApp = (name: string) => new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(tokens)?.[1];
    for (const name of ['lamp', 'halo', 'record', 'walnut', 'walnut-edge', 'anodized', 'anodized-hi', 'brass']) expect(valuesOf(`--roadie-${name}`)[1], name).toBe(ofTheApp(name));
    for (let string = 1; string <= 6; string++) expect(valuesOf(`--roadie-string-${string}`)[1]).toBe(STRING_COLORS[string]);
    expect(valuesOf('--color-background-body')[1]).toBe(palette.ground);
    expect(valuesOf('--color-text-primary')[1]).toBe(palette.ivory);
    expect(valuesOf('--color-text-secondary')[1]).toBe(palette.quiet);
    expect(roadieTheme.name).toBe('roadie');
  });

  // Both player actions must be readable across the full stage gradient and on hover.
  it('keeps both ways to play legible on stage', () => {
    for (const surface of ['--roadie-stage-top', '--roadie-stage', '--roadie-stage-low']) {
      for (const accent of ['--roadie-session', '--roadie-lamp']) {
        expect(contrast(valuesOf(accent)[1], valuesOf(surface)[1])).toBeGreaterThan(4.5);
      }
    }
  });

  it('can be read on every surface, by day and on stage', () => {
    for (const mode of [0, 1] as const) {
      const of = (token: string) => valuesOf(token)[mode];
      for (const under of ['--color-background-body', '--color-background-card', '--color-background-muted', '--color-background-popover'].map(of)) {
        expect(contrast(of('--color-text-primary'), under)).toBeGreaterThan(7);
        expect(contrast(of('--color-text-secondary'), under)).toBeGreaterThan(4.4);
        expect(contrast(of('--color-text-error'), under)).toBeGreaterThan(4.5);
      }
      expect(contrast(of('--color-on-accent'), of('--color-accent'))).toBeGreaterThan(7);
      // Edges of fields and buttons, and the bright part of a bar on the dim one.
      expect(contrast(of('--color-border-control'), of('--color-background-body'))).toBeGreaterThan(3);
      expect(contrast(of('--color-accent'), of('--color-track'))).toBeGreaterThan(3);
    }
  });

  it('is the only place of the design system and the website with colours in it', () => {
    const files = readdirSync(join(web, 'src/design'), { recursive: true, encoding: 'utf8' })
      .filter((name) => /\.(css|tsx?)$/.test(name) && !/theme[\\/]/.test(name))
      .map((name) => join('src/design', name));
    for (const file of [...files, '../../site/assets/style.css']) expect(read(file).match(/#[0-9a-f]{6}\b/gi), file).toBeNull();
  });
});
