import catalog from '../../../../../crates/rh-dsp/presets/encyclopedia.json';
import type { Patch } from '../../core/model';
import { CABS, COMPS, DIRTS, ECHOES, MICS, MOTIONS, SPACES, type Kind } from '../board/kinds';
import { plain } from '../play/findSongs';
import type { Archetype, RGB } from './guitars';
import { inBothUnits } from './lengths';
import type { OrchestraModel } from './orchestra';

// Keep the mesh and playback references separate because several instruments share one sample set.
export type InstrumentFamily = 'guitar' | 'bass' | 'drums' | 'keyboard' | 'strings' | 'trumpet' | 'saxophone' | 'flute';
export type FxGroup = 'dirt' | 'comp' | 'echo' | 'space' | 'motion';
export type SourceRef = { label: string; url: string };

// Give each section its own comparison axes while sharing the fields displayed on every card.
interface Entry<Stat extends string> {
  id: string;
  name: string;
  era: string;
  maker: string;
  priceLabel: string;
  color: RGB;
  tags: readonly string[];
  stats: Record<Stat, number>;
  specs: Record<string, string>;
  history: string;
  source: SourceRef;
}

export interface InstrumentEntry extends Entry<'output' | 'sustain' | 'brightness' | 'attack' | 'warmth'> {
  family: InstrumentFamily;
  model:
    | Archetype | OrchestraModel
    | 'bass' | 'drumKit' | 'drumMachine' | 'grandPiano' | 'stagePiano' | 'organ' | 'synth' | 'trumpet' | 'mutedTrumpet' | 'saxophone';
  presetId?: string;
  instrumentId?: string;
}

export interface AmpEntry extends Entry<'headroom' | 'gain' | 'punch' | 'sag' | 'warmth'> {
  matchedCab: string;
  powerClass: string;
  mods: Record<'stock' | 'preampBoost' | 'hotRod', string>;
}

export type CabEntry = Entry<'lowEnd' | 'midPush' | 'sparkle' | 'dispersion' | 'weight'>;
export type MicEntry = Entry<'focus' | 'warmth' | 'air' | 'punch' | 'depth'>;
export interface FxEntry extends Entry<'character' | 'warmth' | 'clarity' | 'dynamics' | 'versatility'> {
  group: FxGroup;
}

// Narrow the static JSON once, with tuple lengths, enum values and references checked in showroom-catalog.test.ts.
export const ENCYCLOPEDIA = catalog as unknown as {
  version: 1;
  instruments: readonly InstrumentEntry[];
  amps: readonly AmpEntry[];
  cabs: readonly CabEntry[];
  mics: readonly MicEntry[];
  fx: readonly FxEntry[];
};

// Share the original arrays so detail views and search always read the same records.
export const {
  amps: AMPS_HISTORY,
  cabs: CABS_HISTORY,
  mics: MICS_HISTORY,
  fx: FX_HISTORY,
} = ENCYCLOPEDIA;

// Lengths can only be compared in one unit, except for drums, which go by their inches everywhere.
export const INSTRUMENTS: readonly InstrumentEntry[] = ENCYCLOPEDIA.instruments.map((entry) => {
  if (entry.family === 'drums') return entry;
  return { ...entry, specs: Object.fromEntries(Object.entries(entry.specs).map(([name, value]) => [name, inBothUnits(value)])) };
});

// Resolve an instrument by its individual ID because family and model can both repeat.
export const instrumentHistoryOf = (id: string) => INSTRUMENTS.find((entry) => entry.id === id);
// Scope amp IDs to the amp list because tape is also an echo.
export const ampHistoryOf = (id: string) => AMPS_HISTORY.find((entry) => entry.id === id);
// Keep matched and direct selectable alongside physical cabinets.
export const cabHistoryOf = (id: string) => CABS_HISTORY.find((entry) => entry.id === id);
// Resolve the mic placement as well as the model for separate off-axis and room views.
export const micHistoryOf = (id: string) => MICS_HISTORY.find((entry) => entry.id === id);
// Check the effect group so a pedal cannot be selected in the wrong slot.
export const fxHistoryOf = (group: FxGroup, id: string) => FX_HISTORY.find((entry) => entry.group === group && entry.id === id);

// Personal profiles can be searched before the player adds historical notes or measurements.
export type CatalogHit =
  | (InstrumentEntry & { kind: 'instrument' })
  | (AmpEntry & { kind: 'amp' })
  | (CabEntry & { kind: 'cab' })
  | (MicEntry & { kind: 'mic' })
  | (FxEntry & { kind: 'fx' })
  | (Pick<InstrumentEntry, 'id' | 'name' | 'tags'> & Partial<InstrumentEntry> & { kind: 'profile'; patch?: Patch });
export type CatalogKind = CatalogHit['kind'];
export interface SearchQuery {
  kind?: CatalogKind;
  family?: InstrumentFamily;
  tag?: string;
  id?: string;
  query?: string;
}

