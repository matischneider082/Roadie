import { useStudio } from '../../core/react';
import { MACRO_NAMES } from '../../core/music';
import type { Track } from '../../core/model';
import { switchedOff } from '../board/pedals';
import { Fader, Icon, Slider } from '../controls';
import { useIsPhone } from '../mobile/viewport';
import { workspace } from '../frame/workspace';
import { useUsual } from './useUsual';

/** Smallest perceptible macro deviation before showing a reset affordance. */
const SAME = 0.004;

/**
 * The same six sliders for every sound: horizontal thumb-friendly rows on phones, six vertical columns on desktop.
 * A number with an arrow has been changed; tapping it puts it back. "Off" switches the bypassed pedal back on.
 */
export function Macros({ track }: { track: Track }) {
  const studio = useStudio();
  const { controls } = workspace.use();
  const usually = useUsual(track.patch)?.macros;
  const isPhone = useIsPhone();
  if (isPhone) {
    return (
      <div className="macros mobile-macros scrolls" role="group" aria-label="Sound">
        {controls.map((i) => {
          const name = MACRO_NAMES[i]!;
          const off = switchedOff(track.patch, i);
          const value = track.patch.macros[i]!;
          const usual = usually?.[i];
          const isChanged = usual !== undefined && Math.abs(value - usual) > SAME;
          const set = (next: number) => studio.dispatch({ type: 'setMacro', track: track.id, index: i, value: next });
          const end = () => studio.dispatch({ type: 'endGesture' });
          return (
            <div key={name} className="mobile-macro" data-off={off ? '' : undefined}>
              <span className="mobile-macro-name">{name}</span>
              <div className="mobile-macro-fader">
                <Fader
                  label={name}
                  orientation="horizontal"
                  value={value}
                  defaultValue={usual}
                  own={isChanged ? usual : undefined}
                  bubble={false}
                  off={Boolean(off)}
                  onChange={set}
                  onEnd={end}
                />
              </div>
              {off ? (
                <button
                  type="button"
                  className="mobile-macro-value"
                  aria-label={`${name} is off. Switch it on`}
                  onClick={() => studio.dispatch({ type: 'runRemote', command: off.command })}
                >
                  Off
                </button>
              ) : (
                <button
                  type="button"
                  className="mobile-macro-value"
                  data-zero={value < 0.005 || undefined}
                  disabled={!isChanged}
                  aria-label={`Reset ${name}`}
                  onClick={() => {
                    set(usual!);
                    end();
                  }}
                >
                  <span>{Math.round(value * 100)}</span>
                  {isChanged && <Icon name="reset" size={16} />}
                </button>
              )}
            </div>
          );
        })}
      </div>
    );
  }
  return (
    <div className="macros" role="group" aria-label="Sound">
      {controls.map((i) => {
        const name = MACRO_NAMES[i]!;
        const off = switchedOff(track.patch, i);
        return (
          <Slider
            key={name}
            className="macro"
            name={name}
            value={track.patch.macros[i]!}
            usual={usually?.[i]}
            onChange={(value) => studio.dispatch({ type: 'setMacro', track: track.id, index: i, value })}
            onEnd={() => studio.dispatch({ type: 'endGesture' })}
            onSwitchOn={off ? () => studio.dispatch({ type: 'runRemote', command: off.command }) : undefined}
          />
        );
      })}
    </div>
  );
}
