import { useEffect } from 'react';
import { useStudio } from '../../core/react';

/** As long as this is open the instrument plays that track, and afterwards what it played before. Null for none. */
export function useInstrument(track: number | null): void {
  const studio = useStudio();
  useEffect(() => {
    const { armed, recording } = studio.view;
    if (track === null || track === armed || recording) return;
    const song = studio.currentSong;
    studio.dispatch({ type: 'armTrack', track });
    return () => {
      const { view } = studio;
      // Unless it was given to another track meanwhile.
      if (view.armed !== track || view.recording || studio.currentSong !== song) return;
      const before = view.project.tracks.find(({ id }) => id === armed);
      if (before) studio.dispatch({ type: 'armTrack', track: before.id });
    };
  }, [studio, track]);
}
