import { barTicks } from '../../core/music';
import type { GrooveInfo, Project } from '../../core/model';
import { songEnd, type Host } from '../arrange/commands';
import { createStore } from '../store';

/** Bars to put down where nothing says how many: long enough to jam over for a while. */
const JAM_BARS = 32;

export interface Drummer {
  groove: string;
  region: number;
  /** The first bar, counted from 1. */
  bar: number;
}

/** The one that was added last. It may be gone from the song by now; see `drummerIn`. */
export const lastDrummer = createStore<Drummer | null>(null);

/** The drummer with this pattern, for as long as it is in the song. */
export function drummerIn(project: Project, groove: GrooveInfo, last: Drummer | null): Drummer | null {
  if (last?.groove !== groove.id) return null;
  return project.tracks.some((track) => track.regions.some(({ id }) => id === last.region)) ? last : null;
}

/**
 * A drummer for the marked part, if that is being repeated. Otherwise from the bar the playhead is in: to
 * the end of the song, or for a good while where that has been reached. An empty song also takes on the
 * tempo the pattern was made for, since nothing else depends on it yet. Null if it could not be added;
 * the notice says why.
 */
export function addDrummer(host: Host, groove: GrooveInfo, playhead: number): Drummer | null {
  const { project } = host.view;
  const bar = barTicks(project.timeSig);
  const { cycle } = project;
  const start = cycle.on ? cycle.start : Math.floor(Math.max(0, playhead) / bar) * bar;
  const songEndsAt = songEnd(project);
  const bars = Math.ceil(((cycle.on ? cycle.end : songEndsAt) - start) / bar);
  const before = new Set(project.tracks.flatMap((track) => track.regions.map(({ id }) => id)));
  host.dispatch({ type: 'addGroove', groove: groove.id, start, bars: bars > 0 ? bars : JAM_BARS });
  const added = host.view.project.tracks.flatMap((track) => track.regions).find(({ id }) => !before.has(id));
  if (!added) return null;
  if (songEndsAt === 0 && project.tempo !== groove.tempo) {
    host.dispatch({ type: 'setTempo', bpm: groove.tempo });
    host.dispatch({ type: 'endGesture' });
  }
  return { groove: groove.id, region: added.id, bar: Math.floor(start / bar) + 1 };
}
