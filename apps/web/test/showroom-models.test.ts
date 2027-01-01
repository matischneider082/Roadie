import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { hashConfig } from '../src/core/measureProfile';
import type { AmpKind } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { INSTRUMENTS, searchCatalog, type CatalogHit } from '../src/ui/showroom/catalog';
import { GUITARS } from '../src/ui/showroom/guitars';
import { inBothUnits } from '../src/ui/showroom/lengths';
import { keyOf, modelOf, recordOf } from '../src/ui/showroom/models';
import { soundWith } from '../src/ui/showroom/putOn';
import { coreModule } from './support/core';

const { patches: sounds } = new SessionCore(coreModule).catalog();
const now = sounds.find(({ id }) => id === 'velvet-room')!;

const amp = (id: string) => searchCatalog({ kind: 'amp', id })[0]!;
const cab = (id: string) => searchCatalog({ kind: 'cab', id })[0]!;
const card = (id: string) => searchCatalog({ kind: 'instrument', id })[0]!;

describe('What stands on the stage', () => {
  it('shows an amp with the speakers that are built into it, and a head without', () => {
    for (const id of ['tweed', 'california', 'smallStudio', 'radio']) expect(modelOf(amp(id)).model, id).toBe('cabCombo');
    for (const id of ['clean', 'chime', 'jazzSolid']) expect(modelOf(amp(id)).model, id).toBe('cab2x12');
    expect(modelOf(amp('suitcase')).model).toBe('cabStack');
    for (const id of ['stack', 'plexi', 'modern', 'boutique', 'bass']) expect(modelOf(amp(id)).model, id).toBe('ampHead');
    expect(modelOf(amp('none')).model).toBe('signalDirect');
    expect(modelOf(amp('tape')).model).toBe('tapeMachine');
  });

  it('gives every cabinet as many speakers as its name says', () => {
    const models: Record<string, string> = { 1: 'cabCombo', 2: 'cab2x12', 4: 'cabStack', 8: 'cab8x10' };
    const counted = searchCatalog({ kind: 'cab' }).flatMap((hit) => {
      const speakers = /(\d)×\d+$/.exec(hit.name)?.[1];
      return speakers ? [[hit.name, modelOf(hit).model, models[speakers]]] : [];
    });
    expect(counted.length).toBeGreaterThan(10);
    for (const [name, model, wanted] of counted) expect(model, name).toBe(wanted);
  });

  it('shows every microphone as what it is', () => {
    const shown = Object.fromEntries(searchCatalog({ kind: 'mic' }).map((hit) => [hit.id, modelOf(hit).model]));
    expect(shown).toEqual({
      dynamic57: 'dynamicMic',
      dynamicOffAxis: 'dynamicMic',
      ribbon121: 'ribbonMic',
      condenser87: 'studioMic',
      blend57121: 'micPair',
      roomMic: 'roomMic',
    });
  });

  it('shows House Pairing as the cabinet that goes with the amp of the track', () => {
    const pairedWith = (kind: AmpKind) => modelOf(cab('matched'), { ...now, shape: { ...now.shape, amp: kind } }).model;
    expect(pairedWith('stack')).toBe('cabStack');
    expect(pairedWith('chime')).toBe('cab2x12');
    expect(pairedWith('tweed')).toBe('cabCombo');
    expect(pairedWith('none')).toBe('signalDirect');
    expect(modelOf(cab('direct')).model).toBe('signalDirect');
  });

  it('tells all things of the room apart', () => {
    const everything = searchCatalog({});
    expect(new Set(everything.map(keyOf)).size).toBe(everything.length);
  });
});

describe('What developers find on a card', () => {
  it('has numbers for whole sounds only', () => {
    for (const kind of ['amp', 'cab', 'mic', 'fx'] as const)
      for (const hit of searchCatalog({ kind })) expect(recordOf(hit, soundWith(hit, now, sounds)), hit.name).toBeNull();
  });

  it('names what was measured, on the very sound that the card gives', () => {
    const sound = soundWith(card('tineStageEp'), undefined, sounds)!;
    const record = recordOf(card('tineStageEp'), sound)!;
    expect(JSON.parse(record.json)).toMatchObject({ format: 'roadie-derivation/v1', id: sound.id, configHash: record.hash });
    expect(record.figures.map(([name]) => name)).toEqual(['Loudness', 'Brightness', 'Attack', 'Decay']);
    expect(record.figures.map(([, value]) => value.replace(/^[-−]?[\d.]+ /, ''))).toEqual(['LUFS', 'Hz', 'ms', 's']);
  });

  it('has the settings of a guitar as it would go on the track, and no numbers that nobody measured', () => {
    const guitar: CatalogHit = card('superCut');
    for (const ownAmp of [false, true]) {
      const sound = soundWith(guitar, now, sounds, { ownAmp })!;
      const record = recordOf(guitar, sound)!;
      expect(record.hash).toBe(hashConfig(sound));
      expect(JSON.parse(record.json).config).toEqual(sound);
      expect(record.figures).toEqual([]);
    }
  });
});

describe('Lengths', () => {
  it('stand in one unit first, whatever the catalogue has', () => {
    expect(inBothUnits('24.75 in')).toBe('629 mm (24.75 in)');
    expect(inBothUnits('650 mm')).toBe('650 mm (25.6 in)');
    expect(inBothUnits('67 cm')).toBe('670 mm (26.4 in)');
    expect(inBothUnits('356 mm, spruce and maple')).toBe('356 mm (14 in), spruce and maple');
    expect(inBothUnits('About 410 mm')).toBe('About 410 mm (16.1 in)');
    expect(inBothUnits('Maple / rosewood')).toBe('Maple / rosewood');
  });

  // The gear page of the website draws its cards from the same two lists.
  it('stand like that in the lists that all cards are made of', () => {
    const lists = [...GUITARS, ...INSTRUMENTS.filter(({ family }) => family !== 'drums')];
    const lengths = lists.flatMap(({ specs }) => Object.values(specs)).filter((text) => /\d (in|cm|mm)\b/.test(text));
    expect(lengths.length).toBeGreaterThan(20);
    for (const length of lengths) expect(length).toMatch(/\d mm \([\d.]+ in\)/);
  });
});

describe('The way to the guide', () => {
  // The app is renewed before the website, so it may keep an address that the website leads on from.
  it('leads to a heading that is there', () => {
    const read = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
    const moved = JSON.parse(read('../../../site/moved.json')) as Record<string, string>;
    const [, old] = /'\.\.\/([\w-]+\/#[\w-]+)'/.exec(read('../src/ui/showroom/Card.tsx'))!;
    const [, page, heading] = /^guide\/([\w-]+)\/#([\w-]+)$/.exec(moved[`guide/${old}`] ?? `guide/${old}`)!;
    const headings = [...read(`../../../docs/guide/${page}.md`).matchAll(/^##+ (.+)$/gm)].map(([, text]) =>
      text!.toLowerCase().replace(/[^\w\s-]/g, '').replace(/\s/g, '-'),
    );
    expect(headings).toContain(heading);
  });
});
