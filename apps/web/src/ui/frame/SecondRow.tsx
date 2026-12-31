import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { isWithoutInputs, type Jam } from '../../core/jam';
import { useJam, useStudio, useView } from '../../core/react';
import { RoadiePick } from '../ai/Pick';
import { useAiState } from '../ai/useAiState';
import { Button, Chooser } from '../controls';
import { LeaveButton } from '../jam/LeaveButton';
import { People } from '../jam/People';
import { SessionButton } from '../jam/SessionButton';
import { useSelection, type ViewName } from '../selection';
import { askPanel } from '../store';
import { Boundary } from './Boundary';
import { Chord } from './Chord';
import { GuitarState } from './GuitarState';
import { goAsk, neckIsShown, openShowroom, showView, singleKeys, toggleTuner } from './state';
import { Layout } from './Layout';
import { workspace } from './workspace';
import { ViewLinePlace } from './ViewLine';
import { useViewNames } from './viewNames';
import { BARS } from './words';

const VIEWS: readonly { value: ViewName; label: string }[] = [
  { value: 'create', label: 'Create' },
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
  const asking = askPanel.use();
  const letters = singleKeys.use() === 'on';
  const soundsWait = useAiState().unseen === 'sounds';
  const hasNeck = neckIsShown.use() > 0;
  const isListener = jam?.rights === 'listen';
  const row = useRef<HTMLDivElement>(null);
  useViewNames(row, '[aria-checked=true]');
  return (
    <div ref={row} className="second-row">
      <Chooser<ViewName | ''>
        label="View"
        size="large"
        byEnter
        options={jam ? VIEWS.filter(({ value }) => value !== 'create') : VIEWS}
        value={tuning ? '' : chosen}
        onChange={(next) => next && showView(studio, next)}
      />
      {!jam && (
        <Button
          icon="guitar"
          className="showroom-trigger"
          aria-label="Showroom"
          title={BARS.Showroom}
          onClick={() => openShowroom()}
        >
          Showroom
        </Button>
      )}
      {!jam && <Layout />}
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
        {!hasNeck && <GuitarState />}
        {!isWithoutInputs(jam) && !isListener && (
          <Button
            icon="tuningFork"
            className="tuner-button"
            here={tuning}
            aria-pressed={tuning}
            title={tuning ? 'Back to playing' : BARS.Tuner}
            onClick={() => toggleTuner(studio)}
          >
            Tuner
          </Button>
        )}
        {jam ? <LeaveButton jam={jam} /> : (
          <>
            <SessionButton />
            <Button className="roadie-button" picture={<RoadiePick size={40} />} here={asking} aria-expanded={asking} title={letters ? `${BARS.Roadie} (S)` : BARS.Roadie}
              // The face shows it. The name says it.
              aria-label={soundsWait ? 'Roadie, new sounds are ready' : undefined}
              onClick={() => asking ? askPanel.set(false) : goAsk(studio)}>
              Roadie
            </Button>
          </>
        )}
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
  const layout = workspace.use();
  useLayoutEffect(() => {
    const { style } = document.documentElement;
    const measure = () => {
      const { right, width } = place.current!.getBoundingClientRect();
      const row = place.current!.parentElement!.getBoundingClientRect();
      style.setProperty('--notice-y', `${row.top + row.height / 2}px`);
      style.setProperty('--notice-right', `${innerWidth - right}px`);
      style.setProperty('--notice-room', `${width}px`);
    };
    const resized = new ResizeObserver(measure);
    resized.observe(place.current!);
    return () => {
      resized.disconnect();
      style.removeProperty('--notice-right');
      style.removeProperty('--notice-room');
      style.removeProperty('--notice-y');
    };
  }, [layout]);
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
