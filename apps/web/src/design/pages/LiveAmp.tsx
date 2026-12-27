import { useState } from 'react';
import { Valves } from '../../ui/board/Valves';
import { Footswitch } from '../../ui/controls/Footswitch';
import { Knob } from '../../ui/controls/Knob';
import { Room } from '../Room';

const USUAL = { Gain: 0.62, Bass: 0.45, Middle: 0.6, Treble: 0.55, Master: 0.5 };
type Name = keyof typeof USUAL;

/** The front of an amplifier to play with, from the controls of the pedalboard. The gain heats the valves. No sound. */
export function LiveAmp() {
  const [knobs, setKnobs] = useState(USUAL);
  const [on, setOn] = useState(true);
  return (
    <Room on="stage" className="amp-demo">
      <section className="amp-front board-unit" data-unit="amp" data-off={!on || undefined} aria-label="An amplifier to try, without sound">
        <Valves heat={on ? knobs.Gain : 0} />
        <div className="amp-front-knobs">
          {(Object.keys(USUAL) as Name[]).map((name) => (
            <Knob key={name} name={name} value={knobs[name]} usual={USUAL[name]} off={!on} onChange={(value) => setKnobs((now) => ({ ...now, [name]: value }))} />
          ))}
        </div>
        <Footswitch label="Amplifier" on={on} onPress={() => setOn(!on)} />
      </section>
    </Room>
  );
}
