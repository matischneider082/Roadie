/** What the frame remembers, apart from the song. */
import { useLayoutEffect } from 'react';
import { isWithoutInputs } from '../../core/jam';
import type { Studio } from '../../core/studio';

import { getSelection, setSelection, type ViewName } from '../selection';
import { askPanel, createSavedStore, createStore } from '../store';

/** The panel over the view, if any. */
export const sheet = createStore<'songs' | 'guitar' | null>(null);

/** Something lies over the view and has the keys: a sheet, or a menu or another popover. */
export const isCovered = (): boolean => sheet.get() !== null || document.querySelector('.popover') !== null;

/** Keys typed there are text. */
export const isField = (target: EventTarget | null): boolean =>
  target instanceof HTMLElement && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));

/** What the Record button does from a stop. */
export type RecordMode = 'countIn' | 'firstNote';
export const recordMode = createSavedStore<RecordMode>('roadie.record-mode', ['countIn', 'firstNote'], 'countIn');

export function pressRecord(studio: Studio): void {
  // In somebody else's song it is for them to say how recording starts.
  const waits = recordMode.get() === 'firstNote' && !studio.jam;
  studio.dispatch({ type: waits ? 'recordOnFirstNote' : 'toggleRecord' });
}

/** The tuner takes the place of the view, so choosing a view puts it away. */
export function showView(studio: Studio, view: ViewName): void {
  if (studio.view.tuner) studio.closeTuner();
  setSelection({ view });
}

export function toggleTuner(studio: Studio): void {
  if (isWithoutInputs(studio.jam)) return;
  if (studio.view.tuner) return studio.closeTuner();
  sheet.set(null);
  studio.openTuner();
}

/** Someone is about to type a wish: the field of the panel takes the focus and sets this back. */
export const askFocus = createStore(false);

/** The S key: from anywhere, straight to typing a wish. Language models are not asked in somebody else's song. */
export function goAsk(studio: Studio): void {
  if (studio.jam) return;
  sheet.set(null);
  showView(studio, 'play');
  askPanel.set(true);
  askFocus.set(true);
}

/** The Escape key, when nothing on top wants it. */
export function goBack(studio: Studio): void {
  if (studio.view.tuner) studio.closeTuner();
  else if (getSelection().view === 'play') askPanel.set(false);
}

/**
 * How many necks are on the screen, large or as a strip. Each shows the chord and the guitar's state beside it; while
 * there is none, the frame shows both in its own lines.
 */
export const neckIsShown = createStore(0);

/** For whatever draws a neck with the chord and `GuitarState` beside it. */
export function useIsNeck(): void {
  useLayoutEffect(() => {
    neckIsShown.set(neckIsShown.get() + 1);
    return () => neckIsShown.set(neckIsShown.get() - 1);
  }, []);
}

/** Which instrument lies along the bottom of the Play view. */
export const surface = createSavedStore('roadie.surface', ['neck', 'keys', 'learn'], 'neck');

/** The letters of the computer keyboard play notes. */
export const typing = createStore(false);
/** Lowest C on the screen and under the letter A. Three octaves from C2 hold most of a guitar's notes. */
export const keysOctave = createStore(globalThis.innerWidth < 1300 ? 3 : 2);
