import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import lockFile from '../../../crates/rh-dsp/presets/lock.json';
import samples from '../../../crates/rh-dsp/presets/instruments.json';
import { AMPS, CABS, COMPS, DIRTS, ECHOES, MICS, MOTIONS, SPACES } from '../src/ui/board/kinds';
import {
  AMPS_HISTORY, CABS_HISTORY, ENCYCLOPEDIA, FX_HISTORY, INSTRUMENTS, MICS_HISTORY,
  ampHistoryOf, boardName, cabHistoryOf, fxHistoryOf, instrumentHistoryOf, kindName, micHistoryOf, searchCatalog,
  type CatalogHit,
} from '../src/ui/showroom/catalog';
import { GUITARS } from '../src/ui/showroom/guitars';

// Pin the playback IDs independently of the catalog so a renamed sound cannot silently disappear.
const families = {
  guitar: GUITARS.map(({ id }) => id),
  bass: ['splitCoilBass', 'offsetDualBass', 'uprightDoubleBass', 'activeFiveBass'],
  drums: ['mapleStudioKit', 'brushedJazzKit', 'tightFunkKit', 'analogDrumMachine'],
  keyboard: ['concertGrand', 'feltSoftGrand', 'tineStageEp', 'reedEp', 'tonewheelOrgan', 'analogPolySynth', 'midnightVibes'],
  strings: ['parlourViolin', 'duskViola', 'hearthCello'],
  trumpet: ['harmonMutedTrumpet', 'classicBrassTrumpet'],
  saxophone: ['vintageTenorSax', 'brightAltoSax'],
  flute: ['morningFlute'],
};

// Preserve the DSP head-to-speaker defaults even when two rigs use the same cabinet.
const cabinets = {
  none: 'direct', suitcase: 'suitcase4x12', tweed: 'combo1x12Tweed', clean: 'combo2x12Open',
  chime: 'combo2x12Alnico', stack: 'cab4x12Green', modern: 'cab4x12Scooped', bass: 'cab4x10Bass',
  tape: 'direct', radio: 'pocketRadio', smallStudio: 'combo1x8', plexi: 'cab4x12Green',
  boutique: 'cab2x12Closed', jazzSolid: 'combo2x12Open', california: 'combo1x12American',
  britishHigh: 'cab4x12Vintage', rectifier: 'cab4x12Vintage', stoner: 'cab4x12Green', acoustic: 'direct',
};

// Match each pedal to the slot in which the engine accepts it.
const effects = {
  dirt: ['overdrive', 'distortion', 'fuzz', 'boost', 'transparent', 'rodent', 'octaveFuzz'],
  comp: ['optical', 'fet', 'stomp'],
  echo: ['tape', 'analog', 'digital', 'reverse'],
  space: ['studio', 'spring', 'plate', 'hall', 'shimmer'],
  motion: ['tremolo', 'autoPan', 'chorus', 'rotary', 'phaser', 'flanger', 'wah', 'vibrato', 'microPitch'],
};

// Read only the IDs so coverage checks also catch duplicates.
const ids = (entries: readonly { id: string }[]) => entries.map(({ id }) => id);

