import { useEffect, useEffectEvent, useId, useLayoutEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useBackCloses } from './back';
import { IconButton } from './Button';
import { tellOpened } from './opened';

export interface SheetProps {
  title: string;
  onClose: () => void;
  side?: 'right' | 'left' | 'bottom';
  /** CSS width of a side sheet, or height of a bottom one. */
  size?: string;
  /** Stays in place below the scrolling part. */
  footer?: ReactNode;
  children: ReactNode;
}

/** Sheets that are open, the last one on top. */
const open: symbol[] = [];

/** Whatever carries `data-behind-sheets` cannot be reached while a sheet is open. */
function updateBackground(): void {
  for (const element of document.querySelectorAll<HTMLElement>('[data-behind-sheets]')) {
    element.inert = open.length > 0;
  }
}

/**
 * On the same enamel as the window, over a part of the view and below the top line, so that the transport keeps
 * working. A tap outside, Escape, Close or the way back of the phone dismisses it. Render it only while it is open.
 */
export function Sheet({ title, onClose, side = 'right', size, footer, children }: SheetProps) {
  const panel = useRef<HTMLElement>(null);
  const titleId = useId();
  const close = useEffectEvent(onClose);
  useBackCloses(onClose);
  useLayoutEffect(tellOpened, []);

  useEffect(() => {
    const id = Symbol(title);
    const before = document.activeElement;
    open.push(id);
    updateBackground();
    panel.current?.focus({ preventScroll: true });
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || open.at(-1) !== id) return;
      event.preventDefault();
      close();
    };
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('keydown', onKeyDown);
      open.splice(open.indexOf(id), 1);
      updateBackground();
      if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
    };
  }, []);

  const measure = side === 'bottom' ? { height: size } : { width: size };
  return createPortal(
    <div className="sheet-layer">
      <div className="sheet-scrim" onClick={onClose} />
      <section
        ref={panel}
        role="dialog"
        aria-labelledby={titleId}
        tabIndex={-1}
        className={`sheet ${side}`}
        style={size ? measure : undefined}
      >
        <header className="panel-header">
          <h2 id={titleId}>{title}</h2>
          <IconButton icon="close" label="Close" edge="end" onClick={onClose} />
        </header>
        <div className="sheet-body scrolls">{children}</div>
        {footer && <footer className="sheet-footer">{footer}</footer>}
      </section>
    </div>,
    document.body,
  );
}
