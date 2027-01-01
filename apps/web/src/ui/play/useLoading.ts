import { useSyncExternalStore } from 'react';
import { useStudio } from '../../core/react';
import { isSilent } from '../../core/jam';
import type { Patch } from '../../core/model';
import { absentIn, loadingShare, type Absent } from './shelves';

/**
 * Follows the recordings of a sound; see `loadingShare`. In whole percent, to redraw no more than needed. A
 * browser that makes no sound fetches none, and running is only what it says so that nobody asks for a tap.
 */
export function useLoading(sound: Patch, isNext = false): number | null {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => {
    const isPlaying = studio.audio.state === 'running' && !isSilent(studio.jam);
    const share = loadingShare(sound, studio.instruments, isNext && isPlaying);
    return share === null ? null : Math.round(share * 100) / 100;
  });
}

/** The recording in whose place a stand-in is heard, if one is; see `absentIn`. */
export function useAbsent(sound: Patch): Absent | null {
  const studio = useStudio();
  const which = useSyncExternalStore(studio.subscribe, () => {
    const absent = absentIn(sound, studio.instruments);
    return absent && `${absent.why} ${absent.id}`;
  });
  return which === null ? null : absentIn(sound, studio.instruments);
}
