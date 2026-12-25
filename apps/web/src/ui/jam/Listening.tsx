import type { Jam } from '../../core/jam';
import { Amp } from './Amp';
import './door.css';
import { hostName } from './peopleWords';

/** In place of an instrument, for somebody who is only here to listen. */
export function Listening({ jam }: { jam: Jam }) {
  const host = hostName(jam);
  return (
    <div className="door listening">
      <div className="door-page">
        <Amp heat="hot" />
        <div>
          <h1>You are listening</h1>
          <p>
            {jam.sound === 'here' ? `You hear the song and everybody in it.` : `The song comes from ${host}'s speakers.`} When{' '}
            {host} lets you play, your instrument appears here.
          </p>
        </div>
      </div>
    </div>
  );
}
