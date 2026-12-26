import { useEffect, useMemo } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import type { Patch, Track } from '../../core/model';
import { Chooser, type Option } from '../controls';
import { createStore } from '../store';
import { CloudStudio } from './CloudStudio';
import { MySounds } from './MySounds';
import { lastStation, PlayAlong } from './PlayAlong';
import { partOf, shelfAfter, shelfOf, stationRows, type Shelf, type Stock } from './shelves';
import { currentPart, pinnedSong } from './songs';
import { SoundTile } from './SoundTile';

const SHELVES: readonly Option<Shelf>[] = [
  { value: 'keys', label: 'Keys' },
  { value: 'organ', label: 'Organ' },
  { value: 'guitar', label: 'Guitar' },
  { value: 'bass', label: 'Bass' },
  { value: 'pads', label: 'Pads' },
  { value: 'leads', label: 'Leads' },
  { value: 'drums', label: 'Drums' },
  { value: 'mine', label: 'My sounds', apart: true },
  { value: 'along', label: 'Roadie Radio', apart: true },
];

/** All sounds, one tap away. */
export function SoundPicker({ track }: { track: Track }) {
  const studio = useStudio();
  const jam = useJam();
  const stations = useMemo(() => stationRows(studio.catalog), [studio.catalog]);
  const [shelf, setShelf] = useShelf(track.patch);
  const choose = (preset: string) => studio.dispatch({ type: 'setPreset', track: track.id, preset });
  const isThere = (one: Shelf) => (one === 'along' ? stations.length > 0 : one !== 'mine' || !jam);
  return (
    <div className="sound-picker">
      <Chooser label="Kind of sound" options={SHELVES.filter(({ value }) => isThere(value))} value={shelf} onChange={setShelf} />
      <div key={shelf} className={`sound-shelf ${shelf === 'along' ? 'along' : 'scrolls'}`}>
        {shelf === 'mine' ? (
          <>
            {!jam && import.meta.env.VITE_STUDIO_SYNC === '1' && location.origin === 'https://getroadie.studio' && <CloudStudio />}
            <MySounds track={track} onChoose={choose} />
          </>
        ) : shelf === 'along' ? (
          <PlayAlong stations={stations} current={track.patch.id} onChoose={choose} />
        ) : (
          <div className="sound-tiles">
            {studio.catalog.patches
              .filter((sound) => sound.category === shelf)
              .map((sound) => (
                <SoundTile key={sound.id} sound={sound} isCurrent={sound.id === track.patch.id} onChoose={choose} />
              ))}
          </div>
        )}
      </div>
    </div>
  );
}

/** Outlives the view, so that a visit to the tuner or the mixer leads back to the same shelf. */
const lastShelf = createStore<{ shelf: Shelf; sound: string } | null>(null);

function useShelf(sound: Patch): [Shelf, (shelf: Shelf) => void] {
  const { catalog } = useStudio();
  const mySounds = useView((view) => view.mySounds);
  const last = lastShelf.use();
  const stock: Stock = { catalog, mySounds };
  // The parts of a song may not be among those of its station.
  const isPart = currentPart(pinnedSong.use(), sound) !== null && last?.shelf === 'along';
  const shelf = !last ? shelfOf(sound, stock) : last.sound === sound.id || isPart ? last.shelf : shelfAfter(last.shelf, sound, stock);
  useEffect(() => lastShelf.set({ shelf, sound: sound.id }), [shelf, sound.id]);
  return [shelf, (next) => lastShelf.set({ shelf: next, sound: sound.id })];
}

/** What to play with a sound that was picked from a station, while the stations are open. */
export function useStationPart(sound: Patch): string | null {
  const { catalog } = useStudio();
  const isAlong = lastShelf.use()?.shelf === 'along';
  const station = lastStation.use();
  return useMemo(() => (isAlong ? partOf(stationRows(catalog), station, sound.id) : null), [catalog, isAlong, station, sound.id]);
}
