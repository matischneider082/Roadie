/** Constants and small conversions for display. They mirror `rh-model`; nothing here decides anything. */
import type { TimeSig } from './model';

/** Ticks per quarter note. */
export const PPQ = 960;
export const MAX_TRACKS = 16;
export const MACRO_NAMES = ['Tone', 'Drive', 'Motion', 'Space', 'Echo', 'Sustain'] as const;

export const beatTicks = (sig: TimeSig): number => (PPQ * 4) / Math.max(1, sig.den);
export const barTicks = (sig: TimeSig): number => beatTicks(sig) * Math.max(1, sig.num);

/** Bar and beat as musicians count them, from 1. */
export function barBeat(tick: number, sig: TimeSig): { bar: number; beat: number } {
  const whole = Math.max(0, tick);
  const bar = Math.floor(whole / barTicks(sig));
  const beat = Math.floor((whole - bar * barTicks(sig)) / beatTicks(sig));
  return { bar: bar + 1, beat: beat + 1 };
}

/** Linear gain of a fader position, 0..=1: 0 is silent, 0.8 is 0 dB, 1 is +6 dB. */
export function faderGain(position: number): number {
  const p = Math.min(1, Math.max(0, position));
  return p >= 0.8 ? 10 ** ((((p - 0.8) / 0.2) * 6) / 20) : (p / 0.8) ** 3;
}

/** Decibels, or -Infinity for silence. */
export const gainDb = (gain: number): number => 20 * Math.log10(gain);

const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'] as const;

/** `keyName(60)` is C4, `keyName(40)`, the open low E string, is E2. */
export const keyName = (key: number): string => `${NOTE_NAMES[((key % 12) + 12) % 12]}${Math.floor(key / 12) - 1}`;
