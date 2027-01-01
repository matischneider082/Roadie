import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import type { DesignerState } from '../../core/ai';
import { useStudio } from '../../core/react';
import { Button, Field, isKeyboardUser, Row } from '../controls';
import { listModels } from './models';
import { askPage, shortcut } from './state';
import { nameOf } from './words';

/** The recommended models first, then everything the service has. Any other name can be typed. */
export function ModelsPage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const ai = studio.ai.designer!;
  const { provider, problem, model } = designer;
  const [typed, setTyped] = useState('');
  const [found, setFound] = useState<{ id: string; name: string }[] | null>(null);
  const latest = useRef(0);
  const look = async () => {
    const mine = ++latest.current;
    setFound(null);
    const models = await ai.models();
    if (latest.current === mine) setFound(models);
  };
  useEffect(() => {
    void look();
    return () => void latest.current++;
  }, [ai]);

  const choose = (id: string) => {
    ai.setModel(id);
    askPage.set(shortcut.get() === 'models' ? 'ask' : 'service');
  };
  const { choices, own } = listModels(provider.models, found ?? [], typed);
  /** The one that the Tab key comes to. */
  const stop = choices.some(({ id }) => id === model) ? model : choices[0]?.id;
  /** As in a chooser: the arrow keys take the next one. Enter takes it too, and leaves. */
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    if (!step || !isKeyboardUser()) return;
    event.preventDefault();
    event.stopPropagation();
    const rows = [...event.currentTarget.querySelectorAll<HTMLElement>('[role=radio]')];
    const next = (rows.indexOf(document.activeElement as HTMLElement) + step + rows.length) % rows.length;
    ai.setModel(choices[next]!.id);
    rows[next]!.focus();
  };
  return (
    <div className="ask-page scrolls">
      <Field
        label="Search, or type a name"
        icon="search"
        value={typed}
        spellCheck={false}
        onChange={(event) => setTyped(event.currentTarget.value)}
      />
      {own && (
        <Row detail="Use this name as it is" onClick={() => choose(own)}>
          {own}
        </Row>
      )}
      <ul className="services" role="radiogroup" aria-label="Models" onKeyDown={onKeyDown}>
        {choices.map(({ id, word }) => (
          <li key={id} role="none">
            <Row
              role="radio"
              aria-checked={id === model}
              tabIndex={id === stop ? 0 : -1}
              current={id === model}
              detail={word}
              onClick={() => choose(id)}
            >
              {id}
            </Row>
          </li>
        ))}
      </ul>
      {!found && (
        <p className="hint" role="status">
          Looking for more
        </p>
      )}
      {found && problem && (
        <p className="ask-trouble" role="alert">
          {problem.say}
        </p>
      )}
      {found?.length === 0 && !problem && provider.models.length === 0 && (
        <p className="hint">{nameOf(provider)} has no models yet. Download one there first, then look again.</p>
      )}
      {found?.length === 0 && (
        <div className="ask-row">
          <Button variant="second" onClick={() => void look()}>
            Look again
          </Button>
        </div>
      )}
    </div>
  );
}
