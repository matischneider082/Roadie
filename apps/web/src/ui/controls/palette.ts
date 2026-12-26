/** The colours of tokens.css for canvas code, which cannot read custom properties cheaply. */
const slate = {
  top: '#212726',
  ground: '#1b201f',
  low: '#161a1a',
  ivory: '#f1ece0',
  choice: '#c3c9c5',
  quiet: '#a3aaa7',
  engraved: '#707a77',
  hair: '#46504d',
  body: '#2a3130',
  touch: '#37403e',
  lamp: '#ffc774',
  halo: '#ff9a3c',
  record: '#ff4b40',
};
export type Palette = typeof slate;

/** Every look, by name. `slate` is the usual one; `graphite` can be switched on in ui/extras. */
export const PALETTES = {
  slate,
  graphite: {
    top: '#23282f',
    ground: '#14171c',
    low: '#0e1014',
    ivory: '#eceef0',
    choice: '#c6cdd6',
    quiet: '#9aa4b1',
    engraved: '#717c8b',
    hair: '#3d4652',
    body: '#22272f',
    touch: '#2e353f',
    lamp: '#f6bf45',
    halo: '#e0a12e',
    record: '#ff4b40',
  },
} satisfies Record<string, Palette>;

/** The colours of now. Read them while drawing, or mix them with `fromPalette`, and they follow the look. */
export const palette: Palette = { ...slate };

const mixed: (() => void)[] = [];

/** Colours made from the palette: the same object for good, made anew inside whenever the look changes. */
export function fromPalette<T extends object>(make: () => T): Readonly<T> {
  const made = make();
  mixed.push(() => Object.assign(made, make()));
  return made;
}

/** Change the colours of everything drawn on a canvas. What is on the screen already has to be drawn again. */
export function paintWith(look: keyof typeof PALETTES): void {
  Object.assign(palette, PALETTES[look]);
  for (const mixAgain of mixed) mixAgain();
}

/** By string number, 1 (high e) to 6 (low E). Index 0 is for notes that came from no string. */
export const STRING_COLORS = fromPalette((): [string, string, string, string, string, string, string] => [palette.quiet, '#b68bf5', '#54a8ee', '#62c684', '#e9d251', '#f39b43', '#f0685b']);

export const stringColor = (string: number): string => STRING_COLORS[string] ?? STRING_COLORS[0];

/** How thick a string is drawn, by its number. */
export const GAUGES = [1.5, 1.2, 1.5, 1.9, 2.4, 2.9, 3.4] as const;

const channels = (hex: string): number[] => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));

/** `share` of the way from one colour to another. */
export function mix(from: string, to: string, share: number): string {
  const end = channels(to);
  const mixed = channels(from).map((value, i) => Math.round(value + (end[i]! - value) * share));
  return `#${mixed.map((value) => value.toString(16).padStart(2, '0')).join('')}`;
}

/** Nobody plays it. */
export const AT_REST = fromPalette(() => STRING_COLORS.map((color) => mix(color, palette.ground, 0.42)));
/** It has been played and written down. Pure while it sounds or is selected. */
export const RECORDED = fromPalette(() => STRING_COLORS.map((color) => mix(color, palette.ground, 0.1)));

/** The two families, for `ctx.font`: what is read, and what is touched. */
export const READ = "Barlow, 'Segoe UI', sans-serif";
export const HAND = "'Barlow Semi Condensed', Barlow, 'Segoe UI', sans-serif";
