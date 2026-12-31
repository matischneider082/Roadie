import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { useJam, useLink, useStudio } from '../../core/react';
import type { ModeSetting } from '../../core/model';
import type { MidiLink } from '../../core/studio';
import { Button, Lamp, MenuButton, type MenuItem } from '../controls';
import { guitarStatus, SWITCH_NAMES } from '../frame/guitarStatus';
import { openController, toggleTuner } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { GET_APP } from '../jam/links';
import type { PartProps } from './GuitarSheet';
import { KeyMeters } from './KeyMeters';
import { toChosenRow } from './menuKeys';
import { kindOf } from './settings';
import { PlainMeter, StringMeters } from './StringMeters';

/** Where the word for the state alone would send somebody the wrong way. */
const STATES: { [reason in NonNullable<MidiLink['reason']>]?: string } = {
  device: 'No MIDI on iPhone and iPad',
  unanswered: 'MIDI is not allowed yet',
  failed: 'MIDI did not start',
};

/** What came of trying again, when it changed nothing. */
const STILL: { [state in NonNullable<MidiLink['reason']> | MidiLink['state']]?: string } = {
  blocked: 'Still blocked.',
  unanswered: 'Still not allowed.',
  failed: 'It still does not start.',
  busy: 'Still in use.',
};

/** In the guide, next to the page that `GET_APP` leads to. */
const GUIDE = new URL('../connect-a-guitar/', GET_APP).href;

/** The browser often answers at once, and then nobody would see that it was asked. */
const TRYING_MS = 600;

/** The first page: what is plugged in and whether it arrives, how its notes come in, and where to go from here. */
export function Connection({ config, set, hasTuner, onClose }: PartProps & { hasTuner: boolean; onClose: () => void }) {
  const studio = useStudio();
  const jam = useJam();
  // The tuner may be open behind the sheet already.
  const openTuner = () => (studio.view.tuner ? onClose() : toggleTuner(studio));
  return (
    <div className="connection-page">
      <State config={config} />
      <section>
        <Mode mode={config.mode} onChoose={(mode) => set({ mode })} />
        <Input />
        {hasTuner && (
          <div className="guitar-quick-actions">
            <Button icon="tuningFork" onClick={openTuner}>
              Open the tuner
            </Button>
            {(!jam || jam.granted.control) && (
              <Button icon="sliders" onClick={() => openController(studio)}>
                Open the stage controller
              </Button>
            )}
          </div>
        )}
        <a
          className="guide-link"
          href={GUIDE}
          target="_blank"
          rel="noopener noreferrer"
          // Everywhere else but on a button, Enter takes the song back to its start.
          onKeyDown={(event) => event.key === 'Enter' && event.stopPropagation()}
        >
          More in the guide: Connect a controller or guitar
        </a>
      </section>
    </div>
  );
}

function State({ config }: Pick<PartProps, 'config'>) {
  const studio = useStudio();
  const link = useLink();
  const heard = useStatus((status) => (status.modeKnown ? status.mode : 'none'));
  const { text, kind } = guitarStatus(link, heard === 'none' ? null : heard);
  const state = useRef<HTMLParagraphElement>(null);

  const canAsk = link.state === 'askPermission' || link.state === 'denied' || link.state === 'busy';
  const why = link.reason ?? link.state;
  const [attempt, setAttempt] = useState<{ why: string; isOver: boolean } | null>(null);
  const isTrying = Boolean(link.trying) || attempt?.isOver === false;
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const tryAgain = () => {
    clearTimeout(timer.current);
    setAttempt({ why, isOver: false });
    timer.current = setTimeout(() => setAttempt({ why, isOver: true }), TRYING_MS);
    void studio.start();
  };

  // With the last thing to answer goes its button, and the focus would go back to the top of the page.
  const couldAsk = useRef(canAsk);
  useEffect(() => {
    if (couldAsk.current && !canAsk && document.activeElement === document.body) state.current?.focus();
    couldAsk.current = canAsk;
  }, [canAsk]);

  const message =
    link.message ??
    (link.state === 'none'
      ? 'Connect a keyboard or MIDI guitar via USB or Bluetooth. It is found automatically.'
      : link.state === 'askPermission'
        ? 'The browser will ask about MIDI devices. Choose Allow.'
        : undefined);
  return (
    <section className="connection">
      <p className="connection-state" data-kind={kind} ref={state} tabIndex={-1}>
        <Lamp on={kind === 'ok'} />
        {(link.reason && STATES[link.reason]) ?? text}
      </p>
      {message && <p className="hint">{message}</p>}
      {canAsk && (
        <div className="connection-retry">
          <Button variant="answer" onClick={tryAgain}>
            {link.state === 'askPermission' ? 'Connect' : 'Try again'}
          </Button>
          <span role="status">{isTrying ? 'Trying…' : attempt?.why === why && STILL[why]}</span>
        </div>
      )}
      {link.state === 'connected' && <Meters isGuitar={kindOf(link, config, heard) === 'guitar'} isKnown={heard !== 'none'} />}
    </section>
  );
}

