import type { CSSProperties, ReactNode } from 'react';
import type { Patch } from '../../core/model';
import { Row } from '../controls';
import { useLoading } from './useLoading';

interface SoundTileProps {
  sound: Patch;
  isCurrent: boolean;
  onChoose: (id: string) => void;
  /** A second line, such as what to play with it. */
  detail?: ReactNode;
  /** At the other end of the line. */
  end?: ReactNode;
}

/** One sound to tap; the current one has a lamp. A line along its foot shows how much of its recordings has arrived. */
export function SoundTile({ sound, isCurrent, onChoose, detail, end }: SoundTileProps) {
  const share = useLoading(sound);
  return (
    <Row
      className="sound-tile"
      aria-pressed={isCurrent}
      current={isCurrent}
      detail={detail}
      end={end}
      style={share === null ? undefined : ({ '--share': share } as CSSProperties)}
      data-loading={share === null ? undefined : ''}
      onClick={() => onChoose(sound.id)}
    >
      {sound.name}
    </Row>
  );
}
