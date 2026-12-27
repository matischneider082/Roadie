/** The Arrange view: track headers, timeline, the bar with actions, and the note editor below. */
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { MAX_TRACKS } from '../../core/music';
import { useJam, useStudio, useView } from '../../core/react';
import type { Studio } from '../../core/studio';
import { BandPlace } from '../band/BandPlace';
import { Button, IconButton } from '../controls';
import { EditorPanel } from '../editor/EditorPanel';
import { NeckStrip } from '../frame/NeckStrip';
import { usePlayerOn } from '../jam/PlayerDot';
import { arrangeSideCollapsed } from '../mobile/state';
import { useIsPhone } from '../mobile/viewport';
import { getSelection, setSelection, useSelection } from '../selection';
import { ActionBar, barsOf } from './ActionBar';
import type { TimeAxis } from './axis';
import './arrange.css';
import { useCanvas } from './canvas';
import { deleteRegion, duplicateRegion, findRegion, moveToNeighbour, nudgeRegion, type Place } from './commands';
import type { Gestures } from './gestures';
import { usePointers, wheelZoom, type SurfaceHandlers } from './pointers';
import type { Patch } from './drawTimeline';
import { DrummerSheet, SoundSheet } from './sheets';
import { Timeline } from './timeline';
import type { Side } from './timeScroll';
import { TrackHeaders } from './TrackHeaders';

type Open = { sheet: 'sound'; track: number | null } | { sheet: 'drummer' } | null;

/** Where the view was when it was last left, per song. */
let remembered: { song: string; axis: TimeAxis; scrollY: number } | null = null;

function createTimeline(studio: Studio): Timeline {
  const timeline = new Timeline({
    get view() {
      return studio.view;
    },
    get song() {
      return studio.currentSong;
    },
    dispatch: (action) => studio.dispatch(action),
    seek: (tick) => {
      const go = () => studio.dispatch({ type: 'seek', tick });
      // The playhead lives in the engine, so the first tap has to start that.
      if (studio.audio.state === 'off') void studio.start().then(go);
      else go();
    },
    openEditor: (region) => setSelection({ region, editor: region, notes: [] }),
    allows: (what) => {
      const may = studio.jam?.granted;
      return !may || (typeof what === 'number' ? may.track(what) : may[what]);
    },
  });
  if (remembered?.song === studio.currentSong) {
    timeline.time.axis = remembered.axis;
    timeline.scrollY = remembered.scrollY;
  }
  return timeline;
}

