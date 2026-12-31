/**
 * The line at the foot of Arrange: what can be done with what is selected, or what can be added while nothing is. In a
 * view below 1180 px there is room for one of the two, so adding and zooming step aside. A new section always does,
 * and M is the way to one while something is selected.
 */
import { useEffect, useRef, type RefObject } from 'react';
import { MAX_TRACKS } from '../../core/music';
import type { SectionSpan } from '../../core/model';
import { useJam, useStudio, useView } from '../../core/react';
import { Button } from '../controls';
import { usePlayerOn } from '../jam/PlayerDot';
import { useIsPhone } from '../mobile/viewport';
import { useSelection } from '../selection';
import {
  Action,
  ActionBar,
  barsFrom,
  barsOf,
  GroupBar,
  MenuAction,
  PasteAction,
  SectionBar,
  SelectAction,
  useCells,
  type Cell,
} from './ActionBar';
import { clipName, findRegions, findSection, namedSections, samePlaces, type Place } from './commands';
import { useIsCompact, useIsNarrow, useIsTiny } from './room';

interface Props {
  onEdit: (region: number) => void;
  onAddTrack: () => void;
  onAddDrummer: () => void;
  /** Without a button when it comes from a menu, which is gone by then. */
  onAddSection: (button?: HTMLElement) => void;
  onRenameSection: (section: number, button: HTMLElement) => void;
  onZoom: (factor: number) => void;
  /** Paste or Duplicate have selected something new. */
  onMade: () => void;
}

export function ArrangeBar({ onEdit, onRenameSection, ...rest }: Props) {
  const { onMade } = rest;
  const isCompact = useIsCompact();
  const jam = useJam();
  const { regions, section } = useSelection((s) => ({ regions: s.regions, section: s.section }));
  const places = useView((view) => findRegions(view.project, regions), samePlaces);
  const span = useView((view) => findSection(view, section));
  const [place] = places;
  const isFixed = place !== undefined && jam !== null && !jam.granted.track(place.track.id);
  const line = useRef<HTMLDivElement>(null);
  useKeptFocus(line);
  return (
    <div className="arrange-bar" ref={line}>
      {!isCompact && <AddButtons {...rest} />}
      {span ? (
        <SectionBar span={span} onRename={(button) => onRenameSection(span.id, button)} onMade={onMade} />
      ) : !place ? (
        <NothingSelected {...rest} isCompact={isCompact} />
      ) : isFixed ? (
        <NotYours place={place} />
      ) : places.length > 1 ? (
        <GroupBar places={places} onMade={onMade} />
      ) : (
        <ActionBar place={place} onEdit={() => onEdit(place.region.id)} onMade={onMade} />
      )}
      <Said places={places} span={span} />
    </div>
  );
}

const PLACES: readonly Cell[] = ['edit', 'copy', 'paste', 'duplicate', 'select', 'more', 'delete'];
const placeOf = (element: Element): number =>
  PLACES.indexOf(element.closest<HTMLElement>('.action')?.style.gridRowStart as Cell);

/** Where the focus goes from a button that is gone: to the same place, or the nearest one before it. */
function nextTo(gone: Element, line: HTMLElement): HTMLElement | null | undefined {
  const buttons = [...line.querySelectorAll<HTMLElement>('.action-bar button:enabled')].filter((one) => one.getClientRects().length > 0);
  const place = placeOf(gone);
  const near = buttons.findLast((one) => placeOf(one) >= 0 && placeOf(one) <= place);
  // A guest may be offered nothing at all.
  return near ?? buttons[0] ?? line.parentElement?.querySelector<HTMLElement>('.lanes');
}

/**
 * Delete, Paste and "+ Section" change what stands in the line, and are gone themselves. Without this the focus would be
 * nowhere then, and the next Tab would begin at the top of the page.
 */
function useKeptFocus(line: RefObject<HTMLElement | null>): void {
  useEffect(() => {
    const element = line.current!;
    let last: HTMLElement | null = null;
    const look = ({ type, target }: Event) => {
      const at = target as HTMLElement;
      if (!element.contains(at)) {
        // What a button opens gives the focus back to it.
        if (!at.closest?.('.popover')) last = null;
      } else if (type === 'focusin') last = at;
    };
    const observer = new MutationObserver(() => {
      if (!last || last.isConnected || document.activeElement !== document.body) return;
      nextTo(last, element)?.focus({ preventScroll: true });
    });
    observer.observe(element, { childList: true, subtree: true });
    // The timeline takes the focus away without giving it to anything.
    for (const type of ['focusin', 'pointerdown']) document.addEventListener(type, look, { capture: true });
    return () => {
      observer.disconnect();
      for (const type of ['focusin', 'pointerdown']) document.removeEventListener(type, look, { capture: true });
    };
  }, [line]);
}

