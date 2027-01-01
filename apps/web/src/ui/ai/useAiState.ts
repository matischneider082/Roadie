import { useSyncExternalStore } from 'react';
import type { AiState } from '../../core/ideas';
import { useStudio } from '../../core/react';

/** What became of the wishes for sounds. Unlike `useAi` it starts nothing, so it can be read outside the panel too. */
export function useAiState(): AiState {
  const { ai } = useStudio();
  return useSyncExternalStore(ai.subscribe, () => ai.state);
}
