import { useEffect, useMemo, useRef } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import type { Patch, Track } from '../../core/model';
import { Chooser, type Option } from '../controls';
import { createStore } from '../store';
import { chooseSound } from './chooseSound';
import { lately } from './lately';
import { MySounds } from './MySounds';
import { lastStation, PlayAlong } from './PlayAlong';
import { reveal } from './reveal';
import { KINDS, partOf, shelfAfter, SHELF_NAMES, shelfOf, shownSounds, stationRows, type Shelf, type Stock } from './shelves';
import { currentPart, pinnedSong } from './songs';
import { SoundTiles } from './SoundTile';
import { useIsFixed } from './useIsFixed';

/** The player's own first, because that is where what they come back to is. */
const SHELVES: readonly Option<Shelf>[] = (['mine', ...KINDS, 'along'] as const).map((value) => ({
  value,
  label: SHELF_NAMES[value],
  apart: value === 'along',
}));

/** All sounds, one tap away. */
export function SoundPicker({ track }: { track: Track }) {
  const studio = useStudio();
  const jam = useJam();
  const picker = useRef<HTMLDivElement>(null);
  const stations = useMemo(() => stationRows(studio.catalog), [studio.catalog]);
  const [shelf, setShelf] = useShelf(track.patch);
  const choose = useIsFixed(track.id) ? null : (preset: string) => chooseSound(studio, track, preset);
  const isThere = (one: Shelf) => (one === 'along' ? stations.length > 0 : one !== 'mine' || !jam);
  const isKind = (KINDS as readonly Shelf[]).includes(shelf);
  useEffect(() => {
    if (isKind) shownSounds.set(null);
  }, [isKind]);
  useEffect(() => {
    // The arrows or a song may have brought them from beyond the edge.
    for (const box of picker.current!.querySelectorAll<HTMLElement>('.chooser, .sound-shelf')) {
      reveal(box, box.querySelector('[aria-checked="true"], .sound-tile[data-current]'));
    }
  }, [shelf, track.patch.id]);
  return (
    <div ref={picker} className="sound-picker">
      <Chooser label="Kind of sound" options={SHELVES.filter(({ value }) => isThere(value))} value={shelf} onChange={setShelf} />
      <div key={shelf} className="sound-shelf scrolls">
        {shelf === 'mine' ? (
          <MySounds track={track} onChoose={choose} />
        ) : shelf === 'along' ? (
          <PlayAlong stations={stations} current={track.patch.id} onChoose={choose} />
        ) : (
          <SoundTiles
            label={SHELF_NAMES[shelf]}
            sounds={studio.catalog.patches.filter((sound) => sound.category === shelf)}
            current={track.patch.id}
            onChoose={choose}
          />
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
  const shelf = !last ? shelfOf(sound, stock) : last.sound === sound.id || isPart ? last.shelf : shelfAfter(last.shelf, sound, stock, lately.get());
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