/** What a thing is, in the word a player has for it, and other words they may type for the same. */
const FAMILY_WORDS: Record<InstrumentFamily, readonly [name: string, others: string]> = {
  guitar: ['Guitar', 'guitars'],
  bass: ['Bass', 'basses'],
  drums: ['Drums', 'drum kit percussion'],
  keyboard: ['Keys', 'keyboard'],
  strings: ['Strings', 'string'],
  trumpet: ['Trumpet', 'trumpets brass'],
  saxophone: ['Sax', 'saxophone'],
  flute: ['Flute', 'flutes'],
};
const FX_WORDS: Record<FxGroup, readonly [name: string, others: string]> = {
  dirt: ['Drive pedal', 'dirt distortion effect fx'],
  comp: ['Compressor', 'leveler limiter pedal effect fx'],
  echo: ['Echo', 'delay pedal effect fx'],
  space: ['Reverb', 'space room pedal effect fx'],
  motion: ['Motion effect', 'modulation pedal fx'],
};
function kindWords(hit: CatalogHit): readonly [name: string, others: string] {
  // The bass on the wall of guitars is still a bass.
  if (hit.kind === 'instrument') return FAMILY_WORDS[hit.id === 'studioBass' ? 'bass' : hit.family];
  if (hit.kind === 'fx') return FX_WORDS[hit.group];
  if (hit.kind === 'amp') return ['Amp', 'amplifier'];
  if (hit.kind === 'cab') return ['Cabinet', 'cab speaker'];
  if (hit.kind === 'mic') return ['Microphone', 'mic'];
  return ['My profile', 'measured'];
}
export const kindName = (hit: CatalogHit): string => kindWords(hit)[0];

const MENUS: Record<'cab' | 'mic' | FxGroup, readonly Kind<string>[]> = { cab: CABS, mic: MICS, dirt: DIRTS, comp: COMPS, echo: ECHOES, space: SPACES, motion: MOTIONS };
/** What the pedalboard calls it, where that is another name. Whoever goes from here to there looks for one of the two. */
export function boardName(hit: CatalogHit): string | undefined {
  if (hit.kind !== 'cab' && hit.kind !== 'mic' && hit.kind !== 'fx') return undefined;
  const name = MENUS[hit.kind === 'fx' ? hit.group : hit.kind].find(({ value }) => value === hit.id)?.name;
  return name === hit.name ? undefined : name;
}

// Accept the keyboard spelling of a cabinet size as well as the printed multiplication sign.
const normalize = (text: string) => plain(text.replaceAll('×', 'x'));

/** Whether one of the words begins like this, so that "amp" is an amplifier and not a lamp. */
const begins = (text: string, word: string): boolean => ` ${text}`.includes(` ${word}`);

// Keep name and tag matches distinct from historical mentions for ranking.
function indexHit(hit: CatalogHit) {
  // Include spec labels so a search can name a feature and its value in either order.
  const specs = Object.entries(hit.specs ?? {}).flat().join(' ');
  const names = [hit.name, boardName(hit) ?? ''].map(normalize);
  return {
    hit,
    names,
    name: names.join(' '),
    is: normalize(kindWords(hit).join(' ')),
    tags: normalize(hit.tags.join(' ')),
    text: normalize([hit.era, hit.maker, hit.history, specs].join(' ')),
  };
}

// Index the fixed catalog once in browsing order so tied results stay stable between keystrokes.
const builtIn = [
  ...INSTRUMENTS.map((entry) => indexHit({ ...entry, kind: 'instrument' })),
  ...AMPS_HISTORY.map((entry) => indexHit({ ...entry, kind: 'amp' })),
  ...CABS_HISTORY.map((entry) => indexHit({ ...entry, kind: 'cab' })),
  ...MICS_HISTORY.map((entry) => indexHit({ ...entry, kind: 'mic' })),
  ...FX_HISTORY.map((entry) => indexHit({ ...entry, kind: 'fx' })),
];

// Apply exact filters first, then require every word and rank by the weakest match as in song search.
export function searchCatalog(query: SearchQuery, customProfiles: ReadonlyArray<CatalogHit> = []): CatalogHit[] {
  // Normalize the request once and keep user profiles local to this search.
  const typed = query.query?.trim().toLowerCase() ?? '';
  const phrase = normalize(typed);
  const words = phrase.split(' ');
  const tag = query.tag?.trim().toLowerCase();
  const results: { hit: CatalogHit; rank: number; sum: number }[] = [];
  for (const { hit, names, name, is, tags, text } of builtIn.concat(customProfiles.map(indexHit))) {
    if (query.kind && hit.kind !== query.kind) continue;
    if (query.family && (!('family' in hit) || hit.family !== query.family)) continue;
    if (query.id && hit.id !== query.id) continue;
    if (tag && !hit.tags.some((value) => value.toLowerCase() === tag)) continue;

    // Prefer a complete ID or a leading phrase to a match scattered across multiple fields.
    let rank = hit.id.toLowerCase() === typed ? 5 : names.some((one) => one.startsWith(phrase)) ? 4 : 3;
    let sum = 0;
    if (rank === 3) {
      for (const word of words) {
        const found = begins(name, word) ? 3 : begins(is, word) ? 2.5 : name.includes(word) ? 2.2 : tags.includes(word) ? 2 : text.includes(word) ? 1 : 0;
        rank = Math.min(rank, found);
        sum += found;
      }
    }
    if (rank) results.push({ hit, rank, sum });
  }
  // Among equals the other words decide: of all that mention valves, "valve amp" means the amps.
  return results.sort((a, b) => b.rank - a.rank || b.sum - a.sum).map(({ hit }) => hit);
}
