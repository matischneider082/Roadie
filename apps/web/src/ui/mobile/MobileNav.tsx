/** Thumb-reachable bottom navigation bar for phones, using ivory 2 px underlines with no glyphs per look.md. */
import { isWithoutInputs } from '../../core/jam';
import { useJam, useStudio, useView } from '../../core/react';
import { playShows } from '../board/pedals';
import { controllerOpen, openController, sheet, showView, toggleTuner } from '../frame/state';
import { useSelection } from '../selection';
import { askPanel } from '../store';
import { closeMobileOverlays, surfaceExpanded } from './state';

/** Identifiers for every destination in the phone bottom tab bar. */
export type MobileTab = 'play' | 'board' | 'controller' | 'arrange' | 'mix' | 'tuner';

/** Ordered list of mobile bottom tabs (text-only per look.md Rule 3 and Rule 4). */
const ALL_TABS: readonly { value: MobileTab; label: string }[] = [
  { value: 'play', label: 'Play' },
  { value: 'board', label: 'Board' },
  { value: 'controller', label: 'Control' },
  { value: 'arrange', label: 'Arrange' },
  { value: 'mix', label: 'Mix' },
  { value: 'tuner', label: 'Tuner' },
];

/** Renders the bottom navigation bar docked above the safe-area inset on phone viewports. */
export function MobileNav() {
  const studio = useStudio();
  const jam = useJam();
  const chosen = useSelection((selection) => selection.view);
  const tuning = useView((view) => view.tuner);
  const controlling = controllerOpen.use();
  const shows = playShows.use();

  const tabs = isWithoutInputs(jam) ? ALL_TABS.filter(({ value }) => value !== 'tuner') : ALL_TABS;
  // Create is opened from the sheet of controls, so while it is open none of these is where you are.
  const active: MobileTab | null = tuning
    ? 'tuner'
    : controlling
      ? 'controller'
      : chosen === 'play' && shows === 'board'
        ? 'board'
        : chosen === 'create'
          ? null
          : chosen;

  /** Navigates cleanly to the selected destination and dismisses transient sheets or expanded overlays. */
  const choose = (tab: MobileTab) => {
    closeMobileOverlays();
    sheet.set(null);
    askPanel.set(false);
    if (tab === 'tuner') {
      if (!tuning) toggleTuner(studio);
      return;
    }
    if (tab === 'controller') {
      openController(studio);
      return;
    }
    if (tab === 'play') {
      playShows.set('sounds');
      showView(studio, 'play');
      return;
    }
    if (tab === 'board') {
      surfaceExpanded.set(false);
      playShows.set('board');
      showView(studio, 'play');
      return;
    }
    showView(studio, tab);
  };

  return (
    <nav className="mobile-nav" aria-label="Views" data-behind-sheets>
      <div className="mobile-nav-list" role="radiogroup" aria-label="Views">
        {tabs.map(({ value, label }) => {
          const isCurrent = value === active;
          return (
            <button
              key={value}
              type="button"
              role="radio"
              aria-checked={isCurrent}
              data-value={value}
              onClick={() => choose(value)}
            >
              <span>{label}</span>
            </button>
          );
        })}
      </div>
    </nav>
  );
}
