/** Which sounds lie on which shelf of the Play view. Draws nothing. */
import type { Catalog, Category, GrooveInfo, Patch } from '../../core/model';
import type { InstrumentState } from '../../core/studio';
import type { StationRole } from '../../core/types/StationRole';
import { createStore } from '../store';

/** The factory's kinds of sound, the player's own, and GTA VI's stations. */
export type Shelf = Category | 'mine' | 'along';

/** The kinds in the order of their shelves. */
export const KINDS: readonly Category[] = ['keys', 'organ', 'guitar', 'bass', 'pads', 'leads', 'drums'];

export const SHELF_NAMES: Readonly<Record<Shelf, string>> = {
  mine: 'My sounds',
  keys: 'Keys',
  organ: 'Organ',
  guitar: 'Guitar',
  bass: 'Bass',
  pads: 'Pads',
  leads: 'Leads',
  drums: 'Drums',
  along: 'Roadie Radio',
};

/** Everything there is to choose from. */
export interface Stock {
  catalog: Pick<Catalog, 'patches' | 'grooves' | 'stations'>;
  mySounds: readonly Patch[];
}

/** Where a sound belongs. One that was never kept lies nowhere, so it opens the shelf of its kind. */
export function shelfOf(sound: Patch, { mySounds }: Stock): Shelf {
  return mySounds.some(({ id }) => id === sound.id) ? 'mine' : sound.category;
}

/**
 * The shelf to show once another sound plays. The arrows, a pedal or another track may have brought it.
 * The open shelf stays open if the sound is on it, so that trying out a station, or what was played `lately`,
 * does not lead away from it.
 */
export function shelfAfter(open: Shelf, sound: Patch, stock: Stock, lately: readonly string[] = []): Shelf {
  const isAlong = open === 'along' && stationRows(stock.catalog).some((row) => row.sounds.some(({ patch }) => patch.id === sound.id));
  const isMine = open === 'mine' && lately.includes(sound.id);
  return isAlong || isMine ? open : shelfOf(sound, stock);
}

/** Ids of the sounds on the open shelf, in the order shown. */
export interface Shown {
  shelf: Shelf;
  sounds: readonly string[];
}

/** What the arrows beside the name go round while My sounds or a station is open. Null for the kinds, whose order is known. */
export const shownSounds = createStore<Shown | null>(null);

/**
 * Where the arrows beside the name lead: along the list that is open, and from the end of a kind to the next kind. What
 * the player kept and a station are gone round, and so are the drums, whose patterns would end up on a piano.
 */
export function soundAfter(sound: Pick<Patch, 'id' | 'category'>, step: 1 | -1, open: Shown | null, { catalog }: Stock): string {
  const kinds = sound.category === 'drums' ? ['drums'] : KINDS.filter((kind) => kind !== 'drums');
  const ofKind = (kind: string) => catalog.patches.filter(({ category }) => category === kind).map(({ id }) => id);
  const isRound = (open?.shelf === 'mine' || open?.shelf === 'along') && open.sounds.includes(sound.id);
  const row = isRound ? open.sounds : kinds.flatMap(ofKind);
  const at = row.indexOf(sound.id);
  if (at < 0) return ofKind(sound.category).at(step > 0 ? 0 : -1) ?? row[0]!;
  return row[(at + step + row.length) % row.length]!;
}

export interface StationRow {
  id: string;
  name: string;
  music: string;
  sounds: { patch: Patch; role: string; hint: string }[];
  groove: GrooveInfo | null;
}

const ROLES = { chords: 'Chords', lead: 'Lead', bass: 'Bass' } as const;
export const roleName = (role: StationRole): string => ROLES[role];

/** The stations as rows to show. What this version does not have is left out. */
export function stationRows({ patches, grooves, stations }: Stock['catalog']): StationRow[] {
  return stations
    .map(({ id, name, music, sounds, groove }) => ({
      id,
      name,
      music,
      sounds: sounds.flatMap(({ preset, role, hint }) => {
        const patch = patches.find((one) => one.id === preset);
        return patch ? [{ patch, role: roleName(role), hint }] : [];
      }),
      groove: grooves.find((one) => one.id === groove) ?? null,
    }))
    .filter((row) => row.sounds.length > 0);
}

