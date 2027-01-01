import { Lamp } from './Lamp';

export interface FootswitchProps {
  /** Read aloud. */
  label: string;
  on: boolean;
  onPress: () => void;
  /** The key that presses it, small at its side. */
  figure?: number | string;
  /** It has just been pressed, by whatever, so that the eye finds it. */
  isNews?: boolean;
  disabled?: boolean;
  className?: string;
}

/**
 * A ring on the signal line with its lamp inside, 64 px high and as wide as its place. The middle of the ring stands 24 px from
 * the left, and the line is drawn here too: up to it and on to the end. Off, the line passes over in a half circle.
 */
export function Footswitch({ label, on, onPress, figure, isNews, disabled, className }: FootswitchProps) {
  return (
    <button
      type="button"
      role="switch"
      className={`footswitch ${className ?? ''}`}
      aria-checked={on}
      aria-label={label}
      data-news={isNews || undefined}
      disabled={disabled}
      onClick={onPress}
    >
      <svg className="footswitch-ring" viewBox="0 0 56 56" width="56" height="56" aria-hidden="true">
        {!on && <path className="footswitch-past" d="M2 28a26 26 0 0 1 52 0" />}
        <circle cx="28" cy="28" r="19" />
      </svg>
      <Lamp on={on} />
      {figure !== undefined && <kbd>{figure}</kbd>}
    </button>
  );
}
