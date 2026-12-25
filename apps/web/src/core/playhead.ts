import { PPQ } from './music';
import type { Cycle, EngineStatus } from './model';

/** Errors larger than this are jumps (seek, cycle), not jitter. */
const JUMP_TICKS = PPQ / 4;
/** Never run further ahead of the last snapshot than this. */
const MAX_AHEAD_SECS = 0.1;

/**
 * A playhead that glides. Snapshots arrive about 60 times a second at uneven moments; drawing them
 * directly makes the playhead tremble. This runs on its own clock and leans towards the engine's.
 */
export class Playhead {
  #tick = 0;
  #at = 0;
  #snapshot = { tick: 0, at: 0 };

  /** A snapshot has arrived. Times are in seconds. */
  update(tick: number, at: number): void {
    this.#snapshot = { tick, at };
  }

  /** Where to draw it now. */
  read(status: EngineStatus, tempo: number, cycle: Cycle, at: number): number {
    const moving = status.state === 'playing' || status.state === 'recording';
    if (!moving) {
      this.#tick = this.#snapshot.tick;
      this.#at = at;
      return this.#tick;
    }
    const rate = (tempo / 60) * PPQ;
    const ahead = Math.min(Math.max(at - this.#snapshot.at, 0), MAX_AHEAD_SECS);
    const target = this.#snapshot.tick + ahead * rate;
    const own = this.#tick + Math.max(at - this.#at, 0) * rate;
    this.#at = at;
    this.#tick = Math.abs(target - own) > JUMP_TICKS ? target : own + (target - own) * 0.1;
    // Between snapshots the engine may already have jumped back to the start of the cycle.
    const wraps = cycle.on && this.#snapshot.tick < cycle.end && this.#tick >= cycle.end;
    return wraps ? cycle.start + (this.#tick - cycle.end) : this.#tick;
  }
}
