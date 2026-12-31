import type { ReactNode } from 'react';
import { isSilent, type Jam } from '../../core/jam';
import { useStatus } from '../frame/useStatus';
import { Amp } from './Amp';
import './door.css';
import { hostName } from './peopleWords';

/** Quieter than this nobody hears anything. */
const SILENCE = 0.004;

/** In place of an instrument, for somebody who is only here to listen. The amp shows whether there is something to hear. */
export function Listening({ jam, children }: { jam: Jam; children?: ReactNode }) {
  const host = hostName(jam);
  const isRunning = useStatus(({ state }) => state === 'playing' || state === 'recording');
  const isHeard = useStatus(({ masterPeak }) => Math.max(...masterPeak) > SILENCE);
  const starts = jam.settings.everyoneTransport ? 'somebody' : host;
  return (
    <div className="door listening">
      <div className="door-page">
        <Amp heat={(isSilent(jam) ? isRunning : isHeard) ? 'hot' : 'on'} />
        <div>
          <h1>You are listening</h1>
          <p>
            {isSilent(jam)
              ? `The song comes from ${host}'s speakers.`
              : isRunning
                ? 'You hear the song and everybody in it.'
                : `You hear everybody who plays, and the song as soon as ${starts} starts it.`}{' '}
            When {host} lets you play, your instrument appears here.
          </p>
          {children}
        </div>
      </div>
    </div>
  );
}
