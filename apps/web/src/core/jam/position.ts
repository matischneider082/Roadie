/** Arithmetic with musical positions that move. Mirrors `Transport` in `crates/rh-engine`. */
import { beatTicks, PPQ } from '../music';
import type { Cycle, TimeSig } from '../model';

/** Everything that decides how the playhead moves. */
export interface Tempo {
  bpm: number;
  cycle: Cycle;
  timeSig: TimeSig;
}

export const ticksPerMs = (bpm: number): number => (bpm * PPQ) / 60_000;

/** The stretch that repeats, or null. As in the engine, it lasts at least a beat. */
export function loopOf({ cycle, timeSig }: Tempo): { start: number; end: number; len: number } | null {
  if (!cycle.on) return null;
  const len = Math.max(cycle.end - cycle.start, beatTicks(timeSig));
  return { start: cycle.start, end: cycle.start + len, len };
}

/**
 * Where a playhead at `tick` is after `ms`, or was a little before. One that began beyond the cycle
 * plays on.
 */
export function advance(tick: number, ms: number, tempo: Tempo): number {
  const to = tick + ms * ticksPerMs(tempo.bpm);
  const loop = loopOf(tempo);
  const goesRound = loop && tick < loop.end && (to >= loop.end || (to < loop.start && tick >= loop.start));
  if (!goesRound) return Math.max(0, to);
  return loop.start + ((((to - loop.start) % loop.len) + loop.len) % loop.len);
}

/** How far `to` is ahead of `from`, the short way round when both are inside the cycle. */
export function ticksBetween(from: number, to: number, tempo: Tempo): number {
  const apart = to - from;
  const loop = loopOf(tempo);
  const inside = (tick: number) => loop !== null && tick >= loop.start && tick <= loop.end;
  if (!loop || !inside(from) || !inside(to) || Math.abs(apart) <= loop.len / 2) return apart;
  return apart - Math.sign(apart) * loop.len;
}
