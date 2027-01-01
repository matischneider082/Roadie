/** How a pad is pressed: by a finger or a foot, and with the number that stands on it. */
import { useEffect, useEffectEvent, useRef, type MouseEvent, type PointerEvent } from 'react';
import { useJam } from '../../core/react';
import { isCovered, isField, singleKeys } from '../frame/state';
import { whyStopped } from './logic';

/** Where the page can be moved, a finger may have come for that, and nobody knows until it leaves. */
function mayScroll(pad: Element): boolean {
  if (getComputedStyle(pad).touchAction === 'none') return false;
  for (let around = pad.parentElement; around; around = around.parentElement) {
    if (around.scrollHeight > around.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(around).overflowY)) return true;
  }
  return false;
}

/** The beat is when the finger lands, not when it leaves, so a pad acts then. `at` is that moment in milliseconds. */
export function usePress(act: (at: number) => void) {
  const hasActed = useRef(false);
  return {
    onPointerDown: (event: PointerEvent<HTMLButtonElement>) => {
      hasActed.current = false;
      const pad = event.currentTarget;
      if (event.button !== 0 || pad.disabled || (event.pointerType === 'touch' && mayScroll(pad))) return;
      hasActed.current = true;
      act(event.timeStamp);
    },
    onClick: (event: MouseEvent<HTMLButtonElement>) => {
      // One from the keyboard has no finger before it.
      if (event.detail === 0 || !hasActed.current) act(event.timeStamp);
      hasActed.current = false;
    },
  };
}

/** The numbers on the pads press them. Here they never lead to another view, also where no pad has one. */
export function useNumberKeys(press?: (index: number) => void): void {
  const jam = useJam();
  const onKeyDown = useEffectEvent((event: KeyboardEvent) => {
    if (event.ctrlKey || event.metaKey || event.altKey || singleKeys.get() === 'off' || isField(event.target) || !/^[1-9]$/.test(event.key)) return;
    // The frame listens later, on the way back up, and leaves alone what has been dealt with.
    event.preventDefault();
    const isBehind = isCovered() || document.querySelector('.sheet-layer') !== null || whyStopped(jam) !== null;
    if (!event.repeat && !isBehind) press?.(Number(event.key) - 1);
  });
  useEffect(() => {
    const listener = (event: KeyboardEvent) => onKeyDown(event);
    window.addEventListener('keydown', listener, { capture: true });
    return () => window.removeEventListener('keydown', listener, { capture: true });
  }, []);
}
