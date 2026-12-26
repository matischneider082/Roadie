/** What a finger on the pedals means. Apart from React so that it can be tested. */

/** So far a finger may tremble without meaning anything. */
const STILL_PX = 10;
/** A swipe goes this much further sideways than up or down. */
const SIDEWAYS = 1.5;
/** From here on the next pedal comes, however slow the finger was. */
const FAR_ENOUGH = 0.28;
/** A flick, in pixels per millisecond, and the way it needs at least. */
const FLICK = 0.3;
const FLICK_PX = 24;

/** `null` while it can still become either; `other` belongs to whatever is under the finger. */
export function meaning(dx: number, dy: number): 'swipe' | 'other' | null {
  if (Math.hypot(dx, dy) < STILL_PX) return null;
  return Math.abs(dx) > SIDEWAYS * Math.abs(dy) ? 'swipe' : 'other';
}

/** Where the pedal stands under the finger. At the end of the row it gives way only a little. */
export const follow = (dx: number, isEnd: boolean): number => (isEnd ? dx / 5 : dx);

/** Let go: 1 is the pedal at the right, -1 the one at the left, 0 stays. */
export function landing(dx: number, speed: number, width: number, isEnd: boolean): -1 | 0 | 1 {
  if (isEnd || dx === 0) return 0;
  const isFlick = Math.abs(dx) >= FLICK_PX && Math.abs(speed) >= FLICK;
  // A flick back takes it back, however far it has come.
  if (isFlick && Math.sign(speed) !== Math.sign(dx)) return 0;
  if (!isFlick && Math.abs(dx) < width * FAR_ENOUGH) return 0;
  return dx < 0 ? 1 : -1;
}
