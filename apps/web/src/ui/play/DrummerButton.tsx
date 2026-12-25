import { useJam, useStudio, useView } from '../../core/react';
import type { GrooveInfo } from '../../core/model';
import { Button, Row } from '../controls';
import { useStatus } from '../frame/useStatus';
import { stopPreview } from './songs';
import { addDrummer, drummerIn, lastDrummer } from './addDrummer';

interface DrummerButtonProps {
  groove: GrooveInfo;
  /** With a second line that names the pattern. */
  asTile?: boolean;
}

/** Puts a drummer into the song and says so for as long as it is there. Nothing for a guest who may not change the song. */
export function DrummerButton({ groove, asTile }: DrummerButtonProps) {
  const studio = useStudio();
  const jam = useJam();
  const last = lastDrummer.use();
  const there = useView((view) => drummerIn(view.project, groove, last));
  const isStopped = useStatus((status) => status.state === 'stopped');
  if (jam && !jam.granted.song) return null;

  const add = () => {
    if (studio.status.previewingGroove) stopPreview(studio);
    const added = addDrummer(studio, groove, studio.playheadTick());
    if (added) lastDrummer.set(added);
  };
  const label = there ? 'Drummer added' : 'Add drummer';
  const detail = there ? `From bar ${there.bar}${isStopped ? '. Press play.' : ''}` : `${groove.name}, ${Math.round(groove.tempo)} bpm`;
  if (!asTile) {
    return (
      <Button icon={there ? 'check' : 'drum'} title={`${label}: ${detail}`} aria-label={`${label}: ${detail}`} onClick={add}>
        {label}
      </Button>
    );
  }
  return (
    <Row className="drummer-tile" icon={there ? 'check' : 'drum'} detail={detail} onClick={add}>
      {label}
    </Row>
  );
}
