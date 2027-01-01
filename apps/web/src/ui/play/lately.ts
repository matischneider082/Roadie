/** What was played lately, for the way back to it. This device remembers it. */
import { useEffect } from 'react';
import { createStore, remember, remembered } from '../store';

const KEY = 'roadie.playedLately';
/** Whoever stays with a sound for so long was not only passing by. */
const STAYED_MS = 3000;
const MOST = 8;

/** The newest first, each once. */
export const withPlayed = (ids: readonly string[], id: string): string[] => [id, ...ids.filter((one) => one !== id)].slice(0, MOST);

export function readPlayed(text: string | null): string[] {
  try {
    const ids: unknown = JSON.parse(text ?? '[]');
    return Array.isArray(ids) ? ids.filter((id) => typeof id === 'string').slice(0, MOST) : [];
  } catch {
    return [];
  }
}

/** Ids of sounds. Some of them may not exist any more. */
export const lately = createStore<readonly string[]>(readPlayed(remembered(KEY)), (ids) => remember(KEY, JSON.stringify(ids)));

/** Takes note of the sound that is on, once somebody has stayed with it. */
export function usePlayedLately(sound: string | undefined): void {
  useEffect(() => {
    if (sound === undefined) return;
    const timer = setTimeout(() => lately.set(withPlayed(lately.get(), sound)), STAYED_MS);
    return () => clearTimeout(timer);
  }, [sound]);
}