const ZOOM = 1.5;

/** What a guest without the right to change the song has none of. */
const useMaySong = (): boolean => useJam()?.granted.song ?? true;

interface Addition {
  label: string;
  onSelect: (button?: HTMLElement) => void;
  disabled?: boolean;
  why?: string;
}
function useAdd({ onAddTrack, onAddDrummer }: Pick<Props, 'onAddTrack' | 'onAddDrummer'>): Addition[] {
  const isFull = useView((view) => view.project.tracks.length >= MAX_TRACKS);
  return [
    { label: 'Track', onSelect: () => onAddTrack(), disabled: isFull, why: isFull ? 'A song can hold 16 tracks' : undefined },
    { label: 'Drummer', onSelect: () => onAddDrummer() },
  ];
}

/** Beside the bar in a wide window, where they are always there. */
function AddButtons(adding: Pick<Props, 'onAddTrack' | 'onAddDrummer'>) {
  const items = useAdd(adding);
  if (!useMaySong()) return null;
  return (
    <div className="add-buttons">
      {items.map(({ label, onSelect, disabled, why }) => (
        <Button key={label} icon="plus" disabled={disabled} title={why} onClick={() => onSelect()}>
          {label}
        </Button>
      ))}
    </div>
  );
}

type NothingProps = Omit<Props, 'onEdit' | 'onRenameSection'> & { isCompact: boolean };

function NothingSelected({ isCompact, onZoom, onAddSection, onMade, ...adding }: NothingProps) {
  const toSong = useAdd(adding);
  const isNarrow = useIsNarrow();
  const isPhone = useIsPhone();
  const maySong = useMaySong();
  const isGuest = useJam() !== null;
  const items: Addition[] = [
    ...(isCompact && maySong ? toSong : []),
    // Guests arrange blocks, and leave the sections to the host.
    ...(isGuest ? [] : [{ label: 'Section', onSelect: onAddSection }]),
  ];
  return (
    <div className="action-bar" role="toolbar" aria-label="Timeline" {...useCells()} data-nothing>
      <div className="action-what">
        {!isNarrow &&
          items.map(({ label, onSelect, disabled, why }) => (
            <Action key={label} icon="plus" disabled={disabled} title={why} onClick={onSelect}>
              {label}
            </Action>
          ))}
        <Hint />
      </div>
      {isNarrow && items.length > 0 && (
        <MenuAction
          cell="edit"
          icon="plus"
          label="Add"
          items={() => items.map(({ label, onSelect, disabled, why }) => ({ label, onSelect: () => onSelect(), disabled, icon: 'plus', detail: why }))}
        >
          Add
        </MenuAction>
      )}
      <PasteAction onMade={onMade} />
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
  const hasSections = useView((view) => namedSections(view).length > 0);
  const words = !maySong
    ? `You can change your own track. The rest belongs to ${jam?.host ?? 'the host'}.`
    : isEmpty
      ? ''
      : isSelecting
        ? `Tap blocks, or draw a box.${isTiny ? '' : ' Two fingers scroll.'}`
        : hasSections
          ? 'Tap a section to select all of it.'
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

/** The timeline is a drawing, so a screen reader hears from here what is selected, and that something was copied. */
function Said({ places, span }: { places: readonly Place[]; span: SectionSpan | null }) {
  const sig = useView((view) => view.project.timeSig);
  const clip = useView((view) => view.clip);
  const [first] = places;
  const bars = first && barsOf(places.map(({ region }) => region), sig).toLowerCase();
  const words = span
    ? `Section ${span.name}, ${barsFrom(span.start, span.end, sig).toLowerCase()}`
    : !first
      ? 'Nothing selected'
      : places.length > 1
        ? `${places.length} blocks, ${bars}`
        : `${first.region.name}, ${bars}, on ${first.track.name}`;
  return (
    <>
      <p className="arrange-said" role="status">
        {words}
      </p>
      <p className="arrange-said" role="status">
        {clip && `Copied: ${clipName(clip)}`}
      </p>
    </>
  );
}
