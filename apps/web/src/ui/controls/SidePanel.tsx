import type { CSSProperties, KeyboardEvent, MouseEventHandler, PointerEventHandler, ReactNode, Ref } from 'react';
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
  style?: CSSProperties;
  /** Optional drag/double-click handlers attached to the header bar for floating panels. */
  headerProps?: {
    onPointerDown?: PointerEventHandler<HTMLElement>;
    onDoubleClick?: MouseEventHandler<HTMLElement>;
    title?: string;
  };
  /** Optional trailing chrome (such as a resize handle) rendered after children. */
  afterChildren?: ReactNode;
  ref?: Ref<HTMLElement>;
  children: ReactNode;
}

/**
 * Beside the view and not over it, behind one thin line, with everything else still in reach. The frame places it at the
 * right; see `.view` in App.css. What is inside begins 36 px from the line, which leaves room for lamps.
 */
export function SidePanel({
  title,
  label = title,
  onClose,
  back,
  actions,
  onKeyDown,
  className,
  style,
  headerProps,
  afterChildren,
  ref,
  children,
}: SidePanelProps) {
  return (
    <aside ref={ref} className={`side-panel ${className ?? ''}`} style={style} aria-label={label} onKeyDown={onKeyDown}>
      <header className="panel-header" {...headerProps}>
        {back && <IconButton icon="left" label={`Back to ${back.to}`} onClick={back.onClick} />}
        <h2>{title}</h2>
        {actions}
        <IconButton icon="close" label="Close" edge="end" onClick={onClose} />
      </header>
      {children}
      {afterChildren}
    </aside>
  );
}
