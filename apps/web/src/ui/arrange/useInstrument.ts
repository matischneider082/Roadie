import { useEffect } from 'react';
import { useStudio } from '../../core/react';
import type { Studio } from '../../core/studio';

/** Recording, counting in, or waiting for the first note. The view has a take only once it has begun. */
const isRecording = ({ status: { state }, view }: Studio): boolean => view.recording !== null || (state !== 'stopped' && state !== 'playing');

/**
 * As long as this is open the instrument plays that track, and afterwards what it played before. Null for none. Not while
 * something is recorded, or about to be: that goes wherever the instrument goes.
 */
export function useInstrument(track: number | null): void {
  const studio = useStudio();
  useEffect(() => {
    const { armed } = studio.view;
    if (track === null || track === armed || isRecording(studio)) return;
    const song = studio.currentSong;
    studio.dispatch({ type: 'armTrack', track });
    return () => {
      const { view } = studio;
      // Unless it was given to another track meanwhile.
      if (view.armed !== track || isRecording(studio) || studio.currentSong !== song) return;
      const before = view.project.tracks.find(({ id }) => id === armed);
      if (before) studio.dispatch({ type: 'armTrack', track: before.id });
    };
  }, [studio, track]);
}
