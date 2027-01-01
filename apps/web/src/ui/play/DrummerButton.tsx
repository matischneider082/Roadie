import { useJam, useStudio, useView } from '../../core/react';
import type { GrooveInfo } from '../../core/model';
import { Button, Row, type IconName } from '../controls';
import { useStatus } from '../frame/useStatus';
import { stopPreview } from './songs';
import { addDrummer, drummerIn, lastDrummer } from './addDrummer';

interface DrummerButtonProps {
  groove: GrooveInfo;
  /** With a second line that names the pattern. */
  asTile?: boolean;
}

interface DrummerWords {
  label: string;
  detail: string;
  icon: IconName;
  add: () => void;
}

/** Puts a drummer into the song and says so for as long as it is there. Null without a pattern, and for a guest who may not change the song. */
export function useDrummer(groove: GrooveInfo | null): DrummerWords | null {
  const studio = useStudio();
  const jam = useJam();
  const last = lastDrummer.use();
  const there = useView((view) => groove && drummerIn(view.project, groove, last));
  const isStopped = useStatus((status) => status.state === 'stopped');
  if (!groove || (jam && !jam.granted.song)) return null;
  return {
    label: there ? 'Drummer added' : 'Add drummer',
    detail: there ? `From bar ${there.bar}${isStopped ? '. Press play.' : ''}` : `${groove.name}, ${Math.round(groove.tempo)} bpm`,
    icon: there ? 'check' : 'drum',
    add: () => {
      if (studio.status.previewingGroove) stopPreview(studio);
      const added = addDrummer(studio, groove, studio.playheadTick());
      if (added) lastDrummer.set(added);
    },
  };
}

export function DrummerButton({ groove, asTile }: DrummerButtonProps) {
  const drummer = useDrummer(groove);
  if (!drummer) return null;
  const { label, detail, icon, add } = drummer;
  if (!asTile) {
    return (
      <Button className="add-drummer" icon={icon} title={`${label}: ${detail}`} aria-label={`${label}: ${detail}`} onClick={add}>
        {label}
      </Button>
    );
  }
  return (
    <Row className="drummer-tile" icon={icon} detail={detail} onClick={add}>
      {label}
    </Row>
  );
}
