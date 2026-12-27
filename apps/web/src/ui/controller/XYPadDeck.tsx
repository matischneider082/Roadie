/**
 * XY Pad Expression surface: full-size dual-axis touch pad with `setPointerCapture`, `touch-action: none`,
 * quick pair presets, arbitrary X/Y macro selection, `Latch` vs `Spring` return-to-neutral mode, and live crosshair.
 */
import { useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import type { Track } from '../../core/model';
import { MACRO_NAMES } from '../../core/music';
import { useStudio } from '../../core/react';
import { Chooser, Lamp } from '../controls';
import { useUsual } from '../play/useUsual';
import {
  clamp01,
  formatMacroReadout,
  haptic,
  XY_PRESETS,
  xySpringNeutral,
  xyValuesFromPoint,
  type XYMode,
} from './logic';

const MODE_OPTIONS = [
  { value: 'latch', label: 'Latch' },
  { value: 'spring', label: 'Spring' },
] as const;

export interface XYPadDeckProps {
  track: Track;
}

/** Dual-axis continuous expression pad controlling any two of the six tone macros in real time. */
export function XYPadDeck({ track }: XYPadDeckProps) {
  const studio = useStudio();
  const usual = useUsual(track.patch);
  const [xIndex, setXIndex] = useState<number>(XY_PRESETS[0]!.x);
  const [yIndex, setYIndex] = useState<number>(XY_PRESETS[0]!.y);
  const [mode, setMode] = useState<XYMode>('latch');
  const [dragging, setDragging] = useState(false);
  const padRef = useRef<HTMLDivElement>(null);
  const pointerIdRef = useRef<number | null>(null);

  const xVal = clamp01(track.patch.macros[xIndex] ?? 0.5);
  const yVal = clamp01(track.patch.macros[yIndex] ?? 0.5);
  const neutral = xySpringNeutral(usual?.macros, { x: xIndex, y: yIndex });

  /** Push new X and Y macro values to the active track. */
  const sendPair = (nx: number, ny: number) => {
    studio.dispatch({ type: 'setMacro', track: track.id, index: xIndex, value: nx });
    if (yIndex !== xIndex) {
      studio.dispatch({ type: 'setMacro', track: track.id, index: yIndex, value: ny });
    }
  };

  /** Convert a pointer event on the pad surface into live macro updates. */
  const applyEvent = (event: PointerEvent<HTMLDivElement>) => {
    const pad = padRef.current;
    if (!pad) return;
    const { x, y } = xyValuesFromPoint(event.clientX, event.clientY, pad.getBoundingClientRect());
    sendPair(x, y);
  };

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 && event.pointerType === 'mouse') return;
    event.preventDefault();
    haptic(8);
    pointerIdRef.current = event.pointerId;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    setDragging(true);
    applyEvent(event);
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (pointerIdRef.current !== event.pointerId) return;
    event.preventDefault();
    applyEvent(event);
  };

  const finishGesture = (event: PointerEvent<HTMLDivElement>) => {
    if (pointerIdRef.current !== event.pointerId) return;
    pointerIdRef.current = null;
    try {
      event.currentTarget.releasePointerCapture?.(event.pointerId);
    } catch {
      // Capture may already be released on pointercancel.
    }
    setDragging(false);
    if (mode === 'spring') {
      sendPair(neutral.x, neutral.y);
    }
    studio.dispatch({ type: 'endGesture' });
  };

  /** Support keyboard nudging for accessibility. */
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 0.01 : 0.05;
    if (event.key === 'Home') {
      event.preventDefault();
      sendPair(neutral.x, neutral.y);
      studio.dispatch({ type: 'endGesture' });
      return;
    }
    const dx = event.key === 'ArrowRight' ? step : event.key === 'ArrowLeft' ? -step : 0;
    const dy = event.key === 'ArrowUp' ? step : event.key === 'ArrowDown' ? -step : 0;
    if (dx === 0 && dy === 0) return;
    event.preventDefault();
    sendPair(clamp01(xVal + dx), clamp01(yVal + dy));
    studio.dispatch({ type: 'endGesture' });
  };

  const activePreset = XY_PRESETS.find((preset) => preset.x === xIndex && preset.y === yIndex)?.id ?? '';

  return (
    <div className="ctrl-xy">
      <div className="ctrl-xy-toolbar">
        <div className="ctrl-xy-presets scrolls" role="group" aria-label="XY axis presets">
          {XY_PRESETS.map((preset) => {
            const active = preset.id === activePreset;
            return (
              <button
                key={preset.id}
                type="button"
                className="ctrl-kind-choice"
                data-active={active || undefined}
                aria-pressed={active}
                onClick={() => {
                  haptic(8);
                  setXIndex(preset.x);
                  setYIndex(preset.y);
                }}
              >
                {preset.label}
              </button>
            );
          })}
        </div>

        <div className="ctrl-xy-controls">
          <div className="ctrl-xy-axes">
            <label className="ctrl-axis-pick">
              <span>X</span>
              <select
                aria-label="Horizontal axis macro"
                value={xIndex}
                onChange={(event) => setXIndex(Number(event.currentTarget.value))}
              >
                {MACRO_NAMES.map((name, i) => (
                  <option key={name} value={i}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
            <label className="ctrl-axis-pick">
              <span>Y</span>
              <select
                aria-label="Vertical axis macro"
                value={yIndex}
                onChange={(event) => setYIndex(Number(event.currentTarget.value))}
              >
                {MACRO_NAMES.map((name, i) => (
                  <option key={name} value={i}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <Chooser label="XY release behavior" size="dense" options={MODE_OPTIONS} value={mode} onChange={setMode} />
        </div>
      </div>

      <div
        ref={padRef}
        role="application"
        tabIndex={0}
        aria-label={`XY expression pad: ${formatMacroReadout(xIndex, xVal)}, ${formatMacroReadout(yIndex, yVal)}`}
        className="ctrl-xy-pad"
        data-dragging={dragging || undefined}
        data-spring={mode === 'spring' || undefined}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={finishGesture}
        onPointerCancel={finishGesture}
        onKeyDown={onKeyDown}
      >
        {/* Subtle hairline reference grid */}
        <span className="ctrl-xy-grid-v" style={{ left: '25%' }} aria-hidden="true" />
        <span className="ctrl-xy-grid-v ctrl-xy-grid-mid" style={{ left: '50%' }} aria-hidden="true" />
        <span className="ctrl-xy-grid-v" style={{ left: '75%' }} aria-hidden="true" />
        <span className="ctrl-xy-grid-h" style={{ top: '25%' }} aria-hidden="true" />
        <span className="ctrl-xy-grid-h ctrl-xy-grid-mid" style={{ top: '50%' }} aria-hidden="true" />
        <span className="ctrl-xy-grid-h" style={{ top: '75%' }} aria-hidden="true" />

        {/* Neutral anchor ring shown when Spring mode is active */}
        {mode === 'spring' && (
          <span
            className="ctrl-xy-neutral"
            style={{ left: `${neutral.x * 100}%`, top: `${(1 - neutral.y) * 100}%` }}
            aria-hidden="true"
          />
        )}

        {/* Live ivory crosshair */}
        <span className="ctrl-xy-cross-v" style={{ left: `${xVal * 100}%` }} aria-hidden="true" />
        <span className="ctrl-xy-cross-h" style={{ top: `${(1 - yVal) * 100}%` }} aria-hidden="true" />

        {/* Active expression puck with warm lamp */}
        <span
          className="ctrl-xy-puck"
          style={{ left: `${xVal * 100}%`, top: `${(1 - yVal) * 100}%` }}
          aria-hidden="true"
        >
          <Lamp on />
        </span>

        {/* Edge axis labels and live numeric readout */}
        <span className="ctrl-xy-label-y" aria-hidden="true">
          {MACRO_NAMES[yIndex]}
        </span>
        <span className="ctrl-xy-label-x" aria-hidden="true">
          {MACRO_NAMES[xIndex]}
        </span>
        <span className="ctrl-xy-readout" aria-live="off">
          {formatMacroReadout(xIndex, xVal)} · {formatMacroReadout(yIndex, yVal)}
        </span>
      </div>
    </div>
  );
}
