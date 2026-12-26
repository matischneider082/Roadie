import type { GuitarMode, ModeSetting } from '../../core/model';
import { SWITCH_NAMES } from '../frame/guitarStatus';
import { useStatus } from '../frame/useStatus';

/** Ordered MIDI channel modes matching single-channel keyboards, multi-channel strings, and MPE. */
const POSITIONS: readonly GuitarMode[] = ['single', 'multi', 'mpe'];

/** Plain descriptions for each MIDI channel mode covering both keyboards and MIDI guitars. */
const EXPLAINED: Record<GuitarMode, string> = {
  single: 'I (Single channel): for MIDI keyboards and simple guitar parts; bends move every note at once.',
  multi: 'II (Multi-channel): every string on its own channel, with bends up to a whole step.',
  mpe: 'III (MPE): per-note expression with wide bends and string sustain. Best for MIDI guitars and MPE controllers.',
};

/** Three-position hardware mode selector with Auto detection for keyboards and MIDI guitars. */
export function ModeSwitch({ mode, onChange }: { mode: ModeSetting; onChange: (mode: ModeSetting) => void }) {
  const heard = useStatus((status) => (status.modeKnown ? status.mode : 'none'));
  const position = mode === 'auto' ? heard : mode;
  const at = POSITIONS.indexOf(position as GuitarMode);
  return (
    <>
      <div className="mode-switch" role="radiogroup" aria-label="MIDI channel mode">
        <button type="button" role="radio" className="mode-auto" aria-checked={mode === 'auto'} onClick={() => onChange('auto')}>
          Auto
        </button>
        <div className="mode-slot" data-auto={mode === 'auto' || undefined}>
          <span className="mode-groove" />
          {at >= 0 && <span className="mode-lever" style={{ left: `${(at + 0.5) * (100 / 3)}%` }} />}
          {POSITIONS.map((name) => (
            <button key={name} type="button" role="radio" aria-checked={mode === name} onClick={() => onChange(name)}>
              {SWITCH_NAMES[name]}
            </button>
          ))}
        </div>
      </div>
      <p className="explain">
        {at >= 0
          ? EXPLAINED[POSITIONS[at]!]
          : 'Auto detects your keyboard or MIDI guitar as soon as you play. Choose MPE (III) for expressive MIDI guitars.'}
      </p>
    </>
  );
}
