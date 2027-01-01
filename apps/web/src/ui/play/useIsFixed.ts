import { useJam } from '../../core/react';

/** A guest may look at what somebody else plays, but not change it. */
export function useIsFixed(track: number): boolean {
  const jam = useJam();
  return jam !== null && !jam.granted.track(track);
}
