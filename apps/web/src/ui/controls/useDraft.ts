import { useEffect, useLayoutEffect, useRef, useState, type ChangeEvent, type FocusEvent, type KeyboardEvent } from 'react';

/** The keyboard on a screen covers half of it, and goes only when the field loses the focus. */
const isTypedOnScreen = (): boolean => matchMedia('(pointer: coarse)').matches;

/**
 * Props for a text field that is taken over when the user is done: with Enter, by leaving it, or
 * when it disappears because a tap outside closed its panel. Escape puts back what was there. `commit` ignores text it
 * cannot use; when it answers `false`, that text stays after Enter to be typed again.
 *
 *     <input {...useDraft(song.name, rename)} aria-label="Song name" />
 */
export function useDraft(value: string, commit: (text: string) => void | false) {
  const [typed, setTyped] = useState<string | null>(null);
  const latest = useRef({ typed, commit });
  latest.current = { typed, commit };
  /** All of it is marked once the new text stands there, so that what is typed next takes its place. */
  const [marks, markAll] = useState(0);
  const field = useRef<HTMLInputElement | null>(null);
  useLayoutEffect(() => {
    if (marks) field.current?.select();
  }, [marks]);
  const forget = () => {
    latest.current.typed = null;
    setTyped(null);
  };
  /** Whether the text was of use. */
  const take = (): boolean => {
    const { typed: text, commit: use } = latest.current;
    forget();
    return text === null || use(text) !== false;
  };
  useEffect(() => () => void take(), []);
  return {
    value: typed ?? value,
    autoComplete: 'off',
    /** Read by the panel around it: the first Escape is for the field. */
    'data-typed': typed !== null || undefined,
    onFocus: (event: FocusEvent<HTMLInputElement>) => event.currentTarget.select(),
    onChange: (event: ChangeEvent<HTMLInputElement>) => setTyped(event.currentTarget.value),
    onBlur: () => void take(),
    onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => {
      const isBack = event.key === 'Escape' && latest.current.typed !== null;
      if (event.key !== 'Enter' && !isBack) return;
      field.current = event.currentTarget;
      if (isBack) {
        // Whatever the field stands in stays open.
        event.preventDefault();
        forget();
      } else {
        const text = latest.current.typed;
        if (!take()) setTyped(text);
        else if (isTypedOnScreen()) return field.current.blur();
      }
      // The focus stays, or the next letters would be commands.
      markAll((count) => count + 1);
    },
  };
}
