import { useEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent, type RefObject } from 'react';
import { useStudio } from '../../core/react';
import { Action, barsOf, TidyPanel } from '../arrange/ActionBar';
import { useKeptFocus } from '../arrange/ArrangeBar';
import { useCanvas } from '../arrange/canvas';
import type { Place } from '../arrange/commands';
import { LINE_H, TOP_H } from '../arrange/drawTimeline';
import type { Gestures } from '../arrange/gestures';
import { usePointers, wheelZoom, type SurfaceHandlers } from '../arrange/pointers';
import { askToDeleteNotes } from '../arrange/question';
import type { Side } from '../arrange/timeScroll';
import { useInstrument } from '../arrange/useInstrument';
import { Button, Chooser, IconButton, isKeyboardUser, MenuButton } from '../controls';
import { singleKeys, typing } from '../frame/state';
import { useIsPhone } from '../mobile/viewport';
import { setSelection, useSelection } from '../selection';
import './editor.css';
import { NoteEditor, type Tool } from './noteEditor';
import { Sounder } from './sounder';

const GRIDS = [
  [960, '1/4'],
  [480, '1/8'],
  [320, '1/8 triplet'],
  [240, '1/16'],
  [160, '1/16 triplet'],
  [120, '1/32'],
  [0, 'Off'],
] as const;

const TOOLS = [
  { value: 'draw', label: 'Draw' },
  { value: 'select', label: 'Select' },
] as const;

/** Share of the view the editor takes once somebody has chosen it; kept while the app runs. */
let lastShare: number | null = null;
/** With room for keys, for all that stands left of them, and for the deeds at the foot. */
const MIN_PX = 340;
const ZOOM = 1.5;
/** Two tracks. */
const MIN_TIMELINE_PX = TOP_H + 2 * LINE_H;
/** By itself it leaves the tracks their lines, as long as this much remains for the notes. */
const USUAL_PX = 404;
/** The most tracks that are in sight beside notes, and on a phone. */
const SEEN_TRACKS = [4, 2] as const;

interface Props {
  place: Place;
  /** How many the song has. */
  tracks: number;
  /** The tracks are out of sight behind it. */
  coversTracks: boolean;
  /** Receives what this editor does with a key press. */
  keys: RefObject<((event: KeyboardEvent) => boolean) | null>;
}

