import type { GuitarMode, InputConfig } from '../../core/model';
import type { MidiLink } from '../../core/studio';

/** What is plugged in, as far as its name or its notes tell. Nothing tells an MPE keyboard from an MPE guitar. */
export type Kind = 'guitar' | 'keyboard' | 'unknown';

export function kindOf(link: MidiLink, config: InputConfig, heard: GuitarMode | 'none'): Kind {
  const isNamed = link.isJamstik || /guitar/i.test(link.name ?? '');
  if (isNamed || heard === 'multi' || config.fretRemote) return 'guitar';
  return heard === 'single' ? 'keyboard' : 'unknown';
}

type Settings = Partial<InputConfig>;

/** What the core begins with, on the pages that have a way back to it. A test keeps the two alike. */
export const USUAL = {
  feel: { tuning: [64, 59, 55, 50, 45, 40], transpose: 0, bendRange: null, feel: 'auto', cleanup: 'light', envelope: true },
  others: { stringOrder: 'auto', firstChannel: 1 },
} satisfies Record<string, Settings>;

/** What `these` settings are in `config`. */
export const readSettings = (config: InputConfig, these: Settings): Settings =>
  Object.fromEntries(Object.keys(these).map((name) => [name, config[name as keyof InputConfig]]));

export const isIn = (config: InputConfig, these: Settings): boolean =>
  JSON.stringify(readSettings(config, these)) === JSON.stringify(these);

/** One change that can be taken back. */
export interface Step {
  before: Settings;
  /** The button that is pressed again and again for one change, such as that of a semitone. */
  by?: string;
}

export const addStep = (steps: readonly Step[], next: Step): readonly Step[] =>
  next.by !== undefined && steps.at(-1)?.by === next.by ? steps : [...steps, next];
