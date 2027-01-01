import { useRef, useState } from 'react';
import { useJam, useView } from '../../core/react';
import { formatTempo } from './tapTempo';
import { TempoEditor } from './TempoEditor';

/** Tempo and time signature. They stand too close together to be told apart by a finger, so a tap opens both. */
export function TempoButton({ withClick }: { withClick?: boolean }) {
  const { tempo, timeSig } = useView((view) => ({ tempo: view.project.tempo, timeSig: view.project.timeSig }));
  const jam = useJam();
  const isFixed = jam !== null && !jam.granted.song;
  const [editing, setEditing] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <>
      <button
        ref={button}
        type="button"
        className="tempo-button"
        disabled={isFixed}
        aria-label={`Tempo, ${formatTempo(tempo)} beats per minute. Time signature, ${timeSig.num} ${timeSig.den}`}
        aria-haspopup="dialog"
        aria-expanded={editing}
        onClick={() => setEditing(!editing)}
      >
        <span>
          {formatTempo(tempo)} <small>bpm</small>
        </span>
        <span>
          {timeSig.num}/{timeSig.den}
        </span>
      </button>
      {editing && !isFixed && <TempoEditor anchor={button} withClick={withClick} onClose={() => setEditing(false)} />}
    </>
  );
}