export function ArrangeView() {
  const studio = useStudio();
  const jam = useJam();
  const isPhone = useIsPhone();
  const isSideCollapsed = arrangeSideCollapsed.use();
  const collapsed = isPhone && isSideCollapsed;
  const maySong = jam?.granted.song ?? true;
  const [timeline] = useState(() => createTimeline(studio));
  const [open, setOpen] = useState<Open>(null);
  const [renaming, setRenaming] = useState<number | null>(null);
  const [lost, setLost] = useState<Side | null>(null);

  const { regionId, editorId } = useSelection((s) => ({ regionId: s.region, editorId: s.editor }));
  const place = useView((view) => findRegion(view.project, regionId));
  const edited = useView((view) => {
    const found = findRegion(view.project, editorId);
    return found && (jam?.granted.track(found.track.id) ?? true) ? found : null;
  });
  const trackCount = useView((view) => view.project.tracks.length);
  const isEmpty = useView((view) => !view.recording && view.project.tracks.every((t) => t.regions.length === 0));

  const surface = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const glass = useRef<HTMLCanvasElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const line = useRef<HTMLDivElement>(null);
  const gestures = useRef<Gestures>(null);
  const editorKeys = useRef<((event: KeyboardEvent) => boolean) | null>(null);

  useMemo(() => {
    let lastX = NaN;
    let lastRecording = false;
    let lastGaps: readonly Patch[] = [];
    timeline.listener = {
      scrolled: (y, more) => {
        if (!list.current) return;
        list.current.style.translate = `0 ${-y}px`;
        list.current.closest('.arrange-main')!.toggleAttribute('data-more', more);
      },
      rows: (height) => list.current?.style.setProperty('--row', `${height}px`),
      playhead: (x, recording, gaps) => {
        const element = line.current;
        if (!element) return;
        if (gaps !== lastGaps) {
          lastGaps = gaps;
          (element.lastElementChild as HTMLElement).style.maskImage = withGaps(gaps, element.offsetTop);
        }
        if (x === lastX && recording === lastRecording) return;
        lastX = x;
        lastRecording = recording;
        element.style.translate = `${x}px 0`;
        element.dataset.recording = String(recording);
      },
      lost: setLost,
    };
  }, [timeline]);
  useEffect(() => {
    if (list.current) {
      list.current.style.translate = `0 ${-timeline.scrollY}px`;
      list.current.style.setProperty('--row', `${timeline.rowH}px`);
    }
    return () => {
      remembered = { song: studio.currentSong, axis: timeline.axis, scrollY: timeline.scrollY };
    };
  }, [studio, timeline]);

  const handlers = useMemo<SurfaceHandlers>(
    () => ({
      press: () => timeline.press(),
      tap: (at) => timeline.tap(at),
      hold: (at) => timeline.hold(at),
      dragStart: (at, to) => timeline.dragStart(at, to),
      drag: (to) => timeline.drag(to),
      dragEnd: (velocity, cancelled) => timeline.dragEnd(velocity, cancelled),
      pinchStart: (a, b) => timeline.pinchStart(a, b),
      pinch: (a, b) => timeline.pinch(a, b),
      pinchEnd: () => timeline.pinchEnd(),
      panStart: (at) => timeline.panStart(at),
      wheel: (at, dx, dy, zoom) => (zoom ? timeline.zoomBy(wheelZoom(dy), at.x) : timeline.scrollBy(dx, dy)),
      hover: (at) => surface.current && (surface.current.style.cursor = at ? timeline.cursorAt(at) : ''),
    }),
    [timeline],
  );
  usePointers(surface, handlers, gestures);
  useCanvas(canvas, timeline);
  useCanvas(glass, timeline.glass);

  const isEditing = edited !== null;
  useLayoutEffect(() => {
    timeline.inLines = isEditing;
  }, [timeline, isEditing]);

  useEffect(() => {
    let nudging = false;
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as Element | null;
      if (event.defaultPrevented || target?.closest?.('input, textarea, [role=slider], [role=radiogroup]')) return;
      // Sheets and menus come first.
      if (document.querySelector('.sheet, .popover')) return;
      if (event.key === 'Escape' && gestures.current?.dragging) return gestures.current.reset();
      if (editorKeys.current?.(event)) return event.preventDefault();
      const command = event.ctrlKey || event.metaKey;
      const { region: id, editor } = getSelection();
      if (event.key === 'Escape') {
        if (editor !== null) setSelection({ editor: null, notes: [] });
        else if (id !== null) setSelection({ region: null });
        return;
      }
      const chosen = findRegion(studio.view.project, id);
      // With the editor open these keys are about notes; nobody expects them to take the whole region.
      if (!chosen || event.altKey || editorKeys.current) return;
      if (studio.jam && !studio.jam.granted.track(chosen.track.id)) return;
      const arrows: Record<string, () => void> = {
        ArrowLeft: () => nudgeRegion(studio, chosen, -1, timeline.grid),
        ArrowRight: () => nudgeRegion(studio, chosen, 1, timeline.grid),
        ArrowUp: () => moveToNeighbour(studio, chosen, -1),
        ArrowDown: () => moveToNeighbour(studio, chosen, 1),
      };
      const arrow = command || event.shiftKey ? undefined : arrows[event.key];
      if (arrow) {
        nudging = true;
        arrow();
        timeline.reveal(chosen.region.id);
      } else if (event.key === 'Delete' || event.key === 'Backspace') {
        deleteRegion(studio, chosen.region);
      } else if (command && event.key.toLowerCase() === 'd') {
        duplicateRegion(studio, chosen);
        const copy = getSelection().region;
        if (copy !== null) timeline.reveal(copy);
      } else {
        return;
      }
      event.preventDefault();
    };
    const onKeyUp = () => {
      if (nudging) studio.dispatch({ type: 'endGesture' });
      nudging = false;
    };
    // Before the app's own shortcuts: the arrows change the track unless a region is selected.
    window.addEventListener('keydown', onKeyDown, { capture: true });
    window.addEventListener('keyup', onKeyUp);
    return () => {
      window.removeEventListener('keydown', onKeyDown, { capture: true });
      window.removeEventListener('keyup', onKeyUp);
    };
  }, [studio, timeline]);

  // The region being edited stays in sight when the editor takes half of the view.
  useEffect(() => {
    if (editorId === null) return;
    const wait = requestAnimationFrame(() => timeline.reveal(editorId));
    return () => cancelAnimationFrame(wait);
  }, [editorId, timeline]);

  const full = trackCount >= MAX_TRACKS;
  return (
    <div className="arrange">
      <div className="arrange-main" data-collapsed={collapsed || undefined}>
        <div className="arrange-side">
          <div className="arrange-corner">
            {isPhone ? (
              <>
                <IconButton
                  icon={collapsed ? 'right' : 'left'}
                  label={collapsed ? 'Show track headers' : 'Collapse track headers'}
                  onClick={() => arrangeSideCollapsed.set(!collapsed)}
                />
                {!collapsed && (
                  <Button className="show-all" onClick={() => timeline.showAll()}>
                    Fit
                  </Button>
                )}
              </>
            ) : (
              <>
                <IconButton icon="minus" label="Zoom out" onClick={() => timeline.zoomBy(1 / 1.5)} />
                <IconButton icon="plus" label="Zoom in" onClick={() => timeline.zoomBy(1.5)} />
                <Button className="show-all" onClick={() => timeline.showAll()}>
                  Show all
                </Button>
              </>
            )}
          </div>
          <TrackHeaders
            timeline={timeline}
            list={list}
            inLines={isEditing}
            renaming={renaming}
            onRename={(track) => setRenaming(track < 0 ? null : track)}
            onChangeSound={(track) => setOpen({ sheet: 'sound', track })}
          />
        </div>
        <div className="lanes" ref={surface} role="application" aria-label="Timeline">
          <canvas ref={canvas} />
          <canvas ref={glass} className="lanes-glass" />
          <div className="playhead" ref={line}>
            <svg width="12" height="10" viewBox="0 0 12 10" aria-hidden="true">
              <path d="M0 0h12L6 10z" />
            </svg>
            <i />
          </div>
          {isEmpty && (
            <p className="arrange-empty">
              {jam ? (
                <>
                  Nothing has been recorded yet.
                  <small>What you and the others play appears here when {jam.granted.record ? 'you record it' : `${jam.host ?? 'the host'} records it`}.</small>
                </>
              ) : trackCount === 0 ? (
                <>
                  This song has no tracks yet.
                  <small>Add one below, then press record.</small>
                </>
              ) : (
                <>
                  Press record, or play something and tap Capture.
                  <small>You can also add a drummer, or tap a track here to write notes by hand.</small>
                </>
              )}
            </p>
          )}
        </div>
        {lost && (
          <Button
            className={`find-playhead ${lost}`}
            icon={lost === 'left' ? 'left' : 'right'}
            onClick={() => timeline.catchPlayhead()}
          >
            Go to playhead
          </Button>
        )}
      </div>
      {!edited && (
        <div className="arrange-bar">
          {isPhone && (
            <div className="arrange-mobile-zoom">
              <IconButton icon="minus" label="Zoom out" onClick={() => timeline.zoomBy(1 / 1.5)} />
              <IconButton icon="plus" label="Zoom in" onClick={() => timeline.zoomBy(1.5)} />
            </div>
          )}
          {maySong && (
            <div className="add-buttons">
              <Button
                icon="plus"
                disabled={full}
                title={full ? 'A song can hold 16 tracks' : undefined}
                onClick={() => setOpen({ sheet: 'sound', track: null })}
              >
                Track
              </Button>
              <Button icon="plus" onClick={() => setOpen({ sheet: 'drummer' })}>
                Drummer
              </Button>
            </div>
          )}
          {place && jam && !jam.granted.track(place.track.id) ? (
            <NotYours place={place} />
          ) : place ? (
            <ActionBar place={place} onEdit={() => setSelection({ editor: place.region.id })} />
          ) : (
            <p className="arrange-hint">{hintFor(isEmpty, maySong, jam?.host)}</p>
          )}
        </div>
      )}
      {!edited && <BandPlace />}
      {!edited && <NeckStrip />}
      {edited && <EditorPanel key={edited.region.id} place={edited} tracks={trackCount} keys={editorKeys} />}
      {open?.sheet === 'sound' && <SoundSheet track={open.track} onClose={() => setOpen(null)} />}
      {open?.sheet === 'drummer' && (
        <DrummerSheet
          onClose={() => setOpen(null)}
          onAdded={(start) => {
            const added = studio.view.project.tracks
              .filter((t) => t.patch.category === 'drums')
              .flatMap((t) => t.regions)
              .find((r) => r.start === start);
            if (!added) return;
            setSelection({ region: added.id, notes: [] });
            timeline.reveal(added.id);
          }}
        />
      )}
    </div>
  );
}

