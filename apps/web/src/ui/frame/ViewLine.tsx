import type { ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { createStore } from '../store';

const place = createStore<HTMLElement | null>(null);
const hold = (element: HTMLElement | null) => place.set(element);

/** In the second line, between the views and the tuner. */
export const ViewLinePlace = () => <div ref={hold} className="view-line" />;

/**
 * What belongs to the view that is open, in the second line of the frame: put it around the words, wherever in the view
 * that is. It begins where the right half of the view does, below "Cycle".
 */
export function ViewLine({ children }: { children: ReactNode }) {
  const element = place.use();
  return element && createPortal(children, element);
}
