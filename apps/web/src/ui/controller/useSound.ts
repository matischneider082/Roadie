import type { Patch, Track } from '../../core/model';
import { useStudio } from '../../core/react';
import { haptic } from './logic';

/** Another kind of dirt, amp or motion, as one step of Undo. */
export function useSetSound({ id }: Track): (patch: Patch) => void {
  const studio = useStudio();
  return (patch) => {
    haptic(10);
    studio.dispatch({ type: 'setSound', track: id, patch });
    studio.dispatch({ type: 'endGesture' });
  };
}
