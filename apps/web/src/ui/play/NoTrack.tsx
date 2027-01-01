import { MAX_TRACKS } from '../../core/music';
import { useJam, useStudio, useView } from '../../core/react';
import { Button } from '../controls';
import { hostName } from '../jam/peopleWords';

interface Silence {
  why: string;
  /** What a guest can do about it. Only the host can give them a track. */
  help?: string;
}

/** Why the instrument is silent, if there is no track that would sound. A guest's is their own, whichever they look at. */
export function useSilence(): Silence | null {
  const jam = useJam();
  const isThere = useView((view) => {
    const own = jam ? jam.me?.track : view.armed;
    return view.project.tracks.some(({ id }) => id === own);
  });
  const isFull = useView((view) => view.project.tracks.length >= MAX_TRACKS);
  if (isThere) return null;
  if (!jam) return { why: 'Add a track to hear it.' };
  // Whoever is let play gets a track, but is not thought of again once there is room for another.
  const again = `choose ${jam.me?.rights === 'change' ? 'Play and change the song' : 'Play'} for you again.`;
  return {
    why: 'There is no track for you yet.',
    help: isFull
      ? `This song has all the ${MAX_TRACKS} tracks it can have. Ask ${hostName(jam)} to delete one, and then to ${again}`
      : `Ask ${hostName(jam)} to ${again}`,
  };
}

/** In place of the sounds where there is no track, or, with `isLine`, over a lesson, which can be read without one. */
export function NoTrack({ isLine = false }: { isLine?: boolean }) {
  const studio = useStudio();
  const jam = useJam();
  const { why, help } = useSilence() ?? { why: '' };
  return (
    <div className={isLine ? 'no-track-line' : 'no-track'}>
      {!isLine && <h1>{jam ? 'No track for you yet' : 'Nothing to play yet'}</h1>}
      <p>{isLine ? [why, help].filter(Boolean).join(' ') : help ?? 'Add a track and it gets a sound.'}</p>
      {!jam && (
        <Button
          size="large"
          variant="answer"
          icon="plus"
          onClick={() => studio.dispatch({ type: 'addTrack', preset: studio.catalog.patches[0]!.id })}
        >
          Add a track
        </Button>
      )}
    </div>
  );
}
