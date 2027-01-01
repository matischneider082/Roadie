/**
 * Two of the six sliders under one finger: one goes sideways, the other upwards. What belongs to them, such as a pedal that
 * is off, stands beside their names, and the ring on the pad is the sound as it was made.
 */
import { useId, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import type { Patch, Track } from '../../core/model';
import { MACRO_NAMES } from '../../core/music';
import { useJam, useStudio } from '../../core/react';
import { Button, Chooser, Lamp, type ButtonProps } from '../controls';
import { usePresses } from '../controls/usePresses';
import { useUsual } from '../play/useUsual';
import { AddKind } from './AddKind';
import {
  chooseAxis,
  clamp01,
  formatMacroReadout,
  haptic,
  whatStops,
  whyStopped,
  XY_PRESETS,
  xySpringNeutral,
  xyValuesFromPoint,
} from './logic';
import { lettingGo, setKnobs, useKnobs } from './state';

const MODES = [
  { value: 'latch', label: 'Latch' },
  { value: 'spring', label: 'Spring' },
] as const;

/** Nobody could have made a smaller difference by hand. */
const SAME = 0.004;
/** A finger that comes down so near to the ring means the ring, */
const NEAR = 24;
/** until it has moved so far. */
const STILL = 5;

interface Point {
  x: number;
  y: number;
}

export interface XYPadDeckProps {
  track: Track;
}

export function XYPadDeck({ track }: XYPadDeckProps) {
  const studio = useStudio();
  const isStopped = whyStopped(useJam()) !== null;
  const sound = track.patch;
  const usual = useUsual(sound);
  const knobs = useKnobs();
  const mode = lettingGo.use();
  const [isAdding, setAdding] = useState(false);
  if (isStopped && isAdding) setAdding(false);
  const [isDragging, setDragging] = useState(false);
  /** `at` in the window, `before` on the pad. */
  const drag = useRef<{ pointer: number; at: Point; isStill: boolean; before: Point } | null>(null);
  const keys = useId();

  const now: Point = { x: clamp01(sound.macros[knobs.x] ?? 0.5), y: clamp01(sound.macros[knobs.y] ?? 0.5) };
  const own = usual && xySpringNeutral(usual.macros, knobs);

  const send = ({ x, y }: Point) => {
    studio.dispatch({ type: 'setMacro', track: track.id, index: knobs.x, value: x });
    studio.dispatch({ type: 'setMacro', track: track.id, index: knobs.y, value: y });
  };
  const endGesture = () => studio.dispatch({ type: 'endGesture' });
  const { press, release, finish } = usePresses(endGesture);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    const pad = event.currentTarget;
    if (event.button !== 0 || (drag.current && pad.hasPointerCapture(drag.current.pointer))) return;
    event.preventDefault();
    finish();
    haptic(8);
    pad.setPointerCapture(event.pointerId);
    const at = { x: event.clientX, y: event.clientY };
    const box = pad.getBoundingClientRect();
    const isOnRing = own !== null && Math.hypot(box.left + own.x * box.width - at.x, box.bottom - own.y * box.height - at.y) <= NEAR;
    drag.current = { pointer: event.pointerId, at, isStill: isOnRing, before: now };
    setDragging(true);
    send(isOnRing ? own : xyValuesFromPoint(at.x, at.y, box));
  };
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const active = drag.current;
    if (active?.pointer !== event.pointerId) return;
    if (active.isStill && Math.hypot(event.clientX - active.at.x, event.clientY - active.at.y) < STILL) return;
    active.isStill = false;
    send(xyValuesFromPoint(event.clientX, event.clientY, event.currentTarget.getBoundingClientRect()));
  };
  /** When the browser takes a finger to move the page with it, nobody has let go, and both sliders are where they were. */
  const letGoOf = (event: PointerEvent<HTMLDivElement>) => {
    const active = drag.current;
    if (active?.pointer !== event.pointerId) return;
    drag.current = null;
    setDragging(false);
    if (event.type === 'pointercancel') send(active.before);
    else if (mode === 'spring') send(xySpringNeutral(usual?.macros, knobs, active.before));
    endGesture();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 0.01 : 0.05;
    const [dx, dy] =
      { ArrowRight: [step, 0], ArrowLeft: [-step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] }[event.key] ?? [0, 0];
    const isHome = event.key === 'Home' && own;
    if (!dx && !dy && !isHome) return finish();
    // The arrows also change the track and must not do both.
    event.preventDefault();
    event.stopPropagation();
    press();
    send(isHome ? own : { x: clamp01(now.x + dx!), y: clamp01(now.y + dy!) });
  };
  const letGo =
    mode === 'latch'
      ? 'The pad stays where you leave it.'
      : own
        ? "It goes back to the sound's own values."
        : 'It goes back to where it was.';
  const axes = { onAdd: () => setAdding(true), sound, usual, track };
  const stops = { x: whatStops(sound, knobs.x), y: whatStops(sound, knobs.y) };
  const onPad = (axis: 'x' | 'y') => {
    const why = stops[axis];
    const name = MACRO_NAMES[knobs[axis]]!;
    return why ? `${name} is ${'empty' in why ? 'empty' : 'off'}` : formatMacroReadout(knobs[axis], now[axis]);
  };

  return (
    <div className="ctrl-xy">
      <div className="ctrl-xy-tools scrolls">
        <Chooser
          label="Pair of sliders"
          size="dense"
          className="ctrl-wraps"
          options={XY_PRESETS.map(({ id, label }) => ({ value: id, label }))}
          value={XY_PRESETS.find(({ x, y }) => x === knobs.x && y === knobs.y)?.id ?? ''}
          onChange={(id) => {
            haptic(8);
            setKnobs(XY_PRESETS.find((pair) => pair.id === id)!);
          }}
        />
        <div className="ctrl-axes">
          <Axis name="Horizontal" slider={knobs.x} onChoose={(slider) => setKnobs(chooseAxis(knobs, 'x', slider))} {...axes} />
          <Axis name="Vertical" slider={knobs.y} onChoose={(slider) => setKnobs(chooseAxis(knobs, 'y', slider))} {...axes} />
        </div>
        <div className="ctrl-letting-go">
          <span>When you let go</span>
          <Chooser label="When you let go" size="dense" options={MODES} value={mode} onChange={lettingGo.set} />
          <small>{letGo}</small>
        </div>
      </div>

      <div
        role="application"
        tabIndex={0}
        aria-label={`XY pad: ${onPad('x')}, ${onPad('y')}`}
        aria-describedby={keys}
        className="ctrl-xy-pad"
        data-dragging={isDragging || undefined}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerCancel={letGoOf}
        onLostPointerCapture={letGoOf}
        onKeyDown={onKeyDown}
        onKeyUp={release}
        onBlur={finish}
      >
        {[25, 50, 75].map((at) => (
          <span key={`v${at}`} className={`ctrl-xy-grid-v ${at === 50 ? 'ctrl-xy-grid-mid' : ''}`} style={{ left: `${at}%` }} />
        ))}
        {[25, 50, 75].map((at) => (
          <span key={`h${at}`} className={`ctrl-xy-grid-h ${at === 50 ? 'ctrl-xy-grid-mid' : ''}`} style={{ top: `${at}%` }} />
        ))}
        {own && <span className="ctrl-xy-neutral" style={{ left: `${own.x * 100}%`, top: `${(1 - own.y) * 100}%` }} />}
        <span className="ctrl-xy-cross-v" data-idle={stops.x ? '' : undefined} style={{ left: `${now.x * 100}%` }} />
        <span className="ctrl-xy-cross-h" data-idle={stops.y ? '' : undefined} style={{ top: `${(1 - now.y) * 100}%` }} />
        <span className="ctrl-xy-puck" style={{ left: `${now.x * 100}%`, top: `${(1 - now.y) * 100}%` }}>
          <Lamp on={!stops.x || !stops.y} />
        </span>
        <span className="ctrl-xy-label-y" data-idle={stops.y ? '' : undefined} aria-hidden="true">
          {onPad('y')}
        </span>
        <span className="ctrl-xy-label-x" data-idle={stops.x ? '' : undefined} aria-hidden="true">
          {onPad('x')}
        </span>
      </div>
      <p id={keys} className="ctrl-spoken">
        The arrow keys move it, and with Shift in smaller steps.{own && " Home goes back to the sound's own values."}
      </p>
      {isAdding && <AddKind place="motion" track={track} onClose={() => setAdding(false)} />}
    </div>
  );
}

