/** What stands on the stage for each thing of the catalogue, and what there is to know about its sound for developers. */
import lockFile from '../../../../../crates/rh-dsp/presets/lock.json';
import { hashConfig, serializeProfile, type SoundProfile } from '../../core/measureProfile';
import type { AmpKind, CabKind, MicKind, Patch } from '../../core/model';
import { resolvedCab } from '../board/pedals';
import type { CatalogHit } from './catalog';
import { finishOf, neutralTrim, tintFinish } from './finishes';
import type { ShowcaseModel } from './geometry';
import type { Finish } from './guitars';
import { guitarOf } from './putOn';

/** One thing among all others. An amp and an echo are both called tape. */
export const keyOf = (hit: CatalogHit): string => [hit.kind, hit.kind === 'fx' ? hit.group : '', hit.id].join(':');

const ONE_SPEAKER: ReadonlySet<CabKind> = new Set<CabKind>(['combo1x8', 'combo1x12Tweed', 'combo1x12American', 'cab1x15Warm', 'pocketRadio']);
const TWO_SPEAKERS: ReadonlySet<CabKind> = new Set<CabKind>(['combo2x12Open', 'combo2x12Alnico', 'cab2x12Closed']);
function cabinet(cab: CabKind): ShowcaseModel {
  if (cab === 'direct') return 'signalDirect';
  if (cab === 'cab8x10Fridge') return 'cab8x10';
  return ONE_SPEAKER.has(cab) ? 'cabCombo' : TWO_SPEAKERS.has(cab) ? 'cab2x12' : 'cabStack';
}
/** An amp that has its speakers built in looks like them, and only the others are a head. */
function amplifier(amp: AmpKind): ShowcaseModel {
  if (amp === 'none') return 'signalDirect';
  if (amp === 'tape') return 'tapeMachine';
  const own = resolvedCab({ amp, cab: 'matched' });
  return /^(combo|pocket|suitcase)/.test(own) ? cabinet(own) : 'ampHead';
}
const MICROPHONES: Readonly<Record<MicKind, ShowcaseModel>> = {
  dynamic57: 'dynamicMic',
  dynamicOffAxis: 'dynamicMic',
  ribbon121: 'ribbonMic',
  condenser87: 'studioMic',
  blend57121: 'micPair',
  roomMic: 'roomMic',
};

/** The model of a thing and what it is made of. `now` is the sound of the track, for the cabinet that follows its amp. */
export function modelOf(hit: CatalogHit, now?: Patch, profile?: SoundProfile): { model: ShowcaseModel; finish: Finish } {
  if (profile) return profile;
  if (hit.kind === 'instrument') return { model: hit.model, finish: guitarOf(hit)?.finishes[0] ?? finishOf(hit) };
  const finish = tintFinish(hit.name, hit.color ?? neutralTrim, hit.kind === 'mic');
  if (hit.kind === 'amp') return { model: amplifier(hit.id as AmpKind), finish };
  if (hit.kind === 'mic') return { model: MICROPHONES[hit.id as MicKind], finish };
  if (hit.kind !== 'cab') return { model: 'pedalFx', finish };
  const cab = hit.id === 'matched' ? resolvedCab({ amp: now?.shape.amp ?? 'none', cab: 'matched' }) : (hit.id as CabKind);
  return { model: cabinet(cab), finish };
}

interface Derivation {
  id: string;
  configHash: string;
  metrics: { loudness: number; attackMs: number; decaySecs: number; brightnessHz: number };
}
const LOCKED = new Map((lockFile as unknown as { derivations: readonly Derivation[] }).derivations.map((entry) => [entry.id, entry]));

export interface DevRecord {
  hash: string;
  json: string;
  figures: (readonly [name: string, value: string])[];
}

/** What can be checked about a whole sound. A part of a rig has no sound of its own, so nothing was measured on it. */
export function recordOf(hit: CatalogHit, sound: Patch | null, profile?: SoundProfile): DevRecord | null {
  if (profile) return { hash: profile.configHash, json: serializeProfile(profile), figures: figuresOf(profile) };
  if (hit.kind !== 'instrument' || !sound) return null;
  const locked = LOCKED.get(sound.id);
  if (locked) {
    const { loudness, brightnessHz, attackMs, decaySecs } = locked.metrics;
    return {
      hash: locked.configHash,
      json: JSON.stringify(locked, null, 2),
      figures: [
        ['Loudness', `${loudness.toFixed(1)} LUFS`],
        ['Brightness', `${Math.round(brightnessHz)} Hz`],
        ['Attack', `${attackMs.toFixed(1)} ms`],
        ['Decay', `${decaySecs.toFixed(1)} s`],
      ],
    };
  }
  const configHash = hashConfig(sound);
  const { id, name, source } = hit;
  const derivation = { format: 'roadie-derivation/v1', id, name, category: sound.category, configHash, config: sound, source };
  return { hash: configHash, json: JSON.stringify(derivation, null, 2), figures: [] };
}

function figuresOf({ measurements: m }: SoundProfile): DevRecord['figures'] {
  if (!m.durationSecs) return [];
  const db = (value: number) => value.toFixed(1);
  const cents = `${m.centsOff > 0 ? '+' : ''}${m.centsOff.toFixed(1)}`;
  return [
    ['Note', m.fundamentalHz ? `${m.nearestNote}, ${m.fundamentalHz.toFixed(1)} Hz, ${cents} cents` : 'No steady pitch'],
    ['Loudness', `${db(m.rmsDbfs)} dBFS on average, ${db(m.peakDbfs)} at most`],
    ['Brightness', `${Math.round(m.centroidHz)} Hz`],
    ['Attack', `${m.attackMs.toFixed(1)} ms`],
    ['Decay', m.decayT60Secs ? `${m.decayT60Secs.toFixed(2)} s` : 'Too short to say'],
    ['Low, middle, high', `${[m.lowDb, m.midDb, m.highDb].map(db).join(', ')} dB`],
  ];
}
