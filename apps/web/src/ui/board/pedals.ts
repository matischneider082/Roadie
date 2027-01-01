/** The pedalboard in data: which part of a sound each unit is. Draws nothing. */
import type { AmpKind, CabKind, MicKind, Patch, RemoteCommand } from '../../core/model';
import type { Bypass } from '../../core/types/Bypass';
import { createSavedStore, createStore } from '../store';

/** What is between the name of the sound and the neck. */
export const playShows = createSavedStore('roadie.play-shows', ['sounds', 'board'], 'sounds');

/** A unit with a footswitch. */
export type Pedal = keyof Bypass;

/** Positions of the macros in a sound. */
export const MACRO = { tone: 0, drive: 1, motion: 2, space: 3, echo: 4, sustain: 5 } as const;

interface Footswitch {
  pedal: Pedal;
  name: string;
  command: RemoteCommand;
  /** The slider that does nothing while this is off. */
  macro?: number;
}

/** Fixed positions for keys 1 to 6 and learned switches, even when the signal order changes. */
export const PEDALS: readonly Footswitch[] = [
  { pedal: 'leveler', name: 'Leveller', command: 'stomp1' },
  { pedal: 'dirt', name: 'Dirt', command: 'stomp2' },
  { pedal: 'amp', name: 'Amp', command: 'stomp3', macro: MACRO.drive },
  { pedal: 'motion', name: 'Motion', command: 'stomp4', macro: MACRO.motion },
  { pedal: 'echo', name: 'Echo', command: 'stomp5', macro: MACRO.echo },
  { pedal: 'space', name: 'Space', command: 'stomp6', macro: MACRO.space },
];

/** Nothing stands in this place, so its footswitch switches nothing. */
export const isEmptyPlace = ({ dirt, motion }: Pick<Patch, 'dirt' | 'motion'>, pedal: Pedal): boolean =>
  (pedal === 'dirt' && dirt.kind === 'none') || (pedal === 'motion' && motion === 'none');

/** The footswitch that has to be pressed before a slider does anything, or null when it works. */
export const switchedOff = (sound: Pick<Patch, 'dirt' | 'motion' | 'bypass'>, slider: number): Footswitch | null =>
  PEDALS.find(({ pedal, macro }) => macro === slider && sound.bypass[pedal] && !isEmptyPlace(sound, pedal)) ?? null;

/** Why a footswitch does nothing. */
export const nothingThere = ({ name }: Footswitch): string => `No ${name.toLowerCase()} in this sound`;

/** What footswitches did to a sound, in a few words, or null when none was pressed. */
export function pressed(before: Bypass, now: Pick<Patch, 'dirt' | 'motion' | 'bypass'>): string | null {
  const changed = PEDALS.filter(({ pedal }) => before[pedal] !== now.bypass[pedal]);
  if (changed.length === 0) return null;
  return changed
    .map((one) => (isEmptyPlace(now, one.pedal) ? nothingThere(one) : `${one.name} ${now.bypass[one.pedal] ? 'off' : 'on'}`))
    .join(', ');
}

/** Whether a lamp of the board shows each of those changes. In an empty place there is none. */
export const haveLamps = (before: Bypass, now: Pick<Patch, 'dirt' | 'motion' | 'bypass'>): boolean =>
  PEDALS.every(({ pedal }) => before[pedal] === now.bypass[pedal] || !isEmptyPlace(now, pedal));

export interface PedalNews {
  text: string;
  /** A lamp on the board shows it as well. */
  hasLamp: boolean;
}

/** What the board has to say that cannot be told from the switches of the sound. `PedalNotice` says it. */
export const boardSays = createStore<PedalNews | null>(null);

/** How brightly the valves of the amplifier glow: 0 dark, 1 full. They are warm as soon as it is on. */
export const heat = (gain: number, on: boolean): number => (on ? 0.22 + 0.78 * Math.min(1, Math.max(0, gain)) : 0);

/** An effect that somebody puts there does not start at nothing. */
const HEARD = 0.4;
const BARELY = 0.05;
/** At 0 the engine leaves an effect out, and a hundredth of it nobody hears either. */
const NOTHING = 0.01;

/** Turned down so far that nothing is heard of it, whether it is switched on or not. */
export function isSilent({ shape, macros }: Pick<Patch, 'shape' | 'macros'>, pedal: Pedal): boolean {
  const heard = {
    leveler: [shape.squash],
    dirt: [1],
    amp: [1],
    motion: [macros[MACRO.motion]!],
    echo: [macros[MACRO.echo]!],
    space: [macros[MACRO.space]!, shape.room],
  }[pedal];
  return heard.every((amount) => amount <= NOTHING);
}

