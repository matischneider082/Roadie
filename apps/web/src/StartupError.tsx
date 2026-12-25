interface StartupErrorProps {
  reason: string;
  /** It had been running before. */
  isLate?: boolean;
}

/**
 * Shown instead of the app when it cannot even load, or when all of it breaks later on. So it depends on
 * nothing of it: no styles, no shared controls.
 */
export function StartupError({ reason, isLate = false }: StartupErrorProps) {
  // As in tokens.css.
  const [edge, size] = globalThis.innerWidth < 1400 ? [36, 56] : [48, 72];
  return (
    <main style={{ maxWidth: 1000, padding: `124px 40px 40px ${edge}px`, color: '#f1ece0', font: "400 20px/1.4 Barlow, 'Segoe UI', sans-serif" }}>
      <h1 style={{ margin: '0 0 16px', fontSize: size, fontWeight: 500, letterSpacing: '-0.02em', lineHeight: 1.05 }}>
        {isLate ? 'The app stopped working' : 'Roadie could not start'}
      </h1>
      <p style={{ margin: 0 }}>Your songs are safe. Try again, and if it keeps happening, restart the browser.</p>
      <p style={{ margin: '12px 0 32px', color: '#a3aaa7' }}>{reason}</p>
      <button
        type="button"
        style={{
          minHeight: 64,
          padding: '0 32px',
          border: 0,
          borderRadius: 32,
          background: '#f1ece0',
          color: '#161a1a',
          font: "500 20px 'Barlow Semi Condensed', Barlow, 'Segoe UI', sans-serif",
          cursor: 'pointer',
        }}
        onClick={() => location.reload()}
      >
        Try again
      </button>
    </main>
  );
}
