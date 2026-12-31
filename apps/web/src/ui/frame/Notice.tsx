import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { useAudio, useJam, useOpened, useStudio } from '../../core/react';
import type { Said } from '../../core/studio';
import { Button, Icon } from '../controls';

/** The sheet that is open. */
export type Beside = 'songs' | 'guitar' | null;

/**
 * Where a notice stands. In the free part of the second line it is only words. Beside a sheet it lies over what is
 * dimmed, and for a guest over the people, so there it has a body.
 */
export function useNoticeClass(beside: Beside): string {
  const jam = useJam();
  if (beside) return `notice ${beside === 'guitar' ? 'at-left' : 'at-right'} narrowed`;
  return jam ? 'notice at-right' : 'notice at-right in-line';
}

const SIZES = [18, 17, 16, 15];

/** Smaller letters are better than a second line. */
function useOneLine<T extends HTMLElement>(text: string | undefined, className: string): RefObject<T | null> {
  const ref = useRef<T>(null);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const { style } = element;
    style.whiteSpace = 'nowrap';
    for (const size of SIZES) {
      style.fontSize = `${size}px`;
      if (element.scrollWidth <= element.clientWidth) break;
    }
    style.whiteSpace = '';
  }, [text, className]);
  return ref;
}

/** What is wrong, without what the button beside it says already. */
export const troubleWords = (message: string): string => message.replace(/, then try again\.$/, '.').replace(/ Tap to try again\.$/, '');

/** Long enough to read twice from the guitar stool. */
const readingTime = (text: string) => 3500 + text.length * 60;

/** What has been on the screen. This goes away with the view it stands in, and must not begin again with the next one. */
const seen = new WeakSet<Said>();

/**
 * What the app has to say: in the second row, where it covers nothing you play or edit, and next
 * to an open sheet rather than on it. A notice leaves by itself or with a tap; trouble with the
 * sound stays until it is over. The same words said again are shown again: somebody who tries a second time wants an
 * answer to that too.
 *
 * Put it on the screen only where it can be read. What was said before that, such as why the last song did not open,
 * is waiting for it.
 */
export function Notice({ beside }: { beside: Beside }) {
  const className = useNoticeClass(beside);
  const studio = useStudio();
  const audio = useAudio();
  const opened = useOpened();
  const [shown, setShown] = useState<Said | null>(null);

  // It is over with the next action, which may come at once, so it is taken as it is said and kept here.
  useEffect(() => {
    const listen = () => {
      const { said } = studio;
      if (!said || seen.has(said)) return;
      seen.add(said);
      setShown(said);
    };
    listen();
    return studio.subscribe(listen);
  }, [studio]);
  useEffect(() => {
    if (!shown) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Nobody reads in a tab that is out of sight. But going out of sight is what saves a song, and what is said then is
    // for the one who comes back.
    const begin = () => {
      clearTimeout(timer);
      if (document.visibilityState !== 'hidden') timer = setTimeout(() => setShown(null), readingTime(shown.text));
    };
    begin();
    document.addEventListener('visibilitychange', begin);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', begin);
    };
  }, [shown]);

  const trouble = audio.state === 'failed' ? troubleWords(audio.message ?? '') : undefined;
  const isOver = shown?.song !== undefined && shown.song !== opened;
  const text = trouble ?? (isOver ? undefined : shown?.text) ?? (audio.state === 'off' ? audio.message : undefined);
  const words = useOneLine<HTMLButtonElement & HTMLSpanElement>(text, className);
  if (audio.state === 'failed') {
    return (
      <div className={`${className} trouble`} role="alert">
        <Icon name="warning" />
        <span ref={words}>{text}</span>
        <Button variant="answer" onClick={() => void studio.start()}>
          Try again
        </Button>
      </div>
    );
  }
  return (
    <div role="status">
      {text && (
        <button ref={words} type="button" className={className} onClick={() => setShown(null)}>
          {text}
        </button>
      )}
    </div>
  );
}
