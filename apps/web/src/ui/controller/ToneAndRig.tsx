import { useId } from 'react';
import type { Track } from '../../core/model';
import { MACRO_NAMES } from '../../core/music';
import { useStudio } from '../../core/react';
import { AMPS, DIRTS, kindOf, MOTIONS, type Kind } from '../board/kinds';
import { switchedOff, withAmp, withDirt, withMotion } from '../board/pedals';
import { Chooser, Sheet, Slider } from '../controls';
import { useUsual } from '../play/useUsual';
import { GuideLink } from './Connection';
import { formatAmpRig, haptic } from './logic';
import { useSetSound } from './useSound';

/** The six sliders and every kind of dirt, amp and motion, over the pads, which stay where they are. */
export function ToneAndRig({ track, onClose }: { track: Track; onClose: () => void }) {
  const studio = useStudio();
  const setSound = useSetSound(track);
  const sound = track.patch;
  const usual = useUsual(sound);
  return (
    <Sheet title="Tone and rig" side="bottom" onClose={onClose}>
      <div className="ctrl-rig">
        <div className="ctrl-sliders" role="group" aria-label="Six sliders of the sound">
          {MACRO_NAMES.map((name, index) => {
            const off = switchedOff(sound, index);
            const switchOn = () => {
              haptic(12);
              studio.dispatch({ type: 'runRemote', command: off!.command });
            };
            return (
              <Slider
                key={name}
                name={name}
                value={sound.macros[index] ?? 0}
                usual={usual?.macros[index]}
                onChange={(value) => studio.dispatch({ type: 'setMacro', track: track.id, index, value })}
                onEnd={() => studio.dispatch({ type: 'endGesture' })}
                onSwitchOn={off ? switchOn : undefined}
              />
            );
          })}
        </div>
        <div className="ctrl-parts">
          <Kinds name="Dirt" kinds={DIRTS} value={sound.dirt.kind} onChoose={(kind) => setSound(withDirt(sound, kind))} />
          <Kinds
            name="Amp"
            kinds={AMPS}
            value={sound.shape.amp}
            parts={formatAmpRig(sound.shape)}
            onChoose={(kind) => setSound(withAmp(sound, kind))}
          />
          <Kinds name="Motion" kinds={MOTIONS} value={sound.motion} onChoose={(kind) => setSound(withMotion(sound, kind))} />
          <GuideLink />
        </div>
      </div>
    </Sheet>
  );
}

interface KindsProps<T extends string> {
  name: string;
  kinds: readonly Kind<T>[];
  value: T;
  /** What belongs to the chosen one, such as cabinet and microphone. */
  parts?: string;
  onChoose: (value: T) => void;
}

/** All of them at once, and under them what the chosen one does. */
function Kinds<T extends string>({ name, kinds, value, parts, onChoose }: KindsProps<T>) {
  const heading = useId();
  const chosen = kindOf(kinds, value);
  return (
    <section aria-labelledby={heading}>
      <h3 id={heading}>{name}</h3>
      <Chooser
        label={`${name} kind`}
        className="ctrl-wraps"
        options={kinds.map(({ value, name }) => ({ value, label: name }))}
        value={value}
        onChange={onChoose}
      />
      <p>
        {chosen.about}
        {parts && parts !== chosen.name && <small>{parts}</small>}
      </p>
    </section>
  );
}
