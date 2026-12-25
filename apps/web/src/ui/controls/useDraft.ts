import { useEffect, useRef, useState, type ChangeEvent, type FocusEvent, type KeyboardEvent } from 'react';

/**
 * Props for a text field that is taken over when the user is done: with Enter, by leaving it, or
 * when it disappears because a tap outside closed its panel. `commit` ignores text it cannot use.
 *
 *     <input {...useDraft(song.name, rename)} aria-label="Song name" />
 */
export function useDraft(value: string, commit: (text: string) => void) {
  const [typed, setTyped] = useState<string | null>(null);
  const latest = useRef({ typed, commit });
  latest.current = { typed, commit };
  const finish = () => {
    const { typed: text, commit: take } = latest.current;
    latest.current.typed = null;
    setTyped(null);
    if (text !== null) take(text);
  };
  useEffect(() => () => finish(), []);
  return {
    value: typed ?? value,
    autoComplete: 'off',
    onFocus: (event: FocusEvent<HTMLInputElement>) => event.currentTarget.select(),
    onChange: (event: ChangeEvent<HTMLInputElement>) => setTyped(event.currentTarget.value),
    onBlur: finish,
    onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => {
      if (event.key === 'Enter') event.currentTarget.blur();
    },
  };
}