/** The footswitch of something silent: it is switched on, and turned up as if it had just been put there. */
export function withHeard(sound: Patch, pedal: Pedal): Patch {
  const bypass = { ...sound.bypass, [pedal]: false };
  if (pedal === 'leveler') return { ...sound, bypass, shape: { ...sound.shape, squash: HEARD } };
  const macro = PEDALS.find((one) => one.pedal === pedal)!.macro;
  return { ...sound, bypass, macros: sound.macros.map((value, i) => (i === macro ? HEARD : value)) as Patch['macros'] };
}

/** Exchanging a part also switches it on, because somebody who picks a fuzz wants to hear it. */
export const withDirt = (sound: Patch, kind: Patch['dirt']['kind']): Patch => ({
  ...sound,
  dirt: { ...sound.dirt, kind },
  bypass: { ...sound.bypass, dirt: false },
});
/** Swap the head without disturbing the cabinet or chosen circuit. */
export const withAmp = (sound: Patch, amp: Patch['shape']['amp']): Patch => ({
  ...sound,
  shape: { ...sound.shape, amp },
  bypass: { ...sound.bypass, amp: false },
});
/** Set the cabinet on the amp unit, switching the amp on while keeping the mic selection intact. */
export const withCab = (sound: Patch, cab: CabKind): Patch => ({
  ...sound,
  shape: { ...sound.shape, cab },
  bypass: { ...sound.bypass, amp: false },
});
/** Set the microphone on the amp unit, switching the amp on while keeping head and cabinet intact. */
export const withMic = (sound: Patch, mic: MicKind): Patch => ({
  ...sound,
  shape: { ...sound.shape, mic },
  bypass: { ...sound.bypass, amp: false },
});

/** Default matched cabinet per amplifier head, mirroring `rh_dsp::fx::amp::matched_cab`. */
const MATCHED_CAB: Record<AmpKind, CabKind> = {
  none: 'direct',
  suitcase: 'suitcase4x12',
  tweed: 'combo1x12Tweed',
  clean: 'combo2x12Open',
  chime: 'combo2x12Alnico',
  stack: 'cab4x12Green',
  modern: 'cab4x12Scooped',
  bass: 'cab4x10Bass',
  tape: 'direct',
  radio: 'pocketRadio',
  smallStudio: 'combo1x8',
  plexi: 'cab4x12Green',
  boutique: 'cab2x12Closed',
  jazzSolid: 'combo2x12Open',
  california: 'combo1x12American',
  britishHigh: 'cab4x12Vintage',
  rectifier: 'cab4x12Vintage',
  stoner: 'cab4x12Green',
  acoustic: 'direct',
};

/** Resolve `matched` to the head's default cabinet so the UI knows when `direct` mutes the mic. */
export const resolvedCab = (shape: Pick<Patch['shape'], 'amp' | 'cab'>): CabKind =>
  shape.cab === 'matched' ? MATCHED_CAB[shape.amp] : shape.cab;
/** Select a circuit and make quiet effects audible without resetting a working mix. */
export function withMode<K extends 'comp' | 'ampMod' | 'echoKind' | 'spaceKind'>(sound: Patch, key: K, value: Patch['shape'][K]): Patch {
  // Each mode belongs to an existing switch, so learned footswitches keep their numbering.
  const pedal = ({ comp: 'leveler', ampMod: 'amp', echoKind: 'echo', spaceKind: 'space' } as const)[key];
  const shape = { ...sound.shape, [key]: value };
  const macros = sound.macros.slice() as Patch['macros'];
  if (pedal === 'leveler' && shape.squash < BARELY) shape.squash = HEARD;
  if (pedal === 'echo' && macros[MACRO.echo]! < BARELY) macros[MACRO.echo] = HEARD;
  if (pedal === 'space' && macros[MACRO.space]! < BARELY) macros[MACRO.space] = HEARD;
  return { ...sound, shape, macros, bypass: { ...sound.bypass, [pedal]: false } };
}

/** Move both returns together without changing either effect's bypass state. */
export const withRoute = (sound: Patch): Patch => ({ ...sound, shape: { ...sound.shape, preEcho: !sound.shape.preEcho } });

/** Keep the six footswitch positions fixed while showing the actual audio path. */
export const signalPath = (pre: boolean): string =>
  pre ? 'Input → Gate → Leveller → Dirt → Echo → Space → Amp → Motion' : 'Input → Gate → Leveller → Dirt → Amp → Motion → Echo → Space';

/** Start a newly chosen modulator audibly, preserving a nonzero depth. */
export const withMotion = (sound: Patch, motion: Patch['motion']): Patch => ({
  ...sound,
  motion,
  macros: sound.macros.map((value, i) => (i === MACRO.motion && value < BARELY ? HEARD : value)) as Patch['macros'],
  bypass: { ...sound.bypass, motion: false },
});
