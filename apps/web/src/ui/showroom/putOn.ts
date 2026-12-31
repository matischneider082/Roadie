/**
 * What a thing from the showroom does to a track. The track, Audition and the words before and after the press
 * all come from `soundWith`, so that nobody hears one sound and gets another. Draws nothing.
 */
import type { AmpKind, AmpMod, CabKind, MicKind, Patch, Track } from '../../core/model';
import type { Studio } from '../../core/studio';
import { AMP_MODS, kindOf } from '../board/kinds';
import { resolvedCab, withAmp, withCab, withDirt, withMic, withMode, withMotion } from '../board/pedals';
import { SoundEdit } from '../board/soundEdit';
import { searchCatalog, type CatalogHit, type InstrumentFamily } from './catalog';
import { GUITARS, guitarPatch, type Guitar } from './guitars';

type Stage = Pick<Studio, 'view' | 'dispatch'> & { catalog: { patches: readonly Patch[] } };
type Sounds = readonly Patch[];

/** What a player can choose on a card beside the thing itself. */
export interface Wish {
  /** A guitar with the amp, cabinet and microphone that belong to it, in place of the track's. */
  ownAmp?: boolean;
  /** One of the three ways to wire an amp. Without it the track's stays. */
  mod?: AmpMod;
}

export const guitarOf = (gear: CatalogHit): Guitar | undefined =>
  gear.kind === 'instrument' ? GUITARS.find(({ id }) => id === gear.id) : undefined;

/** The session keeps single precision, so a sound that has been there differs in the last digits. */
function same(a: unknown, b: unknown): boolean {
  if (typeof a === 'number' && typeof b === 'number') return Math.fround(a) === Math.fround(b);
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return a === b;
  const keys = Object.keys(a);
  return (
    keys.length === Object.keys(b).length &&
    keys.every((key) => key in b && same((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key]))
  );
}

/** A guitar from the wall is a sound of its own, or Play would go on calling it by what was there before. */
const guitarId = (id: string): string => 'showroom-' + id.replace(/[A-Z]/g, (letter) => '-' + letter.toLowerCase());

const sortOf = ({ id }: Guitar) => (id === 'studioBass' ? 'bass' : 'guitar');

/** Where a track is a guitar already, its amp stays unless the player wants the one that belongs to the new guitar. */
export function takesAnAmp(gear: CatalogHit, now: Patch | undefined): boolean {
  const guitar = guitarOf(gear);
  return !!guitar && now?.category === sortOf(guitar);
}

function withGuitar(guitar: Guitar, now: Patch | undefined, sounds: Sounds, ownAmp: boolean): Patch | null {
  const category = sortOf(guitar);
  let sound: Patch;
  if (now?.category === category) sound = guitarPatch(now, guitar, ownAmp);
  else {
    // Between keys and their second voice a guitar would not be a guitar, so here it comes whole.
    const plain = sounds.find((patch) => patch.category === category);
    if (!plain) return null;
    sound = guitarPatch({ ...plain, layers: [{ ...plain.layers[0]!, transpose: 0, pan: 0 }] }, guitar, true);
  }
  return { ...sound, id: guitarId(guitar.id), name: guitar.name, blurb: `${guitar.specs['Best for']}.`, category };
}

/** Whether it is an amp with three ways to wire it, by the rule of the pedalboard. */
export const isWired = ({ kind, id }: Pick<CatalogHit, 'kind' | 'id'>): boolean => kind === 'amp' && id !== 'none' && id !== 'tape';

function withUnit(gear: CatalogHit, sound: Patch, mod?: AmpMod): Patch | null {
  if (gear.kind === 'amp') {
    const wired = withAmp(sound, gear.id as AmpKind);
    return mod && isWired(gear) ? withMode(wired, 'ampMod', mod) : wired;
  }
  if (gear.kind === 'cab') return withCab(sound, gear.id as CabKind);
  if (gear.kind === 'mic') return withMic(sound, gear.id as MicKind);
  if (gear.kind !== 'fx') return null;
  if (gear.group === 'dirt') return withDirt(sound, gear.id as Patch['dirt']['kind']);
  if (gear.group === 'motion') return withMotion(sound, gear.id as Patch['motion']);
  if (gear.group === 'comp') return withMode(sound, 'comp', gear.id as Patch['shape']['comp']);
  if (gear.group === 'echo') return withMode(sound, 'echoKind', gear.id as Patch['shape']['echoKind']);
  return withMode(sound, 'spaceKind', gear.id as Patch['shape']['spaceKind']);
}

