import type { ReactNode } from 'react';
import { Icon } from '../controls';
import { askFocus } from '../frame/state';
import { partsOf, withoutCommonWay, type Part } from './answer';
import { askPage, wishDraft } from './state';

/** An answer of Roadie. What can be sent, or opened in the guide, is a button. */
export function Reply({ answer, onSend }: { answer: string; onSend: (request: string) => void }) {
  return partsOf(answer).map((part, i, all) => <OnePart key={i} part={part} next={all[i + 1]} onSend={onSend} />);
}

function OnePart({ part, next, onSend }: { part: Part; next: Part | undefined; onSend: (request: string) => void }) {
  switch (part.kind) {
    case 'text':
      if (next?.kind === 'requests' && !/[.:!?]$/.test(part.text)) return <h3>{part.text}</h3>;
      return <p className="ask-say">{part.text}</p>;
    case 'steps':
      return (
        <ol className="ask-steps" start={part.from}>
          {part.steps.map((step, i) => (
            <li key={i}>{step}</li>
          ))}
        </ol>
      );
    case 'points':
      return (
        <ul className="ask-steps">
          {part.points.map((point, i) => (
            <li key={i}>{point}</li>
          ))}
        </ul>
      );
    case 'requests':
      return (
        <div className="starters">
          {part.requests.map((request) => (
            <button type="button" key={request} onClick={() => onSend(request)}>
              {request}
            </button>
          ))}
        </div>
      );
    case 'places': {
      const words = withoutCommonWay(part.places);
      return part.places.map((place, i) => (
        <Way key={place} name={place} onGo={() => onSend(place)}>
          {words[i]}
        </Way>
      ));
    }
    case 'wish':
      return (
        <Way
          onGo={() => {
            wishDraft.set(part.words);
            askFocus.set(true);
            askPage.set('ask');
          }}
        >
          Ask Sound design for this
        </Way>
      );
  }
}

/** Leads on, on a line of its own. */
function Way({ name, onGo, children }: { name?: string; onGo: () => void; children: ReactNode }) {
  return (
    <button type="button" className="ask-way" aria-label={name} onClick={onGo}>
      {children}
      <Icon name="right" size={18} />
    </button>
  );
}
