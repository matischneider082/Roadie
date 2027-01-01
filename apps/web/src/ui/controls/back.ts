/**
 * The way back of a phone, or of the browser, closes what lies over the view, the last thing first, and leads out of
 * Roadie only when nothing is open. For that every such layer has a step in the browser's history. A step is made while
 * the tap that opened the layer still counts, because browsers pass over those that a page makes by itself.
 */
import { useEffectEvent, useLayoutEffect } from 'react';

/** What closes each layer, the last one on top. */
const layers: (() => void)[] = [];
/** The fragments of links that have been dealt with. */
const dropped = new Set<string>();
let isListening = false;
let isDue = false;
/** On the way back over steps that no layer needs any more. */
let isGoing = false;

/** How many steps lead to where the history stands. Undefined where nothing was counted yet, as after a link. */
const steps = (): number | undefined => (history.state as { layers?: number } | null)?.layers;
const mark = (how: 'pushState' | 'replaceState', count: number): void => history[how]({ ...(history.state as object | null), layers: count }, '');
const clearFragment = (): void => history.replaceState(history.state, '', location.pathname + location.search);

/** As many steps as layers, a moment later, so that what one layer leads to takes over its step. */
function followSoon(): void {
  if (isDue) return;
  isDue = true;
  setTimeout(() => {
    isDue = false;
    if (isGoing) return;
    if (steps() === undefined) mark('replaceState', 0);
    try {
      for (let count = steps()!; count < layers.length; ) mark('pushState', ++count);
    } catch {
      // A browser may refuse after a hundred steps in half a minute. The way back then leads further than it should.
    }
    const spare = steps()! - layers.length;
    if (spare <= 0) return;
    isGoing = true;
    history.go(-spare);
  });
}

function onPopState(): void {
  const count = steps();
  // A step made earlier still has the address of its time.
  if (count !== undefined && dropped.has(location.hash)) clearFragment();
  // A link that is opened here is a new place in the history, not a way back.
  if (!isGoing && count !== undefined) for (const close of layers.slice(count).reverse()) close();
  isGoing = false;
  followSoon();
}

function listen(): void {
  if (isListening) return;
  isListening = true;
  addEventListener('popstate', onPopState);
}

/** For a layer that covers the view, for as long as `isOpen`. */
export function useBackCloses(onClose: () => void, isOpen = true): void {
  const close = useEffectEvent(onClose);
  useLayoutEffect(() => {
    if (!isOpen) return;
    const layer = () => close();
    listen();
    layers.push(layer);
    followSoon();
    return () => {
      layers.splice(layers.indexOf(layer), 1);
      followSoon();
    };
  }, [isOpen]);
}

/** The same as an element. It stands in front of the layer, so that whatever opens inside comes after it. */
export function BackCloses({ onClose }: { onClose: () => void }): null {
  useBackCloses(onClose);
  return null;
}

/** Takes what a link carried out of the address, for good. */
export function dropFragment(): void {
  dropped.add(location.hash);
  clearFragment();
}

// After a reload nothing is open, and the steps are still there.
if (typeof history === 'object' && steps()) {
  listen();
  followSoon();
}
