/** Sounds the player measured or opened from a file: while they are made, as they are kept, and as cards in the showroom. */
import {
  buildDerivation,
  loadSavedProfiles,
  matchRigFromMeasurement,
  measureAudioFile,
  measurementToPatch,
  parseUploadedProfile,
  PROFILE_BYTES,
  saveProfiles,
  serializeProfile,
  type SoundMeasurement,
  type SoundProfile,
} from '../../core/measureProfile';
import type { Patch } from '../../core/model';
import { AMP_MODS, AMPS, CABS, COMPS, DIRTS, ECHOES, kindOf, MICS, SPACES } from '../board/kinds';
import { MACRO, resolvedCab } from '../board/pedals';
import { createStore } from '../store';
import type { CatalogHit } from './catalog';
import type { ShowcaseModel } from './geometry';
import { GUITARS, type Finish } from './guitars';
import { isWired } from './putOn';

type Sounds = readonly Patch[];

/** The same measured sound has the same id wherever it is kept, so that it is in My sounds only once. */
const soundId = (hash: string): string => 'my-profile-' + hash.replace(/^.*:/, '').slice(0, 12);

/** "2.1 s" for a note that rings, and words for one that does not. */
export const rings = (seconds: number): string => (seconds ? `${seconds.toFixed(1)} s` : 'Too short to say');

/** Where it comes from, in the place where other cards name the year and the workshop. */
export const cameFrom = ({ measurements: { durationSecs, nearestNote } }: SoundProfile): string =>
  !durationSecs ? 'Opened from a file' : nearestNote ? `Measured from the note ${nearestNote}` : 'Measured';

/** What a sound goes through, by the names of the pedalboard. What is not heard is left out. */
export function rigOf({ shape, dirt, bypass, macros }: Patch): [place: string, name: string][] {
  const wiring = shape.ampMod !== 'stock' && isWired({ kind: 'amp', id: shape.amp }) ? `, ${kindOf(AMP_MODS, shape.ampMod).name.toLowerCase()}` : '';
  const rows: [string, string][] = [['Amp', bypass.amp ? 'Switched off' : kindOf(AMPS, shape.amp).name + wiring]];
  const cab = resolvedCab(shape);
  if (!bypass.amp && cab !== 'direct') rows.push(['Cabinet', kindOf(CABS, cab).name], ['Microphone', kindOf(MICS, shape.mic).name]);
  if (!bypass.dirt && dirt.kind !== 'none') rows.push(['Drive', kindOf(DIRTS, dirt.kind).name]);
  if (!bypass.leveler && shape.squash > 0) rows.push(['Compressor', kindOf(COMPS, shape.comp).name]);
  if (!bypass.echo && macros[MACRO.echo] > 0) rows.push(['Echo', kindOf(ECHOES, shape.echoKind).name]);
  if (!bypass.space && macros[MACRO.space] > 0) rows.push(['Reverb', kindOf(SPACES, shape.spaceKind).name]);
  return rows;
}

export function profileToHit(profile: SoundProfile): CatalogHit & { kind: 'profile' } {
  const { patch, measurements, configHash } = profile;
  const measured = measurements.durationSecs > 0;
  return {
    kind: 'profile',
    id: configHash,
    name: profile.name,
    family: profile.family,
    tags: ['custom', 'measured', profile.family, patch.shape.amp],
    era: profile.era,
    maker: profile.maker,
    color: profile.finish.body,
    source: profile.source,
    patch: { ...patch, id: soundId(configHash) },
    // Without a recording there is nothing to compare, and five empty bars would say something else.
    ...(measured && { stats: profile.stats }),
    specs: { ...Object.fromEntries(rigOf(patch)), ...(measured && { 'Rings for': rings(measurements.decayT60Secs) }) },
  };
}

// ---------------------------------------------------------------- in the making

/** Measured or opened, and not saved yet. */
export interface Draft {
  measured?: SoundMeasurement;
  opened?: SoundProfile;
  /** All sounds of the opened file. */
  bank: readonly SoundProfile[];
  /** The saved profile that is edited. */
  saved?: string;
  /** What was not saved yet when that began, and comes back after it. */
  under?: Draft | null;
  name: string;
  maker: string;
  era: string;
  url: string;
  label: string;
  family: SoundProfile['family'];
  model: SoundProfile['model'];
  /** Through the amp and the effects that suit what was heard. */
  matched: boolean;
}

/** Outside the window it is made in, because a note that rang so well may not come again. */
export const draft = createStore<Draft | null>(null);

/** What it can look like. The sound itself is a plucked string in any case. */
export const LOOKS = {
  guitar: GUITARS.map(({ id }) => id).filter((id) => id !== 'studioBass'),
  bass: ['studioBass', 'bass', 'uprightBass'],
} as const satisfies Record<string, readonly SoundProfile['model'][]>;

export const withFamily = (it: Draft, family: keyof typeof LOOKS): Draft => ({ ...it, family, model: LOOKS[family][0]! });

/** After another take of the same thing everything that was typed is still true. */
export function takeDraft(measured: SoundMeasurement, before?: Draft | null): Draft {
  if (before?.measured) return { ...before, measured };
  const it: Draft = { measured, bank: [], name: 'My tone', maker: '', era: '', url: '', label: '', family: 'guitar', model: 'singleCut', matched: true };
  return withFamily(it, matchRigFromMeasurement(measured).amp === 'bass' ? 'bass' : 'guitar');
}

export function fileDraft(opened: SoundProfile, bank: readonly SoundProfile[]): Draft {
  const { name, maker, era, source, family, model } = opened;
  return { opened, bank, name, maker, era, url: source?.url ?? '', label: source?.label ?? '', family, model, matched: false };
}

