import { useJam, useStudio, useView } from '../../core/react';
import { Button } from '../controls';
import { useStatus } from './useStatus';

/**
 * Covers the view while recording is about to start. Touches pass through, so the neck still plays,
 * and while the app waits for a note the neck, if it is there, stays lit.
 */
export function RecordOverlay({ overNeck }: { overNeck: boolean }) {
  const studio = useStudio();
  const state = useStatus((status) => status.state);
  const count = useStatus((status) => status.countIn);
  const jam = useJam();
  const track = useView((view) => view.project.tracks.find((t) => t.id === view.armed)?.name);
  if (state === 'countIn' && count > 0) {
    return (
      <div className="record-overlay counting" role="timer" aria-live="assertive">
        <span key={count} className="count">
          {count}
        </span>
      </div>
    );
  }
  // The clicks are heard at the host's only, and so is the note that recording may be waiting for.
  if (jam) {
    if (state !== 'countIn') return null;
    return (
      <div className="record-overlay" data-over-neck={overNeck || undefined} role="status">
        <p className="waiting">Get ready</p>
        <p>{jam.host ?? 'The host'} is counting in. Recording starts in a moment.</p>
      </div>
    );
  }
  if (state !== 'waiting') return null;
  return (
    <div className="record-overlay" data-over-neck={overNeck || undefined} role="status">
      <p className="waiting">Waiting for your first note</p>
      <p>Play anything{track && ` on ${track}`} and recording starts with it.</p>
      <Button size="large" variant="second" onClick={() => studio.dispatch({ type: 'playStop' })}>
        Cancel
      </Button>
    </div>
  );
}
