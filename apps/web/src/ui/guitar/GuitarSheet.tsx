import { useEffect, useState } from 'react';
import { useJam, useLink, useStudio, useView } from '../../core/react';
import { keyName } from '../../core/music';
import type { Cleanup, InputConfig, PickFeel, StringOrder } from '../../core/model';
import { Button, Chooser, IconButton, Lamp, Row, Sheet, Stepper, StringDot, Switch, type Option } from '../controls';
import { guitarStatus } from '../frame/guitarStatus';
import { toggleController, toggleTuner } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { workspace } from '../frame/workspace';
import { COMMANDS, commandName, triggerName } from './commands';
import { FretRemote } from './FretRemote';
import './guitar.css';
import { ModeSwitch } from './ModeSwitch';
import { StringMeters } from './StringMeters';
import { sameTuning, TUNINGS } from './tunings';

/** Velocity response curves shared by MIDI keyboards and MIDI guitars. */
const FEELS: readonly (Option<PickFeel> & { detail: string })[] = [
  { value: 'auto', label: 'Auto', detail: 'Learns how hard you play as you go, and sets itself to it.' },
  { value: 'soft', label: 'Soft', detail: 'Light playing already speaks up.' },
  { value: 'natural', label: 'Natural', detail: 'As loud as you play.' },
  { value: 'firm', label: 'Firm', detail: 'Only firm playing reaches full volume.' },
  { value: 'even', label: 'Even', detail: 'Every note is equally loud.' },
];

/** Ghost-note filtering presets for MIDI guitar tracking and sensitive controllers. */
const CLEANUPS: readonly (Option<Cleanup> & { detail: string })[] = [
  { value: 'off', label: 'Off', detail: 'You hear everything your MIDI controller sends.' },
  { value: 'light', label: 'Light', detail: 'Keeps soft notes and drops only clear ghost notes. Right for most players.' },
  { value: 'medium', label: 'Medium', detail: 'Also removes quiet notes from lightly brushed strings.' },
  { value: 'strong', label: 'Strong', detail: 'For noisy MIDI guitar tracking. Very soft notes may go missing.' },
];

/** String-to-channel ordering options for multi-channel and MPE MIDI guitars. */
const STRING_ORDERS: readonly Option<StringOrder>[] = [
  { value: 'auto', label: 'Automatic' },
  { value: 'highFirst', label: 'High string first' },
  { value: 'lowFirst', label: 'Low string first' },
];

type Page = 'guitar' | 'feel' | 'remote' | 'others';
/** Tabs of the MIDI controller sheet; values stay stable for saved tab state and automated checks. */
const PAGES: readonly Option<Page>[] = [
  { value: 'guitar', label: 'Controller' },
  { value: 'feel', label: 'Tuning & feel' },
  { value: 'remote', label: 'Hands-free' },
  { value: 'others', label: 'MIDI guitars' },
];
/** Whoever is setting something up comes back to it. */
let lastPage: Page = 'guitar';

/**
 * MIDI controller sheet for keyboards and MIDI guitars: connection, mode, tuning/velocity feel,
 * hands-free controls, and per-string MIDI guitar mapping.
 */
export function GuitarSheet({ onClose }: { onClose: () => void }) {
  const studio = useStudio();
  const isGuest = useJam() !== null;
  const config = useView((view) => view.input);
  const pages = isGuest ? PAGES.filter(({ value }) => value !== 'remote') : PAGES;
  const [chosen, setChosen] = useState(lastPage);
  const page = pages.some(({ value }) => value === chosen) ? chosen : 'guitar';
  const set = (change: Partial<InputConfig>) => studio.dispatch({ type: 'setInput', config: { ...config, ...change } });
  return (
    <Sheet title="MIDI controller" onClose={onClose}>
      <Chooser
        className="guitar-pages"
        label="MIDI controller settings"
        options={pages}
        value={page}
        onChange={(next) => setChosen((lastPage = next))}
      />
      <div key={page} className="guitar-page">
        {page === 'guitar' && <GuitarPage config={config} set={set} />}
        {page === 'feel' && <FeelPage config={config} set={set} />}
        {page === 'remote' && <RemotePage config={config} set={set} />}
        {page === 'others' && <OtherGuitars config={config} set={set} />}
      </div>
    </Sheet>
  );
}

/** First page of the MIDI controller sheet: connection status, quick tuner/controller launches, and MIDI mode. */
function GuitarPage({ config, set }: PartProps) {
  const studio = useStudio();
  return (
    <>
      <Connection />
      <div className="guitar-quick-actions">
        <Button icon="tuningFork" edge="start" className="guitar-tuner" onClick={() => toggleTuner(studio)}>
          Open the tuner
        </Button>
        <Button icon="sliders" className="guitar-tuner" onClick={() => toggleController(studio)}>
          Open controller
        </Button>
      </div>
      <section>
        <h3>MIDI mode</h3>
        <ModeSwitch mode={config.mode} onChange={(mode) => set({ mode })} />
      </section>
    </>
  );
}

