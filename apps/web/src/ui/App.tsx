/**
 * The whole interface: the frame with its sheets, and one of three views.
 *
 *     App
 *       TopBar        song, transport, bar and beat, tempo, cycle, click, undo, volume
 *       SecondRow     the views, what the open one puts there (see frame/ViewLine.tsx), tuner, session, notices
 *       PlayView | ArrangeView | MixView | TunerView, under the RecordOverlay
 *         the neck with the chord and the guitar's state over it; elsewhere a NeckStrip has them, or the two lines
 *       AskPanel      asking a language model for a sound, beside the PlayView
 *       SongsSheet | GuitarSheet
 *       StartScreen   until the first tap
 *
 * For a guest in somebody else's song it is slimmer: the people stand beside the views, and what guests cannot
 * have is left out. What they see before and after is in jam/Door.tsx.
 */
import { lazy, Suspense, useCallback, useEffect, useState, useSyncExternalStore } from 'react';
import './tokens.css';
import './App.css';
import { useJam, useStudio, useView } from '../core/react';
import { PedalNotice } from './board/PedalNotice';
import { playShows } from './board/pedals';
import { Boundary } from './frame/Boundary';
import './frame/devGuitar';
import './frame/frame.css';
import { Notice } from './frame/Notice';
import { RecordOverlay } from './frame/RecordOverlay';
import { SecondRow } from './frame/SecondRow';
import { useShortcuts } from './frame/shortcuts';
import { StartScreen } from './frame/StartScreen';
import { sheet } from './frame/state';
import { TopBar } from './frame/TopBar';
import { GuitarSheet } from './guitar/GuitarSheet';
import { Listening } from './jam/Listening';
import { Pocket } from './jam/Pocket';
import { PlayView } from './play/PlayView';
import { clearSelection, setSelection, useSelection } from './selection';
import { SongsSheet } from './songs/SongsSheet';
import { askPanel } from './store';

const ArrangeView = lazy(async () => ({ default: (await import('./arrange/ArrangeView')).ArrangeView }));
const MixView = lazy(async () => ({ default: (await import('./mix/MixView')).MixView }));
const TunerView = lazy(async () => ({ default: (await import('./tuner/TunerView')).TunerView }));
const AskPanel = lazy(async () => ({ default: (await import('./ai/AskPanel')).AskPanel }));

/** Guests come with whatever they have in their pockets. */
const phone = window.matchMedia('(max-width: 799px), (max-height: 559px)');

function useMatches(query: MediaQueryList): boolean {
  const watch = useCallback(
    (changed: () => void) => {
      query.addEventListener('change', changed);
      return () => query.removeEventListener('change', changed);
    },
    [query],
  );
  return useSyncExternalStore(watch, () => query.matches);
}

export function App({ projectLink = null }: { projectLink?: string | null }) {
  const studio = useStudio();
  const jam = useJam();
  const [started, setStarted] = useState(() => {
    if (!studio.jam) return false;
    setSelection({ view: 'play' });
    // The tap on Join was the first one. After a reload there was none yet.
    return studio.audio.state !== 'off';
  });
  const chosen = useSelection((selection) => selection.view);
  const tuning = useView((view) => view.tuner);
  const asking = askPanel.use();
  const view = tuning ? 'tuner' : chosen;
  const open = sheet.use();
  const shows = playShows.use();
  const isPhone = useMatches(phone);
  const close = () => sheet.set(null);
  useShortcuts();
  useNoBrowserGestures();
  useFreshSelection();

  if (jam && isPhone) {
    return (
      <>
        <Pocket jam={jam} />
        {!started && <StartScreen onDone={() => setStarted(true)} />}
      </>
    );
  }
  return (
    <div className="app">
      <TopBar />
      <div className="below" data-behind-sheets>
        <SecondRow />
        <main className="view" data-board={(view === 'play' && shows === 'board') || undefined}>
          <div className="view-main">
            <Boundary resetKey={view}>
              <Suspense fallback={null}>
                {view === 'play' && (jam?.rights === 'listen' ? <Listening jam={jam} /> : <PlayView />)}
                {view === 'arrange' && <ArrangeView />}
                {view === 'mix' && <MixView />}
                {view === 'tuner' && <TunerView />}
              </Suspense>
            </Boundary>
          </div>
          {asking && !jam && view === 'play' && (
            <Boundary fallback={null}>
              <Suspense fallback={<aside className="side-panel" />}>
                <AskPanel />
              </Suspense>
            </Boundary>
          )}
          <RecordOverlay overNeck={view === 'play'} />
        </main>
      </div>
      <Notice beside={open} />
      <PedalNotice beside={open} />
      <Boundary resetKey={open ?? ''} fallback={null}>
        {open === 'songs' && !jam && <SongsSheet onClose={close} />}
        {open === 'guitar' && <GuitarSheet onClose={close} />}
      </Boundary>
      {!started && <StartScreen projectLink={jam ? null : projectLink} onDone={() => setStarted(true)} />}
    </div>
  );
}

/** A long press must not open the browser's menu, nor a pinch or Ctrl with the wheel zoom the page. */
function useNoBrowserGestures(): void {
  useEffect(() => {
    const onContextMenu = (event: Event) => {
      // Fields keep it: that is how a finger pastes.
      if (!(event.target as Element).closest('input, textarea')) event.preventDefault();
    };
    const onWheel = (event: WheelEvent) => {
      if (event.ctrlKey) event.preventDefault();
    };
    const onDrag = (event: DragEvent) => event.preventDefault();
    document.addEventListener('contextmenu', onContextMenu);
    document.addEventListener('wheel', onWheel, { passive: false });
    document.addEventListener('dragstart', onDrag);
    return () => {
      document.removeEventListener('contextmenu', onContextMenu);
      document.removeEventListener('wheel', onWheel);
      document.removeEventListener('dragstart', onDrag);
    };
  }, []);
}

/** Selected ids mean nothing in another song. */
function useFreshSelection(): void {
  const studio = useStudio();
  // `currentSong` is replaced after the view, so this looks one step later.
  const project = useView((view) => view.project);
  const [song, setSong] = useState(studio.currentSong);
  useEffect(() => {
    if (studio.currentSong === song) return;
    setSong(studio.currentSong);
    clearSelection();
  }, [project, song, studio]);
}
