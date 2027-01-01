import { useEffect, useRef } from 'react';
import marks from '../../../../../assets/station-marks.json';
import { Button, Icon } from '../controls';
import { createStore } from '../store';
import { DrummerButton } from './DrummerButton';
import { shownSounds, type StationRow } from './shelves';
import { SoundTile } from './SoundTile';
import { useListKeys } from './useListKeys';

interface PlayAlongProps {
  /** At least one. */
  stations: readonly StationRow[];
  /** Id of the sound that plays now. */
  current: string;
  /** Null if it can only be looked at. */
  onChoose: ((id: string) => void) | null;
}

/** The station that is open, or nothing while all of them are shown. A visit to the tuner or the mixer leads back to it. */
export const lastStation = createStore('');

/** Roadie Radio: first all stations, then the sounds of the chosen one, each with what to do with it, and a drummer. */
export function PlayAlong({ stations, current, onChoose }: PlayAlongProps) {
  const last = lastStation.use();
  const place = useRef<HTMLDivElement>(null);
  const before = useRef(last);
  const shown = stations.find(({ id }) => id === last);
  useEffect(() => {
    if (before.current === last) return;
    const from = before.current;
    before.current = last;
    place.current!.closest('.sound-shelf')?.scrollTo(0, 0);
    // What was pressed is gone, so the focus goes to the way back, or to the station one comes from.
    if (document.activeElement !== document.body) return;
    place.current!.querySelector<HTMLElement>(last ? '.all-stations' : `[data-id="${from}"]`)?.focus();
  }, [last]);
  return (
    <div ref={place} className="along">
      {shown ? <Station station={shown} current={current} onChoose={onChoose} /> : <Stations stations={stations} />}
    </div>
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

function Stations({ stations }: { stations: readonly StationRow[] }) {
  const { stop, keys } = useListKeys(stations.map(({ id }) => id), '');
  useEffect(() => shownSounds.set(null), []);
  return (
    <>
      {import.meta.env.VITE_SESSION_ROOM === '1' && (
        <a href="/room/" target="_blank" rel="noopener noreferrer">Reference player and calls ↗</a>
      )}
      <div className="stations" role="group" aria-label="Roadie Radio" {...keys}>
        {stations.map(({ id, name, music }) => (
          <button key={id} type="button" data-id={id} title={`${name}: ${music}`} tabIndex={id === stop ? 0 : -1} onClick={() => lastStation.set(id)}>
            <StationMark id={id} />
            <b>{name}</b>
            <span>{music}</span>
          </button>
        ))}
      </div>
    </>
  );
}

function Station({ station, current, onChoose }: { station: StationRow } & Pick<PlayAlongProps, 'current' | 'onChoose'>) {
  const { id, name, music, sounds, groove } = station;
  const { stop, keys } = useListKeys(sounds.map(({ patch }) => patch.id), current);
  useEffect(() => shownSounds.set({ shelf: 'along', sounds: sounds.map(({ patch }) => patch.id) }), [sounds]);
  return (
    <>
      <header className="station">
        <Button className="all-stations" icon="left" edge="start" onClick={() => lastStation.set('')}>
          All stations
        </Button>
        <StationMark id={id} />
        <p>
          <b>{name}</b>
          <span>{music}</span>
        </p>
      </header>
      <div className="along-sounds" role="group" aria-label={name} {...keys}>
        {sounds.map(({ patch, role, hint }) => (
          <SoundTile
            key={`${role} ${patch.id}`}
            sound={patch}
            isCurrent={patch.id === current}
            detail={hint}
            end={role}
            tabIndex={patch.id === stop ? 0 : -1}
            onChoose={onChoose}
          />
        ))}
        {groove && <DrummerButton groove={groove} asTile />}
      </div>
    </>
  );
}