function Meters({ isGuitar, isKnown }: { isGuitar: boolean; isKnown: boolean }) {
  if (isGuitar) return <StringMeters />;
  if (isKnown) return <KeyMeters />;
  return (
    <>
      <PlainMeter />
      <p className="explain">Play a note to see that it arrives.</p>
    </>
  );
}

const MODES: readonly { value: ModeSetting; label: string; detail: string }[] = [
  { value: 'auto', label: 'Auto', detail: 'Finds out as you play.' },
  { value: 'single', label: 'All on one channel', detail: 'Usual for keyboards, and for a guitar switched to I. A bend moves every note.' },
  { value: 'multi', label: 'One channel per string', detail: 'For a guitar switched to II. Each string bends on its own.' },
  {
    value: 'mpe',
    label: 'One channel per note (MPE)',
    detail: 'For MPE keyboards, and a guitar switched to III. Each note bends and swells on its own.',
  },
];
const modeOf = (mode: ModeSetting) => MODES.find(({ value }) => value === mode)!;

function Mode({ mode, onChoose }: { mode: ModeSetting; onChoose: (mode: ModeSetting) => void }) {
  const heard = useStatus((status) => (status.modeKnown ? status.mode : 'none'));
  const { isJamstik } = useLink();
  const found = () => {
    if (heard === 'none') return modeOf('auto').detail;
    const words = heard === 'mpe' ? 'one channel per note' : modeOf(heard).label.toLowerCase();
    return `Found: ${words}${isJamstik ? `, which is ${SWITCH_NAMES[heard]} on the guitar` : ''}.`;
  };
  return (
    <Setting
      name="MIDI mode"
      detail={mode === 'auto' ? found() : modeOf(mode).detail}
      value={modeOf(mode).label}
      items={MODES.map(({ value, label, detail }) => ({ label, detail, checked: value === mode, onSelect: () => onChoose(value) }))}
    />
  );
}

/** Which of several to listen to. */
function Input() {
  const studio = useStudio();
  const { ports, selected } = useLink();
  if (ports.length === 0 || (ports.length === 1 && selected === undefined)) return null;
  const named = ports.map(({ id, name }, i) => {
    const before = ports.slice(0, i).filter((port) => port.name === name).length;
    return { id, label: before ? `${name} (${before + 1})` : name };
  });
  const chosen = named.find(({ id }) => id === selected);
  const isAutomatic = selected === undefined;
  return (
    <Setting
      name="Input"
      detail={isAutomatic || chosen ? 'What Roadie listens to.' : 'The input you chose is not plugged in.'}
      value={isAutomatic ? 'Automatic' : (chosen?.label ?? 'Choose another')}
      items={[
        { label: 'Automatic', detail: 'Roadie finds your instrument by itself.', checked: isAutomatic, onSelect: () => studio.choosePort(null) },
        ...named.map(({ id, label }) => ({ label, checked: id === selected, onSelect: () => studio.choosePort(id) })),
      ]}
    />
  );
}

/** One line for a choice whose names need explaining: they are in its menu. */
function Setting({ name, detail, value, items }: { name: string; detail: ReactNode; value: string; items: readonly MenuItem[] }) {
  const id = useId();
  return (
    <div className="setting-row" onClick={toChosenRow}>
      <div>
        <b id={`${id}name`}>{name}</b>
        <p className="explain">{detail}</p>
      </div>
      <MenuButton label={name} edge="end" aria-labelledby={`${id}name ${id}value`} items={items}>
        <span id={`${id}value`}>{value}</span>
      </MenuButton>
    </div>
  );
}
