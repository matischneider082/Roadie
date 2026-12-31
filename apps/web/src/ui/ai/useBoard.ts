import { useStudio } from '../../core/react';
import { playShows } from '../board/pedals';
import { folded, showView, surface } from '../frame/state';
import { showPane } from '../mobile/panes';
import { useIsPhone } from '../mobile/viewport';
import { isSearching } from '../play/songs';
import { useSelection } from '../selection';

/**
 * The pedalboard is where the sound on the track is tuned, also one that was just found: the panel has no knobs of its
 * own. It stands beside the panel. A phone has no room for both, so there the panel makes way.
 */
export function useBoard(): { isOpen: boolean; toggle: () => void } {
  const studio = useStudio();
  const isPhone = useIsPhone();
  const inPlay = useSelection((selection) => selection.view === 'play');
  const isShown = playShows.use() === 'board';
  const isCovered = [folded.use() === 'sounds', surface.use() === 'learn', isSearching.use()].some(Boolean);
  const isOpen = !isPhone && inPlay && isShown && !isCovered;
  const toggle = () => {
    if (isOpen) return playShows.set('sounds');
    if (isPhone) return showPane(studio, 'board');
    if (folded.get() === 'sounds') folded.set('none');
    if (surface.get() === 'learn') surface.set('neck');
    isSearching.set(false);
    playShows.set('board');
    showView(studio, 'play');
  };
  return { isOpen, toggle };
}
