/** What the mixer makes of its values, and how it says them. Draws nothing. */
import type { Track } from '../../core/model';
import { faderGain, gainDb } from '../../core/music';

interface Settling {
  /** The value that matters. */
  at: number;
  /** How far a finger may be from it and still rest there. */
  within: number;
  /** Where it stood before. */
  from: number;
  byKey: boolean;
}

/** Nobody could have made a smaller difference by hand. Sums of small steps are never quite exact. */
const SAME = 0.001;

/**
 * Lets a finger rest on a value that matters while passing over it. A key only stops there where it would jump across,
 * and leaves with the next press: its steps are smaller than what a finger needs. Home and End go all the way.
 */
export function settle(next: number, { at, within, from, byKey }: Settling): number {
  if (!byKey) return Math.abs(next - at) < within ? at : next;
  if (Number.isInteger(next)) return next;
  const jumps = Math.abs(from - at) > SAME && (from - at) * (next - at) < 0;
  return jumps || Math.abs(next - at) < SAME ? at : next;
}

/** "+1.5 dB", "0 dB", "−7.5 dB" with a real minus, which is as wide as the plus, or "Silent". */
export const volumeText = (position: number): string => {
  const db = Math.round(gainDb(faderGain(position)) * 10) / 10;
  if (db < -60) return 'Silent';
  if (db === 0) return '0 dB';
  return `${db > 0 ? '+' : '−'}${Math.abs(db).toFixed(1)} dB`;
};

export const panText = (pan: number): string => {
  const amount = Math.round(Math.abs(pan) * 100);
  return amount === 0 ? 'Centre' : `${amount} ${pan < 0 ? 'left' : 'right'}`;
};

/** The same for the dial. */
export const panNumber = (pan: number): string => {
  const amount = Math.round(Math.abs(pan) * 100);
  return amount === 0 ? '0' : `${amount} ${pan < 0 ? 'L' : 'R'}`;
};

type Heard = Pick<Track, 'name' | 'mix'>;

/** Who is on solo, in a few words, or null. */
export function onSolo(tracks: readonly Heard[]): string | null {
  const alone = tracks.filter(({ mix }) => mix.solo);
  return alone.length > 1 ? `${alone.length} tracks` : (alone[0]?.name ?? null);
}

/** Why nothing is heard of a track that is not on solo while another one is. That it is muted says its own lamp. */
export function whySilent(tracks: readonly Heard[], track: Heard): string | null {
  const alone = track.mix.solo ? null : onSolo(tracks);
  if (alone === null) return null;
  return `${alone} ${tracks.filter(({ mix }) => mix.solo).length > 1 ? 'are' : 'is'} on solo`;
}
