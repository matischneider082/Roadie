/** The foot of the room: what a press will do, the presses themselves, and what has come of the last one. */
import { useId, type MouseEvent } from 'react';
import type { Patch } from '../../core/model';
import { Button, Lamp } from '../controls';
import type { Plan } from './putOn';
import type { useAudition } from './useAudition';

/** What has just happened, and the way back while there is one. */
export interface News {
  text: string;
  undo?: () => void;
}

/** The second half of a double click meets whatever has come to lie there, and nobody meant that. */
const once = (act: () => void) => (event: MouseEvent) => {
  if (event.detail < 2) act();
};

/** Always there, because a line that comes together with its words is not read aloud. */
export function Answer({ news }: { news: News | null }) {
  return (
    <div className="showroom-answer">
      <p role="status">{news?.text}</p>
      {news?.undo && (
        <Button icon="undo" edge="end" onClick={once(news.undo)}>
          Undo
        </Button>
      )}
    </div>
  );
}

interface PressesProps {
  plan: Plan;
  /** Something has just been said about the track, and the plan would say it again. */
  isAnswered: boolean;
  onPress: () => void;
  onOther?: () => void;
  audition: ReturnType<typeof useAudition>;
  /** What the main button gives, to be heard before. Null where there is nothing to hear. */
  sound: Patch | null;
  /** The moment it can be heard, for whatever moves with it. */
  onBegan: () => void;
}

export function Presses({ plan, isAnswered, onPress, onOther, audition, sound, onBegan }: PressesProps) {
  const line = useId();
  const { state, share, words } = audition;
  const isStill = state === 'still';
  const isLoading = state === 'coming' && share > 0;
  return (
    <>
      {!isAnswered && (
        <p id={line} className="showroom-plan">
          {plan.line}
        </p>
      )}
      <p className="showroom-heard">
        <span role="status">{isLoading ? 'Loading its recording…' : words}</span>
        {isLoading && ` ${Math.round(share * 100)}%`}
      </p>
      {plan.other && (
        <Button icon="plus" edge="start" onClick={once(() => onOther?.())}>
          {plan.other}
        </Button>
      )}
      <div className="showroom-presses">
        {sound && (
          <Button
            variant="second"
            className="showroom-listen"
            icon={isStill ? 'play' : 'stop'}
            onClick={() => (isStill ? void audition.play(sound, onBegan) : audition.stop())}
          >
            {isStill ? 'Audition' : 'Stop'}
          </Button>
        )}
        <Button
          // The same button before and after, so that whoever pressed it with a key still stands on it.
          variant={plan.on ? 'second' : 'answer'}
          className="showroom-main"
          picture={plan.on && <Lamp on />}
          aria-disabled={plan.on}
          aria-describedby={isAnswered ? undefined : line}
          onClick={once(() => !plan.on && onPress())}
        >
          {plan.button}
        </Button>
      </div>
    </>
  );
}