export const editDraft = (profile: SoundProfile, under: Draft | null = null): Draft => ({ ...fileDraft(profile, []), saved: profile.id, under });

/** Whether there is anything in it that is not kept yet. */
export function isEdited(it: Draft, profiles: readonly SoundProfile[]): boolean {
  const saved = profiles.find(({ id }) => id === it.saved);
  const before = saved && editDraft(saved);
  return !before || (['name', 'maker', 'era', 'url', 'label'] as const).some((key) => it[key] !== before[key]);
}

/** What it looks like on the stage. */
export const lookOf = ({ opened, model }: Draft): { model: ShowcaseModel; finish: Finish } => ({
  model,
  finish: opened?.finish ?? (GUITARS.find(({ id }) => id === model) ?? GUITARS[0]!).finishes[0],
});

/** A measured note as a sound of its own. A second voice or a pedal that nobody measured has no place in it. */
export function measuredSound(
  measured: SoundMeasurement,
  { name, family, matched }: { name: string; family: SoundProfile['family']; matched: boolean },
  sounds: Sounds,
): Patch {
  const category = family === 'bass' ? 'bass' : 'guitar';
  const plain = sounds.find((sound) => sound.category === category && sound.layers.length === 1 && sound.layers[0]!.voice.type === 'plucked');
  return measurementToPatch(measured, { basePatch: plain!, family, name, matchedRig: matched });
}

/** What would be saved now. The source is left out, because half an address is none. */
export function profileOf(it: Draft, sounds: Sounds): SoundProfile {
  const { opened, measured, maker, era, family } = it;
  const name = it.name.trim();
  const patch = opened ? { ...opened.patch, name: name === opened.name ? opened.patch.name : name } : measuredSound(measured!, it, sounds);
  return buildDerivation(patch, opened?.measurements ?? measured!, { name, maker, era, family, ...lookOf(it) });
}

// ---------------------------------------------------------------- kept

export interface Refusal {
  refused: string;
  /** Where to put it right. */
  field?: 'name' | 'url';
}

/** Ready to be kept, here or as a file. */
export function finished(it: Draft, sounds: Sounds): { profile: SoundProfile; json: string } | Refusal {
  const [url, label] = [it.url.trim(), it.label.trim()];
  if (!it.name.trim()) return { refused: 'Give it a name first.', field: 'name' };
  if (label && !url) return { refused: 'Add the web address of the source, or leave its name out.', field: 'url' };
  const bare = profileOf(it, sounds);
  const profile = url ? { ...bare, source: { label: label || url.slice(0, 160), url } } : bare;
  try {
    return { profile, json: serializeProfile(profile) };
  } catch (reason) {
    if (!url) throw reason;
    return { refused: 'The source has to be a web address that begins with https://, without a name or a password in it.', field: 'url' };
  }
}

/** Always into the list as it is now, because another window may have changed it. */
export function save(it: Draft, sounds: Sounds): { profile: SoundProfile } | Refusal {
  const answer = finished(it, sounds);
  if ('refused' in answer) return answer;
  const { profile } = answer;
  if (saveProfiles([profile, ...loadSavedProfiles().filter(({ id }) => id !== profile.id && id !== it.saved)])) return { profile };
  return { refused: 'This browser has no room for it. Download the profile to keep it.' };
}

/** Null when this browser does not let it. The recording was never kept, so there must be a way back. */
export function deleteProfile(profile: SoundProfile): { putBack: () => boolean } | null {
  const others = () => loadSavedProfiles().filter(({ id }) => id !== profile.id);
  const at = loadSavedProfiles().findIndex(({ id }) => id === profile.id);
  if (!saveProfiles(others())) return null;
  return { putBack: () => saveProfiles([...others().slice(0, at), profile, ...others().slice(at)]) };
}

// ---------------------------------------------------------------- files

const READABLE = {
  recording: 'Roadie cannot read this file. Choose a WAV, MP3, FLAC, M4A or OGG.',
  profile: 'This file is not a Roadie profile. Choose one that ends in .rhprofile.json or .rhsound.json.',
};

/** What a player can do about it. The parser's own words are for those who build Roadie. */
export function whyUnreadable(reason: unknown, kind: keyof typeof READABLE): string {
  const text = reason instanceof Error ? reason.message : '';
  if (/up to 12 MB/.test(text)) return 'This recording is over 12 MB. A few seconds of one note are enough: make it shorter, then choose it again.';
  if (/512 KB/.test(text)) return 'This file is too large for a Roadie profile. Choose one of 512 KB at most.';
  if (/mismatch|Inconsistent/.test(text))
    return 'This profile was changed after Roadie saved it, so its numbers no longer belong to its sound. Open the original, or measure the sound again.';
  if (/^Unsupported/.test(text)) return 'This profile seems to come from a newer Roadie. Reload this page, then open it again.';
  return READABLE[kind];
}

export async function openRecording(file: File): Promise<Draft | Refusal> {
  try {
    const heard = await measureAudioFile(file);
    if (!heard.durationSecs || heard.peakDbfs <= -180) return { refused: 'This recording is silent. Choose one with a note in it.' };
    return takeDraft(heard, draft.get());
  } catch (reason) {
    return { refused: whyUnreadable(reason, 'recording') };
  }
}

export async function openProfile(file: File): Promise<Draft | Refusal> {
  try {
    if (file.size > PROFILE_BYTES) throw new Error('Over 512 KB');
    const bank = parseUploadedProfile(await file.text());
    return bank[0] ? fileDraft(bank[0], bank) : { refused: 'There is no sound in this file. Choose another one.' };
  } catch (reason) {
    return { refused: whyUnreadable(reason, 'profile') };
  }
}
