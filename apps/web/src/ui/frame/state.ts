/** What the frame remembers, apart from the song. */
import { useLayoutEffect } from 'react';
import { isWithoutInputs } from '../../core/jam';
import type { Studio } from '../../core/studio';

import { startTyping } from '../ai/focus';
import { askPage } from '../ai/state';
import { setSelection, type ViewName } from '../selection';
import { askPanel, createSavedStore, createStore } from '../store';

/** The panel over the view, if any. */
export const sheet = createStore<'songs' | 'guitar' | null>(null);

/** The page of the sheet for MIDI controllers. Whoever is setting something up comes back to it. */
export type GuitarPage = 'guitar' | 'feel' | 'remote' | 'others';
export const guitarPage = createStore<GuitarPage>('guitar');

/** Straight to where pedals and knobs are taught. */
export function openHandsFree(): void {
  guitarPage.set('remote');
  sheet.set('guitar');
}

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

/** Optional initial category tab and item ID when opening the showroom from the pedalboard. */
export const showroomTarget = createStore<{ tab: string; itemId?: string } | null>(null);

/** The 3D studio gear showroom modal is open. */
export const showroomOpen = createStore(false);

/** Opens the 3D showroom overlay (optionally focused on a category tab and item ID) and dismisses competing sheets. */
export function openShowroom(tab?: string, itemId?: string): void {
  sheet.set(null);
  showroomTarget.set(tab ? { tab, itemId } : null);
  showroomOpen.set(true);
}

/** The stage controller view is open over the regular views (wired to ControllerView at integration). */
export const controllerOpen = createStore(false);

/** Opens the stage controller view and dismisses tuner, sheets, and side panels. */
export function openController(studio: Studio): void {
  if (studio.view.tuner) studio.closeTuner();
  sheet.set(null);
  askPanel.set(false);
  controllerOpen.set(true);
}

/** Toggles the stage controller view on or off. */
export function toggleController(studio: Studio): void {
  if (controllerOpen.get()) controllerOpen.set(false);
  else openController(studio);
}

/** The tuner takes the place of the view, so choosing a view puts it away. */
export function showView(studio: Studio, view: ViewName): void {
  if (studio.view.tuner) studio.closeTuner();
  controllerOpen.set(false);
  setSelection({ view });
}

/** Opens or closes the tuner, in place of the view or of the controller's pads, and puts away the sheet over it. */
export function toggleTuner(studio: Studio): void {
  if (isWithoutInputs(studio.jam)) return;
  if (studio.view.tuner) return studio.closeTuner();
  sheet.set(null);
  studio.openTuner();
}

/** Someone is about to type a wish: the field of the panel takes the focus and sets this back. */
export const askFocus = createStore(false);

/** From anywhere, straight to Roadie. No local tools in somebody else's song. */
export function goAsk(studio: Studio, byKey = false): void {
  if (studio.jam) return;
  sheet.set(null);
  if (controllerOpen.get()) showView(studio, 'play');
  showroomOpen.set(false);
  askPage.set('roadie');
  askPanel.set(true);
  if (byKey) askFocus.set(true);
  else startTyping();
}

/** What the last Undo or Redo did, for those who hear the page. */
export const undone = createStore('');
function tell(words: string): void {
  // The same words a second time are only read when something in them is new.
  undone.set(undone.get() === words ? `${words}\u00a0` : words);
}

/** Somebody else's page answers later, so only one's own says what went. */
export function undo(studio: Studio): void {
  const { canUndo, undoLabel } = studio.view;
  if (!canUndo) return;
  studio.dispatch({ type: 'undo' });
  if (!studio.jam) tell(undoLabel ? `Undone: ${undoLabel}` : 'Undone');
}
export function redo(studio: Studio): void {
  if (!studio.view.canRedo) return;
  studio.dispatch({ type: 'redo' });
  // What came back is what Undo would take away next.
  const { undoLabel } = studio.view;
  if (!studio.jam) tell(undoLabel ? `Redone: ${undoLabel}` : 'Redone');
}

/** The Escape key, when nothing on top wants it. */
export function goBack(studio: Studio): void {
  const isAboutToRecord = studio.status.state === 'countIn' || studio.status.state === 'waiting';
  if (isAboutToRecord && (studio.jam?.granted.transport ?? true)) studio.dispatch({ type: 'playStop' });
  else if (showroomOpen.get()) showroomOpen.set(false);
  else if (studio.view.tuner) studio.closeTuner();
  else if (controllerOpen.get()) controllerOpen.set(false);
  else askPanel.set(false);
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

/** Keep one panel open. Folding the other one gives its space to the one in use. */
export const folded = createSavedStore<'sounds' | 'instrument' | 'none'>('roadie.folded', ['none', 'sounds', 'instrument'], 'none');

/** Which instrument lies along the bottom of the Play view. */
export const surface = createSavedStore('roadie.surface', ['neck', 'keys', 'learn'], 'neck');

/** The letters of the computer keyboard play notes. */
export const typing = createStore(false);
/** Lowest C on the screen and under the letter A. Three octaves from C2 hold most of a guitar's notes. */
export const keysOctave = createStore(globalThis.innerWidth < 1300 ? 3 : 2);
