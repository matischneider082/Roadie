import type { GuitarMode, ModeSetting } from '../../core/model';
import { SWITCH_NAMES } from '../frame/guitarStatus';
import { useStatus } from '../frame/useStatus';

const POSITIONS: readonly GuitarMode[] = ['single', 'multi', 'mpe'];

const EXPLAINED: Record<GuitarMode, string> = {
  single: 'I: all strings together. For simple parts; bends move every note at once.',
  multi: 'II: every string on its own, with bends up to a whole step.',
  mpe: 'III: every string on its own, with wide bends and the way each string rings. Best with this app.',
};

/** Drawn like the three-way switch on the guitar. Auto listens for where the real one is. */
export function ModeSwitch({ mode, onChange }: { mode: ModeSetting; onChange: (mode: ModeSetting) => void }) {
  const heard = useStatus((status) => (status.modeKnown ? status.mode : 'none'));
  const position = mode === 'auto' ? heard : mode;
  const at = POSITIONS.indexOf(position as GuitarMode);
  return (
    <>
      <div className="mode-switch" role="radiogroup" aria-label="Switch on the guitar">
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
          : 'Auto finds the position as soon as you play. Set the switch on the guitar to III for the best result.'}
      </p>
    </>
  );
}
