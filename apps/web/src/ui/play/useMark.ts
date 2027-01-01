import { useState, type FocusEvent, type KeyboardEvent } from 'react';
import { isKeyboardUser } from '../controls';

/** Where the arrow keys go. */
export const WAYS: Record<string, readonly [across: number, down: number]> = {
  ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1],
};
/** The finger that Enter puts down. Real ones count up from 1. */
export const ENTER = 0;

interface Marked {
  move: (across: number, down: number) => void;
  play: () => void;
  stop: () => void;
}

/**
 * For an instrument that was reached with the Tab key: the arrows move a mark over it, and Enter plays what is marked for
 * as long as it is held. After a touch the same keys go on meaning what they mean in the rest of the app.
 */
export function useMark({ move, play, stop }: Marked) {
  const [isOn, setOn] = useState(false);
  const end = () => {
    stop();
    setOn(false);
  };
  return {
    isOn,
    listeners: {
      tabIndex: 0,
      onFocus: () => setOn(isKeyboardUser()),
      onBlur: (_: FocusEvent) => end(),
      onKeyDown: (event: KeyboardEvent) => {
        if (!isKeyboardUser() || event.ctrlKey || event.metaKey || event.altKey) return;
        const way = WAYS[event.key];
        if (way) move(...way);
        else if (event.key !== 'Enter') return;
        else if (!event.repeat) play();
        event.preventDefault();
      },
      onKeyUp: (event: KeyboardEvent) => event.key === 'Enter' && stop(),
    },
  };
}
