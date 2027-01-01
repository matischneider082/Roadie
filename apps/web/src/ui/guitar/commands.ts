import { MACRO_NAMES } from '../../core/music';
import type { RemoteCommand, Trigger } from '../../core/model';
import { PEDALS } from '../board/pedals';

export const GROUPS = ['Song', 'Sounds and tracks', 'Pedalboard', 'Sliders'] as const;
type Group = (typeof GROUPS)[number];

/** Everything a pedal, knob or fret can do, most useful first. The player's own order goes by their places here. */
export const COMMANDS: readonly { command: RemoteCommand; name: string; group: Group }[] = [
  { command: 'record', name: 'Record', group: 'Song' },
  { command: 'playStop', name: 'Play or stop', group: 'Song' },
  { command: 'capture', name: 'Capture', group: 'Song' },
  { command: 'undo', name: 'Undo', group: 'Song' },
  { command: 'tuner', name: 'Tuner', group: 'Song' },
  { command: 'rewind', name: 'Rewind', group: 'Song' },
  { command: 'toggleCycle', name: 'Cycle', group: 'Song' },
  { command: 'toggleClick', name: 'Click', group: 'Song' },
  { command: 'nextSound', name: 'Next sound', group: 'Sounds and tracks' },
  { command: 'prevSound', name: 'Previous sound', group: 'Sounds and tracks' },
  { command: 'nextTrack', name: 'Next track', group: 'Sounds and tracks' },
  { command: 'prevTrack', name: 'Previous track', group: 'Sounds and tracks' },
  { command: 'trackVolume', name: 'Track volume', group: 'Sounds and tracks' },
  // Motion, Space and Echo are both a pedal and a slider, so each name says which.
  ...PEDALS.map(({ name, command }) => ({ command, name: `${name} on or off`, group: 'Pedalboard' as const })),
  ...MACRO_NAMES.map((name, i) => ({ command: `macro${i + 1}` as RemoteCommand, name: `${name} slider`, group: 'Sliders' as const })),
];

export const commandName = (command: RemoteCommand): string =>
  COMMANDS.find((entry) => entry.command === command)?.name ?? command;

/** The controls that every maker gives the same number. As in `Trigger::name` of crates/rh-model/src/engine_api.rs. */
const KNOWN: Readonly<Record<number, string>> = { 1: 'Modulation wheel', 11: 'Expression pedal', 64: 'Sustain pedal' };

export function triggerName({ type, number, channel }: Trigger): string {
  const name = type === 'cc' ? (KNOWN[number] ?? `Control ${number}`) : `Program ${number}`;
  return `${name}, channel ${channel}`;
}

/**
 * What two quick plucks of a fret do: on the low E, and next to it on the A string. The same as in
 * crates/rh-guitar/src/remote.rs.
 */
export const FRET_COMMANDS: readonly { fret: number; lowE: RemoteCommand; a: RemoteCommand }[] = [
  { fret: 15, lowE: 'capture', a: 'stomp1' },
  { fret: 16, lowE: 'prevSound', a: 'stomp2' },
  { fret: 17, lowE: 'nextSound', a: 'stomp3' },
  { fret: 18, lowE: 'undo', a: 'stomp4' },
  { fret: 19, lowE: 'playStop', a: 'stomp5' },
  { fret: 20, lowE: 'record', a: 'stomp6' },
];