/** The factory sound that plays an instrument from the shelves. Several of them share one. */
const factorySound = (gear: CatalogHit & { kind: 'instrument' }, sounds: Sounds): Patch | undefined =>
  sounds.find(({ id }) => id === gear.presetId) ??
  sounds.find(({ layers: [first] }) => first?.voice.type === 'sampled' && first.voice.instrument === gear.instrumentId);
const instruments = searchCatalog({ kind: 'instrument' });

/** The sound of a track with this on it. Without a track, that of a new one. */
export function soundWith(gear: CatalogHit, now: Patch | undefined, sounds: Sounds, wish: Wish = {}): Patch | null {
  const guitar = guitarOf(gear);
  if (guitar) return withGuitar(guitar, now, sounds, !!wish.ownAmp);
  if (gear.kind === 'profile') return gear.patch ?? null;
  if (gear.kind === 'instrument') return factorySound(gear, sounds) ?? null;
  // On a new track it needs a guitar with an amp and a cabinet, or most of them could not be heard.
  const base = now ?? sounds.find(({ category, layers: [first], shape }) =>
    category === 'guitar' && first?.voice.type === 'plucked' && resolvedCab(shape) !== 'direct');
  return base ? withUnit(gear, base, wish.mod) : null;
}

const isUnit = ({ kind }: CatalogHit): boolean => kind !== 'instrument' && kind !== 'profile';

/** Whether the track sounds exactly as this would make it. */
export function isOnTrack(gear: CatalogHit, now: Patch | undefined, sounds: Sounds, wish?: Wish): boolean {
  if (!now || (gear.kind === 'mic' && resolvedCab(now.shape) === 'direct')) return false;
  return same(soundWith(gear, now, sounds, wish), now);
}

const ALL_ON: Patch['bypass'] = { leveler: false, dirt: false, amp: false, motion: false, echo: false, space: false };
const EMPTY = new Set(['none', 'direct']);

/** What stands in the place of this unit, switched on or not. */
function standing(gear: CatalogHit, now: Patch): CatalogHit | null {
  if ((gear.kind === 'cab' || gear.kind === 'mic') && resolvedCab(now.shape) === 'direct') return null;
  const lit = { ...now, bypass: ALL_ON };
  const fits = (other: CatalogHit) =>
    (gear.kind !== 'fx' || (other.kind === 'fx' && other.group === gear.group)) && same(withUnit(other, lit), lit);
  const found = searchCatalog({ kind: gear.kind }).find(fits);
  return found && !EMPTY.has(found.id) ? found : null;
}

/** What the track has among these, so that a shelf opens there. It may have been changed or switched off since. */
export function inUse(items: readonly CatalogHit[], now: Patch | undefined, sounds: Sounds): CatalogHit | undefined {
  if (!now) return undefined;
  return (
    items.find((gear) => isOnTrack(gear, now, sounds)) ??
    items.find((gear) => (isUnit(gear) ? standing(gear, now)?.id === gear.id : soundWith(gear, now, sounds)?.id === now.id))
  );
}

/** Its name, with the wiring where that is not the usual one. */
function called(gear: CatalogHit, { shape: { ampMod } }: Patch): string {
  return isWired(gear) && ampMod !== 'stock' ? `${gear.name} (${kindOf(AMP_MODS, ampMod).name})` : gear.name;
}

/** The name of what the track has in this place, or null when nothing is heard there. */
export function nowOn(gear: CatalogHit, now: Patch): string | null {
  const unit = standing(gear, now);
  return unit && called(unit, now);
}

