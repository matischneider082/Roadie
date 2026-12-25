import { useRef } from 'react';
import { faderGain, gainDb } from '../../core/music';
import { useFrame, useStudio, useView } from '../../core/react';
import { Fader } from '../controls';
import { Needle } from './meter';

export const formatVolume = (position: number): string => {
  const db = gainDb(faderGain(position));
  return Number.isFinite(db) ? `${db > 0.05 ? '+' : ''}${db.toFixed(1)} dB` : 'Silent';
};

/** Output volume, below two lines that say how loud it is. */
export function Master() {
  const studio = useStudio();
  const volume = useView((view) => view.project.masterVolume);
  const bars = [useRef<HTMLSpanElement>(null), useRef<HTMLSpanElement>(null)];
  const needles = useRef([new Needle(), new Needle()]);
  useFrame((status, _, now) => {
    needles.current.forEach((needle, side) => {
      const bar = bars[side]!.current!;
      const peak = status.masterPeak[side] ?? 0;
      bar.style.setProperty('--level', needle.update(peak, now).toFixed(3));
      if (peak >= 1) bar.dataset.hot = '';
      else if (needle.position < 0.9) delete bar.dataset.hot;
    });
  });
  return (
    <div className="master">
      <Fader
        label="Volume"
        orientation="horizontal"
        value={volume}
        defaultValue={0.8}
        format={formatVolume}
        onChange={(next) => studio.dispatch({ type: 'setMaster', volume: next })}
        onEnd={() => studio.dispatch({ type: 'endGesture' })}
      >
        <span className="master-meter" ref={bars[0]} />
        <span className="master-meter" ref={bars[1]} />
      </Fader>
    </div>
  );
}
