import { useCallback, useLayoutEffect, useRef, type RefObject } from 'react';

/** The patch name takes the largest of these that fits. Only a few sizes, as in the desktop app. */
const STEPS = [36, 32, 28, 24, 20, 18, 16, 15];

/** To a fraction of a pixel, because that is enough for three dots to take the place of the last letters. */
function fits(heading: HTMLElement): boolean {
  const words = document.createRange();
  words.selectNodeContents(heading);
  const { paddingLeft, paddingRight, borderLeftWidth, borderRightWidth } = getComputedStyle(heading);
  // Not `clientWidth`, which is rounded: a display only as wide as its words would be too narrow for them.
  const room = [paddingLeft, paddingRight, borderLeftWidth, borderRightWidth]
    .reduce((left, edge) => left - parseFloat(edge), heading.getBoundingClientRect().width);
  return words.getBoundingClientRect().width <= room + 0.02;
}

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
      if (fits(element)) return;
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
