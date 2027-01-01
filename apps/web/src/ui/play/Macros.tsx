import { useStudio } from '../../core/react';
import { MACRO_NAMES } from '../../core/music';
import type { Track } from '../../core/model';
import { switchedOff } from '../board/pedals';
import { Slider } from '../controls';
import { workspace } from '../frame/workspace';
import { useIsFixed } from './useIsFixed';
import { useUsual } from './useUsual';

/**
 * The same six sliders for every sound. They stand upright on a phone too, so that a finger that goes sideways can change the pedal.
 * A number with an arrow has been changed; tapping it puts it back. "Off" switches the bypassed pedal back on.
 */
export function Macros({ track }: { track: Track }) {
  const studio = useStudio();
  const { controls } = workspace.use();
  const usually = useUsual(track.patch)?.macros;
  const isFixed = useIsFixed(track.id);
  return (
    <div className="macros" role="group" aria-label="Sound" data-fixed={isFixed || undefined}>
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
            disabled={isFixed}
            onSwitchOn={off ? () => studio.dispatch({ type: 'runRemote', command: off.command }) : undefined}
          />
        );
      })}
    </div>
  );
}
