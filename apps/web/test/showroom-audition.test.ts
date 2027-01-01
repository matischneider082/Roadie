import { describe, expect, it } from 'vitest';
import type { Patch } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { Core } from '../src/core/wasm';
import { renderAudition } from '../src/ui/showroom/audition';
import { searchCatalog, type CatalogHit } from '../src/ui/showroom/catalog';
import { GUITARS } from '../src/ui/showroom/guitars';
import { soundWith } from '../src/ui/showroom/putOn';
import { coreModule } from './support/core';

const { patches } = new SessionCore(coreModule).catalog();
const core = new Core(coreModule);
const RATE = 24_000;
const hear = (patch: Patch, bpm = 100) => renderAudition(core, patch, RATE, bpm);
const gear = (kind: CatalogHit['kind'], id: string): CatalogHit => searchCatalog({ kind, id })[0]!;
/** The guitar that the parts of a rig are heard on when the song has no track. */
const guitar = soundWith(gear('mic', 'dynamic57'), undefined, patches)!;

const loudest = (samples: Float32Array) => samples.reduce((peak, sample) => Math.max(peak, Math.abs(sample)), 0);
/** How far apart two renderings are, as a part of the first. */
function apart([a]: Float32Array[], [b]: Float32Array[]): number {
  let off = 0;
  let all = 0;
  a!.forEach((sample, i) => {
    off += (sample - b![i]!) ** 2;
    all += sample ** 2;
  });
  return Math.sqrt(off / all);
}

describe('Audition', () => {
  it('can be heard for every kind of sound, never too loud, and ends in silence', () => {
    const cards = searchCatalog({ kind: 'instrument' });
    // One of each sound: several cards share one, and the guitars are all their own.
    const sounds = new Map(cards.map((card) => [soundWith(card, undefined, patches)!.id, card]));
    expect(sounds.size).toBeGreaterThan(GUITARS.length + 12);
    for (const card of sounds.values()) {
      for (const side of hear(soundWith(card, undefined, patches)!)) {
        expect(side.every(Number.isFinite), card.id).toBe(true);
        expect(loudest(side), card.id).toBeGreaterThan(0.01);
        expect(loudest(side), card.id).toBeLessThanOrEqual(1);
        expect(Math.abs(side.at(-1)!), card.id).toBeLessThan(0.001);
      }
    }
  }, 60_000);

  // For a player who chooses by ear, a pedal that Audition leaves out is a pedal that does nothing.
  it('has the amp, the cabinet, the microphone and the effect in it', () => {
    const usual = hear(guitar);
    for (const thing of [
      gear('amp', 'rectifier'), gear('cab', 'pocketRadio'), gear('mic', 'roomMic'), gear('fx', 'fuzz'),
      gear('fx', 'reverse'), gear('fx', 'shimmer'), gear('fx', 'tremolo'), gear('fx', 'fet'),
    ]) {
      expect(apart(usual, hear(soundWith(thing, guitar, patches)!)), thing.id).toBeGreaterThan(0.02);
    }
  }, 60_000);

  it('is in stereo, or an auto-pan would stand still', () => {
    const [left, right] = hear(soundWith(gear('fx', 'autoPan'), guitar, patches)!);
    expect(apart([left!], [right!])).toBeGreaterThan(0.05);
  });

  it('repeats its echoes in the tempo of the song', () => {
    const echo = soundWith(gear('fx', 'digital'), guitar, patches)!;
    expect(apart(hear(echo, 60), hear(echo, 160))).toBeGreaterThan(0.02);
  });

  it('plays what sounds one note at a time one note at a time', () => {
    const flute = soundWith(gear('instrument', 'morningFlute'), undefined, patches)!;
    expect(flute.play.mono).toBe(true);
    const [left] = hear(flute);
    // Something begins in each half second of the first two, so nothing was cut off by the next.
    for (let i = 0; i < 4; i++) expect(loudest(left!.subarray(i * RATE * 0.5, (i + 1) * RATE * 0.5)), `${i}`).toBeGreaterThan(0.01);
  });
});
