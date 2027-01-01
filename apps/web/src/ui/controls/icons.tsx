/**
 * The icon set: 24 x 24 grid, round strokes that are 1.5 px wide at every size. Solid shapes only where a line
 * would be lost. A deed has one before its word; a place never has. Icons are decoration, so they are hidden from
 * screen readers.
 */
import type { ReactNode } from 'react';

const solid = { fill: 'currentColor' };

const drawings = {
  // The transport has larger ones of its own; see `LargeGlyph` below.
  play: <path d="M8 5.5v13l10.5-6.5z" {...solid} />,
  stop: <rect x="6.5" y="6.5" width="11" height="11" rx="1" {...solid} />,
  record: <circle cx="12" cy="12" r="6.5" {...solid} />,
  rewind: (
    <>
      <path d="M18 6v12l-9-6z" {...solid} />
      <path d="M6 6v12" />
    </>
  ),
  /** What was just played, caught in a tray. */
  capture: (
    <>
      <path d="M12 3v10" />
      <path d="m8 9.5 4 4 4-4" />
      <path d="M4 14v4.5A1.5 1.5 0 0 0 5.5 20h13a1.5 1.5 0 0 0 1.5-1.5V14" />
    </>
  ),
  undo: (
    <>
      <path d="m8.5 3.5-5 5 5 5" />
      <path d="M4 8.5h11a5.5 5.5 0 0 1 0 11H9" />
    </>
  ),
  redo: (
    <>
      <path d="m15.5 3.5 5 5-5 5" />
      <path d="M20 8.5H9a5.5 5.5 0 0 0 0 11h6" />
    </>
  ),

  // Editing
  pencil: (
    <>
      <path d="m4 20 1-4.5 11-11a1.8 1.8 0 0 1 2.5 0l1 1a1.8 1.8 0 0 1 0 2.5l-11 11z" />
      <path d="m14 6.5 3.5 3.5" />
    </>
  ),
  duplicate: (
    <>
      <rect x="4" y="8" width="12" height="12" rx="2" />
      <path d="M9 4.5h9A1.5 1.5 0 0 1 19.5 6v9" />
    </>
  ),
  /** Two sheets, one behind the other. */
  copy: (
    <>
      <path d="M9.5 3.5h6l4 4V15a1.5 1.5 0 0 1-1.5 1.5H9.5A1.5 1.5 0 0 1 8 15V5a1.5 1.5 0 0 1 1.5-1.5z" />
      <path d="M15.5 3.5v4h4" />
      <path d="M4.5 8v11A1.5 1.5 0 0 0 6 20.5h8.5" />
    </>
  ),
  /** A board with a clip. */
  paste: (
    <>
      <path d="M9 5H6.5A1.5 1.5 0 0 0 5 6.5v12A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5v-12A1.5 1.5 0 0 0 17.5 5H15" />
      <rect x="9" y="3.5" width="6" height="3.5" rx="1" />
      <path d="M12 10.5v6M9.5 14l2.5 2.5 2.5-2.5" />
    </>
  ),
  cut: (
    <>
      <circle cx="6" cy="6.5" r="2.5" />
      <circle cx="6" cy="17.5" r="2.5" />
      <path d="M8 8l12 9.5M8 16l12-9.5" />
    </>
  ),
  split: (
    <>
      <path d="M12 3v18" strokeDasharray="3 3" />
      <path d="M8 7H5a1.5 1.5 0 0 0-1.5 1.5v7A1.5 1.5 0 0 0 5 17h3" />
      <path d="M16 7h3a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 19 17h-3" />
    </>
  ),
  /** Tidy timing. */
  clock: (
    <>
      <circle cx="12" cy="12" r="8" />
      <path d="M12 7.5V12l3 2" />
    </>
  ),
  transpose: (
    <>
      <path d="M8 20V5" />
      <path d="M4.5 8.5 8 5l3.5 3.5" />
      <path d="M16 4v15" />
      <path d="M12.5 15.5 16 19l3.5-3.5" />
    </>
  ),
  mute: (
    <>
      <path d="M3 9h3.5L11 5v14l-4.5-4H3z" />
      <path d="m16 9 6 6" />
      <path d="m22 9-6 6" />
    </>
  ),
  solo: (
    <>
      <path d="M3.5 18v-5a8.5 8.5 0 0 1 17 0v5" />
      <path d="M3.5 14.5v5M20.5 14.5v5" strokeWidth={3.5} />
    </>
  ),
  trash: (
    <>
      <path d="M4 7h16" />
      <path d="M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" />
      <path d="m6 7 1 12a1.5 1.5 0 0 0 1.5 1.5h7A1.5 1.5 0 0 0 17 19l1-12" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  minus: <path d="M5 12h14" />,
  drum: (
    <>
      <ellipse cx="12" cy="10" rx="8" ry="3.5" />
      <path d="M4 10v6c0 2 3.6 3.5 8 3.5s8-1.5 8-3.5v-6" />
      <path d="m14 9.5 6-6" />
    </>
  ),
  /** Fit the whole song in view. */
  velocity: <path d="M5 20v-5M10 20V9M15 20v-8M20 20V4" />,

  // Frame and sheets
  close: <path d="m6 6 12 12M18 6 6 18" />,
  check: <path d="m5 12.5 4.5 4.5L19 7.5" />,
  /** Everything there is, one under the other. */
  menu: <path d="M4 7h16M4 12h16M4 17h16" />,
  more: (
    <>
      <circle cx="5.5" cy="12" r="1.7" {...solid} stroke="none" />
      <circle cx="12" cy="12" r="1.7" {...solid} stroke="none" />
      <circle cx="18.5" cy="12" r="1.7" {...solid} stroke="none" />
    </>
  ),
  /** To pick something up by. */
  grip: (
    <>
      {[7, 12, 17].flatMap((y) => [9.25, 14.75].map((x) => <circle key={`${x} ${y}`} cx={x} cy={y} r="1.4" {...solid} stroke="none" />))}
    </>
  ),
  /** After a word that opens something; see `Caret`. */
  chevron: <path d="m4.5 8.5 7.5 7 7.5-7" />,
  left: <path d="m14.5 5-7 7 7 7" />,
  right: <path d="m9.5 5 7 7-7 7" />,
  up: <path d="m5 14.5 7-7 7 7" />,
  down: <path d="m5 9.5 7 7 7-7" />,
  folder: (
    <path d="M3.5 18V6.5A1.5 1.5 0 0 1 5 5h4.5l2 2.5H19A1.5 1.5 0 0 1 20.5 9v9a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 18z" />
  ),
  save: (
    <>
      <path d="M12 4v11" />
      <path d="M7.5 11l4.5 4.5 4.5-4.5" />
      <path d="M5 20h14" />
    </>
  ),
  note: (
    <>
      <ellipse cx="8" cy="17.5" rx="3.5" ry="2.7" {...solid} />
      <path d="M11.5 17.5v-13c1 3 5.5 3 5.5 7" />
    </>
  ),
  wave: <path d="M3.5 12h.1M8 8v8M12 4.5v15M16 8v8M20.5 12h.1" />,
  guitar: (
    <>
      <path d="M13.5 10.5 20 4" />
      <path d="M18.5 3 21 5.5" />
      <path d="M13.8 10.2c-1.6-1.4-3.7-1.3-4.7.2-.5.8-1.2 1-2.1 1.2-3.3.6-4.6 4.4-2 7s6.4 1.3 7-2c.2-.9.4-1.6 1.2-2.1 1.5-1 1.9-2.8.6-4.3z" />
      <circle cx="9.2" cy="14.8" r="1.2" />
    </>
  ),
  violin: (
    <>
      <path d="M12 9.5c-2.2 0-3.5 1-3.5 2.5 0 1.2 1 1.4 1 2.2s-1.8 1.3-1.8 3.2c0 2 1.7 3.1 4.3 3.1s4.3-1.1 4.3-3.1c0-1.9-1.8-2.4-1.8-3.2s1-1 1-2.2c0-1.5-1.3-2.5-3.5-2.5z" />
      <path d="M12 17.5V3M9.8 5h4.4" />
    </>
  ),
  trumpet: (
    <>
      <path d="M3 10.5h11.5c2.6 0 4.7-1.4 6-3.5v8c-1.3-2.6-3.4-4.5-6-4.5" />
      <path d="M6 10.5v3.5a2 2 0 0 0 2 2h5a2 2 0 0 0 2-2v-3.5M8.5 10.5v-4M10.5 10.5v-4M12.5 10.5v-4" />
    </>
  ),
  saxophone: (
    <>
      <path d="m4 6.5 3-1.8c1.4-.7 2.5 0 2.5 1.6v9.9a3.6 3.6 0 0 0 7.2 0V13c0-1.5.8-2.7 2.3-3.5h-5.5" />
      <path d="M12.5 13v.1M12.5 16v.1" />
    </>
  ),
  flute: (
    <>
      <path d="m3.2 8.3 1.2-2.1 16.4 9.5-1.2 2.1z" />
      <path d="M7.6 9.5v.1M12.4 12.2v.1M15.2 13.8v.1" />
    </>
  ),
  keys: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="1.5" />
      <path d="M9.2 12.5V19M14.8 12.5V19" />
      <path d="M8 5v7.5h2.4V5zM13.6 5v7.5H16V5z" {...solid} />
    </>
  ),
  /** Drawbars, pulled out by different amounts. */
  organ: <path d="M6 4v8M12 4v12M18 4v5M4 12h4v4H4zM10 16h4v4h-4zM16 9h4v4h-4z" />,
  /** A bass clef. */
  bass: <path d="M6.5 10.5a4.5 4.5 0 1 1 8.7 1.5c-.9 3.6-3.9 6.3-8.2 8M19 8v.1M19 13v.1" />,
  /** Slow waves. */
  pads: <path d="M3.5 8c2.8-3 5.7-3 8.5 0s5.7 3 8.500 0M3.5 16c2.8-3 5.7-3 8.5 0s5.7 3 8.500 0" />,
  /** A saw wave. */
  leads: <path d="M3.5 17 10 7v10l6.5-10v10l4-6" />,
  /** A frame around notes. */
  selectAll: (
    <>
      <path d="M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2" />
      <path d="M8 9.5h5M11 14.5h5" />
    </>
  ),
  /** Choose several: the frame, with a tick. */
  select: (
    <>
      <path d="M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2" />
      <path d="m8.5 12.3 2.5 2.5 4.5-5" />
    </>
  ),
  reset: (
    <>
      <path d="M5 5v4.5h4.5" />
      <path d="M5.3 9.3a7.5 7.5 0 1 1-.8 4.7" />
    </>
  ),
  /** People playing together. */
  people: (
    <>
      <circle cx="9" cy="8.5" r="3.5" />
      <path d="M2.5 19.5a6.5 6.5 0 0 1 13 0" />
      <path d="M15.5 5.3a3.5 3.5 0 0 1 0 6.4" />
      <path d="M18 14.3a6.5 6.5 0 0 1 3.5 5.2" />
    </>
  ),
  tuningFork: (
    <>
      <path d="M8 3.5V10a4 4 0 0 0 8 0V3.5" />
      <path d="M12 14v6.5" />
    </>
  ),
  search: (
    <>
      <circle cx="10.5" cy="10.5" r="6.5" />
      <path d="m15.5 15.5 5 5" />
    </>
  ),
  zoomIn: (
    <>
      <circle cx="10.5" cy="10.5" r="6.5" />
      <path d="m15.5 15.5 5 5M10.5 7.8v5.4M7.8 10.5h5.4" />
    </>
  ),
  zoomOut: (
    <>
      <circle cx="10.5" cy="10.5" r="6.5" />
      <path d="m15.5 15.5 5 5M7.8 10.5h5.4" />
    </>
  ),
  /** The few settings of one thing, as opposed to a sheet. */
  amplifier: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="1.5" />
      <path d="M3.5 9.5h17" />
      <circle cx="12" cy="14.5" r="2.75" />
      <path d="M7 7h.01M10.3 7h.01M13.7 7h.01M17 7h.01" />
    </>
  ),
  sliders: (
    <>
      <path d="M4 7.5h8M17 7.5h3M4 16.5h3M12 16.5h8" />
      <circle cx="14.5" cy="7.5" r="2.5" />
      <circle cx="9.5" cy="16.5" r="2.5" />
    </>
  ),
  microphone: (
    <>
      <rect x="9" y="3.5" width="6" height="11" rx="3" />
      <path d="M5.5 11.5a6.5 6.5 0 0 0 13 0" />
      <path d="M12 18v3" />
    </>
  ),
  /** Say what you want. */
  speech: (
    <path d="M5.5 5h13A1.5 1.5 0 0 1 20 6.5v8a1.5 1.5 0 0 1-1.5 1.5H12l-4.5 4v-4h-2A1.5 1.5 0 0 1 4 14.5v-8A1.5 1.5 0 0 1 5.5 5z" />
  ),
  /** Hand something out as a file; the opposite of `capture`. */
  share: (
    <>
      <path d="M12 14V4" />
      <path d="M8 7.5 12 3.5l4 4" />
      <path d="M4 14v4.5A1.5 1.5 0 0 0 5.5 20h13a1.5 1.5 0 0 0 1.5-1.5V14" />
    </>
  ),
  /** Keep with your own things. */
  keep: <path d="M7 4h10v16l-5-4.2L7 20z" />,
  /** Stacked speaker cabinet symbol for the showroom picker. */
  layers: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="2" />
      <circle cx="9.5" cy="9.5" r="2" />
      <circle cx="14.5" cy="9.5" r="2" />
      <circle cx="9.5" cy="14.5" r="2" />
      <circle cx="14.5" cy="14.5" r="2" />
    </>
  ),
  /** Effects pedal sparkle symbol for the showroom picker. */
  sparkle: (
    <>
      <path d="M12 3.5 14.3 9.7 20.5 12l-6.2 2.3L12 20.5l-2.3-6.2L3.5 12l6.2-2.3z" />
    </>
  ),
  help: (
    <>
      <circle cx="12" cy="12" r="8.75" />
      <path d="M9.4 9.7a2.6 2.6 0 1 1 3.9 2.3c-.9.5-1.3 1-1.3 1.9M12 16.7v.1" />
    </>
  ),
  warning: (
    <>
      <path d="M12 4 2.8 19.5h18.4z" />
      <path d="M12 10v4M12 16.8v.1" />
    </>
  ),
} satisfies Record<string, ReactNode>;

