/** The Arrange view: track headers, timeline, the bar with actions, and the note editor below. */
import { useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import type { SectionSpan } from '../../core/model';
import type { Studio } from '../../core/studio';
import { BandPlace } from '../band/BandPlace';
import { Button, IconButton, isKeyboardUser, type Anchor } from '../controls';
import { EditorPanel } from '../editor/EditorPanel';
import { NeckStrip } from '../frame/NeckStrip';
import { answersItself } from '../frame/shortcuts';
import { isField, singleKeys, typing } from '../frame/state';
import { arrangeSideCollapsed } from '../mobile/state';
import { SHORT_PHONE_QUERY, useIsPhone, useMediaQuery } from '../mobile/viewport';
import { getSelection, setSelection, useSelection } from '../selection';
import { ArrangeBar } from './ArrangeBar';
import type { TimeAxis } from './axis';
import './arrange.css';
import { useCanvas } from './canvas';
import {
  barAt,
  chosenIn,
  copyChosen,
  cutChosen,
  duplicateChosen,
  findRegion,
  findRegions,
  forgetGone,
  moveToNeighbour,
  namedSections,
  nudgeRegions,
  pasteAt,
  reachRegion,
  regionBeside,
  startOfBar,
  type Way,
} from './commands';
import type { Gestures } from './gestures';
import { usePointers, wheelZoom, type SurfaceHandlers } from './pointers';
import { TOP_H, type Patch } from './drawTimeline';
import { askToDelete, askToDuplicate, LastQuestion } from './question';
import { RoomProvider, roomWords, useRoom } from './room';
import { RulerHandles } from './RulerHandles';
import { NewSection, RenameSection } from './SectionPanel';
import { SectionRow } from './SectionRow';
import { DrummerSheet, SoundSheet } from './sheets';
import { Timeline } from './timeline';
import type { Side } from './timeScroll';
import { TrackHeaders } from './TrackHeaders';

type Open = { sheet: 'sound'; track: number | null } | { sheet: 'drummer' } | null;
/** The panel for a section: one that is there, or a new one at a bar. */
type Naming = { anchor: Anchor } & ({ section: number } | { bar: number });

const shortPhone = globalThis.matchMedia?.(SHORT_PHONE_QUERY) ?? null;

const ARROWS: Partial<Record<string, Way>> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };

/** With less than the ruler in sight the tracks are behind the notes. */
const COVERED_PX = TOP_H;

/** Nothing here unmarks words elsewhere, as a click on text does. After it Ctrl + C is about the song again. */
const forgetWords = (): void => window.getSelection()?.removeAllRanges();

/** Where the view was when it was last left, per song. */
let remembered: { song: string; axis: TimeAxis; scrollY: number } | null = null;

function seekTo(studio: Studio, tick: number): void {
  const go = () => studio.dispatch({ type: 'seek', tick });
  // The playhead lives in the engine, so the first tap has to start that.
  if (studio.audio.state === 'off') void studio.start().then(go);
  else go();
}

