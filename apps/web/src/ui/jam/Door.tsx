import { useEffect, useId, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent } from 'react';
import { isIn, isSilent, isWithoutInputs, type Jam } from '../../core/jam';
import { LONGEST_NAME } from '../../core/jam/visit';
import { useJam, useLink, useStudio } from '../../core/react';
import { reload } from '../../core/reload';
import { Button, Field, Lamp } from '../controls';
import { RestingStrings } from '../frame/StartScreen';
import '../tokens.css';
import '../App.css';
import { Amp } from './Amp';
import './door.css';
import { doorWords, isNo, PLAY_ON, turnedAwayUntil, waitedFor, type DoorWords } from './doorWords';
import { LeaveButton } from './LeaveButton';
import { PLAY_HERE } from './links';
import { hostName } from './peopleWords';

/**
 * A page with something to read can be made larger with two fingers, and the app behind it cannot. Whoever comes in while
 * it is large has to be able to make it smaller again, so this goes on for as long as the page lives.
 */
globalThis.visualViewport?.addEventListener('resize', () => {
  document.documentElement.toggleAttribute('data-enlarged', visualViewport!.scale > 1.01);
});

/** What somebody sees who opened an invitation, until they are in, and once it is over. */
export function Door() {
  const jam = useJam();
  return jam && <Page jam={jam} />;
}

function Page({ jam }: { jam: Jam }) {
  const { state, why, message } = jam;
  const [hasChosen, setChosen] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  // The link of a controller says that it is one. Whoever chooses that here is still invited to play.
  const controller = jam.controller && !(state === 'naming' && hasChosen);
  const words = doorWords({ ...jam, controller, turnedAwayUntil: useTurnedAway(jam) });
  const isAsking = state === 'naming' || words.action?.does === 'join';
  // What was pressed is gone. The field of somebody who has just come takes the focus by itself.
  useEffect(() => {
    if (state !== 'naming' && document.activeElement === document.body) heading.current!.focus();
  }, [state, why, message]);
  useTitle(words.heading);
  return (
    <main className="door">
      <div className="door-page">
        <Amp heat={words.heat} />
        <div className="door-words" role="status">
          <h1 ref={heading} tabIndex={-1}>{words.heading}</h1>
          <p>{words.text}</p>
        </div>
        <div className="door-answer">
          {isAsking && <NameForm jam={jam} label={words.action?.label} onChoose={() => setChosen(true)} />}
          <Ways jam={jam} action={words.action} />
          {state === 'waiting' && message === null && <Patience jam={jam} />}
        </div>
      </div>
      <div className="door-strings">
        <RestingStrings />
      </div>
    </main>
  );
}

/** Until when the host's computer turns this device away, which it only does on the "Same Wi-Fi" link. */
function useTurnedAway(jam: Jam): number | null {
  const [until, setUntil] = useState<number | null>(null);
  const isTurnedAway = isWithoutInputs(jam) && isNo(jam);
  useLayoutEffect(() => {
    if (isTurnedAway) setUntil((before) => turnedAwayUntil(before, Date.now()));
  }, [isTurnedAway]);
  return isTurnedAway ? until : null;
}

/** For the list of tabs, and for those who are told the title when they come back to one. */
function useTitle(title: string): void {
  const studio = useStudio();
  useEffect(() => {
    document.title = `${title} – Roadie`;
    return () => {
      const { jam } = studio;
      if (jam && isIn(jam)) document.title = `${hostName(jam)}'s song – Roadie`;
    };
  }, [studio, title]);
}

interface NameFormProps {
  jam: Jam;
  /** On the button. Without one it is the first time. */
  label?: string;
  /** They have decided what they want to be. */
  onChoose: () => void;
}

/** Joining is a tap, so it starts the sound as well unless pairing as a silent companion controller. */
function NameForm({ jam, label, onChoose }: NameFormProps) {
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  const [name, setName] = useState(jam.name);
  const [isMissing, setMissing] = useState(false);
  const { controller } = jam;
  const type = (next: string) => {
    setName(next);
    setMissing(false);
    jam.draft?.(next);
  };
  const choose = (next: boolean) => {
    onChoose();
    jam.draft?.(name, { controller: next });
  };
  const join = (event: FormEvent) => {
    event.preventDefault();
    if (name.trim()) return jam.join(name, { controller });
    setMissing(true);
    field.current!.focus();
  };
  return (
    <form onSubmit={join}>
      <div className="door-label">
        <label htmlFor={id}>{controller ? 'Device or name' : 'Your name'}</label>
        <span id={`${id}-missing`} role="status">{isMissing && 'Type a name first.'}</span>
      </div>
      <div className="door-row">
        <Field
          ref={field}
          id={id}
          height="large"
          value={name}
          maxLength={LONGEST_NAME}
          autoComplete="nickname"
          autoCapitalize="words"
          spellCheck={false}
          enterKeyHint="go"
          autoFocus={jam.state === 'naming'}
          aria-invalid={isMissing || undefined}
          aria-describedby={isMissing ? `${id}-missing` : undefined}
          onChange={(event) => type(event.currentTarget.value)}
        />
        <Button type="submit" size="large" variant="answer">
          {label ?? (controller ? 'Connect' : 'Join')}
        </Button>
      </div>
      <Roles jam={jam} onChange={choose} />
      <MidiQuestion jam={jam} />
    </form>
  );
}

