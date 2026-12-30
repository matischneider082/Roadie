/** What is under a pointer in the lanes, and in the cycle strip. */
import type { Cycle, Region, Track } from '../../core/model';
import type { PointerKind } from './gestures';
import { tickAt, xOf, type TimeAxis } from './axis';

export type Edge = 'body' | 'left' | 'right';

/** Full width of an edge handle to a finger, however thin it is drawn. */
export const HANDLE_PX = 48;
const MOUSE_EDGE_PX = 9;

/**
 * Which part of a bar from `left` to `right` is at `x`, or null when it is missed. With `handles` the edges
 * reach outside the bar, so that even a sliver keeps a body to hold; a mouse finds thin edges without them.
 */
export function edgeAt(x: number, left: number, right: number, kind: PointerKind, handles: boolean): Edge | null {
  const width = right - left;
  if (handles) {
    const inside = Math.min(HANDLE_PX / 2, width / 4);
    const outside = kind === 'mouse' ? 12 : HANDLE_PX - inside;
    if (x >= right - inside && x <= right + outside) return 'right';
    if (x <= left + inside && x >= left - outside) return 'left';
  } else if (kind === 'mouse') {
    const inside = Math.min(MOUSE_EDGE_PX, width / 4);
    if (x <= right && x >= right - inside) return 'right';
    if (x >= left && x <= left + inside) return 'left';
  }
  return x >= left && x < right ? 'body' : null;
}

export interface RegionHit {
  track: Track;
  region: Region;
  edge: Edge;
}

/** `track` is the one whose lane is at the pointer. `selected` is the region with handles; it wins, since they stick out. */
export function regionAt(
  track: Track | undefined,
  axis: TimeAxis,
  x: number,
  kind: PointerKind,
  selected: number | null,
): RegionHit | null {
  if (!track) return null;
  const chosen = track.regions.find((r) => r.id === selected);
  if (chosen) {
    const edge = edgeAt(x, xOf(axis, chosen.start), xOf(axis, chosen.start + chosen.len), kind, true);
    if (edge) return { track, region: chosen, edge };
  }
  // Regions too small to hit get a little help from the empty space around them.
  const slack = kind === 'mouse' ? 0 : 8 / axis.zoom;
  const tick = tickAt(axis, x);
  let nearest: Region | undefined;
  let distance = slack;
  for (const region of track.regions) {
    const away = Math.max(region.start - tick, tick - (region.start + region.len), 0);
    if (away === 0 && tick < region.start + region.len) {
      nearest = region;
      break;
    }
    if (away < distance) {
      nearest = region;
      distance = away;
    }
  }
  if (!nearest) return null;
  const edge = edgeAt(x, xOf(axis, nearest.start), xOf(axis, nearest.start + nearest.len), kind, false);
  return { track, region: nearest, edge: edge ?? 'body' };
}

export function cycleAt(cycle: Cycle, axis: TimeAxis, x: number, kind: PointerKind): Edge | null {
  return edgeAt(x, xOf(axis, cycle.start), xOf(axis, cycle.end), kind, true);
}

// ---------------------------------------------------------------- drags

/** The range after dragging a part of it by `delta` ticks to grid lines, at least one step long. */
export function dragCycle(cycle: Cycle, edge: Edge, delta: number, grid: number): Cycle {
  const at = (tick: number) => Math.max(0, Math.round(tick / grid) * grid);
  if (edge === 'left') return { ...cycle, start: Math.min(at(cycle.start + delta), at(cycle.end) - grid) };
  if (edge === 'right') return { ...cycle, end: Math.max(at(cycle.end + delta), cycle.start + grid) };
  const start = at(cycle.start + delta);
  return { ...cycle, start, end: start + cycle.end - cycle.start };
}

/** The range swept from one place in the strip to another. */
export function sweepCycle(from: number, to: number, grid: number): Cycle {
  const low = Math.max(0, Math.floor(Math.min(from, to) / grid) * grid);
  const high = Math.ceil(Math.max(from, to) / grid) * grid;
  return { on: true, start: low, end: Math.max(high, low + grid) };
}

/** Places where a moved region would meet its neighbours, as starts for that region. `along` move with it. */
export function neighbourStarts(track: Track, moving: Region, along: ReadonlySet<number> = new Set([moving.id])): number[] {
  const starts: number[] = [];
  for (const other of track.regions) {
    if (along.has(other.id)) continue;
    starts.push(other.start + other.len);
    if (other.start >= moving.len) starts.push(other.start - moving.len);
  }
  return starts;
}