/** What to do with a sound, as the station it was picked from says it, or null. */
export function partOf(stations: readonly StationRow[], station: string, sound: string): string | null {
  const parts = (row: StationRow) => row.sounds.filter(({ patch }) => patch.id === sound);
  const chosen = stations.filter(({ id }) => id === station).flatMap(parts)[0] ?? stations.flatMap(parts)[0];
  return chosen ? `${chosen.role}: ${chosen.hint}` : null;
}

/** What a sound says about itself. One of the player's own still has the words of the sound it was made from, which fit only that. */
export function aboutSound(sound: Patch, { catalog, mySounds }: Stock): string {
  const isOwn = mySounds.some(({ id }) => id === sound.id);
  const origin = isOwn ? catalog.patches.find(({ blurb }) => blurb === sound.blurb) : undefined;
  return origin ? `Made from ${origin.name}.` : sound.blurb;
}

/** A difference no one could have made by hand. The core also keeps fewer digits than JavaScript. */
const SAME = 0.004;

function isAlike(a: unknown, b: unknown): boolean {
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) <= SAME * Math.max(1, Math.abs(b));
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b) return a === b;
  const [one, other] = [a as Record<string, unknown>, b as Record<string, unknown>];
  return Object.keys(one).length === Object.keys(other).length && Object.keys(one).every((key) => isAlike(one[key], other[key]));
}

const heard = ({ layers, dirt, shape, motion, bypass, macros, play, gainDb }: Patch) => ({
  layers, dirt, shape, motion, bypass, macros, play, gainDb,
});

/** Whether somebody has turned a knob, pressed a footswitch or exchanged something. The name does not count. */
export const isChanged = (now: Patch, usual: Patch): boolean => !isAlike(heard(now), heard(usual));

/** The sound as its maker left it, or null if no one knows it. */
export function usualSound(sound: Pick<Patch, 'id'>, known: readonly (readonly Patch[])[]): Patch | null {
  for (const sounds of known) {
    const original = sounds.findLast(({ id }) => id === sound.id);
    if (original) return original;
  }
  return null;
}

/** Ids of the recorded instruments in a sound. */
export const recordingsIn = ({ layers }: Patch): string[] =>
  layers.flatMap(({ voice }) => (voice.type === 'sampled' ? [voice.instrument] : []));

/**
 * How much of its recordings a sound has, 0 to 1, or null when it waits for none. `isNext` counts
 * recordings that have not been started on too.
 */
export function loadingShare(sound: Patch, states: ReadonlyMap<string, InstrumentState>, isNext = false): number | null {
  const all = recordingsIn(sound).map((id) => states.get(id));
  if (!all.some((one) => one?.state === 'loading' || (isNext && !one))) return null;
  const shares = all.map((one) => (one === undefined ? 0 : one.state === 'loading' ? one.share : 1));
  return shares.reduce((sum, share) => sum + share, 0) / shares.length;
}

/** A recording that is not here: Roadie has none of it, the browser no room for it, or it broke off on the way. */
export interface Absent {
  id: string;
  why: 'none' | 'noRoom' | 'brokeOff';
}

/**
 * The recording that a sound has to do without, and first of all one that can be asked for again. Null while it is on its
 * way, and as long as nobody has asked for it.
 */
export function absentIn(sound: Patch, states: ReadonlyMap<string, InstrumentState>): Absent | null {
  const absent = recordingsIn(sound).flatMap((id): Absent[] => {
    const one = states.get(id);
    if (one?.state === 'missing') return [{ id, why: 'none' }];
    return one?.state === 'failed' ? [{ id, why: 'isFinal' in one ? 'noRoom' : 'brokeOff' }] : [];
  });
  return absent.find(({ why }) => why === 'brokeOff') ?? absent[0] ?? null;
}
