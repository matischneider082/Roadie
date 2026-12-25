import { MACRO_NAMES } from '../../core/music';
import type { RemoteCommand, Trigger } from '../../core/model';
import { PEDALS } from '../board/pedals';

/** Everything a pedal, knob or fret can do, most useful first. */
export const COMMANDS: readonly { command: RemoteCommand; name: string }[] = [
  { command: 'record', name: 'Record' },
  { command: 'playStop', name: 'Play or stop' },
  { command: 'capture', name: 'Capture' },
  { command: 'undo', name: 'Undo' },
  { command: 'tuner', name: 'Tuner' },
  { command: 'rewind', name: 'Rewind' },
  { command: 'toggleCycle', name: 'Cycle' },
  { command: 'toggleClick', name: 'Click' },
  { command: 'nextSound', name: 'Next sound' },
  { command: 'prevSound', name: 'Previous sound' },
  { command: 'nextTrack', name: 'Next track' },
  { command: 'prevTrack', name: 'Previous track' },
  { command: 'trackVolume', name: 'Track volume' },
  // Some have the name of a slider, which a pedal can move as well.
  ...PEDALS.map(({ name, command }) => ({ command, name: `${name} on or off` })),
  ...MACRO_NAMES.map((name, i) => ({ command: `macro${i + 1}` as RemoteCommand, name })),
];

export const commandName = (command: RemoteCommand): string =>
  COMMANDS.find((entry) => entry.command === command)?.name ?? command;

export const triggerName = (trigger: Trigger): string =>
  `${trigger.type === 'cc' ? 'Controller' : 'Program'} ${trigger.number}, channel ${trigger.channel}`;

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
