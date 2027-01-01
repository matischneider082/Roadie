import type { MouseEvent, PointerEvent } from 'react';
import { Fader } from './Fader';
import { Icon } from './icons';

export interface SliderProps {
  /** Stands below the line. */
  name: string;
  /** From 0 to 1; a number from 0 to 100 stands above the line. */
  value: number;
  onChange: (value: number) => void;
  /** The gesture is over. */
  onEnd?: () => void;
  /** The value of the sound itself. Once the slider stands elsewhere the number has a glyph, and a tap goes back. */
  usual?: number;
  /** What it belongs to is switched off: "Off" stands instead of the number, and a tap there calls this. */
  onSwitchOn?: () => void;
  /** Somebody else's: it can be read and not changed. */
  disabled?: boolean;
  className?: string;
}

/** Nobody could have made a smaller difference by hand. */
const SAME = 0.004;
const percent = (value: number) => Math.round(value * 100);
/** What is pressed with the keyboard is gone afterwards, so the keyboard goes on with the slider. */
const goOn = ({ currentTarget }: MouseEvent<HTMLElement>) => currentTarget.parentElement!.querySelector<HTMLElement>('[role=slider]')!.focus();

/**
 * One of the six for a sound: its number, the line with its handle, its name. The whole column can be dragged, so
 * the fader takes the fingers for all of it, and the number is only pressed with the keyboard, when that does something.
 */
export function Slider({ name, value, onChange, onEnd, usual, onSwitchOn, disabled, className }: SliderProps) {
  const isChanged = usual !== undefined && Math.abs(value - usual) > SAME;
  const isZero = value < 0.005 || undefined;
  const reset = (event: MouseEvent<HTMLElement>) => {
    onChange(usual!);
    onEnd?.();
    goOn(event);
  };
  const switchOn = (event: MouseEvent<HTMLElement>) => {
    onSwitchOn!();
    goOn(event);
  };
  /** Above the line stands the number or "Off", below it the name. */
  const onTap = ({ clientY, currentTarget }: PointerEvent<HTMLElement>): boolean => {
    const { top, bottom } = currentTarget.getBoundingClientRect();
    if (clientY >= top && clientY <= bottom) return false;
    if (clientY < top && onSwitchOn) onSwitchOn();
    else if (isChanged) onChange(usual!);
    return true;
  };
  return (
    <div className={`slider-column ${className ?? ''}`} data-off={onSwitchOn ? '' : undefined}>
      {onSwitchOn ? (
        <button type="button" className="slider-value" aria-label={`${name} is off. Switch it on`} disabled={disabled} onClick={switchOn}>
          Off
        </button>
      ) : isChanged && !disabled ? (
        <button
          type="button"
          className="slider-value"
          data-zero={isZero}
          aria-label={`${name} ${percent(value)} %, put back to ${percent(usual)} %`}
          onClick={reset}
        >
          {percent(value)}
          <Icon name="reset" size={16} />
        </button>
      ) : (
        <span className="slider-value" data-zero={isZero} aria-hidden="true">
          {percent(value)}
        </span>
      )}
      <Fader
        label={name}
        value={value}
        defaultValue={usual}
        own={isChanged ? usual : undefined}
        bubble={false}
        off={Boolean(onSwitchOn)}
        disabled={disabled}
        onChange={onChange}
        onEnd={onEnd}
        onTap={onTap}
      />
      <span className="slider-name" aria-hidden="true">
        {name}
      </span>
    </div>
  );
}
