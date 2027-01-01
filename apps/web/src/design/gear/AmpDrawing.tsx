import type { CSSProperties } from 'react';
import type { CabKind } from '../../core/model';
import { arc, onDial } from '../../ui/controls/dial';
import type { AmpEntry } from '../../ui/showroom/catalog';
import type { RGB } from '../../ui/showroom/guitars';
import { cssColor } from '../../ui/showroom/renderer';

interface Box {
  wide: number;
  high: number;
  /** Speakers beside each other, and rows of them. */
  across: number;
  rows: number;
  radius: number;
  /** The amplifier is in the same box, so no head stands on it. */
  combo?: boolean;
}

/** Every cabinet to one scale, so that a stack is a stack beside a practice amp. `direct` has no box at all. */
const BOXES: Record<CabKind, Box | null> = {
  direct: null,
  matched: { wide: 184, high: 168, across: 2, rows: 2, radius: 37 },
  pocketRadio: { wide: 116, high: 58, across: 1, rows: 1, radius: 23, combo: true },
  combo1x8: { wide: 128, high: 84, across: 1, rows: 1, radius: 31, combo: true },
  combo1x12Tweed: { wide: 164, high: 108, across: 1, rows: 1, radius: 44, combo: true },
  combo1x12American: { wide: 170, high: 108, across: 1, rows: 1, radius: 44, combo: true },
  combo2x12Open: { wide: 226, high: 108, across: 2, rows: 1, radius: 44, combo: true },
  combo2x12Alnico: { wide: 226, high: 108, across: 2, rows: 1, radius: 44, combo: true },
  cab2x12Closed: { wide: 218, high: 106, across: 2, rows: 1, radius: 43 },
  cab4x12Green: { wide: 184, high: 168, across: 2, rows: 2, radius: 37 },
  cab4x12Vintage: { wide: 184, high: 168, across: 2, rows: 2, radius: 37 },
  cab4x12Scooped: { wide: 184, high: 168, across: 2, rows: 2, radius: 37 },
  cab1x15Warm: { wide: 168, high: 142, across: 1, rows: 1, radius: 60 },
  cab4x10Bass: { wide: 172, high: 156, across: 2, rows: 2, radius: 33 },
  cab8x10Fridge: { wide: 150, high: 196, across: 2, rows: 4, radius: 22 },
  suitcase4x12: { wide: 252, high: 74, across: 4, rows: 1, radius: 27 },
};

const WIDE = 280;
const HIGH = 264;
const FLOOR = 256;
const HEAD = 58;
/** Room for the handle and its line. The drawing ends there, so that a small amplifier has no empty wall over it. */
const ABOVE = 10;

/** The panel with its knobs: as high as this wherever it is, in a head or on top of a combo. */
const PANEL = 34;

interface AmpDrawingProps {
  amp: Pick<AmpEntry, 'matchedCab' | 'color' | 'stats'>;
  /** Somebody plays through it. */
  on?: boolean;
}

/**
 * An amplifier on the cabinet that goes with it, in the lines of the app's own icon. Its knobs stand where its numbers
 * are. As high as the thing itself, so let those in a row end on one line. A picture only: say beside it what it is.
 */
