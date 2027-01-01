import { useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { DoubleTap, FaderDrag, snap } from './drag';
import { isKeyboardUser } from './keyboard';
import { usePresses } from './usePresses';

export interface SlideOptions {
  value: number;
  min: number;
  max: number;
  /** Values snap to multiples of this. */
  step?: number;
  /** A double tap, Backspace or Delete goes back to this. */
  defaultValue?: number;
  orientation: 'vertical' | 'horizontal';
  /** Pixels a finger travels for the whole range. Normally the size of the element. */
  travel?: number;
  disabled?: boolean;
  onChange: (value: number) => void;
  onEnd?: () => void;
  /** A touch that did not move. True if that was all it was for, so that it does not count towards a double tap. */
  onTap?: (event: PointerEvent<HTMLElement>) => boolean;
}

/**
 * How a finger or the keyboard changes a value: the common part of `Fader` and `Knob`. Give `pointer` to the
 * element that is dragged and `keys` to the one with the role of a slider; they may be the same.
 */
export function useSlide(options: SlideOptions) {
  const { value, min, max, step, defaultValue, orientation, travel, disabled, onChange, onEnd, onTap } = options;
  const drag = useRef<{ pointer: number; motion: FaderDrag; x: number; y: number; from: number; moved: boolean } | null>(null);
  const taps = useRef(new DoubleTap());
  const [dragging, setDragging] = useState(false);
  const { isMoving, press, release, finish } = usePresses(onEnd);

  const change = (next: number) => {
    const snapped = snap(next, step, min, max);
    if (snapped !== value) onChange(snapped);
  };

  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    if (disabled || drag.current || event.button !== 0) return;
    finish();
    event.currentTarget.setPointerCapture(event.pointerId);
    const box = event.currentTarget.getBoundingClientRect();
    const length = travel ?? (orientation === 'vertical' ? box.height : box.width);
    const { clientX: x, clientY: y } = event;
    const motion = new FaderDrag(value, x, y, { min, max, length, orientation });
    drag.current = { pointer: event.pointerId, motion, x, y, from: value, moved: false };
    setDragging(true);
  };
  const onPointerMove = (event: PointerEvent<HTMLElement>) => {
    const active = drag.current;
    if (active?.pointer !== event.pointerId) return;
    if (!active.moved) {
      const [dx, dy] = [Math.abs(event.clientX - active.x), Math.abs(event.clientY - active.y)];
      if (Math.hypot(dx, dy) <= 4) return;
      // On a phone a finger that sets off sideways wants the next pedal, not another value.
      if (orientation === 'vertical' && dx > 1.5 * dy && event.currentTarget.closest('[data-swipes]')) {
        drag.current = null;
        setDragging(false);
        event.currentTarget.releasePointerCapture(event.pointerId);
        return;
      }
      active.moved = true;
    }
    change(active.motion.move(event.clientX, event.clientY));
  };
  /** The browser took the finger to move the page with it, so it never meant this. Of one that rests nothing more is heard. */
  const onPointerCancel = (event: PointerEvent<HTMLElement>) => {
    const active = drag.current;
    if (active?.pointer !== event.pointerId) return;
    drag.current = null;
    setDragging(false);
    change(active.from);
    onEnd?.();
  };
  const onLostPointerCapture = (event: PointerEvent<HTMLElement>) => {
    const active = drag.current;
    if (active?.pointer !== event.pointerId) return;
    drag.current = null;
    setDragging(false);
    const { clientX: x, clientY: y, timeStamp } = event;
    const isDone = !active.moved && onTap?.(event);
    if (!active.moved && !isDone && defaultValue !== undefined && taps.current.tap(x, y, timeStamp)) change(defaultValue);
    onEnd?.();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    // After a tap or click Up and Down go on to mean the tracks, and Delete what is selected. The others mean nothing else.
    const isOurs = isKeyboardUser() || /^(ArrowLeft|ArrowRight|PageUp|PageDown|Home|End)$/.test(event.key);
    if (disabled || event.altKey || event.ctrlKey || event.metaKey || !isOurs) return finish();
    const small = step ?? (max - min) / 100;
    const large = Math.max(small, (max - min) / 10);
    const next = {
      ArrowUp: value + small,
      ArrowRight: value + small,
      ArrowDown: value - small,
      ArrowLeft: value - small,
      PageUp: value + large,
      PageDown: value - large,
      Home: min,
      End: max,
      Backspace: defaultValue,
      Delete: defaultValue,
    }[event.key];
    if (next === undefined) return finish();
    // The arrows also change the track and must not do both.
    event.preventDefault();
    event.stopPropagation();
    press();
    change(next);
  };

  return {
    dragging,
    /** By a finger or with the keys, and for a moment after them. */
    turning: dragging || isMoving,
    pointer: { onPointerDown, onPointerMove, onPointerCancel, onLostPointerCapture },
    keys: { onKeyDown, onKeyUp: release, onBlur: finish },
  };
}
