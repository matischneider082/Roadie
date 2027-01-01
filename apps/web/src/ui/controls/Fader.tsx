import type { CSSProperties, PointerEvent, ReactNode } from 'react';
import { useSlide } from './useSlide';

export interface FaderProps {
  /** Read aloud, e.g. "Bass volume". */
  label: string;
  value: number;
  onChange: (value: number) => void;
  /** The gesture is over. Dispatch `endGesture` here so that one drag is one undo step. */
  onEnd?: () => void;
  /** A touch that did not move. True if that was all it was for. */
  onTap?: (event: PointerEvent<HTMLElement>) => boolean;
  min?: number;
  max?: number;
  /** Values snap to multiples of this. */
  step?: number;
  /** A double tap, Backspace or Delete goes back to this. */
  defaultValue?: number;
  /** The value of the sound itself: a small ring on the line. Leave it out while the handle is there. */
  own?: number;
  orientation?: 'vertical' | 'horizontal';
  /** `slider` lights the way it has come; `level` is for volumes, with a larger handle and a meter beside it. */
  look?: 'slider' | 'level';
  /** Shown in the bubble and read aloud. Normally a percentage. */
  format?: (value: number) => string;
  /** The value stands next to the handle while it moves. On unless you show the value yourself. */
  bubble?: boolean;
  /** It can be moved, but what it belongs to is switched off. */
  off?: boolean;
  disabled?: boolean;
  className?: string;
  /** Drawn on top; does not catch touches. */
  children?: ReactNode;
}

/**
 * An ivory bar across a thin line. Drag anywhere on it: it fills its parent, so give it a size, at least 48 px
 * across. The value never jumps to the finger, and moving the finger sideways makes it finer.
 */
export function Fader(props: FaderProps) {
  const { label, value, onChange, onEnd, onTap, min = 0, max = 1, step, defaultValue, own, orientation = 'vertical' } = props;
  const { look = 'slider', bubble = true, off, disabled, className, children } = props;
  const share = (v: number) => (v - min) / (max - min);
  const format = props.format ?? ((v: number) => `${Math.round(share(v) * 100)} %`);
  const { dragging, turning, pointer, keys } = useSlide({ value, min, max, step, defaultValue, orientation, disabled, onChange, onEnd, onTap });
  const style = { '--at': share(value), ...(own !== undefined && { '--own': share(own) }) } as CSSProperties;
  return (
    <div
      role="slider"
      tabIndex={disabled ? -1 : 0}
      aria-label={label}
      aria-orientation={orientation}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-valuetext={format(value)}
      aria-disabled={disabled || undefined}
      className={['fader', orientation, look, className].filter(Boolean).join(' ')}
      data-dragging={dragging || undefined}
      data-off={off || disabled || undefined}
      style={style}
      {...pointer}
      {...keys}
    >
      <i className="fader-ahead" />
      <i className="fader-gone" />
      {own !== undefined && <i className="fader-own" />}
      <i className="fader-handle" />
      {children}
      {bubble && turning && <output className="value-bubble">{format(value)}</output>}
    </div>
  );
}
