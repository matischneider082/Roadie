import { useStudio, useView } from '../../core/react';
import type { Patch } from '../../core/model';
import { usualOf } from './chooseSound';

/** The sound as its maker left it; see `usualOf`. */
export function useUsual(sound: Patch): Patch | null {
  const studio = useStudio();
  useView((view) => view.mySounds);
  return usualOf(studio, sound);
}