export function AmpDrawing({ amp, on }: AmpDrawingProps) {
  const box = BOXES[amp.matchedCab as CabKind] ?? null;
  const { gain, punch, warmth, headroom } = amp.stats;
  // A small one has room for two.
  const knobs = box && box.wide < 140 ? [gain, warmth] : [gain, punch, warmth, headroom];
  const headWide = Math.max(box?.wide ?? 0, 176);
  // At the left, where the text under it begins as well.
  const wide = box?.combo ? box.wide : headWide;
  const middle = 1 + wide / 2;
  const top = box?.combo ? FLOOR - box.high - PANEL - 14 : FLOOR - (box?.high ?? 0) - HEAD - (box ? 3 : 0);
  return (
    <svg className="gear-drawing gear-amp" viewBox={`0 ${top - ABOVE} ${WIDE} ${HIGH - top + ABOVE}`} style={tint(amp.color)} aria-hidden="true">
      {box?.combo ? (
        <>
          <Handle x={middle} y={top} />
          <rect className="gear-shell" x={middle - box.wide / 2} y={top} width={box.wide} height={FLOOR - top} rx="10" />
          <Panel x={middle - box.wide / 2 + 8} y={top + 7} wide={box.wide - 16} knobs={knobs} on={on} />
          <Speakers box={box} x={middle - box.wide / 2} y={FLOOR - box.high} />
        </>
      ) : (
        <>
          <Handle x={middle} y={top} />
          <rect className="gear-shell" x={middle - headWide / 2} y={top} width={headWide} height={HEAD} rx="9" />
          <Panel x={middle - headWide / 2 + 9} y={top + 12} wide={headWide - 18} knobs={knobs} on={on} />
          {box && (
            <>
              <rect className="gear-shell" x={middle - box.wide / 2} y={FLOOR - box.high} width={box.wide} height={box.high} rx="9" />
              <Speakers box={box} x={middle - box.wide / 2} y={FLOOR - box.high} />
            </>
          )}
        </>
      )}
      <path className="gear-line" d={`M${middle - wide / 4} ${FLOOR}v6M${middle + wide / 4} ${FLOOR}v6`} />
    </svg>
  );
}

const Handle = ({ x, y }: { x: number; y: number }) => (
  <path className="gear-line" d={`M${x - 26} ${y}v-3a6 6 0 0 1 6-6h40a6 6 0 0 1 6 6v3`} />
);

function Panel({ x, y, wide, knobs, on }: { x: number; y: number; wide: number; knobs: readonly number[]; on?: boolean }) {
  // The last place is that of the lamp.
  const step = wide / (knobs.length + 1);
  return (
    <>
      <rect className="gear-panel" x={x} y={y} width={wide} height={PANEL} rx="5" />
      {knobs.map((value, i) => (
        // A dial is drawn for 64 by 64; see dial.ts.
        <g key={i} transform={`translate(${(x + step * (i + 0.5) - 11).toFixed(1)} ${y + 6}) scale(.344)`}>
          <path className="gear-line" d={arc(0, 1)} />
          <path className="gear-value" d={arc(0, value / 100)} />
          <path className="gear-value" d="M32 9v15" transform={`rotate(${onDial(value / 100).toFixed(1)} 32 32)`} />
        </g>
      ))}
      <circle className="gear-lamp" data-lit={on || undefined} cx={x + step * (knobs.length + 0.5)} cy={y + PANEL / 2} r="4" />
    </>
  );
}

function Speakers({ box, x, y }: { box: Box; x: number; y: number }) {
  const inset = 9;
  const wide = box.wide - 2 * inset;
  const high = box.high - 2 * inset;
  return (
    <>
      <rect className="gear-cloth" x={x + inset} y={y + inset} width={wide} height={high} rx="5" />
      {Array.from({ length: box.across * box.rows }, (_, i) => {
        const cx = x + inset + (wide / box.across) * ((i % box.across) + 0.5);
        const cy = y + inset + (high / box.rows) * (Math.floor(i / box.across) + 0.5);
        const r = Math.min(box.radius, wide / box.across / 2 - 2, high / box.rows / 2 - 2);
        return (
          <g key={i}>
            <circle className="gear-line" cx={cx} cy={cy} r={r} />
            <circle className="gear-cone" cx={cx} cy={cy} r={r * 0.8} />
            <circle className="gear-line" cx={cx} cy={cy} r={r * 0.3} />
          </g>
        );
      })}
    </>
  );
}

/** The colour a thing has, under the lines it is drawn with. */
export const tint = (color: RGB): CSSProperties => ({ '--tint': cssColor(color) }) as CSSProperties;
