import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { isWithoutInputs, type Jam } from '../../core/jam';
import { useJam, useStudio, useView } from '../../core/react';
import { Button, Chooser } from '../controls';
import { LeaveButton } from '../jam/LeaveButton';
import { People } from '../jam/People';
import { SessionButton } from '../jam/SessionButton';
import { useSelection, type ViewName } from '../selection';
import { Boundary } from './Boundary';
import { Chord } from './Chord';
import { GuitarState } from './GuitarState';
import { neckIsShown, openShowroom, showView, toggleTuner } from './state';
import { ViewLinePlace } from './ViewLine';

const VIEWS: readonly { value: ViewName; label: string }[] = [
  { value: 'play', label: 'Play' },
  { value: 'arrange', label: 'Arrange' },
  { value: 'mix', label: 'Mix' },
];

/** The views, what belongs to the one that is open, the tuner and the session; for a guest, the people they play with. */
export function SecondRow() {
  const studio = useStudio();
  const jam = useJam();
  const chosen = useSelection((selection) => selection.view);
  const tuning = useView((view) => view.tuner);
  const hasNeck = neckIsShown.use() > 0;
  return (
    <div className="second-row">
      <Chooser<ViewName | ''>
        label="View"
        size="large"
        options={VIEWS}
        value={tuning ? '' : chosen}
        onChange={(next) => next && showView(studio, next)}
      />
      {/* Keep Showroom beside the view switcher so Ask for a sound and line-end actions never collide. */}
      {!jam && (
        <Button
          icon="guitar"
          className="showroom-trigger"
          aria-label="Showroom"
          title="Browse 3D studio gear showroom"
          onClick={() => openShowroom()}
        >
          Showroom
        </Button>
      )}
      <NoticePlace>
        {jam && (
          <Boundary fallback={null}>
            <People jam={jam} />
          </Boundary>
        )}
      </NoticePlace>
      {jam && <OwnTrack jam={jam} />}
      <ViewLinePlace />
      <div className="line-end">
        {/* Normally both stand beside a neck, and they are shown once. */}
        {!hasNeck && <Chord />}
        {!jam && <SessionButton />}
        {!hasNeck && <GuitarState />}
        {!isWithoutInputs(jam) && (
          <Button
            icon="tuningFork"
            className="tuner-button"
            here={tuning}
            aria-pressed={tuning}
            title={tuning ? 'Back to playing' : 'Tune the guitar'}
            onClick={() => toggleTuner(studio)}
          >
            Tuner
          </Button>
        )}
        {jam ? <LeaveButton jam={jam} /> : <SessionButton />}
      </div>
    </div>
  );
}

/**
 * The room that is left, for notices, because the words beside it are wanted at any moment. For a guest the people
 * stand here, and notices lie over them. `.notice` in frame.css reads where that is.
 */
function NoticePlace({ children }: { children: ReactNode }) {
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const { style } = document.documentElement;
    const measure = () => {
      const { right, width } = place.current!.getBoundingClientRect();
      style.setProperty('--notice-right', `${innerWidth - right}px`);
      style.setProperty('--notice-room', `${width}px`);
    };
    const resized = new ResizeObserver(measure);
    resized.observe(place.current!);
    return () => {
      resized.disconnect();
      style.removeProperty('--notice-right');
      style.removeProperty('--notice-room');
    };
  }, []);
  return (
    <div ref={place} className="notice-place">
      {children}
    </div>
  );
}

/** While a guest looks at somebody else's track: the way back. */
function OwnTrack({ jam }: { jam: Jam }) {
  const studio = useStudio();
  const armed = useView((view) => view.armed);
  const track = jam.me?.track ?? null;
  if (track === null || armed === track) return null;
  return (
    <Button className="own-track" icon="left" onClick={() => studio.dispatch({ type: 'armTrack', track })}>
      Your track
    </Button>
  );
}
