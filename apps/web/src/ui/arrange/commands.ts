/** What the action bar, the keyboard and the note editor can do to regions and sections. Each call is one undo step. */
import { barBeat, barTicks, beatTicks, PPQ } from '../../core/music';
import type { Action, Chosen, ClipInfo, Project, Region, SectionSpan, SessionView, TimeSig, Track } from '../../core/model';
import { shallowEqual } from '../../core/select';
import { getSelection, setSelection, type Selection } from '../selection';
import { lineBeside, snap } from './axis';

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

/** Those of `ids` that are in the song, track by track. */
export function findRegions(project: Project, ids: readonly number[]): Place[] {
  if (ids.length === 0) return [];
  const wanted = new Set(ids);
  return project.tracks.flatMap((track) => track.regions.filter(({ id }) => wanted.has(id)).map((region) => ({ track, region })));
}

/** For `useView`: the same regions on the same tracks, with nothing about them changed. */
export const samePlaces = (a: readonly Place[], b: readonly Place[]): boolean =>
  a.length === b.length && a.every(({ track, region }, i) => track === b[i]!.track && region === b[i]!.region);

const idsOf = (places: readonly Place[]): number[] => places.map(({ region }) => region.id);
export const allOf = (places: readonly Place[]): Chosen => ({ type: 'regions', ids: idsOf(places) });
export const onOneTrack = (places: readonly Place[]): boolean => places.every(({ track }) => track.id === places[0]!.track.id);

// ---------------------------------------------------------------- sections

/** Those that go by a name. The others only say that no section goes on there. */
export const namedSections = ({ sections }: Pick<SessionView, 'sections'>): SectionSpan[] =>
  sections.filter(({ name }) => name !== '');

/** For `useView`: the same names over the same bars. */
export const sameSections = (a: readonly SectionSpan[], b: readonly SectionSpan[]): boolean =>
  a.length === b.length && a.every((span, i) => shallowEqual(span, b[i]));

export const findSection = (view: Pick<SessionView, 'sections'>, id: number | null): SectionSpan | null =>
  id === null ? null : (namedSections(view).find((span) => span.id === id) ?? null);

type Things = Pick<SessionView, 'project' | 'sections'>;

/** What is selected, as the actions want it, or null when nothing is. */
export function chosenIn(view: Things, { regions, section }: Pick<Selection, 'regions' | 'section'>): Chosen | null {
  const span = findSection(view, section);
  if (span) return { type: 'section', id: span.id };
  const places = findRegions(view.project, regions);
  return places.length > 0 ? allOf(places) : null;
}

/** What Undo took away is no longer selected. Its id may soon belong to something else. */
export function forgetGone(view: Things): void {
  const { regions, section } = getSelection();
  const there = new Set(findRegions(view.project, regions).map(({ region }) => region.id));
  if (there.size < regions.length) setSelection({ regions: regions.filter((id) => there.has(id)) });
  if (section !== null && !findSection(view, section)) setSelection({ section: null });
}

export const endOf = (region: Region): number => region.start + region.len;

/** The end of the last region. */
export const songEnd = (project: Project): number =>
  project.tracks.reduce((end, t) => t.regions.reduce((e, r) => Math.max(e, endOf(r)), end), 0);

export function deleteRegion(host: Host, region: Region): void {
  host.dispatch({ type: 'deleteRegion', region: region.id });
  setSelection({ region: null, notes: [], ...(getSelection().editor === region.id && { editor: null }) });
}

export function deleteRegions(host: Host, places: readonly Place[]): void {
  const [first] = places;
  if (!first) return;
  if (places.length === 1) return deleteRegion(host, first.region);
  deleteChosen(host, allOf(places));
}

export function deleteChosen(host: Host, what: Chosen): void {
  host.dispatch({ type: 'delete', what });
  forgetGone(host.view);
}

/** Selects the copies, as with one. */
export function duplicateRegions(host: Host, places: readonly Place[]): void {
  const [first] = places;
  if (!first) return;
  if (places.length === 1) return duplicateRegion(host, first);
  duplicateChosen(host, allOf(places));
}

