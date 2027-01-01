/** Where the keys go while the panel is open. Without a place in it they fall to the studio, where R records. */
import { useEffect, useLayoutEffect, useRef, type KeyboardEvent, type RefObject } from 'react';
import { isKeyboardUser } from '../controls';
import { askFocus, isField } from '../frame/state';
import { askPanel } from '../store';

type Panel = RefObject<HTMLElement | null>;

/** A phone or a tablet: a finger does it all, and there is no program beside the browser. */
export const isTouchDevice = (): boolean => globalThis.matchMedia?.('(pointer: coarse)').matches ?? false;

/** The panel is fetched, so it can come when somebody types elsewhere already. They go on there. */
export const isTypingElsewhere = (): boolean => isField(document.activeElement) && !document.activeElement!.closest('.ask-panel');

/** The field gets them, unless that would push the keyboard of a touchscreen over the page. */
export function startTyping(): void {
  askFocus.set(!isTouchDevice() || isKeyboardUser());
}

/** In a conversation the arrow keys scroll for whoever came by keyboard. Everywhere else they choose the track. */
export function arrowsScroll(event: KeyboardEvent): void {
  if (isKeyboardUser() && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) event.stopPropagation();
}

/** A page begins at its title, unless a field already has them. */
export function useFocusOnTitle(panel: Panel, page: string | null): void {
  useEffect(() => {
    if (!page || isField(document.activeElement)) return;
    const title = panel.current!.querySelector('h2')!;
    title.tabIndex = -1;
    title.focus({ preventScroll: true });
  }, [panel, page]);
}

/**
 * A button can be gone with the tap on it, when a suggestion gives way to its answer. Then the newest part of the
 * conversation has them, and the Tab key goes on from there.
 */
export function useKeptFocus(panel: Panel): void {
  useEffect(() => {
    const element = panel.current!;
    const listening = new AbortController();
    const { signal } = listening;
    let last: HTMLElement | null = null;
    const isThere = (one: HTMLElement) => one.isConnected && !one.matches(':disabled');
    element.addEventListener('focusin', (event) => (last = event.target as HTMLElement), { signal });
    element.addEventListener(
      'focusout',
      ({ target }) => {
        // Whoever goes elsewhere leaves something behind that is still there. The browser says so before it takes
        // the element away, so look when that is done.
        queueMicrotask(() => {
          if (last && last === target && isThere(last)) last = null;
        });
      },
      { signal },
    );
    const watcher = new MutationObserver(() => {
      if (!last || isThere(last)) return;
      const { activeElement } = document;
      const isLost = !activeElement || activeElement === document.body || activeElement === last;
      last = null;
      if (!isLost) return;
      const next = ['[data-newest]', '.ask-talk', 'h2'].map((one) => element.querySelector<HTMLElement>(one)).find(Boolean);
      next?.focus({ preventScroll: true });
    });
    watcher.observe(element, { childList: true, subtree: true, attributes: true, attributeFilter: ['disabled'] });
    return () => {
      listening.abort();
      watcher.disconnect();
    };
  }, [panel]);
}

/** When the panel is closed, what opened it has them again. */
export function useFocusBack(panel: Panel): void {
  const opener = useRef<Element | null>(null);
  useLayoutEffect(() => {
    const element = panel.current!;
    opener.current ??= document.activeElement;
    return () => {
      const { activeElement } = document;
      // Still open: it is only taken apart to be put together for another size of the window.
      if (askPanel.get() || (activeElement !== document.body && !element.contains(activeElement))) return;
      const isLeft = opener.current?.isConnected && opener.current !== document.body;
      (isLeft ? (opener.current as HTMLElement) : document.querySelector<HTMLElement>('.roadie-button'))?.focus({ preventScroll: true });
    };
  }, [panel]);
}
