import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { usePress } from './press';

interface PadProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'onClick'> {
  /** What stands over the word: a glyph, a lamp or a number. */
  sign: ReactNode;
  /** Under the word, such as what Undo takes back. */
  detail?: ReactNode;
  onPress: (at: number) => void;
}

/**
 * A word that can be hit without looking. Those of one row stand on one line; see `.ctrl-row`. One with nothing to do keeps
 * the focus, because a footswitch may send Enter, and Enter on nothing means the start of the song.
 */
export function Pad({ sign, detail, disabled, onPress, className, children, ...rest }: PadProps) {
  const press = usePress((at) => {
    if (!disabled) onPress(at);
  });
  return (
    <button
      type="button"
      {...rest}
      {...press}
      aria-disabled={disabled || undefined}
      className={['ctrl-pad', className].filter(Boolean).join(' ')}
    >
      <span className="ctrl-pad-sign">{sign}</span>
      <span className="ctrl-pad-word">{children}</span>
      {detail && <span className="ctrl-pad-detail">{detail}</span>}
    </button>
  );
}
