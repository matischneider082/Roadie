import type { CSSProperties } from 'react';

interface ValvesProps {
  /** 0 dark to 1 full. */
  heat: number;
  /** There is no amplifier: only where they would stand, dotted like every empty place of the board. */
  isEmpty?: boolean;
}

/** From the middle of one to that of the other. */
const APART = 54;

/** The two valves of the app's own amplifier, as in its icon. They stand free, and are the only thing here drawn for its looks. */
export function Valves({ heat, isEmpty }: ValvesProps) {
  return (
    <svg
      className="board-valves"
      viewBox={`0 0 ${WIDE + APART} ${HIGH}`}
      preserveAspectRatio="xMinYMax"
      data-empty={isEmpty || undefined}
      style={{ '--heat': heat.toFixed(3) } as CSSProperties}
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="valve-light" x1="0" y1="1" x2="0" y2="0">
          <stop offset="0" stopOpacity="0.5" />
          <stop offset="0.25" stopOpacity="0.3" />
          <stop offset="0.5" stopOpacity="0.15" />
          <stop offset="1" stopOpacity="0.03" />
        </linearGradient>
        <linearGradient id="valve-cap" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopOpacity="0.42" />
          <stop offset="1" stopOpacity="0.2" />
        </linearGradient>
        <radialGradient id="valve-halo">
          <stop offset="0" stopOpacity="0.5" />
          <stop offset="0.45" stopOpacity="0.16" />
          <stop offset="1" stopOpacity="0" />
        </radialGradient>
      </defs>
      {!isEmpty && <circle className="valves-halo" cx={(WIDE + APART) / 2} cy={HIGH * 0.58} r={HIGH * 1.05} />}
      {[0, APART].map((x) => (
        <g key={x} transform={`translate(${x})`}>
          {isEmpty ? <Outline /> : <Valve />}
        </g>
      ))}
    </svg>
  );
}

/** A valve is drawn 112 high, and 0.37 of that wide. */
const HIGH = 112;
const WIDE = 41.4;
const MIDDLE = WIDE / 2;
/** Where the glass goes into its foot, where its straight sides end, and where its round top does. */
const FOOT = 100.8;
const SHOULDER = 28.5;
const TOP = 7;

/** It narrows a little towards the foot, and has a tip where it was closed. */
const GLASS = `M4.2 ${FOOT}C4.2 94.1 0 93 0 84V${SHOULDER}A${MIDDLE} 21.5 0 0 1 ${MIDDLE - 3} ${TOP}V4A3 3 0 0 1 ${MIDDLE + 3} 4V${TOP}A${MIDDLE} 21.5 0 0 1 ${WIDE} ${SHOULDER}V84C${WIDE} 93 ${WIDE - 4.2} 94.1 ${WIDE - 4.2} ${FOOT}Z`;
/** Where the metal has settled on the glass. Its lower edge hangs like a curtain. */
const CAP = `M2.8 31V${SHOULDER}A${MIDDLE - 2.8} 18.7 0 0 1 ${WIDE - 2.8} ${SHOULDER}V31Q${MIDDLE} 18 2.8 31Z`;
/** One bent wire. */
const HEATER = `M${MIDDLE - 4.8} ${FOOT - 1}V56.9a4.8 4.8 0 0 1 9.6 0V${FOOT - 1}`;

function Valve() {
  return (
    <>
      <path className="valve-light" d={GLASS} />
      <rect className="valve-plate" x={MIDDLE - 12.4} y="43.4" width="24.8" height="42.8" rx="1.5" />
      <path className="valve-rods" d={`M${MIDDLE - 16.2} 43.4h32.4M${MIDDLE - 16.2} 86.2h32.4`} />
      <path className="valve-glow" d={HEATER} strokeWidth="11" opacity="0.18" />
      <path className="valve-glow" d={HEATER} strokeWidth="6" opacity="0.4" />
      <path className="valve-heater" d={HEATER} />
      <path className="valve-cap" d={CAP} />
      <path className="valve-shine" d="M6.7 25.5A15 15.9 0 0 1 14.5 13.9" />
      <path className="valve-glass" d={GLASS} />
      <rect className="valve-foot" x="0.8" y={FOOT} width={WIDE - 1.6} height={HIGH - FOOT} rx="2.5" />
      <path className="valve-rim" d={`M0.8 ${FOOT + 1}h${WIDE - 1.6}`} />
    </>
  );
}

function Outline() {
  return (
    <>
      <path className="valve-dots" d={GLASS} />
      <path className="valve-dots" d={`M0.8 ${FOOT}v8a2.5 2.5 0 0 0 2.5 2.5h${WIDE - 6.6}a2.5 2.5 0 0 0 2.5-2.5v-8`} />
    </>
  );
}
