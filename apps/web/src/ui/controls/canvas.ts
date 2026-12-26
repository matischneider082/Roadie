import { useEffect, useRef, type RefObject } from 'react';

export interface CanvasSize {
  width: number;
  height: number;
}

/** A length that the styles decide, in pixels, for code that draws. */
export const lengthOf = (element: Element, token: string): number =>
  parseFloat(getComputedStyle(element).getPropertyValue(token)) || 0;

/**
 * Keeps a canvas as sharp as the screen. `size` is in CSS pixels, and drawing is too: the context
 * is already scaled. `onResize` runs after every change of size, when the canvas is blank, and when
 * a font has arrived, which does not redraw a canvas by itself.
 */
export function useCanvas(onResize?: () => void): { ref: RefObject<HTMLCanvasElement | null>; size: RefObject<CanvasSize> } {
  const ref = useRef<HTMLCanvasElement>(null);
  const size = useRef<CanvasSize>({ width: 0, height: 0 });
  const resized = useRef(onResize);
  resized.current = onResize;
  useEffect(() => {
    const canvas = ref.current!;
    const fit = () => {
      // It may have gone while a font was on its way, or be hidden while the next view is being fetched.
      if (!ref.current || !canvas.isConnected) return;
      const { clientWidth: width, clientHeight: height } = canvas;
      size.current = { width, height };
      canvas.width = Math.round(width * devicePixelRatio);
      canvas.height = Math.round(height * devicePixelRatio);
      canvas.getContext('2d')!.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0);
      resized.current?.();
    };
    const observer = new ResizeObserver(fit);
    observer.observe(canvas);
    // The window can also move to a screen with smaller dots, where the canvas is as large as before.
    let screen: MediaQueryList;
    const onScreen = () => {
      screen?.removeEventListener('change', onScreen);
      screen = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
      screen.addEventListener('change', onScreen);
      fit();
    };
    document.fonts.addEventListener('loadingdone', fit);
    onScreen();
    return () => {
      observer.disconnect();
      screen.removeEventListener('change', onScreen);
      document.fonts.removeEventListener('loadingdone', fit);
    };
  }, []);
  return { ref, size };
}
