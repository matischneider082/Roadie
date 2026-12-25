/** What the action bar, the keyboard and the note editor can do to a region. Each call is one undo step. */
import { barTicks, beatTicks } from '../../core/music';
import type { Action, Project, Region, SessionView, Track } from '../../core/model';
import { getSelection, setSelection } from '../selection';
import { snap } from './axis';

/** The part of `Studio` that editing needs, so that tests can do without a browser. */
export interface Host {
  readonly view: SessionView;
  dispatch(action: Action): void;
}

export interface Place {
  track: Track;
  region: Region;
}

export function findRegion(project: Project, id: number | null): Place | null {
  if (id === null) return null;
  for (const track of project.tracks) {
    const region = track.regions.find((r) => r.id === id);
    if (region) return { track, region };
  }
  return null;
}

export const endOf = (region: Region): number => region.start + region.len;

/** The end of the last region. */
export const songEnd = (project: Project): number =>
  project.tracks.reduce((end, t) => t.regions.reduce((e, r) => Math.max(e, endOf(r)), end), 0);

export function deleteRegion(host: Host, region: Region): void {
  host.dispatch({ type: 'deleteRegion', region: region.id });
  setSelection({ region: null, notes: [], ...(getSelection().editor === region.id && { editor: null }) });
}

/** Selects the copy, so that doing it again goes on from there. */
export function duplicateRegion(host: Host, { track, region }: Place): void {
  const before = new Set(track.regions.map((r) => r.id));
  host.dispatch({ type: 'duplicateRegion', region: region.id });
  const after = host.view.project.tracks.find((t) => t.id === track.id);
  const copy = after?.regions.find((r) => r.start === endOf(region) && !before.has(r.id));
  if (copy) setSelection({ region: copy.id, notes: [] });
}

/** While playing nobody hits the exact moment, so the cut goes to the nearest beat. */
export function splitAt(playhead: number, rolling: boolean, view: SessionView): number {
  return Math.round(rolling ? snap(playhead, beatTicks(view.project.timeSig)) : playhead);
}

export const holds = (region: Region, tick: number): boolean => tick > region.start && tick < endOf(region);

/** Move by one grid step, landing on a line. `grid` is what dragging would snap to. */
export function nudgeRegion(host: Host, { track, region }: Place, steps: number, grid: number): void {
  const at = region.start / grid;
  const start = Math.max(0, (steps < 0 ? Math.ceil(at) - 1 : Math.floor(at) + 1) * grid);
  if (start !== region.start) host.dispatch({ type: 'moveRegion', region: region.id, toTrack: track.id, start });
}

export function moveToNeighbour(host: Host, { track, region }: Place, by: number): void {
  const { tracks } = host.view.project;
  const to = tracks[tracks.findIndex((t) => t.id === track.id) + by];
  if (to) host.dispatch({ type: 'moveRegion', region: region.id, toTrack: to.id, start: region.start });
}

/** Free space around a tick on a track, as the empty region that would fit there, or null when it is taken. */
export function roomAt(track: Track, tick: number, project: Project): { start: number; len: number } | null {
  const bar = barTicks(project.timeSig);
  let from = 0;
  let to = Infinity;
  for (const region of track.regions) {
    if (endOf(region) <= tick) from = Math.max(from, endOf(region));
    else if (region.start > tick) to = Math.min(to, region.start);
    else return null;
  }
  const start = Math.max(from, Math.floor(tick / bar) * bar);
  const len = Math.min(to - start, 4 * bar);
  return len >= beatTicks(project.timeSig) / 4 ? { start, len } : null;
}
