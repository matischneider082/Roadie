/** The pedalboard in data: which part of a sound each unit is. Draws nothing. */
import type { AmpKind, CabKind, MicKind, Patch, RemoteCommand } from '../../core/model';
import type { Bypass } from '../../core/types/Bypass';
import { createSavedStore } from '../store';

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

/** In the order of the signal, which is also that of the keys 1 to 6 and of the learned footswitches. */
export const PEDALS: readonly Footswitch[] = [
  { pedal: 'leveler', name: 'Leveler', command: 'stomp1' },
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

/** What footswitches did to a sound, in a few words, or null when none was pressed. */
export function pressed(before: Bypass, now: Pick<Patch, 'dirt' | 'motion' | 'bypass'>): string | null {
  const changed = PEDALS.filter(({ pedal }) => before[pedal] !== now.bypass[pedal]);
  if (changed.length === 0) return null;
  return changed
    .map(({ pedal, name }) =>
      isEmptyPlace(now, pedal) ? `No ${name.toLowerCase()} in this sound` : `${name} ${now.bypass[pedal] ? 'off' : 'on'}`,
    )
    .join(', ');
}

/** How brightly the valves of the amplifier glow: 0 dark, 1 full. They are warm as soon as it is on. */
export const heat = (gain: number, on: boolean): number => (on ? 0.22 + 0.78 * Math.min(1, Math.max(0, gain)) : 0);

/** An effect that somebody puts there does not start at nothing. */
const HEARD = 0.4;
const BARELY = 0.05;

/** Exchanging a part also switches it on, because somebody who picks a fuzz wants to hear it. */
export const withDirt = (sound: Patch, kind: Patch['dirt']['kind']): Patch => ({
  ...sound,
  dirt: { ...sound.dirt, kind },
  bypass: { ...sound.bypass, dirt: false },
});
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
export const withMotion = (sound: Patch, motion: Patch['motion']): Patch => ({
  ...sound,
  motion,
  macros: sound.macros.map((value, i) => (i === MACRO.motion && value < BARELY ? HEARD : value)) as Patch['macros'],
  bypass: { ...sound.bypass, motion: false },
});
