import { useEffect, useMemo, useRef, useState, type CSSProperties, type RefObject } from 'react';
import { faderGain, gainDb } from '../../core/music';
import type { Mix, Track } from '../../core/model';
import { useFrame, useJam, useStudio, useView } from '../../core/react';
import { Fader, Icon, IconButton, MenuButton, type MenuItem } from '../controls';
import { dbPosition, FLOOR_DB, MeterLevel } from '../controls/level';
import { PlayerDot, usePlayerOn } from '../jam/PlayerDot';
import { isLarger } from '../larger';
import { CATEGORY_NAMES, CategoryIcon } from './CategoryIcon';
import { carriedBy, type Carried } from './drawTimeline';
import { Gestures, type GestureHandlers, type PointerKind } from './gestures';
import type { Timeline } from './timeline';

/** "+1.5 dB", "0 dB", "−7.5 dB" with a real minus, which is as wide as the plus, or "Silent". */
export const volumeText = (position: number): string => {
  const db = Math.round(gainDb(faderGain(position)) * 10) / 10;
  if (db < -60) return 'Silent';
  if (db === 0) return '0 dB';
  return `${db > 0 ? '+' : '−'}${Math.abs(db).toFixed(1)} dB`;
};

interface Lift extends Carried {
  track: number;
}

interface Props {
  timeline: Timeline;
  list: RefObject<HTMLDivElement | null>;
  /** Each track is one line: its name, mute and solo. */
  inLines: boolean;
  onChangeSound: (track: number) => void;
  onRename: (track: number) => void;
  renaming: number | null;
}

