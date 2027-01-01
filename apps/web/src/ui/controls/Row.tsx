import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { Icon, type IconName } from './icons';
import { Lamp } from './Lamp';

export interface RowProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  icon?: IconName;
  /** Something drawn, where the glyph would be. */
  picture?: ReactNode;
  /** A second line in small letters. */
  detail?: ReactNode;
  /** It is the one in use: a lamp in the margin before it. Leave it out where nothing is chosen. */
  current?: boolean;
  /** What stands at the other end, such as a word or an arrow. */
  end?: ReactNode;
}

/**
 * One line of a list that can be tapped, as wide as the list: 48 px high, 60 with a second line. The lamp hangs 15 px
 * left of the text, so a list needs that much room, which `.rows` has.
 */
export function Row({ icon, picture, detail, current, end, className, children, ...rest }: RowProps) {
  return (
    <button type="button" {...rest} className={`row ${className ?? ''}`} data-current={current || undefined} data-choice={current !== undefined || undefined}>
      {current && <Lamp on />}
      {icon && <Icon name={icon} />}
      {picture}
      <span className="row-text">
        <b>{children}</b>
        {detail && <small>{detail}</small>}
      </span>
      {end !== undefined && <span className="row-end">{end}</span>}
    </button>
  );
}
