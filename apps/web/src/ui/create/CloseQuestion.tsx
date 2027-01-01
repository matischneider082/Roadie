import { useRef } from 'react';
import { useView } from '../../core/react';
import { Button } from '../controls';

/** Nobody has read the question by then, so it is the second tap of a double one. */
const TOO_SOON_MS = 500;

interface CloseQuestionProps {
  yes: string;
  /** The one filled answer on the screen. Beside the bright button of Create both are outlined. */
  isFilled: boolean;
  onAnswer: (isYes: boolean) => void;
}

/** Asked where the tap was, before the open song makes way for another one. Escape is a no. */
export function CloseQuestion({ yes, isFilled, onAnswer }: CloseQuestionProps) {
  const name = useView((view) => view.project.name);
  const asked = useRef(performance.now());
  const answer = (isYes: boolean) => () => {
    if (performance.now() - asked.current > TOO_SOON_MS) onAnswer(isYes);
  };
  return (
    <div
      className="create-ask"
      role="alertdialog"
      aria-labelledby="create-ask"
      onKeyDown={(event) => {
        if (event.key !== 'Escape') return;
        event.stopPropagation();
        onAnswer(false);
      }}
    >
      <p id="create-ask">
        Close <b>{name}</b>? It stays under Your songs, but its undo steps are lost.
      </p>
      <Button variant="second" autoFocus onClick={answer(false)}>
        Keep it open
      </Button>
      <Button variant={isFilled ? 'answer' : 'second'} onClick={answer(true)}>
        {yes}
      </Button>
    </div>
  );
}