interface AxisProps {
  name: 'Horizontal' | 'Vertical';
  /** The slider that this way moves. */
  slider: number;
  onChoose: (slider: number) => void;
  onAdd: () => void;
  sound: Patch;
  usual: Patch | null;
  track: Track;
}

/**
 * Which slider it is, and the one thing that can be done about it: back to the sound's own value, or switch it on. It is the
 * same button throughout, so whoever pressed it with a key is still there afterwards.
 */
function Axis({ name, slider, onChoose, onAdd, sound, usual, track }: AxisProps) {
  const studio = useStudio();
  const what = MACRO_NAMES[slider]!;
  const why = whatStops(sound, slider);
  const own = usual?.macros[slider];
  const isChanged = own !== undefined && Math.abs((sound.macros[slider] ?? 0) - own) > SAME;
  const reset = () => {
    if (!isChanged) return;
    haptic(10);
    studio.dispatch({ type: 'setMacro', track: track.id, index: slider, value: own });
    studio.dispatch({ type: 'endGesture' });
  };
  let deed: ButtonProps = { icon: 'reset', 'aria-disabled': !isChanged, 'aria-label': `Reset ${what}`, onClick: reset, children: 'Reset' };
  if (why && 'command' in why) {
    const switchOn = () => {
      haptic(12);
      studio.dispatch({ type: 'runRemote', command: why.command });
    };
    deed = { 'aria-label': `${what} is off. Switch it on`, onClick: switchOn, children: 'Switch it on' };
  } else if (why) {
    deed = { 'aria-haspopup': 'dialog', 'aria-label': `${what} is empty. Add ${why.empty}`, onClick: onAdd, children: `Add ${why.empty}` };
  }
  return (
    <div className="ctrl-axis">
      <label>
        <span>{name}</span>
        <select aria-label={`${name} axis`} value={slider} onChange={(event) => onChoose(Number(event.currentTarget.value))}>
          {MACRO_NAMES.map((label, value) => (
            <option key={label} value={value}>
              {label}
            </option>
          ))}
        </select>
      </label>
      <Button {...deed} />
    </div>
  );
}