function createTimeline(studio: Studio): Timeline {
  const timeline = new Timeline({
    get view() {
      return studio.view;
    },
    get song() {
      return studio.currentSong;
    },
    dispatch: (action) => studio.dispatch(action),
    seek: (tick) => seekTo(studio, tick),
    openEditor: (region) => setSelection({ region, editor: region, notes: [] }),
    allows: (what) => {
      const may = studio.jam?.granted;
      return !may || (typeof what === 'number' ? may.track(what) : may[what]);
    },
    get isGuest() {
      return studio.jam !== null;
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
  const [timeline] = useState(() => createTimeline(studio));
  const [open, setOpen] = useState<Open>(null);
  const [renaming, setRenaming] = useState<number | null>(null);
  const [lost, setLost] = useState<Side | null>(null);
  const [naming, setNaming] = useState<Naming | null>(null);
  const isShort = useMediaQuery(shortPhone);
  const root = useRef<HTMLDivElement>(null);
  const room = useRoom(root);
  const hasSections = useView((view) => namedSections(view).length > 0);
  const letters = singleKeys.use() === 'on';

  const editorId = useSelection((s) => s.editor);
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
  const main = useRef<HTMLDivElement>(null);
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

  useEffect(() => {
    const look = () => forgetGone(studio.view);
    look();
    return studio.subscribe(look);
  }, [studio]);
  // The switch belongs to this view.
  useEffect(() => () => setSelection({ selecting: false }), []);

  const isEditing = edited !== null;
  useLayoutEffect(() => {
    timeline.inLines = isEditing;
  }, [timeline, isEditing]);
  const [isCovered, setCovered] = useState(false);
  useLayoutEffect(() => {
    if (!isEditing) return;
    const element = main.current!;
    const measure = () => setCovered(element.clientHeight < COVERED_PX);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => {
      observer.disconnect();
      setCovered(false);
    };
  }, [isEditing]);
  const wasEditing = useRef(false);
  useLayoutEffect(() => {
    const isBack = wasEditing.current && !isEditing;
    wasEditing.current = isEditing;
    // Done is gone with the notes, and the first button of the line that is back is the one that opened them.
    if (!isBack || document.activeElement !== document.body) return;
    (root.current!.querySelector<HTMLElement>('.arrange-bar .action:enabled') ?? surface.current!).focus({ preventScroll: true });
  }, [isEditing]);

  const showSelected = () => timeline.revealSelected();
  /** Tapping it is also the way there, even when it is selected already. Once there, another tap lets go of it. */
  const chooseSection = (span: SectionSpan) => {
    const { state } = studio.status;
    const stays = state === 'recording' || state === 'countIn';
    if (getSelection().section === span.id && (stays || Math.round(studio.playheadTick()) === span.start)) {
      return setSelection({ section: null, notes: [] });
    }
    setSelection({ section: span.id, notes: [] });
    if (!stays) seekTo(studio, span.start);
    showSelected();
  };
  /** For a new section where the playhead is. If one begins there already, it is that one that gets another name. */
  const nameSection = (button?: HTMLElement) => {
    if (naming) return setNaming(null);
    const foot = main.current!.getBoundingClientRect();
    const anchor: Anchor = button ? { current: button } : { x: foot.left + foot.width / 2, y: foot.bottom };
    const sig = studio.view.project.timeSig;
    const bar = barAt(studio.playheadTick(), sig);
    const there = namedSections(studio.view).find(({ start }) => start === startOfBar(bar, sig));
    if (there) setSelection({ section: there.id, notes: [] });
    setNaming({ anchor, ...(there ? { section: there.id } : { bar }) });
  };
  const nameNow = useEffectEvent(nameSection);

  useEffect(() => {
    let nudging = false;
    /** What Escape let go of, and where the playhead was: from there Left and Right go on. */
    let last: { region: number; playhead: number } | null = null;
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as Element | null;
      if (event.defaultPrevented || target?.closest?.('input, textarea, [role=slider], .panel-bar [role=radiogroup]')) return;
      // The word `Arrange` keeps the focus after a click. Only for somebody who came with Tab do the arrows move on from it.
      if (ARROWS[event.key] && isKeyboardUser() && target?.closest?.('[role=radiogroup]')) return;
      // Sheets and menus come first, and for a panel at the foot Escape means its Cancel.
      if (document.querySelector('.sheet, .popover') || (event.key === 'Escape' && document.querySelector('.panel-bar'))) return;
      if (event.key === 'Escape' && gestures.current?.dragging) return gestures.current.reset();
      if (editorKeys.current?.(event)) return event.preventDefault();
      const command = event.ctrlKey || event.metaKey;
      const { regions, section, editor } = getSelection();
      const { view } = studio;
      if (event.key === 'Escape') {
        if (editor !== null) return setSelection({ editor: null, notes: [] });
        const held = regions.at(-1);
        if (held !== undefined) last = { region: held, playhead: studio.playheadTick() };
        return setSelection({ regions: [], section: null, selecting: false });
      }
      const isVertical = (event.key === 'ArrowUp' || event.key === 'ArrowDown') && !event.shiftKey && !command;
      // With the editor open these keys are about notes; nobody expects them to take the whole region.
      if ((event.altKey && !isVertical) || editorKeys.current) return;
      if (isVertical && !event.altKey) {
        // The app goes on to the next track. Left and Right then choose a block over there, and move none unseen.
        if (regions.length > 0 && view.project.tracks.length > 1) setSelection({ regions: [], notes: [] });
        requestAnimationFrame(() => timeline.revealTrack(studio.view.armed));
        return;
      }
      const act = (): boolean => {
        const places = findRegions(view.project, regions);
        const [first] = places;
        const sideways = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : null;
        const letter = event.key.toLowerCase();
        // Words that are marked, such as an answer of Roadie, are what is copied then.
        if (command && (letter === 'c' || letter === 'x') && window.getSelection()?.toString()) return false;
        if (!studio.jam && !event.shiftKey) {
          const what = chosenIn(view, getSelection());
          if (command && letter === 'a') {
            setSelection({ regions: view.project.tracks.flatMap((track) => track.regions.map(({ id }) => id)) });
            return true;
          }
          // Held down they do it once.
          const isNew = !event.repeat;
          if (command && letter === 'c' && what) {
            if (isNew) copyChosen(studio, what);
            return true;
          }
          if (command && letter === 'x' && what) {
            if (isNew) cutChosen(studio, what);
            return true;
          }
          if (command && letter === 'v' && view.clip) {
            if (isNew) pasteAt(studio, barAt(studio.playheadTick(), view.project.timeSig));
            timeline.revealSelected();
            return true;
          }
          if (command && letter === 'd' && what?.type === 'section') {
            if (isNew) duplicateChosen(studio, what);
            timeline.revealSelected();
            return true;
          }
          // Not while letters are switched off, or play notes.
          if (!command && letter === 'm' && singleKeys.get() === 'on' && !typing.get()) {
            if (isNew) nameNow();
            return true;
          }
        }
        if (!first) {
          if (sideways === null || command || event.shiftKey || section !== null) return false;
          const playhead = studio.playheadTick();
          const armed = view.project.tracks.find(({ id }) => id === view.armed);
          const found = reachRegion(armed, playhead, last?.playhead === playhead ? last.region : null, sideways);
          if (!found) return false;
          setSelection({ region: found.id, notes: [] });
          timeline.reveal(found.id);
          return true;
        }
        if (studio.jam && !studio.jam.granted.track(first.track.id)) return false;
        const way = ARROWS[event.key];
        if (way && !command) {
          if (event.shiftKey) {
            if (studio.jam) return false;
            const next = regionBeside(view.project, regions, way);
            if (next) {
              setSelection({ regions: [...regions, next.id] });
              timeline.reveal(next.id);
            }
            return true;
          }
          // A step of its own, also right after the same block was dropped somewhere.
          if (!nudging) studio.dispatch({ type: 'endGesture' });
          nudging = true;
          if (sideways !== null) nudgeRegions(studio, places, sideways, timeline.grid);
          else moveToNeighbour(studio, places, way === 'up' ? -1 : 1);
          timeline.reveal(first.region.id);
          return true;
        }
        if (event.key === 'Delete' || event.key === 'Backspace') {
          askToDelete(studio, places);
          return true;
        }
        if (command && letter === 'd') {
          askToDuplicate(studio, places, () => timeline.revealSelected());
          return true;
        }
        // A button reached with the Tab key is pressed by it.
        if (event.key === 'Enter' && places.length === 1 && !command && !event.shiftKey && !answersItself(event.key)) {
          setSelection({ region: first.region.id, editor: first.region.id, notes: [] });
          return true;
        }
        return false;
      };
      if (!act()) return;
      event.preventDefault();
      forgetWords();
    };
    // Nothing is sent, as any action takes away what the last move had to say about a block it replaced.
    const onKeyUp = () => {
      nudging = false;
    };
    // Before the app's own shortcuts, such as Enter for the start of the song.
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

  return (
    <div className="arrange" ref={root} data-room={roomWords(room)} onPointerDownCapture={({ target }) => isField(target) || forgetWords()}>
      {hasSections && !edited && <SectionRow onChoose={chooseSection} />}
      <div className="arrange-main" ref={main} data-collapsed={collapsed || undefined} inert={isCovered}>
        <div className="arrange-side">
          <h2 className="arrange-title">Tracks</h2>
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
                    Show all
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
            onWriteNotes={(track) => timeline.writeNotes(track)}
          />
        </div>
        <RulerHandles timeline={timeline} onSeek={(tick) => seekTo(studio, tick)} />
        <div
          className="lanes"
          ref={surface}
          role="application"
          aria-label="Timeline"
          aria-description={`Left and Right select a block. Enter opens its notes.${jam || !letters ? '' : ' M names a new section.'}`}
          tabIndex={0}
        >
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
        <RoomProvider value={room}>
          <ArrangeBar
            onEdit={(region) => setSelection({ region, editor: region })}
            onAddTrack={() => setOpen({ sheet: 'sound', track: null })}
            onAddDrummer={() => setOpen({ sheet: 'drummer' })}
            onAddSection={nameSection}
            onRenameSection={(section, button) => setNaming(naming ? null : { section, anchor: { current: button } })}
            onZoom={(factor) => timeline.zoomBy(factor)}
            onMade={showSelected}
          />
        </RoomProvider>
      )}
      {!edited && <BandPlace />}
      {!edited && !(hasSections && isShort) && <NeckStrip />}
      {edited && <EditorPanel key={edited.region.id} place={edited} tracks={trackCount} coversTracks={isCovered} keys={editorKeys} />}
      <LastQuestion />
      {naming && 'section' in naming && <RenameSection {...naming} onClose={() => setNaming(null)} />}
      {naming && 'bar' in naming && (
        <NewSection
          {...naming}
          onClose={() => setNaming(null)}
          onAdded={({ id }) => {
            setSelection({ section: id, notes: [] });
            showSelected();
          }}
        />
      )}
      {open?.sheet === 'sound' && (
        <SoundSheet track={open.track} onClose={() => setOpen(null)} onAdded={(track) => timeline.revealTrack(track)} />
      )}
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