/** Tuning, velocity curve, and ghost-note clean-up settings for keyboards and MIDI guitars. */
function FeelPage({ config, set }: PartProps) {
  return (
    <>
      <TuningSection config={config} set={set} />
      <section>
        <h3>Velocity &amp; pick feel</h3>
        <Chooser label="Velocity and pick feel" options={FEELS} value={config.feel} onChange={(feel) => set({ feel })} />
        <p className="explain">{FEELS.find((feel) => feel.value === config.feel)?.detail}</p>
      </section>
      <section>
        <h3>Clean-up</h3>
        <Chooser label="Clean-up" options={CLEANUPS} value={config.cleanup} onChange={(cleanup) => set({ cleanup })} />
        <p className="explain">{CLEANUPS.find((cleanup) => cleanup.value === config.cleanup)?.detail}</p>
        <Switch
          label="Follow how the strings ring"
          detail="Notes swell and fade with each string. Uses MPE mode (position III on MIDI guitars)."
          on={config.envelope}
          onChange={(envelope) => set({ envelope })}
        />
      </section>
    </>
  );
}

/** Hands-free control bindings for MIDI pedals, knobs, and MIDI guitar fret shortcuts. */
function RemotePage({ config, set }: PartProps) {
  return (
    <>
      <section>
        <Switch
          label="Use the two lowest guitar strings as a remote"
          detail="Pluck one of these frets twice, quickly, and nothing in between: on the A string for the footswitches of the pedalboard, on the low E for the rest. They make no sound while this is on."
          on={config.fretRemote}
          onChange={(fretRemote) => set({ fretRemote })}
        />
        <div data-off={!config.fretRemote || undefined} className="fret-remote-box">
          <FretRemote />
        </div>
      </section>
      <Learned />
    </>
  );
}

/** Live MIDI controller connection readout, port picker, and activity meters. */
function Connection() {
  const studio = useStudio();
  const link = useLink();
  const mode = useStatus((status) => (status.modeKnown ? status.mode : 'unknown'));
  const { text, kind } = guitarStatus(link, mode === 'unknown' ? null : mode);
  const canAsk = link.state === 'askPermission' || link.state === 'denied' || link.state === 'busy';
  const message =
    link.message ??
    (link.state === 'none'
      ? 'Connect a keyboard or MIDI guitar via USB or Bluetooth. It is found automatically.'
      : link.state === 'askPermission'
        ? 'The browser will ask about MIDI devices. Choose Allow.'
        : undefined);
  return (
    <section className="connection">
      <p className="connection-state" data-kind={kind}>
        <Lamp on={kind === 'ok'} />
        {text}
      </p>
      {message && <p className="hint">{message}</p>}
      {canAsk && (
        <Button variant="answer" onClick={() => void studio.start()}>
          {link.state === 'askPermission' ? 'Connect' : 'Try again'}
        </Button>
      )}
      {(link.ports.length > 1 || (link.selected !== undefined && link.ports.length > 0)) && (
        <div className="ports" role="radiogroup" aria-label="Input to use">
          <Port name="Choose MIDI controller automatically" chosen={link.selected === undefined} onChoose={() => studio.choosePort(null)} />
          {link.ports.map((port) => (
            <Port
              key={port.id}
              name={port.name}
              chosen={link.selected === port.id}
              onChoose={() => studio.choosePort(port.id)}
            />
          ))}
        </div>
      )}
      <StringMeters />
    </section>
  );
}

function Port({ name, chosen, onChoose }: { name: string; chosen: boolean; onChoose: () => void }) {
  return (
    <Row role="radio" aria-checked={chosen} current={chosen} onClick={onChoose}>
      {name}
    </Row>
  );
}

interface PartProps {
  config: InputConfig;
  set: (change: Partial<InputConfig>) => void;
}

function TuningSection({ config, set }: PartProps) {
  const { tuning, transpose } = config;
  const tune = (index: number, by: number) => {
    const next = [...tuning] as InputConfig['tuning'];
    next[index] = Math.min(88, Math.max(24, next[index]! + by));
    set({ tuning: next });
  };
  return (
    <section>
      <h3>Tuning</h3>
      <div className="tunings">
        {TUNINGS.map((preset) => (
          <Button
            key={preset.name}
            here={sameTuning(preset.tuning, tuning)}
            aria-pressed={sameTuning(preset.tuning, tuning)}
            onClick={() => set({ tuning: [...preset.tuning] })}
          >
            {preset.name}
          </Button>
        ))}
      </div>
      <div className="string-tunings">
        {[6, 5, 4, 3, 2, 1].map((string) => (
          <div key={string} role="group" aria-label={`String ${string}, ${keyName(tuning[string - 1]!)}`}>
            <StringDot string={string} size={24} numbered />
            <IconButton icon="up" label={`String ${string} up`} onClick={() => tune(string - 1, 1)} />
            <output>{keyName(tuning[string - 1]!)}</output>
            <IconButton icon="down" label={`String ${string} down`} onClick={() => tune(string - 1, -1)} />
          </div>
        ))}
      </div>
      <div className="setting-row">
        <div>
          <b>Transpose</b>
          <p className="explain">{explainTranspose(transpose)}</p>
        </div>
        <Stepper
          label="Transpose"
          value={transpose}
          min={-24}
          max={24}
          format={(n) => (n > 0 ? `+${n}` : String(n))}
          onChange={(next) => set({ transpose: next })}
        />
      </div>
    </section>
  );
}

