import type { CSSProperties } from 'react';
import { reload } from './core/reload';

/** What kept the app from starting, as far as it can be told. */
export type Cause = 'connection' | 'browser' | 'link' | 'unknown';

/** A file that did not arrive, in the words of Chrome, Firefox and Safari, and of `loadCore` in core/studio.ts. */
const NOT_ARRIVED =
  /failed to fetch|network ?error|load failed|input stream|connection was lost|dynamically imported module|importing a module script|roadie\.wasm is missing/i;

export function causeOf(error: unknown, isLate = false): Cause {
  if (typeof WebAssembly === 'undefined' || error instanceof WebAssembly.CompileError) return 'browser';
  if (NOT_ARRIVED.test(String(error))) return 'connection';
  // Browsers withhold much of what the studio needs from a plain http address. A guest's app runs there.
  return !isLate && error instanceof TypeError && globalThis.isSecureContext === false ? 'link' : 'unknown';
}

const WORDS: Record<Cause, { title: string; text: string }> = {
  connection: { title: 'Roadie could not be loaded', text: 'Check your connection, then try again. Your songs are safe.' },
  browser: { title: 'This browser cannot run Roadie', text: 'Update it, or open Roadie in another one. Your songs are safe.' },
  link: {
    title: 'Roadie cannot run on this link',
    text: 'It needs an address that starts with https. Invited to a session? Open the whole link you were sent.',
  },
  unknown: {
    title: 'Roadie could not start',
    text: 'Your songs are safe. Try again, and if it keeps happening, restart the browser.',
  },
};

/** The six strings at rest, from the high e, as in ui/controls/palette.ts. */
const STRINGS: readonly [color: string, gauge: number][] = [
  ['#755e9b', 1.2],
  ['#3c6f97', 1.5],
  ['#44805a', 1.9],
  ['#92873c', 2.4],
  ['#986734', 2.9],
  ['#974a42', 3.4],
];
const QUIET = '#a3aaa7';

interface StartupErrorProps {
  reason: string;
  cause?: Cause;
  /** It had been running before. */
  isLate?: boolean;
}

/**
 * Shown instead of the app when it cannot even load, or when all of it breaks later on. So it depends on
 * nothing of it: no styles, no shared controls. It looks like the start screen all the same, over the same strings.
 */
export function StartupError({ reason, cause = 'unknown', isLate = false }: StartupErrorProps) {
  // As in tokens.css.
  const { innerWidth: width, innerHeight: height } = globalThis;
  const isPhone = width < 800 || height < 560;
  const edge = isPhone ? 16 : width < 1180 ? 24 : width < 1400 ? 36 : 48;
  const [name, blurb] = isPhone ? [27, 15] : width < 1400 ? [56, 18] : [72, 20];
  const pitch = isPhone ? '20px' : 'var(--pitch, 44px)';
  const { title, text } = WORDS[cause];
  const page: CSSProperties = {
    position: 'relative',
    boxSizing: 'border-box',
    padding: isPhone ? '76px 16px 40px 16px' : `124px 40px 40px ${edge}px`,
    color: QUIET,
    font: `400 ${blurb}px/1.3 Barlow, 'Segoe UI', sans-serif`,
  };
  return (
    <>
      <svg
        aria-hidden="true"
        style={{
          position: 'fixed',
          top: `calc(100% - 5.42 * ${pitch} - var(--numbers, 34px))`,
          left: 'var(--nut, 100px)',
          width: 'calc(100% - var(--nut, 100px))',
          height: 1,
          overflow: 'visible',
        }}
      >
        {STRINGS.map(([color, gauge], i) => (
          <line key={color} x2="100%" stroke={color} strokeWidth={gauge} style={{ transform: `translateY(calc(${i} * ${pitch}))` }} />
        ))}
      </svg>
      <main style={page}>
        <div role="alert" style={{ marginTop: isPhone ? 0 : 16 }}>
          <h1 style={{ margin: '0 0 16px -0.03em', color: '#f1ece0', fontSize: name, fontWeight: 500, letterSpacing: '-0.02em', lineHeight: 1 }}>
            {isLate && cause === 'unknown' ? 'The app stopped working' : title}
          </h1>
          <p style={{ maxWidth: 760, margin: 0 }}>{text}</p>
        </div>
        {cause === 'unknown' && (
          <details style={{ marginTop: 8, userSelect: 'text' }}>
            <summary style={{ width: 'max-content', lineHeight: '48px', cursor: 'pointer' }}>Details</summary>
            <p style={{ margin: 0, overflowWrap: 'anywhere' }}>{reason}</p>
          </details>
        )}
        <button
          type="button"
          autoFocus
          style={{
            minHeight: 64,
            marginTop: cause === 'unknown' ? 16 : 28,
            padding: '0 32px',
            border: 0,
            borderRadius: 32,
            background: '#f1ece0',
            color: '#161a1a',
            font: "500 20px 'Barlow Semi Condensed', Barlow, 'Segoe UI', sans-serif",
            cursor: 'pointer',
          }}
          onClick={reload}
        >
          Try again
        </button>
      </main>
    </>
  );
}