/** Derive valid icon names from the drawings so a missing icon fails type checking. */
export type IconName = keyof typeof drawings;

/** Pixels, whatever the size of the icon. */
const STROKE = 1.5;

export function Icon({ name, size = 24 }: { name: IconName; size?: number }) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={(STROKE * 24) / size}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {drawings[name]}
    </svg>
  );
}

const large = {
  rewind: (
    <>
      <path d="M-8.4 -9.5V9.5" strokeWidth="2.25" />
      <path d="M9.5 -9.5V9.5L-4.2 0Z" fill="currentColor" stroke="none" />
    </>
  ),
  play: <path d="M-9.5 -14.2V14.2L13.7 0Z" fill="currentColor" stroke="none" />,
  stop: <rect x="-10.5" y="-10.5" width="21" height="21" rx="1.5" fill="currentColor" stroke="none" />,
  record: <circle r="12.5" fill="currentColor" stroke="none" />,
  /** While it records: the disc in a ring. */
  recording: (
    <>
      <circle r="12.5" fill="currentColor" stroke="none" />
      <circle r="20" strokeWidth="2.5" />
    </>
  ),
  /** The sound before this one, and the next. */
  previous: <path d="M5 -13 -6 0 5 13" strokeWidth="2" />,
  next: <path d="M-5 -13 6 0-5 13" strokeWidth="2" />,
};

export type LargeGlyphName = keyof typeof large;

/** What is hit without looking: 44 px, for buttons of 64. */
export function LargeGlyph({ name }: { name: LargeGlyphName }) {
  return (
    <svg className="icon" width="44" height="44" viewBox="-22 -22 44 44" fill="none" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {large[name]}
    </svg>
  );
}
