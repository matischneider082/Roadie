const px = (length: string): number => parseFloat(length) || 0;

/** Moves something into the sight of its box. `scrollIntoView` would move everything around the box as well. */
export function reveal(box: HTMLElement, one: Element | null): void {
  if (!one) return;
  const [inner, outer] = [one.getBoundingClientRect(), box.getBoundingClientRect()];
  const { scrollPaddingLeft, scrollPaddingRight, scrollPaddingTop, scrollPaddingBottom } = getComputedStyle(box);
  const missing = (start: number, end: number) => Math.min(0, start) || Math.max(0, end);
  box.scrollBy(
    missing(inner.left - outer.left - px(scrollPaddingLeft), inner.right - outer.right + px(scrollPaddingRight)),
    missing(inner.top - outer.top - px(scrollPaddingTop), inner.bottom - outer.bottom + px(scrollPaddingBottom)),
  );
}
