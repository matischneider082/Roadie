import { useStudio, useTuner, useView } from '../../core/react';
import type { TunerSource } from '../../core/tuner';
import { Button, Chooser, Popover, Row, Stepper, Switch, type Anchor, type Option } from '../controls';
import { sameTuning, TUNINGS } from '../guitar/tunings';
import { ownTuning } from './ownTuning';

const SOURCES: readonly Option<TunerSource>[] = [
  { value: 'guitar', label: 'MIDI guitar' },
  { value: 'microphone', label: 'Microphone' },
];

const NO_OFFSETS = [0, 0, 0, 0, 0, 0];

/** What to tune to, and where to listen. Side by side where the window is low, so that nothing has to scroll there. */
export function TunerSettings({ anchor, onClose }: { anchor: Anchor; onClose: () => void }) {
  const studio = useStudio();
  const { tuner } = studio;
  const { source, mic, input, inputs, config } = useTuner();
  const guitar = useView((view) => view.input);
  const [lowest, highest] = tuner.facts.reference;
  const isSweetened = config.offsets.some((cents) => cents !== 0);
  const isReady = TUNINGS.some(({ tuning }) => sameTuning(tuning, guitar.tuning));
  // One that was made string by string stands beside the ready ones, also while one of those is tried.
  const own = isReady ? ownTuning() : guitar.tuning;
  const tunings = own ? [...TUNINGS, { name: 'Own tuning', tuning: own }] : TUNINGS;
  return (
    <Popover anchor={anchor} label="Tuner settings" className="tuner-settings" onClose={onClose}>
      <section>
        <h2>Listen to</h2>
        <Chooser label="Listen to" options={SOURCES} value={source} onChange={(next) => studio.openTuner(next)} />
        <p className="tuner-explain">
          {source === 'guitar'
            ? 'It measures its own strings. No microphone is used.'
            : 'More exact, and it hears strings that are very loose. The sound is not kept.'}
        </p>
        {source === 'microphone' && mic !== 'failed' && inputs.length > 1 && (
          <div className="tuner-inputs" role="radiogroup" aria-label="Microphone">
            <Input name="Let the browser choose" chosen={input === null} onChoose={() => void tuner.chooseInput(null)} />
            {inputs.map(({ id, name }) => (
              <Input key={id} name={name} chosen={input === id} onChoose={() => void tuner.chooseInput(id)} />
            ))}
          </div>
        )}
        <Switch
          label="Any note"
          detail="Shows the nearest note instead of a string. For other instruments, or to check a fret."
          on={config.choice === 'chromatic'}
          onChange={(on) => tuner.configure({ choice: on ? 'chromatic' : 'auto' })}
        />
      </section>
      <section>
        <h2>Tuning, for the neck and the lessons too</h2>
        <div className="tuner-tunings">
          {tunings.map(({ name, tuning }) => (
            <Button
              key={name}
              here={sameTuning(tuning, guitar.tuning)}
              aria-pressed={sameTuning(tuning, guitar.tuning)}
              onClick={() => studio.dispatch({ type: 'setInput', config: { ...guitar, tuning: [...tuning] } })}
            >
              {name}
            </Button>
          ))}
        </div>
        <div className="tuner-row">
          <span>
            Reference pitch
            <small>Most people use 440.</small>
          </span>
          <Stepper
            label="Reference pitch"
            value={config.reference}
            min={lowest}
            max={highest}
            format={(hertz) => `${hertz} Hz`}
            onChange={(reference) => tuner.configure({ reference })}
          />
        </div>
        <Switch
          label="Sweetened"
          detail="Sets some strings a hair off, so that open chords ring cleaner."
          on={isSweetened}
          onChange={(on) => tuner.configure({ offsets: on ? tuner.facts.sweetened : NO_OFFSETS })}
        />
      </section>
    </Popover>
  );
}

function Input({ name, chosen, onChoose }: { name: string; chosen: boolean; onChoose: () => void }) {
  return (
    <Row role="radio" aria-checked={chosen} current={chosen} onClick={onChoose}>
      {name}
    </Row>
  );
}
