/**
 * Time on a horizontal axis: ticks to pixels and back, zooming, the ruler's lines and snapping.
 * Pure functions; the timeline and the note editor share them.
 */
import { barTicks, beatTicks, PPQ } from '../../core/music';
import type { TimeSig } from '../../core/model';

/** `scroll` is the tick at the left edge, `zoom` is pixels per tick. */
export interface TimeAxis {
  readonly scroll: number;
  readonly zoom: number;
}

export const xOf = (axis: TimeAxis, tick: number): number => (tick - axis.scroll) * axis.zoom;
export const tickAt = (axis: TimeAxis, x: number): number => axis.scroll + x / axis.zoom;

/** A quarter note is never drawn narrower or wider than this. */
export const MIN_ZOOM = 1.5 / PPQ;
export const MAX_ZOOM = 640 / PPQ;

export const clamp = (value: number, low: number, high: number): number => Math.max(low, Math.min(high, value));

/** Zoom by `factor`, keeping the time under `x` where it is. */
export function zoomAround(axis: TimeAxis, x: number, factor: number): TimeAxis {
  const zoom = clamp(axis.zoom * factor, MIN_ZOOM, MAX_ZOOM);
  return { zoom, scroll: tickAt(axis, x) - x / zoom };
}

/** Show `from..to` in `width` pixels with a little air on both sides. */
export function fitRange(from: number, to: number, width: number, margin = 24): TimeAxis {
  const zoom = clamp((width - 2 * margin) / Math.max(1, to - from), MIN_ZOOM, MAX_ZOOM);
  return { zoom, scroll: from - margin / zoom };
}

// ---------------------------------------------------------------- grid

/** Lines closer than this are too fine to aim at with a finger. */
const MIN_STEP_PX = 26;

/**
 * What dragging snaps to at this zoom: the finest of bars, beats, eighths and sixteenths (and groups of
 * bars when zoomed far out) whose steps are still wide enough to aim at.
 */
export function gridAt(zoom: number, sig: TimeSig): number {
  const bar = barTicks(sig);
  const beat = beatTicks(sig);
  for (const step of [PPQ / 4, PPQ / 2, beat, bar]) {
    if (step <= bar && step * zoom >= MIN_STEP_PX) return step;
  }
  return bar;
}

export const snap = (tick: number, grid: number): number => (grid > 0 ? Math.round(tick / grid) * grid : tick);
export const snapDown = (tick: number, grid: number): number => (grid > 0 ? Math.floor(tick / grid) * grid : tick);

/** The next line to one side, from anywhere. */
export const lineBeside = (tick: number, grid: number, way: number): number =>
  Math.max(0, (way < 0 ? Math.ceil(tick / grid) - 1 : Math.floor(tick / grid) + 1) * grid);

/** The nearest of `magnets` if it is closer than the grid line, and within `reach` ticks. */
export function snapTo(tick: number, grid: number, magnets: readonly number[] = [], reach = 0): number {
  let best = snap(tick, grid);
  let distance = Math.abs(best - tick);
  for (const magnet of magnets) {
    const away = Math.abs(magnet - tick);
    if (away <= reach && away < distance) {
      best = magnet;
      distance = away;
    }
  }
  return best;
}

// ---------------------------------------------------------------- ruler

export interface GridLine {
  tick: number;
  kind: 'bar' | 'beat' | 'step';
  /** Bar number, or bar and beat, where there is room for it. */
  label: string | null;
}

const MIN_LABEL_PX = 52;
const MIN_BEAT_LABEL_PX = 110;
const MIN_LINE_PX = 11;
const BAR_STEPS = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512];

/** Lines between the edges of the view. `step` adds the editor's own, finer grid. */
export function gridLines(axis: TimeAxis, width: number, sig: TimeSig, step = 0): GridLine[] {
  const bar = barTicks(sig);
  const beat = beatTicks(sig);
  const barPx = bar * axis.zoom;
  const labelBars = BAR_STEPS.find((n) => n * barPx >= MIN_LABEL_PX) ?? 1024;
  const lineBars = BAR_STEPS.find((n) => n * barPx >= MIN_LINE_PX) ?? 1024;
  const showBeats = beat * axis.zoom >= MIN_LINE_PX;
  // Bars are what one looks for; beats get their figures from close by.
  const labelBeats = beat * axis.zoom >= MIN_BEAT_LABEL_PX;
  const showSteps = step > 0 && step * axis.zoom >= MIN_LINE_PX - 3;

  const lines: GridLine[] = [];
  const end = tickAt(axis, width);
  const first = Math.max(0, Math.floor(axis.scroll / (bar * lineBars)) * lineBars);
  for (let index = first; index * bar <= end; index += lineBars) {
    const at = index * bar;
    lines.push({ tick: at, kind: 'bar', label: index % labelBars === 0 ? String(index + 1) : null });
    if (lineBars > 1) continue;
    if (showSteps) {
      for (let t = step; t < bar; t += step) {
        if (t % beat !== 0) lines.push({ tick: at + t, kind: 'step', label: null });
      }
    }
    if (showBeats) {
      for (let i = 1; i < sig.num; i++) {
        lines.push({ tick: at + i * beat, kind: 'beat', label: labelBeats ? `${index + 1}.${i + 1}` : null });
      }
    }
  }
  return lines;
}

/** "Bar 5", "Bar 5, beat 3" or, off the beat, "Bar 5, beat 3 + ½". */
export function placeName(tick: number, sig: TimeSig): string {
  const bar = Math.floor(tick / barTicks(sig));
  const rest = tick - bar * barTicks(sig);
  const beat = Math.floor(rest / beatTicks(sig));
  const inside = rest - beat * beatTicks(sig);
  if (rest < 1) return `Bar ${bar + 1}`;
  const part = inside / beatTicks(sig);
  return `Bar ${bar + 1}, beat ${beat + 1}${part < 0.01 ? '' : ` + ${fraction(part)}`}`;
}

function fraction(part: number): string {
  const names: [number, string][] = [
    [0.25, '¼'],
    [1 / 3, '⅓'],
    [0.5, '½'],
    [2 / 3, '⅔'],
    [0.75, '¾'],
  ];
  return names.find(([value]) => Math.abs(value - part) < 0.01)?.[1] ?? Math.min(part, 0.99).toFixed(2).slice(1);
}

/** "2 bars", "1 bar", "3 beats", "2 bars, 1 beat". */
export function lengthName(ticks: number, sig: TimeSig): string {
  const count = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;
  const bars = Math.floor((ticks + 1) / barTicks(sig));
  const beats = Math.round(((ticks - bars * barTicks(sig)) / beatTicks(sig)) * 100) / 100;
  if (beats <= 0) return count(bars, 'bar');
  return bars > 0 ? `${count(bars, 'bar')}, ${count(beats, 'beat')}` : count(beats, 'beat');
}
