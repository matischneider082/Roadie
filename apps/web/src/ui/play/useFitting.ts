import { useCallback, useLayoutEffect, useRef, type RefObject } from 'react';

/** A name in big letters takes the largest of these that fits, stepping down cleanly for narrow phones. */
const STEPS = [104, 92, 80, 76, 68, 56, 54, 46, 38, 32, 28, 24];

/** Gives a heading that stands in one line the largest size its place allows, up to what the styles say. */
export function useFitting(text: string): RefObject<HTMLHeadingElement | null> {
  const ref = useRef<HTMLHeadingElement>(null);
  const fit = useCallback(() => {
    const element = ref.current;
    if (!element) return;
    element.style.fontSize = '';
    const most = parseFloat(getComputedStyle(element).fontSize);
    for (const size of STEPS) {
      if (size > most) continue;
      element.style.fontSize = `${size}px`;
      if (element.scrollWidth <= element.clientWidth) return;
    }
  }, []);
  useLayoutEffect(fit, [fit, text]);
  useLayoutEffect(() => {
    const observer = new ResizeObserver(fit);
    observer.observe(ref.current!.parentElement!);
    document.fonts.addEventListener('loadingdone', fit);
    return () => {
      observer.disconnect();
      document.fonts.removeEventListener('loadingdone', fit);
    };
  }, [fit]);
  return ref;
}
