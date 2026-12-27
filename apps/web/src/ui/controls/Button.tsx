import type { ButtonHTMLAttributes, ReactNode, Ref } from 'react';
import { Icon, type IconName } from './icons';
import { Lamp } from './Lamp';

interface Look {
  /**
   * `deed`, the usual one: an ivory word with its glyph before it. `switch`: a word with a lamp, lit when `on`.
   * `answer`: filled, for the one answer the app is waiting for, once on a screen at most. `second`: outlined, for
   * the other answer.
   */
  variant?: 'deed' | 'switch' | 'answer' | 'second';
  /** For `switch`. */
  on?: boolean;
  /** `large` is 64 px high, for what is hit without looking. */
  size?: 'normal' | 'large';
  /** Something opens next to it, so a chevron stands after the word. */
  opens?: boolean;
  /** The place it leads to is open: a line under the word. */
  here?: boolean;
  /** Lets the word, not its touch area, stand at the edge of what it is in. */
  edge?: 'start' | 'end';
  ref?: Ref<HTMLButtonElement>;
}

export interface ButtonProps extends Look, ButtonHTMLAttributes<HTMLButtonElement> {
  icon?: IconName;
  /** Something drawn, where the glyph would be. */
  picture?: ReactNode;
}

/** A word that can be touched, on 48 px of height and 12 px to each side. */
export function Button(props: ButtonProps) {
  const { variant = 'deed', on, size = 'normal', opens, here, edge, icon, picture, className, children, ...rest } = props;
  const classes = ['button', variant, size === 'large' && 'large', edge && `at-${edge}`, className].filter(Boolean).join(' ');
  const isIcon = children === undefined;
  return (
    <button
      type="button"
      {...rest}
      className={classes}
      data-on={on || undefined}
      data-here={here || undefined}
      aria-pressed={variant === 'switch' ? Boolean(on) : rest['aria-pressed']}
    >
      {variant === 'switch' && !isIcon && <Lamp on={Boolean(on)} />}
      {icon && <Icon name={icon} />}
      {picture}
      {!isIcon && <span className="button-label">{children}</span>}
      {opens && <Caret />}
    </button>
  );
}

export interface IconButtonProps extends Omit<ButtonProps, 'children' | 'aria-label' | 'opens'> {
  icon: IconName;
  /** Read aloud, and shown as a tooltip to a mouse. */
  label: string;
}

/** Only a glyph, on 48 x 48 px. As a `switch` the glyph itself is the lamp. */
export function IconButton({ label, className, ...rest }: IconButtonProps) {
  return <Button title={label} {...rest} className={`icon-button ${className ?? ''}`} aria-label={label} />;
}

/** After a word: something opens here. */
export function Caret() {
  return (
    <span className="caret">
      <Icon name="chevron" size={16} />
    </span>
  );
}