/** Where the track's own sound stands, so that the room opens there. */
export function shelfOf(now: Patch | undefined, sounds: Sounds): InstrumentFamily {
  if (!now) return 'guitar';
  const card = instruments.find((gear) => soundWith(gear, undefined, sounds)?.id === now.id);
  if (card?.kind === 'instrument') return card.family;
  if (now.category === 'guitar' || now.category === 'bass' || now.category === 'drums') return now.category;
  const voice = now.layers[0]?.voice;
  const recording = voice?.type === 'sampled' ? voice.instrument : '';
  if (/string|violin|viola|cello/.test(recording)) return 'strings';
  if (/trumpet|brass|horn/.test(recording)) return 'trumpet';
  if (/sax/.test(recording)) return 'saxophone';
  return /flute|clarinet|oboe|bassoon/.test(recording) ? 'flute' : 'keyboard';
}

const list = (names: readonly string[]): string =>
  names.length < 2 ? (names[0] ?? '') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)!}`;

/** Says which of Roadie's sounds an instrument gives, and which others give the same one. */
export function sharedSound(gear: CatalogHit, sounds: Sounds): string | null {
  if (gear.kind !== 'instrument' || guitarOf(gear)) return null;
  const sound = factorySound(gear, sounds);
  if (!sound) return null;
  const others = instruments
    .filter((other) => other.id !== gear.id && !guitarOf(other) && soundWith(other, undefined, sounds) === sound)
    .map(({ name }) => name);
  const too = others.length ? ` ${list(others)} ${others.length > 1 ? 'give' : 'gives'} the same one.` : '';
  return `In Roadie this is the sound ${sound.name}.${too}`;
}

// ---------------------------------------------------------------- words

const MOST_LETTERS = 24;

/** "track 2", or the name a player gave it. "Velvet Room 2" is only the sound with a number. */
export function trackName(tracks: readonly Track[], track: Track): string {
  const nobodys = [track.name, track.name.replace(/ \d+$/, '')].includes(track.patch.name);
  if (nobodys) return `track ${tracks.findIndex(({ id }) => id === track.id) + 1}`;
  const letters = [...track.name];
  return letters.length > MOST_LETTERS ? letters.slice(0, MOST_LETTERS - 1).join('').trimEnd() + '…' : track.name;
}
const inSentence = (name: string): string => (/^track \d+$/.test(name) ? name : `the track ${name}`);
const begin = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/** What a track is without it, as in "Track 1 has no echo now." */
function place(gear: CatalogHit): Place {
  if (gear.kind === 'amp') return 'amp';
  if (gear.kind === 'cab') return 'cabinet';
  if (gear.kind === 'mic') return 'microphone';
  if (gear.kind !== 'fx') return 'sound';
  return ({ dirt: 'drive pedal', comp: 'compressor', echo: 'echo', space: 'reverb', motion: 'motion effect' } as const)[gear.group];
}
type Place = 'amp' | 'cabinet' | 'microphone' | 'drive pedal' | 'compressor' | 'echo' | 'reverb' | 'motion effect' | 'sound';
const without = (gear: CatalogHit): string => `without ${place(gear) === 'amp' ? 'an' : 'a'} ${place(gear)}`;

/** Organs are played on keys too. */
const sort = (category: Patch['category']) => (category === 'organ' ? 'keys' : category);
const A_SOUND: Record<Patch['category'], string> = {
  keys: 'a keys sound',
  organ: 'an organ sound',
  guitar: 'a guitar sound',
  bass: 'a bass sound',
  pads: 'a pad sound',
  leads: 'a lead sound',
  drums: 'a drum sound',
};
const A_THING: Record<InstrumentFamily, string> = {
  guitar: 'a guitar',
  bass: 'a bass',
  drums: 'drums',
  keyboard: 'keys',
  strings: 'strings',
  trumpet: 'a trumpet',
  saxophone: 'a sax',
  flute: 'a flute',
};
function newcomer(gear: CatalogHit, { category }: Patch): string {
  if (category === 'guitar' || category === 'bass') return A_THING[category];
  return gear.kind === 'instrument' ? A_THING[gear.family] : A_SOUND[category];
}

/** The one thing a microphone needs. */
export function whyUnheard(gear: CatalogHit, now: Patch | undefined, track: string): string | null {
  if (gear.kind !== 'mic' || !now || resolvedCab(now.shape) !== 'direct') return null;
  return `${begin(track)} has no cabinet, so a microphone changes nothing.`;
}

export interface Plan {
  /** What the track has now, and what becomes of it. */
  line: string;
  button: string;
  /** It is there already, so there is nothing to press. */
  on?: true;
  /** The other way, where the track holds something of another kind. */
  other?: string;
  /** Something else has to be there first: the shelf where it stands. */
  first?: 'cab';
}

function adding(gear: CatalogHit, sound: Patch): string {
  if (gear.kind === 'profile') return 'Add a track with this sound';
  if (gear.kind === 'instrument') {
    const noun = sound.category === 'guitar' || sound.category === 'bass' ? sound.category : 'instrument';
    return `Add a track with this ${noun}`;
  }
  return `Add a guitar track ${EMPTY.has(gear.id) ? without(gear) : `with this ${place(gear)}`}`;
}

/** Everything a player has to know before they press, and what is on the button. */
export function whatItDoes(
  gear: CatalogHit,
  tracks: readonly Track[],
  armed: Track | undefined,
  sounds: Sounds,
  wish: Wish = {},
): Plan {
  const sound = soundWith(gear, armed?.patch, sounds, wish);
  if (!armed) return { line: 'This song has no track yet.', button: sound ? adding(gear, sound) : 'Add a track' };
  const now = armed.patch;
  const name = trackName(tracks, armed);
  const track = begin(inSentence(name));
  const on = isOnTrack(gear, now, sounds, wish) ? ({ button: `On ${name} now`, on: true } as const) : null;
  const button = `Put on ${name}`;

  if (isUnit(gear)) {
    const unheard = whyUnheard(gear, now, track);
    if (unheard) return { line: unheard, button: 'Choose a cabinet', first: 'cab' };
    const has = nowOn(gear, now);
    const off = has && !isOnTrack(standing(gear, now)!, now, sounds) ? ', switched off' : '';
    const line = has ? `${track} has ${has} now${off}.` : `${track} has no ${place(gear)} now.`;
    return { line, button: EMPTY.has(gear.id) ? `Take the ${place(gear)} off ${name}` : button, ...on };
  }

  const line = `${track} has ${now.name} now`;
  if (on || !sound) return { line: line + '.', button, ...on };
  if (sound.id === now.id)
    return { line: line + (wish.ownAmp ? '. This brings its own amp too.' : ', changed. This brings back the original.'), button };
  if (sort(sound.category) === sort(now.category)) return { line: line + '.', button };
  const notes = armed.regions.some((region) => region.notes.length > 0);
  const becomes = `This puts ${newcomer(gear, sound)} in its place${notes ? ', and that plays the notes on it' : ''}.`;
  return { line: `${line}, ${A_SOUND[now.category]}. ${becomes}`, button, other: 'Add it on a new track' };
}

// ---------------------------------------------------------------- deeds

export interface Deed {
  gear: CatalogHit;
  /** "track 1", or "the track Solo". */
  track: string;
  /** Null when nothing was there, or nothing is now. */
  had: string | null;
  has: string | null;
  isNew: boolean;
  /** A guitar brought its amp to a track that had one. */
  withAmp: boolean;
  /** What My sounds had to say about a measured sound, if that is news. */
  kept: string;
  /** How far Undo has to go, and the song as it was left. */
  steps: number;
  revision: number;
}

const trackById = (stage: Stage, id: number | null) => stage.view.project.tracks.find((track) => track.id === id);

/** A measured sound also goes to My sounds, once, under the name that is free there. */
function keep(stage: Stage, sound: Patch): { sound: Patch; kept: string } {
  const mine = () => stage.view.mySounds.find(({ id }) => id === sound.id);
  let kept = '';
  if (!mine()) {
    stage.dispatch({ type: 'saveSound', patch: sound });
    kept = mine() ? 'It is in My sounds too.' : (stage.view.notice ?? '');
  }
  return { sound: { ...sound, name: mine()?.name ?? sound.name }, kept };
}

/** Does it. Null when the track already sounds like this, and nothing is changed then. */
export function putOn(stage: Stage, gear: CatalogHit, { newTrack = false, ...wish }: Wish & { newTrack?: boolean } = {}): Deed | { refused: string } | null {
  const sounds = stage.catalog.patches;
  let track = newTrack ? undefined : trackById(stage, stage.view.armed);
  const before = track?.patch;
  const wanted = soundWith(gear, before, sounds, wish);
  if (!wanted || (before && same(wanted, before))) return null;

  const { sound, kept } = gear.kind === 'profile' ? keep(stage, wanted) : { sound: wanted, kept: '' };
  let steps = 0;
  if (!track) {
    const known = sounds.find(({ id }) => id === sound.id) ?? sounds.find(({ category }) => category === sound.category);
    if (!known) return null;
    const { length } = stage.view.project.tracks;
    stage.dispatch({ type: 'addTrack', preset: known.id });
    track = stage.view.project.tracks[length];
    if (!track) return { refused: stage.view.notice ?? 'There is no room for another track.' };
    steps++;
  }
  const { id } = track;
  if (!same(track.patch, sound)) {
    const { revision } = stage.view;
    new SoundEdit(stage, id).step(() => sound);
    if (stage.view.revision !== revision) steps++;
    // A number that the name of the first sound needed does not belong to this one.
    const called = trackById(stage, id)!;
    if (!before && called.name !== called.patch.name) {
      stage.dispatch({ type: 'renameTrack', track: id, name: called.patch.name });
      stage.dispatch({ type: 'endGesture' });
      steps++;
    }
  }

  const { tracks } = stage.view.project;
  const now = trackById(stage, id)!;
  const has = isUnit(gear) ? nowOn(gear, now.patch) : now.patch.name;
  return {
    gear,
    track: inSentence(before ? trackName(tracks, now) : `track ${tracks.length}`),
    had: before ? (isUnit(gear) ? nowOn(gear, before) : before.name) : null,
    has: before || !isUnit(gear) ? has : `${now.patch.name} ${has ? `with ${has}` : without(gear)}`,
    isNew: !before,
    withAmp: !!wish.ownAmp && takesAnAmp(gear, before),
    kept,
    steps,
    revision: stage.view.revision,
  };
}

/** Undo takes back whatever was last, so it must be this, and never a pass of the take that is running. */
export const canTakeBack = ({ view }: Pick<Stage, 'view'>, deed: Deed): boolean => view.revision === deed.revision && !view.recording;

export function takeBack(stage: Stage, deed: Deed): boolean {
  if (!canTakeBack(stage, deed)) return false;
  for (let i = 0; i < deed.steps; i++) stage.dispatch({ type: 'undo' });
  return true;
}

/** What has become of the track. */
export function answerTo({ gear, track, had, has, isNew, withAmp, kept }: Deed): string {
  const Track = begin(track);
  const where = place(gear);
  const more = kept && ` ${kept}`;
  if (isNew) return `${Track} is new and has ${has}.${more}`;
  if (!has) return `${Track} has no ${where} now.${had ? ` It had ${had}.` : ''}`;
  const what = `${Track} has ${has}${withAmp ? ' with its own amp' : ''} now`;
  if (had !== has) return `${what}${had ? `, in place of ${had}` : ''}.${more}`;
  return `${what}${withAmp ? '' : isUnit(gear) ? ', switched on' : ', as it came'}.${more}`;
}

export function takenBack({ track, had, has, isNew }: Deed): string {
  if (isNew) return `${begin(track)} is gone again.`;
  if (!had) return has ? `${has} is off ${track} again.` : `${begin(track)} is as it was.`;
  return `${begin(track)} has ${had} again${had === has ? ', as it was' : ''}.`;
}
