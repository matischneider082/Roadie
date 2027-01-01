/** The letters that play notes while `typing` is on, to be drawn on what they play. `useShortcuts` hears them. */
import { useEffect, useMemo } from 'react';
import { isField, keysOctave, typing } from '../frame/state';
import { createStore } from '../store';

/** Whether there is something to type on: where there is a mouse there are keys, and elsewhere one of them has been pressed. */
export const hasLetters = createStore(globalThis.matchMedia?.('(any-pointer: fine)').matches ?? true);
globalThis.window?.addEventListener('keydown', ({ code, target }) => {
  if (code && !isField(target)) hasLetters.set(true);
});

/** By place on the keyboard, in half steps up from a C. */
const PLACES = [
  'KeyA', 'KeyW', 'KeyS', 'KeyE', 'KeyD', 'KeyF', 'KeyT', 'KeyG', 'KeyY', 'KeyH', 'KeyU', 'KeyJ',
  'KeyK', 'KeyO', 'KeyL', 'KeyP', 'Semicolon',
];

type Layout = Pick<ReadonlyMap<string, string>, 'get'>;
/** What is printed there. Until the browser has told, or where it cannot, as on an English keyboard. */
const layout = createStore<Layout | null>(null);
const printed = (names: Layout | null, place: string): string =>
  (names?.get(place) ?? (place === 'Semicolon' ? ';' : place.slice(3))).toUpperCase();

export interface TypedLetters {
  /** By the key of the piano that each plays. */
  byKey: ReadonlyMap<number, string>;
  /** What brings them down and up by an octave. */
  down: string;
  up: string;
}

/** Null while the letters play nothing. */
export function useTypedLetters(): TypedLetters | null {
  const isOn = typing.use();
  const octave = keysOctave.use();
  const names = layout.use();
  useEffect(() => {
    if (!isOn || layout.get()) return;
    const { keyboard } = navigator as Navigator & { keyboard?: { getLayoutMap(): Promise<Layout> } };
    keyboard?.getLayoutMap().then(layout.set, () => {});
  }, [isOn]);
  return useMemo(() => isOn ? {
    byKey: new Map(PLACES.map((place, i) => [(octave + 1) * 12 + i, printed(names, place)])),
    down: printed(names, 'KeyZ'),
    up: printed(names, 'KeyX'),
  } : null, [isOn, octave, names]);
}
