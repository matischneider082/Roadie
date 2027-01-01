/**
 * Keeps the screen on, and where that cannot be done says so while there is still time to do something about it: the
 * next press of a foot would wake the phone instead of the pedal. Read once, it does not come back in this visit.
 */
import { Button } from '../controls';
import { createStore } from '../store';
import './dark-screen.css';
import { useWakeLock, type ScreenState } from './useWakeLock';

/** What can be done about it, and what a narrow place leaves out. */
const WORDS: Partial<Record<ScreenState, [first: string, rest: string]>> = {
  missing: ['Set it to stay on', ' in this device\'s settings'],
  refused: ['Turn off battery saving', ', or set it to stay on'],
};

const wasRead = createStore(false);

export function DarkScreen() {
  const state = useWakeLock();
  const words = wasRead.use() ? undefined : WORDS[state];
  return (
    <div className="dark-screen" data-open={words ? '' : undefined} data-behind-sheets>
      <p role="status">
        {words && (
          <>
            This screen may go dark during a song. {words[0]}
            <span className="dark-screen-more">{words[1]}</span>.
          </>
        )}
      </p>
      {words && (
        <Button
          edge="end"
          onClick={() => {
            wasRead.set(true);
            document.querySelector<HTMLElement>('main h1')?.focus({ preventScroll: true });
          }}
        >
          Got it
        </Button>
      )}
    </div>
  );
}