export const duplicateChosen = (host: Host, what: Chosen): void => selectMade(host, { type: 'duplicate', what });

/** Does something that puts something new into the song, and selects that. A refusal leaves all as it was. */
function selectMade(host: Host, action: Action): void {
  const { revision } = host.view;
  host.dispatch(action);
  const { made } = host.view;
  if (!made || host.view.revision === revision) return;
  setSelection(made.type === 'section' ? { section: made.id, notes: [] } : { regions: made.ids, notes: [] });
}

// ---------------------------------------------------------------- copy and paste

export const copyChosen = (host: Host, what: Chosen): void => host.dispatch({ type: 'copy', what });

export function cutChosen(host: Host, what: Chosen): void {
  host.dispatch({ type: 'cut', what });
  forgetGone(host.view);
}

/** The bar that a place in the song is in, counted from 1. A hair before a bar line is on it, as the core rounds. */
export const barAt = (tick: number, sig: TimeSig): number => barBeat(Math.round(tick), sig).bar;
export const startOfBar = (bar: number, sig: TimeSig): number => (bar - 1) * barTicks(sig);

export const pasteAt = (host: Host, bar: number): void =>
  selectMade(host, { type: 'paste', at: startOfBar(bar, host.view.project.timeSig) });

/** What was copied. */
export const clipName = ({ name, section, regions }: ClipInfo): string =>
  section ? name || 'Section' : regions === 1 ? name || '1 block' : `${regions} blocks`;

/** What pasting does to the rest of the song. */
export const clipLands = ({ section, regions }: ClipInfo): string =>
  section ? 'moves the rest later' : regions === 1 ? 'replaces what is there' : 'replace what is there';

/** Several become alike: all muted, or all heard if they were all muted. */
export function muteRegions(host: Host, places: readonly Place[]): void {
  const [first] = places;
  if (!first) return;
  const muted = !places.every(({ region }) => region.muted);
  if (places.length === 1) host.dispatch({ type: 'muteRegion', region: first.region.id, muted });
  else host.dispatch({ type: 'muteRegions', regions: idsOf(places), muted });
}

/** Selects the copy, so that doing it again goes on from there. */
export function duplicateRegion(host: Host, { track, region }: Place): void {
  const before = new Set(track.regions.map((r) => r.id));
  selectMade(host, { type: 'duplicateRegion', region: region.id });
  if (host.view.made) return;
  // In somebody else's song nobody says what was made.
  const after = host.view.project.tracks.find((t) => t.id === track.id);
  const copy = after?.regions.find((r) => r.start === endOf(region) && !before.has(r.id));
  if (copy) setSelection({ region: copy.id, notes: [] });
}

/** While playing nobody hits the exact moment, so the cut goes to the nearest beat. */
export function splitAt(playhead: number, rolling: boolean, view: SessionView): number {
  return Math.round(rolling ? snap(playhead, beatTicks(view.project.timeSig)) : playhead);
}

export const holds = (region: Region, tick: number): boolean => tick > region.start && tick < endOf(region);

/** `lead` goes to a place, and whatever else is selected keeps its distance from it. */
export function moveTo(places: readonly Place[], lead: Region, toTrack: number, start: number): Action {
  if (places.length === 1) return { type: 'moveRegion', region: lead.id, toTrack, start };
  return { type: 'moveRegions', regions: idsOf(places), lead: lead.id, toTrack, start };
}

/** Where a region would come down: on which track, counted from the top, and when. */
export interface Landing {
  row: number;
  start: number;
  len: number;
}

/** The track that takes a drummer's pattern: the one that is played, if it is a drum track, or the first that is. −1 is a new one. */
export function drummerRow({ project: { tracks }, armed }: SessionView): number {
  const isDrums = ({ patch }: Track) => patch.category === 'drums';
  const played = tracks.findIndex((track) => track.id === armed && isDrums(track));
  return played >= 0 ? played : tracks.findIndex(isDrums);
}

