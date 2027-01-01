import type { Jam } from '../../core/jam';
import type { TransportState } from '../../core/model';
import { useView } from '../../core/react';
import { Position } from '../frame/Position';
import { formatTempo } from '../frame/tapTempo';
import { useStatus } from '../frame/useStatus';
import './jam.css';
import { hostName } from './peopleWords';

const WORDS: Record<TransportState, string> = {
  stopped: 'Stopped',
  countIn: 'Counting in',
  waiting: 'Waiting',
  playing: 'Playing',
  recording: 'Recording',
};

/**
 * What the song does and where it is, on a phone: large enough for the stool. What it does is read aloud whenever that
 * changes; where it is would never stop.
 */
export function SongNow({ jam }: { jam: Jam }) {
  const state = useStatus((status) => status.state);
  const { name, tempo, timeSig } = useView(({ project }) => ({ name: project.name, tempo: project.tempo, timeSig: project.timeSig }));
  return (
    <div className="now">
      <p className="now-state" role="status">
        <b>{WORDS[state]}</b>
        {state === 'waiting' && <small>Recording starts when {hostName(jam)} plays.</small>}
      </p>
      <Position />
      {state !== 'waiting' && (
        <p className="now-song">
          <span>{name}</span>
          <span>{formatTempo(tempo)} bpm</span>
          <span>
            {timeSig.num}/{timeSig.den}
          </span>
        </p>
      )}
    </div>
  );
}
