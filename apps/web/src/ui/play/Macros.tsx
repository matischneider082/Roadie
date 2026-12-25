import { useStudio } from '../../core/react';
import { MACRO_NAMES } from '../../core/music';
import type { Track } from '../../core/model';
import { switchedOff } from '../board/pedals';
import { Slider } from '../controls';
import { useUsual } from './useUsual';

/**
 * The same six sliders for every sound. A number with an arrow has been changed; tapping it puts it back. "Off"
 * says that the part of the sound it belongs to is switched off on the pedalboard; a tap switches it on again.
 */
export function Macros({ track }: { track: Track }) {
  const studio = useStudio();
  const usually = useUsual(track.patch)?.macros;
  return (
    <div className="macros" role="group" aria-label="Sound">
      {MACRO_NAMES.map((name, i) => {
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
