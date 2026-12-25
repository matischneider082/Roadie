import { useEffect, useRef, useState } from 'react';
import { arc, onDial } from './dial';
import { useSlide } from './useSlide';

export interface KnobProps {
  /** Written under the knob. */
  name: string;
  /** Read aloud, when the name alone does not say what it belongs to, e.g. "Dirt tone". */
  label?: string;
  value: number;
  onChange: (value: number) => void;
  /** The gesture is over. Dispatch `endGesture` here so that one drag is one undo step. */
  onEnd?: () => void;
  min?: number;
  max?: number;
  /** The value of the sound itself. Once the knob stands elsewhere a small ring marks it, an arrow shows, and a tap on the name goes back. */
  usual?: number;
  /** Where the bright part of the dial starts, e.g. 0 for bass and treble. Normally `min`. */
  origin?: number;
  /** Shown while turning and read aloud. Normally a percentage. */
  format?: (value: number) => string;
  /** It can be turned, but what it belongs to is switched off. */
  off?: boolean;
  disabled?: boolean;
  className?: string;
}

/** The arrow that says the name can be tapped, in the opening of the dial. */
const BACK = 'M26.6 51.6v4h4M27 55.6a5.6 5.6 0 1 1-.4 3.6';
/** Pixels a finger travels from one end to the other, however small the knob is drawn. */
const TRAVEL = 190;
/** No one could have made a smaller difference by hand. */
const SAME = 0.004;
/** In somebody else's song the answer to a change takes a moment. Until then the knob stays where it was put. */
const PATIENCE_MS = 900;

/**
 * A ring with a pointer and its name below, 64 px wide at least and 90 high. Drag up or down anywhere on it;
 * sideways is finer.
 */
export function Knob(props: KnobProps) {
  const { name, label = name, value, onChange, onEnd, min = 0, max = 1, usual, origin = min, off, disabled, className } = props;
  const format = props.format ?? ((v: number) => `${Math.round(((v - min) / (max - min)) * 100)} %`);
  const reset = useRef<HTMLButtonElement>(null);
  /** What the finger says, which may be ahead of what the song says. */
  const [ahead, setAhead] = useState<number | null>(null);
  const shown = ahead ?? value;
  const isChanged = usual !== undefined && Math.abs(shown - usual) > SAME * (max - min);

  const change = (next: number) => {
    setAhead(next);
    onChange(next);
  };
  const goBack = () => {
    change(usual!);
    onEnd?.();
  };
  const { dragging, pointer, keys } = useSlide({
    value: shown,
    min,
    max,
    defaultValue: usual,
    orientation: 'vertical',
    travel: TRAVEL,
    disabled,
    onChange: change,
    onEnd,
    onTap: ({ clientY }) => {
      if (!isChanged || clientY < reset.current!.getBoundingClientRect().top) return false;
      change(usual);
      return true;
    },
  });
  useEffect(() => {
    if (dragging || ahead === null) return;
    if (Math.abs(ahead - value) < SAME * (max - min)) return setAhead(null);
    const timer = setTimeout(() => setAhead(null), PATIENCE_MS);
    return () => clearTimeout(timer);
  }, [dragging, ahead, value, min, max]);

  const share = (v: number) => (v - min) / (max - min);
  const at = share(shown);
  const from = Math.min(at, share(origin));
  const to = Math.max(at, share(origin));
  return (
    <div className={`knob ${className ?? ''}`} data-dragging={dragging || undefined} data-off={off || disabled || undefined} {...pointer}>
      <div
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-disabled={disabled || undefined}
        aria-label={label}
        aria-orientation="vertical"
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={shown}
        aria-valuetext={format(shown)}
        className="knob-dial"
        {...keys}
      >
        <svg viewBox="0 0 64 64" aria-hidden="true">
          <path className="knob-way" d={arc(0, 1)} />
          {to - from > 0.002 && <path className="knob-value" d={arc(from, to)} />}
          {isChanged && <path className="knob-back" d={BACK} />}
          {isChanged && <circle className="knob-own" cx="32" cy="5" r="4" transform={`rotate(${onDial(share(usual))} 32 32)`} />}
          <line className="knob-mark" x1="32" y1="6" x2="32" y2="23.9" transform={`rotate(${onDial(at)} 32 32)`} />
        </svg>
        {dragging && <output className="value-bubble">{format(shown)}</output>}
      </div>
      <button ref={reset} type="button" className="knob-name" disabled={!isChanged || disabled} aria-label={`Reset ${label}`} onClick={goBack}>
        {name}
      </button>
    </div>
  );
}