/** The column of track headers. It scrolls with the lanes, and a header can be picked up and moved. */
export function TrackHeaders({ timeline, list, inLines, onChangeSound, onRename, renaming }: Props) {
  const studio = useStudio();
  const tracks = useView((view) => view.project.tracks);
  const armed = useView((view) => view.armed);
  const column = useRef<HTMLDivElement>(null);
  const [lift, setLift] = useState<Lift | null>(null);
  const lifted = useRef<Lift | null>(null);
  const onGrip = useRef(false);

  const handlers = useMemo<GestureHandlers>(() => {
    let last = 0;
    const show = (next: Lift | null) => {
      setLift((lifted.current = next));
      timeline.carry(next);
    };
    const start = (y: number) => {
      // The order of the tracks belongs to the song.
      if (studio.jam && !studio.jam.granted.song) return false;
      const from = Math.floor((y + timeline.scrollY) / timeline.rowH);
      const track = studio.view.project.tracks[from];
      if (track) show({ track: track.id, from, to: from, dy: 0 });
      return Boolean(track);
    };
    return {
      press: () => timeline.press(),
      tap: () => {},
      hold: (at) => start(at.y),
      dragStart: (at, to) => {
        last = to.y;
        // By its dots a track comes along at once; elsewhere a finger scrolls until it has rested.
        return (at.kind === 'mouse' || onGrip.current) && start(at.y) ? 'object' : 'pan';
      },
      drag: (to, from) => {
        const now = lifted.current;
        if (!now) {
          timeline.scrollBy(0, last - to.y);
          last = to.y;
          return;
        }
        const count = studio.view.project.tracks.length;
        const dy = to.y - from.y;
        show({ ...now, dy, to: Math.max(0, Math.min(count - 1, now.from + Math.round(dy / timeline.rowH))) });
      },
      dragEnd: (velocity, cancelled) => {
        const now = lifted.current;
        if (!now) return timeline.throwY(-velocity.y);
        show(null);
        if (!cancelled && now.to !== now.from) {
          studio.dispatch({ type: 'moveTrack', track: now.track, toIndex: now.to });
        }
      },
    };
  }, [studio, timeline]);

  // Buttons inside keep their taps: the column takes the finger only once it moves or holds.
  useEffect(() => {
    const element = column.current!;
    const machine = new Gestures(handlers);
    let took = false;
    const place = (e: PointerEvent) => e.clientY - element.getBoundingClientRect().top;
    const down = (e: PointerEvent) => {
      const target = e.target as Element;
      if (e.button !== 0 || target.closest('[role=slider], input')) return;
      // With a mouse, buttons are not something to pick a track up by.
      if (e.pointerType === 'mouse' && !target.closest('.track-arm, .track-grip')) return;
      took = false;
      onGrip.current = target.closest('.track-grip') !== null;
      machine.down({ id: e.pointerId, kind: e.pointerType as PointerKind, x: e.clientX, y: place(e), shift: false, ctrl: false }, e.timeStamp);
    };
    const move = (e: PointerEvent) => {
      if (!machine.active) return;
      machine.move(e.pointerId, e.clientX, place(e), e.timeStamp);
      if (machine.dragging && !took) {
        took = true;
        element.setPointerCapture(e.pointerId);
      }
    };
    const up = (e: PointerEvent) => {
      if (lifted.current) took = true;
      machine.up(e.pointerId, e.timeStamp);
    };
    const cancel = (e: PointerEvent) => machine.up(e.pointerId, e.timeStamp, true);
    const click = (e: MouseEvent) => {
      if (!took) return;
      took = false;
      e.stopPropagation();
      e.preventDefault();
    };
    const wheel = (e: WheelEvent) => {
      if (isLarger()) return;
      e.preventDefault();
      timeline.scrollBy(0, e.deltaY);
    };
    element.addEventListener('pointerdown', down);
    element.addEventListener('pointermove', move);
    element.addEventListener('pointerup', up);
    element.addEventListener('pointercancel', cancel);
    element.addEventListener('click', click, { capture: true });
    element.addEventListener('wheel', wheel, { passive: false });
    return () => {
      machine.reset();
      element.removeEventListener('pointerdown', down);
      element.removeEventListener('pointermove', move);
      element.removeEventListener('pointerup', up);
      element.removeEventListener('pointercancel', cancel);
      element.removeEventListener('click', click, { capture: true });
      element.removeEventListener('wheel', wheel);
    };
  }, [handlers, timeline]);

  const shift = (index: number, id: number): CSSProperties | undefined => {
    if (!lift) return undefined;
    return { translate: `0 ${carriedBy(index, lift, timeline.rowH)}px`, zIndex: id === lift.track ? 1 : undefined };
  };

  return (
    <div className="track-column" ref={column} data-lines={inLines || undefined} onContextMenu={(event) => event.preventDefault()}>
      <div className="track-list" ref={list} data-lifting={lift ? true : undefined}>
        {tracks.map((track, index) => (
          <TrackHeader
            key={track.id}
            track={track}
            index={index}
            count={tracks.length}
            inLine={inLines}
            armed={track.id === armed}
            lifted={track.id === lift?.track}
            style={shift(index, track.id)}
            renaming={renaming === track.id}
            onRename={onRename}
            onChangeSound={onChangeSound}
          />
        ))}
      </div>
    </div>
  );
}

interface HeaderProps {
  track: Track;
  index: number;
  count: number;
  inLine: boolean;
  armed: boolean;
  lifted: boolean;
  style: CSSProperties | undefined;
  renaming: boolean;
  onRename: (track: number) => void;
  onChangeSound: (track: number) => void;
}