/** The notes of one region. Give it a `key` per region. */
export function EditorPanel({ place: { track, region }, tracks, coversTracks, keys }: Props) {
  const studio = useStudio();
  const isPhone = useIsPhone();
  const [, redraw] = useState(0);
  const [share, setShare] = useState(lastShare);
  const [full, setFull] = useState(false);
  const [tidying, setTidying] = useState(false);
  const [lost, setLost] = useState<Side | null>(null);
  // Undo may have taken selected notes away.
  const chosen = useSelection((s) => s.notes);
  const count = region.notes.reduce((n, note) => n + (chosen.includes(note.id) ? 1 : 0), 0);
  const drums = track.patch.category === 'drums';

  const panel = useRef<HTMLElement>(null);
  const surface = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const line = useRef<HTMLDivElement>(null);
  const foot = useRef<HTMLDivElement>(null);
  const gestures = useRef<Gestures>(null);
  useKeptFocus(foot);
  // The button that opened it is gone, and here the keys go on.
  useEffect(() => surface.current!.focus({ preventScroll: true }), []);

  const { editor, sounder } = useMemo(() => {
    const sounder = new Sounder(studio, () => editor.invalidate());
    const editor: NoteEditor = new NoteEditor(
      {
        get view() {
          return studio.view;
        },
        dispatch: (action) => studio.dispatch(action),
        seek: (tick) => studio.dispatch({ type: 'seek', tick }),
        losing: (count, go) => askToDeleteNotes(studio, count, go),
      },
      sounder,
      region,
      drums,
    );
    editor.onHabits = () => redraw((n) => n + 1);
    editor.listener = {
      playhead: (x, recording) => {
        const element = line.current;
        if (!element) return;
        element.style.translate = `${x ?? -99}px 0`;
        element.dataset.recording = String(recording);
      },
      lost: setLost,
    };
    return { editor, sounder };
    // One editor for the life of this component; `sync` keeps it up to date.
  }, [studio]);
  editor.sync();

  // Before the instrument goes back to its own track.
  useEffect(() => () => sounder.silence(), [sounder]);
  // What is tapped here should sound like the track it belongs to.
  useInstrument(track.id);

  const handlers = useMemo<SurfaceHandlers>(
    () => ({
      press: (at) => editor.press(at),
      tap: (at) => editor.tap(at),
      hold: (at) => editor.hold(at),
      dragStart: (at, to) => editor.dragStart(at, to),
      drag: (to) => editor.drag(to),
      dragEnd: (velocity, cancelled) => editor.dragEnd(velocity, cancelled),
      pinchStart: (a, b) => editor.pinchStart(a, b),
      pinch: (a, b) => editor.pinch(a, b),
      pinchEnd: () => editor.pinchEnd(),
      panStart: (at) => editor.panStart(at),
      wheel: (at, dx, dy, zoom) => (zoom ? editor.zoomBy(wheelZoom(dy), at.x) : editor.scrollBy(dx, dy)),
      hover: (at) => {
        editor.hover(at);
        if (surface.current) surface.current.style.cursor = at ? editor.cursorAt(at) : '';
      },
    }),
    [editor],
  );
  usePointers(surface, handlers, gestures);
  useCanvas(canvas, editor);

  useEffect(() => {
    keys.current = (event) => {
      if (event.key === 'Escape' && gestures.current?.dragging) {
        gestures.current.reset();
        return true;
      }
      const isHere = document.activeElement === surface.current;
      const isPlain = !event.ctrlKey && !event.metaKey;
      // A sign alone counts only where the keys are, for whoever has switched such keys off or plays notes with them.
      if (isPlain && event.key.length === 1 && !isHere && (singleKeys.get() === 'off' || typing.get())) return false;
      if (event.key === 'Enter' && isPlain && isHere && isKeyboardUser()) {
        if (!event.repeat) editor.write();
        return true;
      }
      return editor.key(event);
    };
    // Keys that repeat while held down are one step.
    const onKeyUp = () => studio.dispatch({ type: 'endGesture' });
    window.addEventListener('keyup', onKeyUp);
    return () => {
      keys.current = null;
      window.removeEventListener('keyup', onKeyUp);
    };
  }, [editor, keys, studio]);

  // The title, and the short bar on the line above the notes, are for changing the height.
  const grab = useRef<{ y: number; height: number } | null>(null);
  const resize = (event: PointerEvent) => {
    const room = panel.current!.parentElement!.clientHeight;
    const height = grab.current!.height + grab.current!.y - event.clientY;
    lastShare = Math.max(MIN_PX, Math.min(room - MIN_TIMELINE_PX, height)) / room;
    setShare(lastShare);
    setFull(height > room - MIN_TIMELINE_PX / 2);
  };

  const handle = {
    onPointerDown: (event: PointerEvent<HTMLElement>) => {
      event.currentTarget.setPointerCapture(event.pointerId);
      grab.current = { y: event.clientY, height: panel.current!.clientHeight };
    },
    onPointerMove: (event: PointerEvent) => grab.current && resize(event),
    onPointerCancel: () => (grab.current = null),
    onLostPointerCapture: () => (grab.current = null),
  };

  const act = (change: () => void) => () => {
    change();
    studio.dispatch({ type: 'endGesture' });
  };
  const none = count === 0;
  const words = editor.words;
  const zoom = (factor: number) => editor.zoomBy(factor, editor.width / 2);
  const grid = GRIDS.find(([ticks]) => ticks === editor.grid)?.[1];
  const timelineH = TOP_H + Math.min(SEEN_TRACKS[isPhone ? 1 : 0], tracks) * LINE_H + 6;
  // All of the view, as soon as there would be less left than the ruler of the tracks.
  const orAll = `100% - max(0px, (100% - ${USUAL_PX + TOP_H}px) * 999)`;
  // Never more than there is, or its foot would lie below the window of a low phone.
  const height = full
    ? '100%'
    : share === null
      ? `min(100%, max(${MIN_PX}px, 100% - ${timelineH}px, ${orAll}))`
      : `min(100%, max(${MIN_PX}px, min(${share * 100}%, 100% - ${MIN_TIMELINE_PX}px)))`;
  return (
    <section
      ref={panel}
      className="editor"
      aria-label={`Notes of ${region.name}`}
      style={{ height, minHeight: share === null ? `min(${USUAL_PX}px, 100%)` : undefined, '--gutter': `${editor.lead}px` } as CSSProperties}
    >
      <div className="editor-main">
        <div className="editor-side">
          <div className="editor-title" {...handle}>
            <h2>{region.name}</h2>
            <small>{words || barsOf([region], studio.view.project.timeSig)}</small>
          </div>
          <Chooser<Tool> label="Tool" options={TOOLS} value={editor.tool} onChange={(tool) => (editor.tool = tool)} />
          <MenuButton
            label="Grid"
            edge="start"
            className="grid-button"
            items={GRIDS.map(([ticks, label]) => ({
              label,
              checked: ticks === editor.grid,
              onSelect: () => (editor.grid = ticks),
            }))}
          >
            Grid {grid}
          </MenuButton>
          {/* On a phone two fingers do this, as in the timeline. */}
          {!isPhone && (
            <div className="editor-zoom">
              <IconButton icon="minus" label="Zoom out" onClick={() => zoom(1 / ZOOM)} />
              <IconButton icon="plus" label="Zoom in" onClick={() => zoom(ZOOM)} />
            </div>
          )}
          <Button
            className="editor-loudness"
            variant="switch"
            on={editor.showsLoudness}
            onClick={() => (editor.showsLoudness = !editor.showsLoudness)}
          >
            Loudness
          </Button>
        </div>
        <div
          className="editor-notes"
          ref={surface}
          role="application"
          aria-label="Notes"
          aria-description={`Left and Right choose a note, and then the arrows move it. ${drums ? '' : 'With Shift, Left and Right change its length. '}Plus and minus change its loudness. Enter writes a note.`}
          tabIndex={0}
        >
          <canvas ref={canvas} />
          <div className="playhead" ref={line} />
          {region.notes.length === 0 && <p className="editor-empty">Tap here to add a note.</p>}
          {lost && (
            <Button
              className={`find-playhead ${lost}`}
              icon={lost === 'left' ? 'left' : 'right'}
              onPointerDown={(event) => event.stopPropagation()}
              onClick={() => editor.catchPlayhead()}
            >
              Go to playhead
            </Button>
          )}
        </div>
        <span className="editor-handle" {...handle} aria-hidden="true" />
      </div>
      <p className="arrange-said" role="status">
        {words || 'No note selected'}
      </p>
      <div className="arrange-bar" ref={foot}>
        <div className="editor-shown">
          {!tidying && (
            <Button variant="answer" aria-label="Done, close the notes" onClick={() => setSelection({ editor: null, notes: [] })}>
              Done
            </Button>
          )}
          {(full || !coversTracks) && (
            <Button icon={full ? 'down' : 'up'} edge={tidying ? 'start' : undefined} onClick={() => setFull(!full)}>
              {full ? 'Show tracks' : 'Full height'}
            </Button>
          )}
        </div>
        {tidying ? (
          <TidyPanel key={region.id} trackId={track.id} region={region} onDone={() => setTidying(false)} />
        ) : (
          <div className="action-bar" role="toolbar" aria-label="Notes">
            <Action icon="selectAll" onClick={() => editor.selectAll()}>
              Select all
            </Action>
            {!drums && (
              <>
                <Action icon="down" dim={none} onClick={act(() => editor.transpose(-12))}>
                  Octave down
                </Action>
                <Action icon="up" dim={none} onClick={act(() => editor.transpose(12))}>
                  Octave up
                </Action>
              </>
            )}
            <Action cell="more" icon="clock" opens on={region.quantize.grid > 0} onClick={() => setTidying(true)}>
              Tidy timing
            </Action>
            <Action cell="delete" icon="trash" className="danger" dim={none} onClick={() => editor.delete()}>
              Delete
            </Action>
          </div>
        )}
      </div>
    </section>
  );
}
