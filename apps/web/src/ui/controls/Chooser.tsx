import { useState, type FocusEvent, type KeyboardEvent } from 'react';
import { isKeyboardUser } from './keyboard';

export interface Option<T> {
  value: T;
  label: string;
  disabled?: boolean;
  /** It and those after it stand at the other end of the line. */
  apart?: boolean;
}

export interface ChooserProps<T> {
  /** Read aloud; put a visible heading next to the words if they need one. */
  label: string;
  options: readonly Option<T>[];
  value: T;
  onChange: (value: T) => void;
  /** `large` for the views, `dense` where many stand in a row. */
  size?: 'normal' | 'large' | 'dense';
  /** For words that take the page away with them: the arrow keys only go along, and Enter or Space chooses. */
  byEnter?: boolean;
  className?: string;
}

/** Where you are, in one line of words: the chosen one is ivory with a line under it. Arrow keys move between them. */
export function Chooser<T extends string | number>(props: ChooserProps<T>) {
  const { label, options, value, onChange, size = 'normal', byEnter = false, className } = props;
  /** Gone along to, but not chosen. */
  const [reached, setReached] = useState<T | null>(null);
  const from = reached ?? value;

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!step || !isKeyboardUser()) return;
    event.preventDefault();
    event.stopPropagation();
    const usable = options.filter((option) => !option.disabled);
    const at = usable.findIndex((option) => option.value === from);
    const next = usable[(at + step + usable.length) % usable.length];
    if (!next) return;
    if (byEnter) setReached(next.value);
    else onChange(next.value);
    event.currentTarget.querySelector<HTMLElement>(`[data-value="${next.value}"]`)?.focus();
  };

  // Whoever comes back begins with the chosen one again.
  const onBlur = (event: FocusEvent<HTMLDivElement>) => {
    if (!event.currentTarget.contains(event.relatedTarget)) setReached(null);
  };

  const isNowhere = options.every((option) => option.value !== from);
  return (
    <div role="radiogroup" aria-label={label} className={['chooser', size, className].filter(Boolean).join(' ')} onKeyDown={onKeyDown} onBlur={onBlur}>
      {options.map((option, i) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          data-value={option.value}
          data-apart={option.apart || undefined}
          aria-checked={option.value === value}
          tabIndex={option.value === from || (isNowhere && i === 0) ? 0 : -1}
          disabled={option.disabled}
          onClick={() => onChange(option.value)}
        >
          <span>{option.label}</span>
        </button>
      ))}
    </div>
  );
}
