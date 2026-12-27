/**
 * The whole interface: the frame with its sheets, and one of three views.
 *
 *     App
 *       TopBar        song, transport, bar and beat, tempo, cycle, click, undo, volume
 *       SecondRow     the views, what the open one puts there (see frame/ViewLine.tsx), tuner, session, notices
 *       PlayView | ArrangeView | MixView | TunerView, under the RecordOverlay
 *         the neck with the chord and the guitar's state over it; elsewhere a NeckStrip has them, or the two lines
 *       AskPanel      Roadie, beside any view
 *       SongsSheet | GuitarSheet
 *       StartScreen   until the first tap
 *
 * For a guest in somebody else's song it is slimmer: the people stand beside the views, and what guests cannot
 * have is left out. What they see before and after is in jam/Door.tsx.
 */
import { lazy, Suspense, useEffect, useState } from 'react';
import './tokens.css';
import './App.css';
import { isControllerMode } from '../core/jam';
import { useJam, useStudio, useView } from '../core/react';
import { PRESET_FRAGMENT } from '../core/presetShare';
import { PedalNotice } from './board/PedalNotice';
import { playShows } from './board/pedals';
import { workspace } from './frame/workspace';
import { Boundary } from './frame/Boundary';
import './frame/devGuitar';
import './frame/frame.css';
import { Notice } from './frame/Notice';
import { RecordOverlay } from './frame/RecordOverlay';
import { SecondRow } from './frame/SecondRow';
import { useShortcuts } from './frame/shortcuts';
import { StartScreen } from './frame/StartScreen';
import { controllerOpen, sheet, showroomOpen } from './frame/state';
import { TopBar } from './frame/TopBar';
import { GuitarSheet } from './guitar/GuitarSheet';
import { Listening } from './jam/Listening';
import { Pocket } from './jam/Pocket';
import './mobile/mobile.css';
import { MobileMoreSheet } from './mobile/MobileMoreSheet';
import { MobileNav } from './mobile/MobileNav';
import { mobileMoreOpen } from './mobile/state';
import { useIsPhone } from './mobile/viewport';
import { PlayView } from './play/PlayView';
import { clearSelection, setSelection, useSelection } from './selection';
import { SongsSheet } from './songs/SongsSheet';
import { askPanel } from './store';

/** Lazily loaded secondary views to keep initial Play load fast. */
const ArrangeView = lazy(async () => ({ default: (await import('./arrange/ArrangeView')).ArrangeView }));
const MixView = lazy(async () => ({ default: (await import('./mix/MixView')).MixView }));
const TunerView = lazy(async () => ({ default: (await import('./tuner/TunerView')).TunerView }));
const AskPanel = lazy(async () => ({ default: (await import('./ai/AskPanel')).AskPanel }));
const ControllerView = lazy(async () => ({ default: (await import('./controller')).ControllerView }));
const GuitarShowroom = lazy(async () => ({ default: (await import('./showroom')).GuitarShowroom }));

/** Top-level application frame switching cleanly between desktop, tablet, and phone workstation shells. */
export function App() {
  const studio = useStudio();
  const layout = workspace.use();
  const jam = useJam();
  const [started, setStarted] = useState(() => {
    if (!studio.jam) return false;
    setSelection({ view: 'play' });
    // The tap on Join was the first one. After a reload there was none yet.
    return studio.audio.state !== 'off';
  });
  const chosen = useSelection((selection) => selection.view);
  const tuning = useView((view) => view.tuner);
  const controlling = controllerOpen.use();
  const showroom = showroomOpen.use();
  const asking = askPanel.use();
  const view = tuning ? 'tuner' : controlling ? 'controller' : chosen;
  const open = sheet.use();
  const moreOpen = mobileMoreOpen.use();
  const shows = playShows.use();
  const isPhone = useIsPhone();
  const close = () => sheet.set(null);
  useShortcuts();
  useNoBrowserGestures();
  useFreshSelection();
  useEffect(() => {
    if (!studio.jam && location.hash.startsWith(PRESET_FRAGMENT)) sheet.set('songs');
  }, [studio]);

  if (isControllerMode(jam)) {
    return (
      <>
        <Boundary fallback={null}>
          <Suspense fallback={null}>
            <ControllerView />
          </Suspense>
        </Boundary>
        {!started && <StartScreen onDone={() => setStarted(true)} />}
      </>
    );
  }
  if (jam && isPhone) {
    return (
      <>
        <Pocket jam={jam} />
        {!started && <StartScreen onDone={() => setStarted(true)} />}
      </>
    );
  }
  if (view === 'controller') {
    return (
      <>
        <Boundary fallback={null}>
          <Suspense fallback={null}>
            <ControllerView onExit={() => controllerOpen.set(false)} />
          </Suspense>
        </Boundary>
        {!started && <StartScreen onDone={() => setStarted(true)} />}
      </>
    );
  }
  return (
    <div className="app" data-phone={isPhone || undefined}
      data-transport-bottom={layout.transportBottom || undefined}
      data-views-bottom={layout.viewsBottom || undefined}
      data-instrument-top={layout.instrumentTop || undefined}
      data-panel-left={layout.panelLeft || undefined}
      data-controls-left={layout.controlsLeft || undefined}
      data-patch-bottom={layout.patchBottom || undefined}>
      <TopBar />
      <div className="below" data-behind-sheets>
        {!isPhone && <SecondRow />}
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
          {asking && !jam && (
            <Boundary fallback={null}>
              <Suspense fallback={<aside className="side-panel" />}>
                <AskPanel />
              </Suspense>
            </Boundary>
          )}
          <RecordOverlay overNeck={view === 'play'} />
        </main>
      </div>
      {isPhone && <MobileNav />}
      <Notice beside={open} />
      <PedalNotice beside={open} />
      <Boundary resetKey={`${open ?? ''}-${moreOpen ? 'more' : ''}`} fallback={null}>
        {open === 'songs' && !jam && <SongsSheet onClose={close} />}
        {open === 'guitar' && <GuitarSheet onClose={close} />}
        {showroom && !jam && (
          <Suspense fallback={null}>
            <GuitarShowroom onClose={() => showroomOpen.set(false)} />
          </Suspense>
        )}
        {moreOpen && isPhone && <MobileMoreSheet onClose={() => mobileMoreOpen.set(false)} />}
      </Boundary>
      {!started && <StartScreen onDone={() => setStarted(true)} />}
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
