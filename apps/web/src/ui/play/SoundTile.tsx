import type { CSSProperties, ReactNode } from 'react';
import type { Patch } from '../../core/model';
import { Row } from '../controls';
import { useAbsent, useLoading } from './useLoading';
import { useListKeys } from './useListKeys';

interface SoundTileProps {
  sound: Patch;
  isCurrent: boolean;
  /** Null if it can only be looked at. */
  onChoose: ((id: string) => void) | null;
  /** A second line, such as what to play with it. */
  detail?: ReactNode;
  /** At the other end of the line. */
  end?: ReactNode;
  tabIndex?: number;
}

/**
 * One sound to tap; the current one has a lamp. A line along its foot shows how much of its recordings has arrived, and
 * a word below its name that there are none, as far as Roadie knows.
 */
export function SoundTile({ sound, isCurrent, onChoose, detail, end, tabIndex }: SoundTileProps) {
  const share = useLoading(sound);
  const isStandIn = useAbsent(sound) !== null;
  return (
    <Row
      className="sound-tile"
      data-id={sound.id}
      title={sound.name}
      tabIndex={tabIndex}
      aria-pressed={isCurrent}
      current={isCurrent}
      detail={detail ?? (isStandIn ? 'Stand-in' : undefined)}
      end={end}
      style={share === null ? undefined : ({ '--share': share } as CSSProperties)}
      data-loading={share === null ? undefined : ''}
      disabled={!onChoose}
      onClick={() => onChoose?.(sound.id)}
    >
      {sound.name}
    </Row>
  );
}

interface SoundTilesProps {
  /** Read aloud. */
  label: string;
  sounds: readonly Patch[];
  /** Id of the sound that is on. */
  current: string;
  onChoose: ((id: string) => void) | null;
}

export function SoundTiles({ label, sounds, current, onChoose }: SoundTilesProps) {
  const { stop, keys } = useListKeys(sounds.map(({ id }) => id), current);
  return (
    <div className="sound-tiles" role="group" aria-label={label} {...keys}>
      {sounds.map((sound) => (
        <SoundTile key={sound.id} sound={sound} isCurrent={sound.id === current} tabIndex={sound.id === stop ? 0 : -1} onChoose={onChoose} />
      ))}
    </div>
  );
}
