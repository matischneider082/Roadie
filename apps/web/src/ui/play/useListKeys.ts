import { useState, type FocusEvent, type KeyboardEvent } from 'react';

const STEPS: Readonly<Record<string, (at: number, all: readonly HTMLElement[]) => number>> = {
  ArrowRight: (at, { length }) => Math.min(at + 1, length - 1),
  ArrowLeft: (at) => Math.max(at - 1, 0),
  ArrowDown: (at, all) => across(at, all, 1),
  ArrowUp: (at, all) => across(at, all, -1),
  Home: () => 0,
  End: (_, { length }) => length - 1,
};

/** The nearest one in the next row, or the same one where there is none. */
function across(at: number, all: readonly HTMLElement[], way: 1 | -1): number {
  const here = document.activeElement!.getBoundingClientRect();
  const ahead = all
    .map((one, i) => ({ i, ...one.getBoundingClientRect().toJSON() as DOMRect }))
    .filter(({ top }) => (top - here.top) * way > 1)
    .sort((a, b) => (a.top - b.top) * way || Math.abs(a.left - here.left) - Math.abs(b.left - here.left));
  return ahead[0]?.i ?? at;
}

/**
 * Lets a list of buttons with a `data-id` each be one stop for the Tab key: the last one in focus, or else the one that
 * is on. The arrow keys go from one to the next while the focus is inside, also after a tap, or they would change the track.
 */
export function useListKeys(ids: readonly string[], current: string) {
  const [last, setLast] = useState<string | null>(null);
  const onFocus = ({ target }: FocusEvent<HTMLElement>) => target.dataset.id !== undefined && setLast(target.dataset.id);
  const onBlur = ({ currentTarget, relatedTarget }: FocusEvent<HTMLElement>) => currentTarget.contains(relatedTarget) || setLast(null);
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const all = [...event.currentTarget.querySelectorAll<HTMLElement>('[data-id]:enabled')];
    const step = STEPS[event.key];
    const focused = document.activeElement!;
    // A menu or a field that opens from the list lies elsewhere in the page and has the arrow keys for itself.
    const isInside = event.currentTarget.contains(focused);
    if (!step || !isInside || all.length === 0 || event.ctrlKey || event.metaKey || event.altKey) return;
    event.preventDefault();
    event.stopPropagation();
    // The keyboard leads from here on, so Enter is for the one in focus.
    document.documentElement.toggleAttribute('data-keyboard', true);
    // From a button between them, such as the one for more, it goes on from the one before it.
    const at = all.findLastIndex((one) => !(focused.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING));
    all[step(at, all)]?.focus();
  };
  return { stop: [last, current].find((id) => id !== null && ids.includes(id)) ?? ids[0], keys: { onFocus, onBlur, onKeyDown } };
}
