import { useEffect, useRef, useState } from 'react';

/** Presses that follow each other within this belong together. */
const REST_MS = 800;

/**
 * Keys that change a value are one movement, as a drag is, and so one step to undo: from the first press until the hand has
 * rested for a moment. Call `press` and `release` for those keys, and `finish` when anything else begins.
 */
export function usePresses(onEnd: (() => void) | undefined) {
  const [isMoving, setMoving] = useState(false);
  const moving = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const end = useRef(onEnd);
  end.current = onEnd;
  const [hand] = useState(() => {
    const finish = () => {
      clearTimeout(timer.current);
      if (!moving.current) return;
      moving.current = false;
      setMoving(false);
      end.current?.();
    };
    return {
      press: () => {
        clearTimeout(timer.current);
        moving.current = true;
        setMoving(true);
      },
      /** A key that is held may take its time until it repeats, so only this starts the rest. */
      release: () => {
        clearTimeout(timer.current);
        timer.current = setTimeout(finish, REST_MS);
      },
      finish,
    };
  });
  // The view may change with the next key.
  useEffect(() => hand.finish, [hand]);
  return { isMoving, ...hand };
}
