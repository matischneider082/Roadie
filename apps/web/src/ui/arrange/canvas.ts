/** A canvas that is as sharp as the screen and only drawn when something changed. */
import { useCallback, useEffect, useRef, type RefObject } from 'react';
import { useFrame, type FrameCallback } from '../../core/react';
import { HAND, palette, READ } from '../controls/palette';

export interface Painter {
  /** Called when the element gets a size, in CSS pixels. */
  resize(width: number, height: number): void;
  /** Runs before every screen refresh. Returns true to have `draw` called. */
  frame(...args: Parameters<FrameCallback>): boolean;
  /** What was there is still there, and the canvas is clear glass: the enamel of the window lies behind it. */
  draw(ctx: CanvasRenderingContext2D): void;
}

export function useCanvas(canvas: RefObject<HTMLCanvasElement | null>, painter: Painter): void {
  const stale = useRef(true);
  const fitted = useRef({ width: 0, height: 0, ratio: 0 });

  const fit = useCallback(() => {
    const element = canvas.current;
    const box = element?.parentElement;
    if (!element || !box) return;
    const { clientWidth: width, clientHeight: height } = box;
    const ratio = window.devicePixelRatio || 1;
    fitted.current = { width, height, ratio };
    element.width = Math.round(width * ratio);
    element.height = Math.round(height * ratio);
    element.style.width = `${width}px`;
    element.style.height = `${height}px`;
    painter.resize(width, height);
    // Setting the size clears the canvas: draw now, before the browser shows it empty.
    paint(element, painter, ratio);
  }, [canvas, painter]);

  useEffect(() => {
    const observer = new ResizeObserver(fit);
    observer.observe(canvas.current!.parentElement!);
    fit();
    const stopFonts = whenFontsChange(() => (stale.current = true));
    return () => {
      stopFonts();
      observer.disconnect();
    };
  }, [canvas, fit]);

  useFrame((...args) => {
    // On another screen the pixels are of another size, while the element's size stays the same.
    if (fitted.current.ratio !== (window.devicePixelRatio || 1)) fit();
    const changed = painter.frame(...args);
    if ((changed || stale.current) && canvas.current) {
      stale.current = false;
      paint(canvas.current, painter, fitted.current.ratio);
    }
  });
}

function paint(element: HTMLCanvasElement, painter: Painter, ratio: number): void {
  const ctx = element.getContext('2d')!;
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  painter.draw(ctx);
}

export const labelFont = (px: number, weight = 600): string => `${weight} ${px}px ${HAND}`;

const fontListeners = new Set<() => void>();

/**
 * A page loads a font when an element uses it, but nobody waits for it on behalf of a canvas: text drawn or
 * measured before that is in the wrong one. Returns how to stop listening.
 */
export function whenFontsChange(listener: () => void): () => void {
  fontListeners.add(listener);
  return () => fontListeners.delete(listener);
}
if (globalThis.document?.fonts) {
  document.fonts.addEventListener('loadingdone', () => fontListeners.forEach((listener) => listener()));
  for (const font of [labelFont(18, 500), labelFont(18), `400 18px ${READ}`]) void document.fonts.load(font);
}

/** A crisp vertical line, one physical pixel or more wide. */
export const crisp = (x: number): number => {
  const ratio = window.devicePixelRatio || 1;
  return Math.round(x * ratio) / ratio;
};

const widths = new Map<string, number>();
whenFontsChange(() => widths.clear());
/** `text`, shortened with an ellipsis to fit. Empty when not even two letters do. Uses the current font. */
export function fitText(ctx: CanvasRenderingContext2D, text: string, room: number): string {
  const measure = (s: string) => {
    const key = `${ctx.font}|${s}`;
    let width = widths.get(key);
    if (width === undefined) {
      if (widths.size > 4000) widths.clear();
      widths.set(key, (width = ctx.measureText(s).width));
    }
    return width;
  };
  if (measure(text) <= room) return text;
  let low = 0;
  let high = text.length;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (measure(`${text.slice(0, middle).trimEnd()}…`) <= room) low = middle;
    else high = middle - 1;
  }
  return low >= 2 ? `${text.slice(0, low).trimEnd()}…` : '';
}

/** A label that follows a finger: what is being dragged, and where to. */
export function drawBubble(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, width: number): void {
  ctx.font = labelFont(18, 500);
  const w = ctx.measureText(text).width + 24;
  const left = Math.max(6, Math.min(width - w - 6, x));
  ctx.fillStyle = palette.touch;
  ctx.beginPath();
  ctx.roundRect(left, y, w, 34, 8);
  // The one soft shadow of whatever lies on top, or it would melt into a selected region.
  ctx.shadowColor = 'rgb(8 11 10 / 0.6)';
  ctx.shadowBlur = 16 * (window.devicePixelRatio || 1);
  ctx.fill();
  ctx.shadowColor = 'transparent';
  ctx.shadowBlur = 0;
  ctx.fillStyle = palette.ivory;
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  ctx.fillText(text, left + 12, y + 18);
}

/** A box that is being drawn to select what it touches, from one corner to the other. */
export interface Marquee {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}
export function drawMarquee(ctx: CanvasRenderingContext2D, { x0, y0, x1, y1 }: Marquee): void {
  const box = [Math.min(x0, x1), Math.min(y0, y1), Math.abs(x1 - x0), Math.abs(y1 - y0)] as const;
  ctx.fillStyle = 'rgb(241 236 224 / 0.1)';
  ctx.fillRect(...box);
  ctx.strokeStyle = palette.ivory;
  ctx.lineWidth = 1.5;
  ctx.strokeRect(...box);
}