// Validate the shared JSON contract at build time, including fields TypeScript widens on import.
describe('gear encyclopedia', () => {
  // Check models and playback references against the actual showroom and factory libraries.
  it('covers all 33 instruments across the eight families', () => {
    expect(ENCYCLOPEDIA.version).toBe(1);
    expect(INSTRUMENTS).toHaveLength(33);
    expect(families.guitar).toHaveLength(10);
    for (const [family, expected] of Object.entries(families)) {
      expect(ids(INSTRUMENTS.filter((entry) => entry.family === family))).toEqual(expected);
    }
    // Keep deliberate sample sharing explicit and catch a missing playback link even if the ID is optional.
    expect(INSTRUMENTS.filter((entry) => entry.family !== 'guitar').map((entry) => entry.instrumentId)).toEqual([
      'flatwound-bass', 'flatwound-bass', 'upright-bass', 'flatwound-bass',
      'studio-kit', 'brushed-kit', 'studio-kit', undefined,
      'grand-piano', 'soft-piano', 'stage-piano', 'reed-piano', undefined, undefined, 'vibraphone',
      'string-section', 'string-section', 'solo-cello',
      'muted-trumpet', 'muted-trumpet', 'tenor-sax', 'tenor-sax', 'flute',
    ]);
    // Only meshes supported by the renderer belong in a profile.
    const models = [...families.guitar, 'bass', 'uprightBass', 'violin', 'viola', 'cello', 'drumKit', 'drumMachine', 'grandPiano', 'stagePiano', 'organ', 'synth', 'vibraphone', 'trumpet', 'mutedTrumpet', 'saxophone', 'flute'];
    for (const entry of INSTRUMENTS) {
      expect(models).toContain(entry.model);
      expect(instrumentHistoryOf(entry.id)).toBe(entry);
      if (entry.presetId !== undefined) expect(ids(lockFile.derivations)).toContain(entry.presetId);
      if (entry.instrumentId !== undefined) expect(ids(samples)).toContain(entry.instrumentId);
    }
    for (const guitar of GUITARS) {
      expect(instrumentHistoryOf(guitar.id)).toMatchObject({
        model: guitar.id, color: guitar.finishes[0].body, specs: guitar.specs,
        stats: Object.fromEntries(Object.entries(guitar.stats).map(([key, value]) => [key.toLowerCase(), value])),
      });
    }
  });

  // Compare the full enum sets so a typo cannot pass by preserving only the section length.
  it('pairs all 19 amp voicings with the 16 cabinets and resolves six mic placements', () => {
    expect(AMPS_HISTORY).toHaveLength(19);
    expect(CABS_HISTORY).toHaveLength(16);
    expect(MICS_HISTORY).toHaveLength(6);
    expect(ids(AMPS_HISTORY)).toEqual(Object.keys(cabinets));
    expect(ids(CABS_HISTORY).sort()).toEqual([...new Set([...Object.values(cabinets), 'matched', 'cab1x15Warm', 'cab8x10Fridge'])].sort());
    expect(ids(MICS_HISTORY)).toEqual(['dynamic57', 'dynamicOffAxis', 'ribbon121', 'condenser87', 'blend57121', 'roomMic']);
    for (const [id, matchedCab] of Object.entries(cabinets)) {
      // Each head needs a playable default and all three switch descriptions.
      const amp = ampHistoryOf(id)!;
      expect(amp.matchedCab).toBe(matchedCab);
      expect(amp.powerClass).toMatch(/\S/);
      expect(amp.mods).toEqual({ stock: expect.stringMatching(/\S/), preampBoost: expect.stringMatching(/\S/), hotRod: expect.stringMatching(/\S/) });
    }
    for (const cab of CABS_HISTORY) expect(cabHistoryOf(cab.id)).toBe(cab);
    for (const mic of MICS_HISTORY) expect(micHistoryOf(mic.id)).toBe(mic);
  });

  // Prove an ID cannot select a pedal outside its engine group.
  it('resolves all 28 effects by group and ID', () => {
    expect(FX_HISTORY).toHaveLength(28);
    for (const [group, expected] of Object.entries(effects)) {
      expect(ids(FX_HISTORY.filter((entry) => entry.group === group))).toEqual(expected);
    }
    for (const fx of FX_HISTORY) expect(fxHistoryOf(fx.group, fx.id)).toBe(fx);
    expect(fxHistoryOf('motion', 'tape')).toBeUndefined();
    expect(instrumentHistoryOf('missing')).toBeUndefined();
  });

  // Validate all five groups offline so tests never depend on a publisher being online.
  it('provides sourced histories, comparable stats, usable tags and normalized colors', () => {
    for (const [entries, axes] of [
      [INSTRUMENTS, 'output sustain brightness attack warmth'],
      [AMPS_HISTORY, 'headroom gain punch sag warmth'],
      [CABS_HISTORY, 'lowEnd midPush sparkle dispersion weight'],
      [MICS_HISTORY, 'focus warmth air punch depth'],
      [FX_HISTORY, 'character warmth clarity dynamics versatility'],
    ] as const) {
      expect(new Set(ids(entries)).size).toBe(entries.length);
      for (const entry of entries) {
        for (const field of [entry.id, entry.name, entry.era, entry.maker, entry.priceLabel, entry.source.label]) {
          expect(field, entry.id).toMatch(/\S/);
        }
        expect(new URL(entry.source.url).protocol).toBe('https:');
        expect(entry.history, entry.id).toMatch(/^([^.]+\. ){1,2}[^.]+\.$/);
        expect(entry.tags.length).toBeGreaterThanOrEqual(3);
        expect(entry.tags.length).toBeLessThanOrEqual(6);
        for (const tag of entry.tags) expect(tag).toMatch(/^[a-z0-9-]+$/);
        expect([4, 5]).toContain(Object.keys(entry.specs).length);
        for (const [key, value] of Object.entries(entry.specs)) {
          expect(key).toMatch(/\S/);
          expect(value).toMatch(/\S/);
        }
        expect(Object.keys(entry.stats).sort()).toEqual(axes.split(' ').sort());
        expect(entry.color).toHaveLength(3);
        for (const [values, max] of [[entry.color, 1], [Object.values(entry.stats), 100]] as const) {
          for (const value of values) expect(Number.isFinite(value) && value >= 0 && value <= max, entry.id).toBe(true);
        }
      }
    }
  });

  // What is read on the cards, as in the rest of Roadie.
  it('is written in British English', () => {
    const american = /\b(?:(?:color|center|favor|flavor|harbor|behavior|fiber|gray|aluminum|analyz)\w*|(?!(?:re|over)?siz|priz|seiz)\w+iz(?:e[ds]?|ers?|ing|ations?)|toward)\b/gi;
    const texts = (it: unknown): string[] => (typeof it === 'string' ? [it] : it && typeof it === 'object' ? Object.values(it).flatMap(texts) : []);
    expect(texts(ENCYCLOPEDIA).flatMap((text) => text.match(american) ?? [])).toEqual([]);
  });

  // Cover the data outside the UI directory as well as its TypeScript consumer.
  it('keeps hex colors out of catalog files', () => {
    for (const file of ['../../../crates/rh-dsp/presets/encyclopedia.json', '../src/ui/showroom/catalog.ts']) {
      expect(readFileSync(new URL(file, import.meta.url), 'utf8')).not.toMatch(/#[0-9a-f]{6}/i);
    }
  });
});

// Exercise the public retrieval surface, including personal profiles that share no factory ID.
describe('smart search', () => {
  // An empty request browses the whole library, and overlapping IDs remain disambiguated by kind.
  it('combines exact filters without conflating amps and effects', () => {
    expect(searchCatalog({})).toHaveLength(102);
    expect(searchCatalog({ id: 'tape' }).map(({ kind }) => kind)).toEqual(['amp', 'fx']);
    expect(ids(searchCatalog({ kind: 'fx', id: 'tape' }))).toEqual(['tape']);
    expect(ids(searchCatalog({ family: 'bass' }))).toEqual(families.bass);
    expect(ids(searchCatalog({ kind: 'instrument', family: 'keyboard', tag: ' SOUL ' }))).toEqual(['tineStageEp', 'reedEp', 'tonewheelOrgan']);
    expect(searchCatalog({ kind: 'amp', family: 'guitar' })).toEqual([]);
    expect(searchCatalog({ tag: 'sou' })).toEqual([]);
  });

  // Words may span era, maker, history, labels, spec values, tags and the printed model name.
  it('requires every word and handles punctuation and case', () => {
    expect(searchCatalog({ query: 'DYNAMIC57' })[0]?.id).toBe('dynamic57');
    expect(ids(searchCatalog({ query: '1962 california selector pickups alder FUNK' }))).toEqual(['doubleCut']);
    expect(ids(searchCatalog({ kind: 'cab', query: '4x12   GREENBACK' }))).toEqual(['cab4x12Green']);
    expect(searchCatalog({ query: '1962 california selector impossible' })).toEqual([]);
    expect(ids(searchCatalog({ query: '  ', kind: 'mic' }))).toEqual(ids(MICS_HISTORY));
  });

  // Put low-priority matches first in the input to prove that order comes from relevance.
  it('ranks exact ID, name prefix, name, tag and text in order and keeps ties stable', () => {
    // A custom profile may omit public-history metadata and still be discoverable.
    const profile = { kind: 'profile', family: 'guitar', tags: [], name: 'Private take' } as const;
    const profiles: CatalogHit[] = [
      { ...profile, id: 'notes', history: 'Recorded at Skylark.' },
      { ...profile, id: 'tag', tags: ['skylark'] },
      { ...profile, id: 'suffix', name: 'My Skylark' },
      { ...profile, id: 'first', name: 'Skylark Z' },
      { ...profile, id: 'second', name: 'Skylark A' },
      { ...profile, id: 'skylark' },
    ];
    expect(ids(searchCatalog({ query: 'skylark', family: 'guitar' }, profiles))).toEqual(['skylark', 'first', 'second', 'suffix', 'tag', 'notes']);
    expect(ids(searchCatalog({ kind: 'profile', tag: 'skylark' }, profiles))).toEqual(['tag']);
    expect(searchCatalog({ query: 'skylark' })).toEqual([]);
  });

  // Whoever types what a thing is wants that thing, not an amplifier whose history mentions it.
  it('puts the kind that was asked for before everything that only mentions it', () => {
    const first = (query: string) => searchCatalog({ query })[0]!;
    const kinds = (query: string) => searchCatalog({ query }).map(kindName);
    expect(kinds('reverb').slice(0, 5)).toEqual(['Reverb', 'Reverb', 'Reverb', 'Reverb', 'Reverb']);
    expect(kinds('delay').slice(0, 4)).toEqual(['Echo', 'Echo', 'Echo', 'Echo']);
    expect(kinds('valve amp').slice(0, 3)).toEqual(['Amp', 'Amp', 'Amp']);
    expect(first('bass amp')).toMatchObject({ kind: 'amp', id: 'bass' });
    expect(first('ribbon microphone')).toMatchObject({ kind: 'mic', id: 'ribbon121' });
    expect(kinds('drums').slice(0, 4)).toEqual(['Drums', 'Drums', 'Drums', 'Drums']);
    expect(kinds('microphone').slice(0, 6)).toEqual(Array(6).fill('Microphone'));
    // A name still comes before a kind, but a lamp is no amp.
    expect(first('fuzz')).toMatchObject({ name: 'Velour Fuzz' });
    expect(kinds('amp').slice(0, 19)).toEqual(Array(19).fill('Amp'));
    // The bass on the wall of guitars is still a bass.
    expect(kindName(searchCatalog({ id: 'studioBass' })[0]!)).toBe('Bass');
  });

  // Most gear has a name of its own here. Whoever comes from the pedalboard, or goes there, looks for the other one.
  it('knows each piece of gear by the name that the pedalboard has for it as well', () => {
    const menus = { cab: CABS, mic: MICS, dirt: DIRTS, comp: COMPS, echo: ECHOES, space: SPACES, motion: MOTIONS };
    for (const [place, kinds] of Object.entries(menus)) {
      const shelf = searchCatalog({ kind: place === 'cab' || place === 'mic' ? place : 'fx' }).filter((hit) => hit.kind !== 'fx' || hit.group === place);
      const there = kinds.filter(({ value }) => value !== 'none');
      expect(shelf.map((hit) => [hit.id, boardName(hit)]), place).toEqual(there.map(({ value, name }) => [value, name]));
      for (const { value, name } of there) {
        const found = searchCatalog({ query: name }).find((hit) => hit.kind === place || (hit.kind === 'fx' && hit.group === place));
        expect(found?.id, name).toBe(value);
      }
    }
    // The heads have one name in both places, and an instrument has no place on the pedalboard.
    for (const { value, name } of AMPS) expect([ampHistoryOf(value)!.name, boardName({ ...ampHistoryOf(value)!, kind: 'amp' })]).toEqual([name, undefined]);
    expect(boardName({ ...instrumentHistoryOf('doubleCut')!, kind: 'instrument' })).toBeUndefined();
  });

  it('has a plain word for every kind of thing', () => {
    const words = new Set(searchCatalog({}).map(kindName));
    expect([...words]).toEqual([
      'Guitar', 'Bass', 'Drums', 'Keys', 'Strings', 'Trumpet', 'Sax', 'Flute', 'Amp', 'Cabinet', 'Microphone',
      'Drive pedal', 'Compressor', 'Echo', 'Reverb', 'Motion effect',
    ]);
  });
});
