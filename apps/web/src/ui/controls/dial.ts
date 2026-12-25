/** Where things lie on the dial of a knob: three quarters of a circle, open at the bottom. */

/** Degrees from one end to the other. */
export const SWEEP = 270;
const CENTRE = 32;
const RADIUS = 27;

/** The angle of a share of the way, 0 to 1, in degrees from straight up. */
export const onDial = (share: number): number => (share - 0.5) * SWEEP;

const point = (share: number): string => {
  const angle = ((onDial(share) - 90) * Math.PI) / 180;
  return `${(CENTRE + RADIUS * Math.cos(angle)).toFixed(2)} ${(CENTRE + RADIUS * Math.sin(angle)).toFixed(2)}`;
};

/** The line from one share of the way to another, for a drawing of 64 by 64. */
export function arc(from: number, to: number): string {
  const long = (to - from) * SWEEP > 180 ? 1 : 0;
  return `M${point(from)}A${RADIUS} ${RADIUS} 0 ${long} 1 ${point(to)}`;
}
