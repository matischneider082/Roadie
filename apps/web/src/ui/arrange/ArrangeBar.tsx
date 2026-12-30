/**
 * The line at the foot of Arrange: what can be done with what is selected, or what can be added while nothing is. In a
 * window below 1180 px there is room for one of the two, so adding and zooming step aside.
 */
import { MAX_TRACKS } from '../../core/music';
import { useJam, useStudio, useView } from '../../core/react';
import { Button } from '../controls';
import { usePlayerOn } from '../jam/PlayerDot';
import { COMPACT_QUERY, NARROW_QUERY, useIsPhone, useMediaQuery } from '../mobile/viewport';
import { useSelection } from '../selection';
import { Action, ActionBar, barsOf, GroupBar, MenuAction, SelectAction, useIsTiny } from './ActionBar';
import { findRegions, samePlaces, type Place } from './commands';

const compact = globalThis.matchMedia?.(COMPACT_QUERY) ?? null;
const narrow = globalThis.matchMedia?.(NARROW_QUERY) ?? null;

interface Props {
  onEdit: (region: number) => void;
  onAddTrack: () => void;
  onAddDrummer: () => void;
  onZoom: (factor: number) => void;
}

export function ArrangeBar({ onEdit, ...adding }: Props) {
  const isCompact = useMediaQuery(compact);
  const jam = useJam();
  const ids = useSelection((s) => s.regions);
  const places = useView((view) => findRegions(view.project, ids), samePlaces);
  const [place] = places;
  const isFixed = place !== undefined && jam !== null && !jam.granted.track(place.track.id);
  return (
    <div className="arrange-bar">
      {!isCompact && <AddButtons {...adding} />}
      {!place ? (
        <NothingSelected {...adding} isCompact={isCompact} />
      ) : isFixed ? (
        <NotYours place={place} />
      ) : places.length > 1 ? (
        <GroupBar places={places} />
      ) : (
        <ActionBar place={place} onEdit={() => onEdit(place.region.id)} />
      )}
      <Said places={places} />
    </div>
  );
}

const ZOOM = 1.5;

/** What a guest without the right to change the song has none of. */
const useMaySong = (): boolean => useJam()?.granted.song ?? true;

function useAdd({ onAddTrack, onAddDrummer }: Pick<Props, 'onAddTrack' | 'onAddDrummer'>) {
  const isFull = useView((view) => view.project.tracks.length >= MAX_TRACKS);
  return [
    { label: 'Track', onSelect: onAddTrack, disabled: isFull, why: isFull ? 'A song can hold 16 tracks' : undefined },
    { label: 'Drummer', onSelect: onAddDrummer, disabled: false, why: undefined },
  ];
}

/** Beside the bar in a wide window, where they are always there. */
function AddButtons(adding: Pick<Props, 'onAddTrack' | 'onAddDrummer'>) {
  const items = useAdd(adding);
  if (!useMaySong()) return null;
  return (
    <div className="add-buttons">
      {items.map(({ label, onSelect, disabled, why }) => (
        <Button key={label} icon="plus" disabled={disabled} title={why} onClick={onSelect}>
          {label}
        </Button>
      ))}
    </div>
  );
}

function NothingSelected({ isCompact, onZoom, ...adding }: Omit<Props, 'onEdit'> & { isCompact: boolean }) {
  const items = useAdd(adding);
  const isNarrow = useMediaQuery(narrow);
  const isPhone = useIsPhone();
  const maySong = useMaySong();
  const isGuest = useJam() !== null;
  const mayAdd = isCompact && maySong;
  return (
    <div className="action-bar" role="toolbar" aria-label="Timeline" data-cells={isGuest ? 'guest' : 'own'} data-nothing>
      <div className="action-what">
        {mayAdd &&
          !isNarrow &&
          items.map(({ label, onSelect, disabled, why }) => (
            <Action key={label} icon="plus" disabled={disabled} title={why} onClick={onSelect}>
              {label}
            </Action>
          ))}
        <Hint />
      </div>
      {mayAdd && isNarrow && (
        <MenuAction cell="edit" icon="plus" label="Add" items={() => items.map(({ why, ...item }) => ({ ...item, icon: 'plus', detail: why }))}>
          Add
        </MenuAction>
      )}
      <SelectAction />
      {isPhone && (
        <>
          <Action cell="more" icon="zoomOut" aria-label="Zoom out" onClick={() => onZoom(1 / ZOOM)}>
            {isNarrow ? 'Out' : 'Zoom out'}
          </Action>
          <Action cell="delete" icon="zoomIn" aria-label="Zoom in" onClick={() => onZoom(ZOOM)}>
            {isNarrow ? 'In' : 'Zoom in'}
          </Action>
        </>
      )}
    </div>
  );
}

/** What a finger can do here. An empty song says so in the timeline itself. */
function Hint() {
  const jam = useJam();
  const maySong = useMaySong();
  const isSelecting = useSelection((s) => s.selecting);
  const isTiny = useIsTiny();
  const isEmpty = useView((view) => !view.recording && view.project.tracks.every((track) => track.regions.length === 0));
  const words = !maySong
    ? `You can change your own track. The rest belongs to ${jam?.host ?? 'the host'}.`
    : isEmpty
      ? ''
      : isSelecting
        ? `Tap blocks, or draw a box.${isTiny ? '' : ' Two fingers scroll.'}`
        : 'Tap a block to move, loop or edit it.';
  return <p className="arrange-hint">{words}</p>;
}

/** A region on a track this guest may only look at. */
function NotYours({ place: { track, region } }: { place: Place }) {
  const studio = useStudio();
  const player = usePlayerOn(track.id);
  return (
    <div className="action-bar">
      <p className="action-what">
        <b>{region.name}</b>
        <small>{barsOf([region], studio.view.project.timeSig)}</small>
      </p>
      <p className="arrange-hint">
        {player ? `This is ${player.name}'s track.` : `This track belongs to the song.`} You can look at it, but not change it.
      </p>
    </div>
  );
}

/** The timeline is a drawing, so a screen reader hears from here what is selected. */
function Said({ places }: { places: readonly Place[] }) {
  const sig = useView((view) => view.project.timeSig);
  const [first] = places;
  const bars = first && barsOf(places.map(({ region }) => region), sig).toLowerCase();
  const words = !first
    ? 'Nothing selected'
    : places.length > 1
      ? `${places.length} blocks, ${bars}`
      : `${first.region.name}, ${bars}, on ${first.track.name}`;
  return (
    <p className="arrange-said" role="status">
      {words}
    </p>
  );
}
