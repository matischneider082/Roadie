import type { Jam } from '../../core/jam';
import { useStudio, useView } from '../../core/react';
import { IconButton } from '../controls';
import { Notice } from '../frame/Notice';
import { useStatus } from '../frame/useStatus';
import { Surface } from '../play/Surface';
import './jam.css';
import { LeaveButton } from './LeaveButton';
import { Listening } from './Listening';
import { People } from './People';

/**
 * The whole app on a phone, for a guest: an instrument, its sound, and the people around it. What needs
 * more room than a phone has is left to larger screens.
 */
export function Pocket({ jam }: { jam: Jam }) {
  const studio = useStudio();
  const own = jam.me?.track ?? null;
  const sound = useView((view) => view.project.tracks.find((track) => track.id === own)?.patch.name);
  const recording = useStatus((status) => status.state === 'recording');
  const step = (offset: number) => own !== null && studio.dispatch({ type: 'stepPreset', track: own, offset });
  return (
    <div className="pocket" data-recording={recording || undefined}>
      <People jam={jam} />
      <LeaveButton jam={jam} />
      <div className="pocket-sound">
        {sound && jam.rights !== 'listen' && (
          <>
            <IconButton icon="left" label="Previous sound" onClick={() => step(-1)} />
            <h1>{sound}</h1>
            <IconButton icon="right" label="Next sound" onClick={() => step(1)} />
          </>
        )}
      </div>
      {jam.rights === 'listen' ? <Listening jam={jam} /> : <Surface hasLessons={false} />}
      <Notice beside={null} />
    </div>
  );
}
