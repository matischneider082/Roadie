import catalog from '../../../../../crates/rh-dsp/presets/encyclopedia.json';
import { plain } from '../play/findSongs';
import type { Archetype, RGB } from './guitars';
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
  instruments: INSTRUMENTS,
  amps: AMPS_HISTORY,
  cabs: CABS_HISTORY,
  mics: MICS_HISTORY,
  fx: FX_HISTORY,
} = ENCYCLOPEDIA;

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
  | (Pick<InstrumentEntry, 'id' | 'name' | 'tags'> & Partial<InstrumentEntry> & { kind: 'profile' });
export type CatalogKind = CatalogHit['kind'];
export interface SearchQuery {
  kind?: CatalogKind;
  family?: InstrumentFamily;
  tag?: string;
  id?: string;
  query?: string;
}

// Accept the keyboard spelling of a cabinet size as well as the printed multiplication sign.
const normalize = (text: string) => plain(text.replaceAll('×', 'x'));

// Keep name and tag matches distinct from historical mentions for ranking.
function indexHit(hit: CatalogHit) {
  // Include spec labels so a search can name a feature and its value in either order.
  const specs = Object.entries(hit.specs ?? {}).flat().join(' ');
  return {
    hit,
    name: normalize(hit.name),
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
  const results: { hit: CatalogHit; rank: number }[] = [];
  for (const { hit, name, tags, text } of builtIn.concat(customProfiles.map(indexHit))) {
    if (query.kind && hit.kind !== query.kind) continue;
    if (query.family && (!('family' in hit) || hit.family !== query.family)) continue;
    if (query.id && hit.id !== query.id) continue;
    if (tag && !hit.tags.some((value) => value.toLowerCase() === tag)) continue;

    // Prefer a complete ID or a leading phrase to a match scattered across multiple fields.
    let rank = hit.id.toLowerCase() === typed ? 5 : name.startsWith(phrase) ? 4 : 3;
    if (rank === 3) {
      for (const word of words) {
        rank = Math.min(rank, name.includes(word) ? 3 : tags.includes(word) ? 2 : text.includes(word) ? 1 : 0);
      }
    }
    if (rank) results.push({ hit, rank });
  }
  return results.sort((a, b) => b.rank - a.rank).map(({ hit }) => hit);
}