function TrackHeader({ track, index, count, inLine, armed, lifted, style, renaming, onRename, onChangeSound }: HeaderProps) {
  const studio = useStudio();
  const { id, name, patch, mix } = track;
  const setMix = (change: Partial<Mix>) => studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, ...change } });
  const move = (by: number) => studio.dispatch({ type: 'moveTrack', track: id, toIndex: index + by });
  // A track that is simply called after its sound says what kind of sound it is.
  const sound = patch.name === name ? CATEGORY_NAMES[patch.category] : patch.name;
  const jam = useJam();
  const player = usePlayerOn(id);
  const mayEdit = jam?.granted.track(id) ?? true;
  const maySong = jam?.granted.song ?? true;
  const own: MenuItem[] = [
    { label: 'Rename', icon: 'pencil', onSelect: () => onRename(id) },
    { label: 'Change sound', icon: 'wave', onSelect: () => onChangeSound(id) },
  ];
  const whole: MenuItem[] = [
    { label: 'Duplicate', icon: 'duplicate', onSelect: () => studio.dispatch({ type: 'duplicateTrack', track: id }) },
    { label: 'Move up', icon: 'up', disabled: index === 0, onSelect: () => move(-1) },
    { label: 'Move down', icon: 'down', disabled: index === count - 1, onSelect: () => move(1) },
    {
      label: 'Delete track',
      icon: 'trash',
      danger: true,
      // Nobody takes away what somebody else plays on.
      disabled: player !== null && player.id !== jam?.me?.id,
      onSelect: () => studio.dispatch({ type: 'deleteTrack', track: id }),
    },
  ];

  return (
    <section
      className="track"
      aria-label={name}
      data-armed={armed || undefined}
      data-lifted={lifted || undefined}
      data-silent={mix.mute || undefined}
      style={style}
    >
      <div className="track-top">
        {renaming ? (
          <RenameField name={name} onDone={(next) => {
            if (next !== null && next !== name) {
              studio.dispatch({ type: 'renameTrack', track: id, name: next });
              studio.dispatch({ type: 'endGesture' });
            }
            onRename(-1);
          }} />
        ) : (
          <button
            type="button"
            className="track-arm"
            aria-pressed={armed}
            title={jam ? 'Look at this track' : 'Play this track with your guitar'}
            onClick={() => studio.dispatch({ type: 'armTrack', track: id })}
          >
            {player ? <PlayerDot player={player} size={26} /> : inLine && <CategoryIcon category={patch.category} size={22} />}
            <span className="track-names">
              <b>{name}</b>
              {!inLine && <small>{player && player.name !== name ? `${player.name}, ${sound}` : sound}</small>}
            </span>
          </button>
        )}
        {mayEdit && !inLine && <MenuButton label={`More for ${name}`} icon="more" items={maySong ? [...own, ...whole] : own} />}
      </div>
      <div className="track-mix">
        {!inLine && (
          <span className="track-grip" data-fixed={!maySong || undefined} aria-hidden="true">
            {maySong && <Icon name="grip" />}
          </span>
        )}
        <IconButton
          className="track-toggle mute"
          icon="mute"
          label={`Mute ${name}`}
          variant="switch"
          on={mix.mute}
          disabled={!mayEdit}
          onClick={() => setMix({ mute: !mix.mute })}
        />
        <IconButton
          className="track-toggle"
          icon="solo"
          label={`Solo ${name}`}
          variant="switch"
          on={mix.solo}
          disabled={!maySong}
          onClick={() => setMix({ solo: !mix.solo })}
        />
        {!inLine && <div className="track-volume">
          <TrackLevel track={id} />
          <Fader
            label={`${name} volume`}
            orientation="horizontal"
            value={mix.volume}
            disabled={!mayEdit}
            defaultValue={0.8}
            format={volumeText}
            onChange={(volume) => setMix({ volume })}
            onEnd={() => studio.dispatch({ type: 'endGesture' })}
          />
        </div>}
      </div>
    </section>
  );
}

/** How loud the track is right now, along the line of its volume. */
function TrackLevel({ track }: { track: number }) {
  const bar = useRef<HTMLElement>(null);
  const level = useRef(new MeterLevel());
  const last = useRef(0);
  useFrame((status, _, now) => {
    const dt = Math.min(0.1, (now - last.current) / 1000);
    last.current = now;
    const peak = status.tracks.find((meter) => meter.id === track)?.peak ?? 0;
    if (!level.current.update(peak, dt)) return;
    const { db } = level.current;
    bar.current!.style.scale = `${db <= FLOOR_DB ? 0 : dbPosition(db).toFixed(3)} 1`;
  });
  return <i ref={bar} className="track-level" />;
}

function RenameField({ name, onDone }: { name: string; onDone: (name: string | null) => void }) {
  const field = useRef<HTMLInputElement>(null);
  const finished = useRef(false);
  useEffect(() => {
    field.current?.select();
  }, []);
  const finish = (next: string | null) => {
    if (finished.current) return;
    finished.current = true;
    onDone(next);
  };
  return (
    <input
      ref={field}
      className="text-field track-rename"
      aria-label="Track name"
      defaultValue={name}
      maxLength={80}
      enterKeyHint="done"
      autoFocus
      onBlur={(event) => finish(event.currentTarget.value.trim())}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === 'Enter') finish(event.currentTarget.value.trim());
        if (event.key === 'Escape') finish(null);
      }}
    />
  );
}