/** A mask for the playhead that leaves out what stands in its way. */
function withGaps(gaps: readonly Patch[], from: number): string {
  if (gaps.length === 0) return '';
  const stops = [...gaps].sort((a, b) => a.top - b.top).map(({ top, bottom }) => {
    const [a, b] = [top - from, bottom - from];
    return `#000 ${a}px, transparent ${a}px ${b}px, #000 ${b}px`;
  });
  return `linear-gradient(${stops.join(', ')})`;
}

function hintFor(isEmpty: boolean, maySong: boolean, host: string | null | undefined): string {
  if (!maySong) return `You can change your own track. The rest belongs to ${host ?? 'the host'}.`;
  return isEmpty ? '' : 'Tap a region to move, loop or edit it.';
}

/** A region on a track this guest may only look at. */
function NotYours({ place: { track, region } }: { place: Place }) {
  const studio = useStudio();
  const player = usePlayerOn(track.id);
  return (
    <div className="action-bar">
      <p className="action-what">
        <b>{region.name}</b>
        <small>{barsOf(region, studio.view.project.timeSig)}</small>
      </p>
      <p className="arrange-hint">
        {player ? `This is ${player.name}'s track.` : `This track belongs to the song.`} You can look at it, but not change it.
      </p>
    </div>
  );
}
