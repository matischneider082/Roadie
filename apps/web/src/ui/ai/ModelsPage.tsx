import { useEffect, useRef, useState } from 'react';
import type { DesignerState } from '../../core/ai';
import { useStudio } from '../../core/react';
import { Button, Field, Row } from '../controls';
import { listModels, type Choice } from './models';
import { askPage } from './state';
import { nameOf } from './words';

/** The recommended models first, then everything the service has. Any other name can be typed. */
export function ModelsPage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const ai = studio.ai.designer!;
  const { provider, problem } = designer;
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
    askPage.set('service');
  };
  const { choices, own } = listModels(provider.models, found ?? [], typed);
  return (
    <div className="ask-page scrolls">
      <Field
        label="Search, or type a name"
        icon="search"
        value={typed}
        spellCheck={false}
        onChange={(event) => setTyped(event.currentTarget.value)}
      />
      <ul className="services" role="radiogroup" aria-label="Models">
        {own && <ModelRow choice={{ id: own, word: 'Use this name as it is' }} chosen={false} onChoose={choose} />}
        {choices.map((choice) => (
          <ModelRow key={choice.id} choice={choice} chosen={choice.id === designer.model} onChoose={choose} />
        ))}
      </ul>
      {!found && <p className="hint">Looking for more</p>}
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

function ModelRow({ choice, chosen, onChoose }: { choice: Choice; chosen: boolean; onChoose: (id: string) => void }) {
  return (
    <li>
      <Row role="radio" aria-checked={chosen} current={chosen} detail={choice.word} onClick={() => onChoose(choice.id)}>
        {choice.id}
      </Row>
    </li>
  );
}
