import { useEffect, useRef, type MouseEvent, type PointerEvent, type ReactNode } from 'react';
import { IconButton } from './Button';
import { Lamp } from './Lamp';
import { stringColor } from './palette';

/** The colour of a guitar string, with its number if there is room. 0 is a note from no string. */
export function StringDot({ string, size = 12, numbered }: { string: number; size?: number; numbered?: boolean }) {
  const style = { width: size, height: size, background: stringColor(string), fontSize: size * 0.62 };
  return (
    <span className="string-dot" style={style} role="img" aria-label={string ? `String ${string}` : 'No string'}>
      {numbered && string > 0 && string}
    </span>
  );
}

interface SwitchProps {
  label: string;
  /** One line that says what it does. */
  detail?: ReactNode;
  on: boolean;
  onChange: (on: boolean) => void;
}

/** A setting that is on or off, with its lamp in the margin before it. The whole row can be tapped; see `Row` for the room it needs. */
export function Switch({ label, detail, on, onChange }: SwitchProps) {
  return (
    <button type="button" role="switch" aria-checked={on} className="row setting" data-choice onClick={() => onChange(!on)}>
      <Lamp on={on} />
      <span className="row-text">
        <b>{label}</b>
        {detail && <small>{detail}</small>}
      </span>
    </button>
  );
}

interface StepperProps {
  label: string;
  value: number;
  onChange: (value: number) => void;
  min: number;
  max: number;
  step?: number;
  format?: (value: number) => string;
  size?: 'normal' | 'large';
}

/** A number between minus and plus. Holding a button keeps going. */
export function Stepper({ label, value, onChange, min, max, step = 1, format = String, size }: StepperProps) {
  const go = (by: number) => onChange(Math.min(max, Math.max(min, value + by)));
  const less = useRepeat(() => go(-step));
  const more = useRepeat(() => go(step));
  return (
    <div className="stepper" role="group" aria-label={label}>
      <IconButton icon="minus" label={`${label}: less`} size={size} disabled={value <= min} {...less} />
      <output aria-live="polite">{format(value)}</output>
      <IconButton icon="plus" label={`${label}: more`} size={size} disabled={value >= max} {...more} />
    </div>
  );
}

const REPEAT_AFTER_MS = 400;
const REPEAT_EVERY_MS = 90;

/**
 * Props for a button that acts when pressed and, while held, again and again. A finger may have come to move the page:
 * nothing happens until it is lifted or has stayed for a moment.
 */
export function useRepeat(action: () => void) {
  const latest = useRef(action);
  latest.current = action;
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  /** The press has acted already, so the click at its end adds nothing. */
  const acted = useRef(false);
  const stop = () => clearTimeout(timer.current);
  useEffect(() => stop, []);
  const run = (wait: number) => {
    acted.current = true;
    latest.current();
    timer.current = setTimeout(() => run(REPEAT_EVERY_MS), wait);
  };
  return {
    onPointerDown: (event: PointerEvent<HTMLButtonElement>) => {
      if (event.button !== 0) return;
      stop();
      acted.current = false;
      if (event.pointerType === 'touch') timer.current = setTimeout(() => run(REPEAT_EVERY_MS), REPEAT_AFTER_MS);
      else run(REPEAT_AFTER_MS);
    },
    onPointerUp: stop,
    onPointerLeave: stop,
    onPointerCancel: stop,
    onClick: (event: MouseEvent<HTMLButtonElement>) => {
      // Keyboard and screen readers click without a pointer.
      if (!acted.current || event.detail === 0) latest.current();
      acted.current = false;
    },
  };
}

const LONG_PRESS_MS = 450;

/**
 * Props for a button with a second function on a long press. The click that ends a long press is
 * swallowed. Offer the second function in another visible way too.
 */
export function useLongPress(onLongPress: () => void, onClick: () => void) {
  const latest = useRef({ onLongPress, onClick });
  latest.current = { onLongPress, onClick };
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const fired = useRef(false);
  const stop = () => clearTimeout(timer.current);
  useEffect(() => stop, []);
  return {
    onPointerDown: (event: PointerEvent) => {
      if (event.button !== 0) return;
      fired.current = false;
      stop();
      timer.current = setTimeout(() => {
        fired.current = true;
        latest.current.onLongPress();
      }, LONG_PRESS_MS);
    },
    onPointerUp: stop,
    onPointerLeave: stop,
    onPointerCancel: stop,
    onClick: () => {
      if (!fired.current) latest.current.onClick();
      fired.current = false;
    },
  };
}
