import { useStudio, useView } from '../../core/react';
import type { Patch } from '../../core/model';
import { usualSound } from './shelves';

/** The sound as its maker left it: the factory, the player, or a language model. Null if no one knows it. */
export function useUsual(sound: Patch): Patch | null {
  const studio = useStudio();
  const mySounds = useView((view) => view.mySounds);
  const ideas = studio.ai.state.designer?.turns.flatMap((turn) => turn.reply.sounds) ?? [];
  return usualSound(sound, [studio.catalog.patches, mySounds, ideas]);
}
