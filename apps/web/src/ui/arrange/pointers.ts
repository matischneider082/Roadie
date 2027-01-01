/** Connects an element's pointer and wheel events to `Gestures`. */
import { useEffect, type RefObject } from 'react';
import { isLarger } from '../larger';
import { Gestures, type GestureHandlers, type PointerKind, type Point2 } from './gestures';

export interface SurfaceHandlers extends GestureHandlers {
  /** `zoom` is set for ctrl + wheel and for a pinch on a touchpad. */
  wheel?(at: Point2, dx: number, dy: number, zoom: boolean): void;
  hover?(at: Point2 | null): void;
}

const LINE_PX = 40;

/**
 * The element takes over every pointer that lands on it, wherever it goes. `onGestures` receives the
 * recogniser, for cancelling a drag from outside.
 */
export function usePointers(
  target: RefObject<HTMLElement | null>,
  handlers: SurfaceHandlers,
  gestures?: RefObject<Gestures | null>,
): void {
  useEffect(() => {
    const element = target.current!;
    const machine = new Gestures(handlers);
    if (gestures) gestures.current = machine;
    const place = (event: MouseEvent): Point2 => {
      const box = element.getBoundingClientRect();
      return { x: event.clientX - box.left, y: event.clientY - box.top };
    };
    const down = (event: PointerEvent) => {
      if (event.pointerType === 'mouse' && event.button !== 0) return;
      // Keeps a mouse from selecting text, but also from moving the focus: do that by hand.
      event.preventDefault();
      (document.activeElement as HTMLElement | null)?.blur();
      element.setPointerCapture(event.pointerId);
      const kind = event.pointerType as PointerKind;
      const { pointerId: id, shiftKey: shift } = event;
      // On a Mac the Command key does this, because a click with Ctrl is a right-click there.
      const ctrl = event.ctrlKey || event.metaKey;
      machine.down({ id, kind, shift, ctrl, ...place(event) }, event.timeStamp);
    };
    const move = (event: PointerEvent) => {
      const at = place(event);
      if (machine.active) machine.move(event.pointerId, at.x, at.y, event.timeStamp);
      if (event.pointerType === 'mouse') handlers.hover?.(at);
    };
    const up = (event: PointerEvent) => machine.up(event.pointerId, event.timeStamp);
    const lost = (event: PointerEvent) => machine.up(event.pointerId, event.timeStamp, true);
    const leave = () => handlers.hover?.(null);
    const wheel = (event: WheelEvent) => {
      if (isLarger()) return;
      event.preventDefault();
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? LINE_PX : 1;
      const [dx, dy] = event.shiftKey && event.deltaX === 0 ? [event.deltaY, 0] : [event.deltaX, event.deltaY];
      handlers.wheel?.(place(event), dx * unit, dy * unit, event.ctrlKey || event.metaKey);
    };
    const menu = (event: Event) => event.preventDefault();
    element.addEventListener('pointerdown', down);
    element.addEventListener('pointermove', move);
    element.addEventListener('pointerup', up);
    element.addEventListener('pointercancel', lost);
    element.addEventListener('lostpointercapture', lost);
    element.addEventListener('pointerleave', leave);
    element.addEventListener('wheel', wheel, { passive: false });
    element.addEventListener('contextmenu', menu);
    return () => {
      machine.reset();
      if (gestures) gestures.current = null;
      element.removeEventListener('pointerdown', down);
      element.removeEventListener('pointermove', move);
      element.removeEventListener('pointerup', up);
      element.removeEventListener('pointercancel', lost);
      element.removeEventListener('lostpointercapture', lost);
      element.removeEventListener('pointerleave', leave);
      element.removeEventListener('wheel', wheel);
      element.removeEventListener('contextmenu', menu);
    };
  }, [target, handlers, gestures]);
}

/** Wheel notches come in hundreds of pixels, touchpad pinches in single ones; both should feel even. */
export const wheelZoom = (dy: number): number => Math.exp(-Math.max(-160, Math.min(160, dy)) * 0.0028);