function explainTranspose(semitones: number): string {
  if (semitones === 0) return 'Raise it to play as if with a capo.';
  if (semitones > 0) return `Sounds like a capo on fret ${semitones}.`;
  return `Everything sounds ${-semitones} ${semitones === -1 ? 'half step' : 'half steps'} lower.`;
}

function Learned() {
  const { midi } = workspace.use();
  const studio = useStudio();
  const { mappings, learning } = useView((view) => ({ mappings: view.mappings, learning: view.learning }));
  const learn = (command: typeof learning) => studio.dispatch({ type: 'learn', command });
  // Otherwise the next pedal press, perhaps minutes later, would be taken for the answer.
  useEffect(
    () => () => {
      if (studio.view.learning) studio.dispatch({ type: 'learn', command: null });
    },
    [studio],
  );
  return (
    <section>
      <h3>Pedals and knobs</h3>
      {mappings.length > 0 && (
        <ul className="mappings">
          {mappings.map(({ trigger, command }) => (
            <li key={JSON.stringify(trigger)}>
              <b>{commandName(command)}</b>
              <span>{triggerName(trigger)}</span>
              <IconButton
                icon="trash"
                label={`Forget ${triggerName(trigger)}`}
                onClick={() => studio.dispatch({ type: 'removeMapping', trigger })}
              />
            </li>
          ))}
        </ul>
      )}
      {learning ? (
        <div className="confirm" role="status">
          <p>
            Press the pedal or turn the knob for <b>{commandName(learning)}</b> now.
          </p>
          <Button variant="second" onClick={() => learn(null)}>
            Cancel
          </Button>
        </div>
      ) : (
        <p className="explain">
          Choose what it should do, then press a pedal or turn a knob. A sustain pedal holds notes until you teach it
          something else.
        </p>
      )}
      <div className="learn-buttons">
        {midi.map((i) => COMMANDS[i]!).map(({ command, name }) => (
          <Button
            key={command}
            variant="switch"
            aria-label={`Learn ${name}`}
            on={learning === command}
            onClick={() => learn(learning === command ? null : command)}
          >
            {name}
          </Button>
        ))}
      </div>
    </section>
  );
}

function explainOrder(order: StringOrder, heard: 'highFirst' | 'lowFirst' | 'none'): string {
  if (order !== 'auto') return 'Go back to Automatic if notes show up on the wrong strings.';
  if (heard === 'none') return 'Found out as you play. Choose one yourself if notes show up on the wrong strings.';
  const found = heard === 'highFirst' ? 'High string first' : 'Low string first';
  return `${found}, going by what you played. Choose one yourself if notes show up on the wrong strings.`;
}

const BEND_RANGES: readonly Option<number>[] = [
  { value: 0, label: 'Auto' },
  { value: 2, label: '2' },
  { value: 12, label: '12' },
  { value: 24, label: '24' },
  { value: 48, label: '48' },
];

/** Per-string channel mapping and pitch-bend settings for MIDI guitars and MPE controllers. */
function OtherGuitars({ config, set }: PartProps) {
  const heard = useStatus((status) => (status.modeKnown ? (status.highFirst ? 'highFirst' : 'lowFirst') : 'none'));
  return (
    <section>
      <h3>MIDI guitar &amp; MPE mapping</h3>
      <div className="string-order">
        <b>String order</b>
        <Chooser
          label="String order"
          options={STRING_ORDERS}
          value={config.stringOrder}
          onChange={(stringOrder) => set({ stringOrder })}
        />
        <p className="explain">{explainOrder(config.stringOrder, heard)}</p>
      </div>
      <div className="setting-row">
        <div>
          <b>Bend range</b>
          <p className="explain">In half steps. Match your keyboard or MIDI guitar so bends stay in tune.</p>
        </div>
        <Chooser
          label="Bend range"
          options={BEND_RANGES}
          value={config.bendRange ?? 0}
          onChange={(range) => set({ bendRange: range === 0 ? null : range })}
        />
      </div>
      <div className="setting-row">
        <div>
          <b>First channel</b>
          <p className="explain">The MIDI channel of the string that comes first.</p>
        </div>
        <Stepper
          label="First channel"
          value={config.firstChannel}
          min={1}
          max={16}
          onChange={(firstChannel) => set({ firstChannel })}
        />
      </div>
    </section>
  );
}
