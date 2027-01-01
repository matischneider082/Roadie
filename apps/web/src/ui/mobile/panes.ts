/**
 * On a phone every interface is one pedal, and they stand in a row: a swipe brings the next one. What a pedal shows is
 * kept where the large layout keeps it as well, so that shortcuts lead to the right one.
 */
import { isWithoutInputs, type Jam } from '../../core/jam';
import { useJam, useView } from '../../core/react';
import type { Studio } from '../../core/studio';
import { playShows } from '../board/pedals';
import { sheet, showView, toggleTuner } from '../frame/state';
import { useSelection, type ViewName } from '../selection';
import { askPanel } from '../store';
import { closeMobileOverlays, phonePart, type PhonePart } from './state';

export type Pane = PhonePart | 'create' | 'board' | 'arrange' | 'mix' | 'tuner';

/** In the order in which a song comes about: have one written or find a sound, play, shape it, arrange and mix. */
const PANES: readonly { value: Pane; label: string }[] = [
  { value: 'create', label: 'Create' },
  { value: 'sounds', label: 'Sounds' },
  { value: 'play', label: 'Play' },
  { value: 'sliders', label: 'Sliders' },
  { value: 'board', label: 'Pedalboard' },
  { value: 'arrange', label: 'Arrange' },
  { value: 'mix', label: 'Mix' },
  { value: 'tuner', label: 'Tuner' },
];

/** Nobody writes in somebody else's song. */
export const panesFor = (jam: Jam | null) =>
  jam ? PANES.filter(({ value }) => value !== 'create' && !(value === 'tuner' && isWithoutInputs(jam))) : PANES;

/** Which pedal is in front, from what the rest of the interface says. */
export function paneOf(tuning: boolean, view: ViewName, shows: 'sounds' | 'board', part: PhonePart): Pane {
  if (tuning) return 'tuner';
  if (view !== 'play') return view;
  return shows === 'board' ? 'board' : part;
}

/** The pedal in front and its neighbours. */
export function usePanes() {
  const jam = useJam();
  const view = useSelection((selection) => selection.view);
  const tuning = useView((now) => now.tuner);
  const pane = paneOf(tuning, view, playShows.use(), phonePart.use());
  const panes = panesFor(jam);
  const at = panes.findIndex(({ value }) => value === pane);
  return { pane, panes, before: panes[at - 1], after: at < 0 ? undefined : panes[at + 1] };
}

/** A swipe may have wanted to see more of the mixer, and has not asked for the microphone. */
export function showPane(studio: Studio, pane: Pane, { bySwipe = false } = {}): void {
  closeMobileOverlays();
  sheet.set(null);
  askPanel.set(false);
  if (pane === 'tuner') {
    if (!studio.view.tuner) toggleTuner(studio, !bySwipe);
    return;
  }
  if (pane === 'create' || pane === 'arrange' || pane === 'mix') return showView(studio, pane);
  playShows.set(pane === 'board' ? 'board' : 'sounds');
  if (pane !== 'board') phonePart.set(pane);
  showView(studio, 'play');
}
