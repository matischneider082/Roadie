import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type SyntheticEvent } from 'react';
import { NOT_CONNECTED } from '../../core/jam/words';
import { useAudio, useJam, useStudio, useView } from '../../core/react';
import { Button, Icon, whenOpened } from '../controls';
import { useSelection } from '../selection';
import { ABOUT_TOO_LOUD, TOO_LOUD } from './meter';
import { keepInPlace } from './noticePlace';
import { useTooLoud } from './useStatus';
import { workspace } from './workspace';

/** The sheet that is open. */
export type Beside = 'songs' | 'guitar' | 'help' | null;

/**
 * Where the news of a footswitch stands. In the free part of the second line it is only words. Beside a sheet it lies
 * over what is dimmed, and for a guest over the people, so there it has a body.
 */
export function useNoticeClass(beside: Beside): string {
  const jam = useJam();
  if (beside) return `notice ${beside === 'guitar' ? 'at-left' : 'at-right'} narrowed`;
  return jam ? 'notice at-right' : 'notice at-right in-line';
}

/** What is wrong, without what the button beside it says already. */
export const troubleWords = (message: string): string => message.replace(/, then try again\.$/, '.').replace(/ Tap to try again\.$/, '');

/** For the ear what stands at the main volume. Every stroke of a drum may be too loud, so it takes half a minute of peace before it is said again. */
function LoudnessAloud() {
  const isTooLoud = useTooLoud(30_000);
  return (
    <span className="read-aloud" aria-live="polite">
      {isTooLoud && `${TOO_LOUD}. ${ABOUT_TOO_LOUD}`}
    </span>
  );
}

/** Long enough to read twice from the guitar stool. */
const readingTime = (text: string) => 3500 + text.length * 60;

/**
 * What the app has to say, for a moment in the place of a name; noticePlace.ts chooses which. A notice leaves by
 * itself or with a tap. Trouble with the sound stays until it is over, and has a line of its own.
 */
export function Notice({ beside }: { beside: Beside }) {
  const studio = useStudio();
  const notice = useView((view) => view.notice);
  const said = useSyncExternalStore(studio.subscribe, () => studio.said);
  const audio = useAudio();
  const [shown, setShown] = useState<{ text: string } | null>(null);
  /** The one that somebody points at, or has reached with the keyboard. It waits for them. */
  const [held, setHeld] = useState<{ text: string } | null>(null);

  useEffect(() => {
    if (notice) setShown({ text: notice });
  }, [notice, said]);

  // Over a menu or a sheet that is opened next it would seem to be about that. What the same tap has said stays.
  const read = useRef<typeof shown>(null);
  useEffect(() => {
    read.current = shown;
  }, [shown]);
  useEffect(() => whenOpened(() => setShown((now) => (now === read.current ? null : now))), []);

  const isInSession = useJam()?.state === 'joined';
  useEffect(() => {
    if (isInSession) setShown((now) => (now?.text === NOT_CONNECTED ? null : now));
  }, [isInSession]);

  useEffect(() => {
    if (!shown || shown === held) return;
    const timer = setTimeout(() => setShown(null), readingTime(shown.text));
    return () => clearTimeout(timer);
  }, [shown, held]);

  const hold = (event: SyntheticEvent<HTMLElement>) => setHeld(event.currentTarget.matches(':hover, :focus') ? shown : null);

  const trouble = audio.state === 'failed' ? troubleWords(audio.message ?? '') : undefined;
  const text = trouble ?? shown?.text ?? (audio.state === 'off' ? audio.message : undefined);
  const isTrouble = trouble !== undefined;
  const view = useSelection((selection) => selection.view);
  const isTuning = useView((now) => now.tuner);
  const layout = workspace.use();
  const box = useRef<HTMLDivElement & HTMLButtonElement>(null);
  const words = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const { current: message } = box;
    if (message) return keepInPlace(message, words.current ?? message, isTrouble);
  }, [text, isTrouble, beside, view, isTuning, layout]);
  if (isTrouble) {
    return (
      <div ref={box} className="notice at-right trouble" role="alert">
        <Icon name="warning" />
        <span ref={words}>{text}</span>
        <Button variant="answer" onClick={() => void studio.start()}>
          Try again
        </Button>
      </div>
    );
  }
  return (
    <>
      <div role="status">
        {text && (
          <button
            ref={box}
            type="button"
            className="notice at-right"
            onClick={() => setShown(null)}
            onPointerEnter={hold}
            onPointerLeave={hold}
            onFocus={hold}
            onBlur={hold}
          >
            {text}
          </button>
        )}
      </div>
      <LoudnessAloud />
    </>
  );
}
