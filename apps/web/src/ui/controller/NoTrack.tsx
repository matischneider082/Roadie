import { useJam, useStudio } from '../../core/react';
import { Button } from '../controls';
import { hostName } from '../jam/peopleWords';

/** The way on while the song has no track. In somebody else's song only they can add one. */
export function NoTrack() {
  const studio = useStudio();
  const jam = useJam();
  if (jam && !jam.granted.song) return <p className="ctrl-ask">Ask {hostName(jam)} to add a track.</p>;
  return (
    <Button
      size="large"
      variant="answer"
      icon="plus"
      onClick={() => studio.dispatch({ type: 'addTrack', preset: studio.catalog.patches[0]!.id })}
    >
      Add a track
    </Button>
  );
}
