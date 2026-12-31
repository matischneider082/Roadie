import { useEffect, useEffectEvent, useLayoutEffect, useRef, type ReactNode, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { useBackCloses } from './back';

/** Where a popover points: an element, or a place on the screen such as a long press. */
export type Anchor = RefObject<HTMLElement | null> | { x: number; y: number };

export interface PopoverProps {
  anchor: Anchor;
  onClose: () => void;
  /** Read aloud. */
  label: string;
  role?: 'dialog' | 'menu';
  className?: string;
  /**
   * Bars that it never covers, as a selector. They may move while it is open: it stays where it opened and gives way
   * to them. Whoever moves them has to render it again.
   */
  keepsFree?: string;
  children: ReactNode;
}

const MARGIN = 12;
const DISTANCE = 8;
/** What the Tab key could stop at. */
const STOPS = 'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), summary, [tabindex]';

const anchorBox = (anchor: Anchor): DOMRect =>
  'x' in anchor ? new DOMRect(anchor.x, anchor.y, 0, 0) : (anchor.current?.getBoundingClientRect() ?? new DOMRect());

/** From where to where the window is free, between bars at its upper and at its lower edge. */
function freeRows(bars: string | undefined): [top: number, bottom: number] {
  let [top, bottom] = [0, innerHeight];
  for (const bar of bars ? document.querySelectorAll(bars) : []) {
    const box = bar.getBoundingClientRect();
    if (box.top + box.bottom < innerHeight) top = Math.max(top, box.bottom);
    else bottom = Math.min(bottom, box.top);
  }
  return [top, bottom];
}

/**
 * A small panel next to what opened it: below if there is room, otherwise above, and always inside
 * the window. It scrolls if it is too tall. A tap anywhere else, Escape, the way back of the phone, or Tab beyond its
 * last control closes it.
 * Render it only while it is open.
 */
export function Popover({ anchor, onClose, label, role = 'dialog', className, keepsFree, children }: PopoverProps) {
  const panel = useRef<HTMLDivElement>(null);
  /** Where it opened, if what opened it may move meanwhile. */
  const opened = useRef<{ middle: number; above: number; below: number }>(null);
  const close = useEffectEvent(onClose);
  useBackCloses(onClose);
  const place = useEffectEvent(() => {
    const element = panel.current;
    if (!element) return;
    const box = anchorBox(anchor);
    const [top, bottom] = freeRows(keepsFree);
    const at = opened.current ?? { middle: box.left + box.width / 2, above: Math.min(box.top, bottom), below: Math.max(box.bottom, top) };
    if (keepsFree) opened.current = at;
    // Without its limit there is nothing to scroll for a moment, and it would forget where it was.
    const scrolled = [element, ...element.querySelectorAll('.scrolls')].map((one) => [one, one.scrollTop] as const);
    element.style.maxHeight = '';
    const width = element.offsetWidth;
    // Rounded up, or half a pixel too little would make it scroll.
    const height = Math.ceil(element.getBoundingClientRect().height);
    const begin = Math.max(at.below, top) + DISTANCE;
    const end = Math.min(at.above, bottom) - DISTANCE;
    const roomBelow = bottom - begin - MARGIN;
    const roomAbove = end - top - MARGIN;
    const isBelow = height <= roomBelow || roomBelow >= roomAbove;
    // What does not fit scrolls, rather than cover the thing it belongs to.
    const shown = Math.min(height, isBelow ? roomBelow : roomAbove);
    const left = at.middle - width / 2;
    // Not beyond the edge at which everything else ends, unless there is hardly any room.
    const edge = innerWidth < width + 200 ? MARGIN : parseFloat(getComputedStyle(element).getPropertyValue('--margin')) || MARGIN;
    element.style.maxHeight = `${shown}px`;
    for (const [one, scrollTop] of scrolled) one.scrollTop = scrollTop;
    element.style.top = `${isBelow ? begin : end - shown}px`;
    element.style.left = `${Math.max(MARGIN, Math.min(left, innerWidth - width - edge))}px`;
  });

  useLayoutEffect(() => {
    place();
    const resized = new ResizeObserver(() => place());
    resized.observe(panel.current!);
    const onResize = () => {
      opened.current = null;
      place();
    };
    window.addEventListener('resize', onResize);
    return () => {
      resized.disconnect();
      window.removeEventListener('resize', onResize);
    };
  }, []);

  useLayoutEffect(() => {
    if (keepsFree) place();
  });

  useEffect(() => {
    const before = document.activeElement;
    panel.current?.focus({ preventScroll: true });
    const isAnchor = (target: Node) => !('x' in anchor) && Boolean(anchor.current?.contains(target));
    /** It hangs at the end of the page. So the key starts from what opened it, and goes on to what stands beside that. */
    const leave = (isBack: boolean) => {
      const at = document.activeElement;
      if (!panel.current?.contains(at)) return;
      const stops = [...panel.current.querySelectorAll<HTMLElement>(STOPS)].filter((one) => one.tabIndex >= 0 && one.getClientRects().length > 0);
      const isLast = at === (isBack ? stops[0] : stops.at(-1)) || (isBack && at === panel.current);
      if (role !== 'menu' && stops.length > 0 && !isLast) return;
      if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
      close();
    };
    // A tap on the opener is left to the opener, which closes too.
    const onPointerDown = (event: globalThis.PointerEvent) => {
      const target = event.target as Node;
      if (!panel.current?.contains(target) && !isAnchor(target)) close();
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Tab') return leave(event.shiftKey);
      // A field in which something was typed puts that back first; see useDraft.
      if (event.key !== 'Escape' || document.activeElement?.hasAttribute('data-typed')) return;
      // Whatever lies below, such as a sheet, stays open.
      event.preventDefault();
      event.stopPropagation();
      close();
    };
    document.addEventListener('pointerdown', onPointerDown, { capture: true });
    document.addEventListener('keydown', onKeyDown, { capture: true });
    const element = panel.current;
    return () => {
      document.removeEventListener('pointerdown', onPointerDown, { capture: true });
      document.removeEventListener('keydown', onKeyDown, { capture: true });
      const kept = !document.activeElement || document.activeElement === document.body || element?.contains(document.activeElement);
      if (kept && before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
    };
  }, []);

  return createPortal(
    <div ref={panel} role={role} aria-label={label} tabIndex={-1} className={`popover scrolls ${className ?? ''}`}>
      {children}
    </div>,
    document.body,
  );
}
