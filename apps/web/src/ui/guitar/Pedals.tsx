import { useEffect, useEffectEvent, useId, useRef, useState } from 'react';
import { useStudio, useView } from '../../core/react';
import type { Mapping, RemoteCommand } from '../../core/model';
import { Button, IconButton } from '../controls';
import { Swaps } from '../frame/Swaps';
import { isUsualOrder, resetCommands, swapControls, workspace } from '../frame/workspace';
import { commandName, COMMANDS, GROUPS, triggerName } from './commands';

/** What a pedal or a knob does: those that were taught, and everything they can be taught. */
export function Pedals() {
  const studio = useStudio();
  const { mappings, learning } = useView((view) => ({ mappings: view.mappings, learning: view.learning }));
  const [forgotten, setForgotten] = useState<Mapping | null>(null);
  /** The commands are being put in an order, so that a tap teaches nothing. */
  const [isOrdering, setOrdering] = useState(false);
  const order = useRef<HTMLButtonElement>(null);
  const { midi } = workspace.use();
  const id = useId();
  const learn = (command: RemoteCommand | null) => {
    setForgotten(null);
    studio.dispatch({ type: 'learn', command });
  };
  // Otherwise the next pedal press, perhaps minutes later, would be taken for the answer.
  useEffect(
    () => () => {
      if (studio.view.learning) studio.dispatch({ type: 'learn', command: null });
    },
    [studio],
  );
  const head = (
    <header className="pedals-head">
      <h3>Pedals and knobs</h3>
      <Button
        ref={order}
        edge="end"
        onClick={() => {
          learn(null);
          setOrdering(!isOrdering);
        }}
      >
        {isOrdering ? 'Done' : 'Change the order'}
      </Button>
    </header>
  );
  if (isOrdering) {
    return (
      <section>
        {head}
        <Swaps label="Order of the commands" names={midi.map((place) => COMMANDS[place]!.name)} onSwap={(a, b) => swapControls(a, b, 'midi')} />
        {!isUsualOrder(midi) && (
          <Button
            icon="reset"
            edge="start"
            onClick={() => {
              // This button goes with it.
              order.current?.focus({ preventScroll: true });
              resetCommands();
            }}
          >
            Back to the usual order
          </Button>
        )}
      </section>
    );
  }
  return (
    <section>
      {head}
      {mappings.length > 0 && (
        <ul className="mappings">
          {mappings.map((mapping) => (
            <li key={JSON.stringify(mapping.trigger)}>
              <b>{commandName(mapping.command)}</b>
              <span>{triggerName(mapping.trigger)}</span>
              <IconButton
                icon="trash"
                label={`Forget ${inSentence(triggerName(mapping.trigger))}`}
                onClick={() => {
                  studio.dispatch({ type: 'removeMapping', trigger: mapping.trigger });
                  setForgotten(mapping);
                }}
              />
            </li>
          ))}
        </ul>
      )}
      {forgotten && (
        <div className="forgotten" role="status">
          <span id={`${id}forgotten`}>
            {triggerName(forgotten.trigger)} no longer runs {commandName(forgotten.command)}.
          </span>
          {/* The bin that was pressed is gone. */}
          <Button
            key={JSON.stringify(forgotten.trigger)}
            autoFocus
            icon="undo"
            aria-describedby={`${id}forgotten`}
            onClick={() => {
              learn(forgotten.command);
              buttonOf(forgotten.command)?.focus({ preventScroll: true });
            }}
          >
            Teach it again
          </Button>
        </div>
      )}
      <p className="explain">
        Choose what it should do, then press a pedal or turn a knob. A sustain pedal holds notes until you teach it
        something else.
      </p>
      {groupsOf(midi).map(({ name, commands }) => (
        <div key={name ?? ''}>
          {name && <h4 id={id + name}>{name}</h4>}
          <div className="learn-buttons" role="group" aria-labelledby={name && id + name}>
            {commands.map(({ command, name }) => {
              const taught = mappings.filter((one) => one.command === command).map(({ trigger }) => triggerName(trigger)).join(', ');
              return (
                <Button
                  key={command}
                  data-command={command}
                  aria-label={`Learn ${name}`}
                  aria-description={taught || undefined}
                  here={learning === command}
                  onClick={() => learn(learning === command ? null : command)}
                >
                  {name}
                  {taught && <small>{taught}</small>}
                </Button>
              );
            })}
          </div>
        </div>
      ))}
    </section>
  );
}

/** By what they are about, or in one row as the player has arranged them. */
function groupsOf(order: readonly number[]): { name?: string; commands: typeof COMMANDS }[] {
  if (!isUsualOrder(order)) return [{ commands: order.map((place) => COMMANDS[place]!) }];
  return GROUPS.map((name) => ({ name, commands: COMMANDS.filter(({ group }) => group === name) }));
}

const inSentence = (words: string) => words.charAt(0).toLowerCase() + words.slice(1);

const buttonOf = (command: RemoteCommand) => document.querySelector<HTMLElement>(`.learn-buttons [data-command=${command}]`);

/** Waits at the foot of the sheet, where it is in sight wherever one has scrolled to. */
export function LearnPrompt({ command }: { command: RemoteCommand }) {
  const studio = useStudio();
  const cancel = useEffectEvent(() => studio.dispatch({ type: 'learn', command: null }));
  useEffect(() => {
    // Before the sheet hears it, which would close.
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      cancel();
    };
    document.addEventListener('keydown', onKeyDown, { capture: true });
    return () => {
      document.removeEventListener('keydown', onKeyDown, { capture: true });
      // Cancel had it.
      if (document.activeElement === document.body) buttonOf(command)?.focus({ preventScroll: true });
    };
  }, [command]);
  return (
    <>
      <p className="learn-prompt" role="status">
        Press the pedal or turn the knob for <b>{commandName(command)}</b> now.
      </p>
      <Button variant="second" onClick={() => studio.dispatch({ type: 'learn', command: null })}>
        Cancel
      </Button>
    </>
  );
}
