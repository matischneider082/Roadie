import type { PointerEvent } from 'react';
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
  className?: string;
}

/** Nobody could have made a smaller difference by hand. */
const SAME = 0.004;

/**
 * One of the six for a sound: its number, the line with its handle, its name. The whole column can be dragged, so
 * the fader takes the fingers for all of it, and the number and the name are only pressed with the keyboard.
 */
export function Slider({ name, value, onChange, onEnd, usual, onSwitchOn, className }: SliderProps) {
  const isChanged = usual !== undefined && Math.abs(value - usual) > SAME;
  const reset = () => {
    onChange(usual!);
    onEnd?.();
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
        <button type="button" className="slider-value" aria-label={`${name} is off. Switch it on`} onClick={onSwitchOn}>
          Off
        </button>
      ) : (
        <button
          type="button"
          className="slider-value"
          data-zero={value < 0.005 || undefined}
          disabled={!isChanged}
          aria-label={`Reset ${name}`}
          onClick={reset}
        >
          {Math.round(value * 100)}
          {isChanged && <Icon name="reset" size={16} />}
        </button>
      )}
      <Fader
        label={name}
        value={value}
        defaultValue={usual}
        own={isChanged ? usual : undefined}
        bubble={false}
        off={Boolean(onSwitchOn)}
        onChange={onChange}
        onEnd={onEnd}
        onTap={onTap}
      />
      <span className="slider-name">{name}</span>
    </div>
  );
}