/** An early first beat may come so long before its bar line, and what makes way for it is not lost. */
const EARLY = PPQ / 8;

/** What the core would take away for these, said before it happens, or nothing. */
export function whatGoes(tracks: readonly Track[], landings: readonly Landing[], moving: ReadonlySet<number>): string {
  const hit = tracks.flatMap(({ regions }, row) => {
    const here = landings.filter((one) => one.row === row);
    return (here.length === 0 ? [] : regions).flatMap((region) => {
      const shared = ({ start, len }: Landing) => Math.max(0, Math.min(endOf(region), start + len) - Math.max(region.start, start));
      const covered = moving.has(region.id) ? 0 : here.reduce((sum, one) => sum + shared(one), 0);
      return covered > EARLY ? [{ name: region.name, isPart: covered < region.len - EARLY }] : [];
    });
  });
  const [first, ...others] = hit;
  if (!first) return '';
  const isPart = hit.some((one) => one.isPart);
  return others.length === 0 ? `replaces ${isPart ? 'part of ' : ''}${first.name}` : `replaces ${isPart ? 'parts of ' : ''}${hit.length} blocks`;
}

/** Move by one grid step, landing on a line. `grid` is what dragging would snap to. */
export const nudgeRegion = (host: Host, place: Place, steps: number, grid: number): void => nudgeRegions(host, [place], steps, grid);

/** The first of them lands on the line. */
export function nudgeRegions(host: Host, places: readonly Place[], steps: number, grid: number): void {
  if (places.length === 0) return;
  const { track, region } = places.reduce((first, one) => (one.region.start < first.region.start ? one : first));
  const start = lineBeside(region.start, grid, steps);
  if (start !== region.start) host.dispatch(moveTo(places, region, track.id, start));
}

/** From several tracks they stay where they are: drums are not for the bass. */
export function moveToNeighbour(host: Host, places: readonly Place[], by: number): void {
  const [first] = places;
  if (!first || !onOneTrack(places)) return;
  const { tracks } = host.view.project;
  const to = tracks[tracks.findIndex((t) => t.id === first.track.id) + by];
  if (to) host.dispatch(moveTo(places, first.region, to.id, first.region.start));
}

// ---------------------------------------------------------------- selecting with the keyboard

const distance = ({ start, len }: Region, tick: number): number => Math.max(start - tick, tick - (start + len), 0);
const nearest = (regions: readonly Region[], tick: number): Region | null =>
  regions.reduce<Region | null>((best, one) => (best && distance(best, tick) <= distance(one, tick) ? best : one), null);

/**
 * What Left and Right take hold of on a track when nothing is selected: the region nearest to the playhead, or the
 * one beside `last`, which was let go of just before. So every region can be reached.
 */
export function reachRegion(track: Track | undefined, playhead: number, last: number | null, way: -1 | 1): Region | null {
  if (!track) return null;
  const at = track.regions.findIndex(({ id }) => id === last);
  return at < 0 ? nearest(track.regions, playhead) : (track.regions[at + way] ?? track.regions[at]!);
}

export type Way = 'left' | 'right' | 'up' | 'down';

/** The next region that way which is not selected yet: on the same track, or on the next one that has any. */
export function regionBeside(project: Project, selected: readonly number[], way: Way): Region | null {
  const from = findRegion(project, selected.at(-1) ?? null);
  if (!from) return null;
  const chosen = new Set(selected);
  const { start } = from.region;
  const free = (track: Track) => track.regions.filter(({ id }) => !chosen.has(id));
  if (way === 'left') return nearest(free(from.track).filter((r) => r.start < start), start);
  if (way === 'right') return nearest(free(from.track).filter((r) => r.start > start), start);
  const at = project.tracks.findIndex(({ id }) => id === from.track.id);
  const others = way === 'up' ? project.tracks.slice(0, at).reverse() : project.tracks.slice(at + 1);
  const found = others.find((track) => free(track).length > 0);
  return found ? nearest(free(found), start) : null;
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