/** Two very different evenings, so both are there to be read, with what they mean for this device. */
function Roles({ jam, onChange }: { jam: Jam; onChange: (controller: boolean) => void }) {
  const { controller } = jam;
  const host = hostName(jam);
  // As a controller this page has no sound of its own, whatever the link allows.
  const isQuiet = controller ? isWithoutInputs(jam) : isSilent(jam);
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (!event.key.startsWith('Arrow')) return;
    event.preventDefault();
    onChange(!controller);
    event.currentTarget.querySelector<HTMLElement>('[aria-checked="false"]')?.focus();
  };
  return (
    <div className="door-roles" role="radiogroup" aria-label="How you join" onKeyDown={onKeyDown}>
      <div>
        <Role
          label="Join as a player"
          detail={
            isQuiet
              ? `This device stays silent. You hear everything through ${host}'s speakers.`
              : 'You hear everybody in this browser. Headphones are best.'
          }
          on={!controller}
          onChoose={() => onChange(false)}
        />
      </div>
      <div className="door-controller">
        <Role
          label="Connect as a controller"
          detail={`You switch ${host}'s pedals and sounds. No notes, and no sound from this device.`}
          on={controller}
          onChoose={() => onChange(true)}
        />
      </div>
    </div>
  );
}

function Role({ label, detail, on, onChoose }: { label: string; detail: string; on: boolean; onChoose: () => void }) {
  return (
    <button type="button" role="radio" aria-checked={on} tabIndex={on ? 0 : -1} className="row" data-choice onClick={onChoose}>
      <Lamp on={on} />
      <span className="row-text">
        <b>{label}</b>
        <small>{detail}</small>
      </span>
    </button>
  );
}

/** The browser asks as soon as somebody joins, and says nothing about what for. */
function MidiQuestion({ jam }: { jam: Jam }) {
  const link = useLink();
  if (jam.controller || link.state !== 'askPermission') return null;
  return (
    <p className="door-hint">
      If the browser asks about MIDI devices, choose Allow. That is how your keyboard, pads or guitar get in.
    </p>
  );
}

/** What there is to press besides the form. Whoever is outside for good may still play on their own. */
function Ways({ jam, action }: { jam: Jam; action: DoorWords['action'] }) {
  const does = action?.does;
  const isOver = jam.state === 'refused' || jam.state === 'ended';
  const act = () => (does === 'reload' ? reload() : jam.join(jam.name, { controller: jam.controller }));
  return (
    <div className="door-ways">
      {(does === 'now' || does === 'back' || does === 'reload') && (
        <Button size="large" variant="answer" onClick={act}>
          {action!.label}
        </Button>
      )}
      {jam.state === 'waiting' && <NeverMind key={does} onClick={jam.leave} />}
      {jam.state === 'reconnecting' && <LeaveButton jam={jam} label="Leave the session" size="large" variant="second" />}
      {isOver && does !== 'back' && (
        <a className="button second large door-way" href={PLAY_HERE}>
          {PLAY_ON}
        </a>
      )}
    </div>
  );
}

/** The buttons with which the host answers a knock wait as long. */
const QUIET_MS = 600;

/** It comes up where a finger has just asked for something, and is not meant by the second tap. */
function NeverMind({ onClick }: { onClick: () => void }) {
  const [since] = useState(() => performance.now());
  return (
    <Button size="large" variant="second" onClick={() => performance.now() - since > QUIET_MS && onClick()}>
      Never mind
    </Button>
  );
}

/** The host may be in the middle of a take, and a knock makes no sound there. */
const PATIENCE_MS = 20_000;

/** For somebody who begins to wonder. It stands below the button, which does not move. */
function Patience({ jam }: { jam: Jam }) {
  const [since] = useState(() => Date.now());
  const [now, setNow] = useState(since);
  useEffect(() => {
    const ticker = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(ticker);
  }, []);
  const isLong = now - since >= PATIENCE_MS;
  return (
    <div className="door-patience">
      <p role="status">
        {isLong && `${jam.host ?? 'The host'} sees only a quiet note on the screen. If nothing happens, send a message.`}
      </p>
      {isLong && <p role="timer">Waiting for {waitedFor(now - since)}</p>}
    </div>
  );
}
