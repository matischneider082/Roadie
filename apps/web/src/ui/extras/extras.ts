/**
 * What can be switched on and off as a whole. Everything here is off until somebody turns it on, and the app is
 * complete without any of it. A choice is remembered on this device; it never goes into a song or a session.
 *
 *     isOn('band')               while drawing something once
 *     useExtra('band')           in a component
 *     switchExtra('band', true)
 *
 * To add one, add it to `EXTRAS`: ExtraSwitches.tsx shows a switch for whatever is there. If something has to happen
 * when it goes on or off, say so in `changed`, which is also called when the app opens with it on. To take one out,
 * delete its entry, its folder, and the line that mounts it.
 */
import { paintWith } from '../controls/palette';
import { createSavedStore } from '../store';

interface Extra {
  label: string;
  /** One short line that says what one will see. */
  blurb: string;
  changed?(on: boolean): void;
}

export const EXTRAS = {
  graphite: { label: 'Graphite look', blurb: 'Darker and cooler, with sharper corners.', changed: paintGraphite },
  band: { label: 'The band', blurb: 'A roadie plays each track, in Arrange and Mix.' },
} satisfies Record<string, Extra>;
export type ExtraName = keyof typeof EXTRAS;
export const extraNames = Object.keys(EXTRAS) as ExtraName[];

const store = (name: ExtraName) => createSavedStore<'on' | 'off'>(`roadie.extra-${name}`, ['on', 'off'], 'off');
const stores = Object.fromEntries(extraNames.map((name) => [name, store(name)])) as Record<ExtraName, ReturnType<typeof store>>;

export const isOn = (name: ExtraName): boolean => stores[name].get() === 'on';
export const useExtra = (name: ExtraName): boolean => stores[name].use() === 'on';

export function switchExtra(name: ExtraName, on: boolean): void {
  // First, so that whatever draws itself again because of the switch already finds the change.
  tell(name, on);
  stores[name].set(on ? 'on' : 'off');
}

function tell(name: ExtraName, on: boolean): void {
  (EXTRAS[name] as Extra).changed?.(on);
}

/** Styles read the attribute, see `:root[data-graphite]` in tokens.css; canvas code reads the palette. */
function paintGraphite(on: boolean): void {
  globalThis.document?.documentElement.toggleAttribute('data-graphite', on);
  paintWith(on ? 'graphite' : 'slate');
}

for (const name of extraNames) if (isOn(name)) tell(name, true);
