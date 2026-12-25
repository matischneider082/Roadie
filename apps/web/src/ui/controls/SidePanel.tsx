import type { KeyboardEvent, ReactNode, Ref } from 'react';
import { IconButton } from './Button';

export interface SidePanelProps {
  title: string;
  /** Read aloud for the whole panel. Normally the title. */
  label?: string;
  onClose: () => void;
  /** Where the arrow before the title leads, e.g. "all services". */
  back?: { to: string; onClick: () => void };
  /** Beside the title, before the cross. */
  actions?: ReactNode;
  onKeyDown?: (event: KeyboardEvent) => void;
  className?: string;
  ref?: Ref<HTMLElement>;
  children: ReactNode;
}

/**
 * Beside the view and not over it, behind one thin line, with everything else still in reach. The frame places it at the
 * right; see `.view` in App.css. What is inside begins 36 px from the line, which leaves room for lamps.
 */
export function SidePanel({ title, label = title, onClose, back, actions, onKeyDown, className, ref, children }: SidePanelProps) {
  return (
    <aside ref={ref} className={`side-panel ${className ?? ''}`} aria-label={label} onKeyDown={onKeyDown}>
      <header className="panel-header">
        {back && <IconButton icon="left" label={`Back to ${back.to}`} onClick={back.onClick} />}
        <h2>{title}</h2>
        {actions}
        <IconButton icon="close" label="Close" edge="end" onClick={onClose} />
      </header>
      {children}
    </aside>
  );
}
