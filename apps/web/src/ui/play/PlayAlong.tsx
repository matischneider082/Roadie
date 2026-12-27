import { useEffect, useRef, type KeyboardEvent } from 'react';
import marks from '../../../../../assets/station-marks.json';
import { useStudio } from '../../core/react';
import { Icon, isKeyboardUser } from '../controls';
import { createStore } from '../store';
import { DrummerButton } from './DrummerButton';
import type { StationRow } from './shelves';
import { isSearching } from './songs';
import { SoundTile } from './SoundTile';

interface PlayAlongProps {
  /** At least one. */
  stations: readonly StationRow[];
  /** Id of the sound that plays now. */
  current: string;
  onChoose: (id: string) => void;
}

/** The station that is open. A visit to the tuner or the mixer leads back to it. */
export const lastStation = createStore('');

/**
 * Roadie Radio. First "Which song?", below it the stations, and beside them the
 * sounds of the chosen one, each with what to do with it, and a drummer.
 */
export function PlayAlong({ stations, current, onChoose }: PlayAlongProps) {
  const { catalog } = useStudio();
  const last = lastStation.use();
  const shown = stations.find(({ id }) => id === last) ?? stations[0]!;
  const choose = (sound: string) => {
    lastStation.set(shown.id);
    onChoose(sound);
  };
  return (
    <>
      <div className="along-list">
        {catalog.songs.length > 0 && (
          <button type="button" className="which-song" onClick={() => isSearching.set(true)}>
            <Icon name="search" />
            Which song?
          </button>
        )}
        {import.meta.env.VITE_SESSION_ROOM === '1' && (
          <a href="/room/" target="_blank" rel="noopener noreferrer">Reference player and calls ↗</a>
        )}
        <Stations stations={stations} shown={shown.id} />
      </div>
      <div key={shown.id} className="along-sounds scrolls" role="group" aria-label={shown.name}>
        {shown.sounds.map(({ patch, role, hint }) => (
          <SoundTile key={`${role} ${patch.id}`} sound={patch} isCurrent={patch.id === current} detail={hint} end={role} onChoose={choose} />
        ))}
        {shown.groove && <DrummerButton groove={shown.groove} asTile />}
      </div>
    </>
  );
}

function StationMark({ id }: { id: string }) {
  const mark = marks[id as keyof typeof marks];
  if (!mark) return <Icon name="drum" />;
  return (
    <svg aria-hidden="true" className="station-mark" viewBox="0 0 24 24" style={{ backgroundColor: 'var(--string-' + mark.color + ')' }}>
      {mark.paths.map((path) => <path key={path} d={path} />)}
    </svg>
  );
}

function Stations({ stations, shown }: { stations: readonly StationRow[]; shown: string }) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    void list.current!.querySelector('[aria-checked="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [shown]);
  const onKeyDown = (event: KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || !isKeyboardUser()) return;
    event.preventDefault();
    event.stopPropagation();
    const at = stations.findIndex(({ id }) => id === shown);
    const next = stations[(at + step + stations.length) % stations.length]!;
    lastStation.set(next.id);
    list.current!.querySelector<HTMLElement>(`[data-station="${next.id}"]`)?.focus();
  };
  return (
    <div ref={list} className="stations scrolls" role="radiogroup" aria-label="Roadie Radio" onKeyDown={onKeyDown}>
      {stations.map(({ id, name, music }) => (
        <button
          key={id}
          type="button"
          role="radio"
          data-station={id}
          aria-checked={id === shown}
          tabIndex={id === shown ? 0 : -1}
          onClick={() => lastStation.set(id)}
        >
          <StationMark id={id} />
          <b>{name}</b>
          <span>{music}</span>
        </button>
      ))}
    </div>
  );
}
