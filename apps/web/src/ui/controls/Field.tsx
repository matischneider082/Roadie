import type { InputHTMLAttributes, ReactNode, Ref } from 'react';
import { Icon, type IconName } from './icons';

export interface FieldProps extends InputHTMLAttributes<HTMLInputElement> {
  /** Stands above it. Without one give it an `aria-label`. */
  label?: string;
  icon?: IconName;
  /** `large` is 64 px high, for the one thing to type on a page. */
  height?: 'normal' | 'large';
  ref?: Ref<HTMLInputElement>;
  /** Inside the field at its end, such as a button that empties it. */
  children?: ReactNode;
}

/** A line to type in, one of the few things with a body: 52 px high. For a paragraph use a `textarea` with the class `field-box`. */
export function Field({ label, icon, height = 'normal', className, children, ...rest }: FieldProps) {
  const box = (
    <span className={`field-box ${height} ${className ?? ''}`}>
      {icon && <Icon name={icon} />}
      <input autoComplete="off" {...rest} />
      {children}
    </span>
  );
  if (label === undefined) return box;
  return (
    <label className="field">
      <span>{label}</span>
      {box}
    </label>
  );
}
