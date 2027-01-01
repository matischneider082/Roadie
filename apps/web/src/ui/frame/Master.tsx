import { useRef } from 'react';
import { useFrame, useStudio, useView } from '../../core/react';
import { Fader } from '../controls';
import { volumeText } from '../mix/values';
import { ABOUT_TOO_LOUD, Needle, TOO_LOUD } from './meter';
import { useTooLoud } from './useStatus';
import { BARS } from './words';

/**
 * `Main`, as in the mixer: the output volume, below two lines that say how loud it is, or words when that is too much.
 * A page with a word of its own beside it names it so.
 */
export function Master({ label = 'Main volume' }: { label?: string }) {
  const studio = useStudio();
  const volume = useView((view) => view.project.masterVolume);
  const isTooLoud = useTooLoud();
  const bars = [useRef<HTMLSpanElement>(null), useRef<HTMLSpanElement>(null)];
  const needles = useRef([new Needle(), new Needle()]);
  useFrame((status, _, now) => {
    needles.current.forEach((needle, side) => {
      bars[side]!.current!.style.setProperty('--level', needle.update(status.masterPeak[side] ?? 0, now).toFixed(3));
    });
  });
  return (
    <div className="master" data-loud={isTooLoud || undefined} title={isTooLoud ? ABOUT_TOO_LOUD : BARS.Main}>
      <span className="master-name" aria-hidden="true">
        Main
      </span>
      <Fader
        label={label}
        orientation="horizontal"
        value={volume}
        defaultValue={0.8}
        format={volumeText}
        onChange={(next) => studio.dispatch({ type: 'setMaster', volume: next })}
        onEnd={() => studio.dispatch({ type: 'endGesture' })}
      >
        <span className="master-meter" ref={bars[0]} />
        <span className="master-meter" ref={bars[1]} />
        {isTooLoud && <span className="master-loud">{TOO_LOUD}</span>}
      </Fader>
    </div>
  );
}
