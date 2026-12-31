import { useLayoutEffect, type RefObject } from 'react';
import { isKeyboardUser } from '../controls';

/** Somebody had walked to a name in the row that is gone. */
let wasThere = false;

/**
 * Create has the names of the views in a row of its own. Whoever opens one with the keyboard goes on in the new row,
 * from the name of the view that is open now: `here` finds it.
 */
export function useViewNames(row: RefObject<HTMLElement | null>, here: string): void {
  useLayoutEffect(() => {
    const element = row.current!;
    if (wasThere) element.querySelector<HTMLElement>(here)?.focus();
    wasThere = false;
    // This runs before the row is taken away, and the focus with it.
    return () => {
      wasThere = isKeyboardUser() && element.contains(document.activeElement);
    };
  }, [row, here]);
}
