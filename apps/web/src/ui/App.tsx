/**
 * The whole interface: the frame with its sheets, and one of three views.
 *
 *     App
 *       TopBar        song, transport, bar and beat, tempo, cycle, click, undo, volume
 *       SecondRow     the views, what the open one puts there (see frame/ViewLine.tsx), tuner, session, notices
 *       CreateView, with CreateNav in the place of SecondRow and the TopBar at the bottom
 *       PlayView | ArrangeView | MixView | TunerView, under the RecordOverlay
 *         the neck with the chord and the guitar's state over it; elsewhere a NeckStrip has them, or the two lines
 *       AskPanel      Roadie the pick, beside any view; its button is in the corner
 *       SongsSheet | GuitarSheet
 *       StartScreen   until the first tap
 *
 * On a phone the PhoneShell takes the place of the SecondRow: every view is one pedal, and a swipe brings the next.
 *
 * For a guest in somebody else's song it is slimmer: the people stand beside the views, and what guests cannot
 * have is left out. What they see before and after is in jam/Door.tsx.
 */
import { lazy, Suspense, useEffect, useState, type ComponentType } from 'react';
import './tokens.css';
import './App.css';
import { isControllerMode } from '../core/jam';
import { useJam, useStudio, useView } from '../core/react';
import { PRESET_FRAGMENT } from '../core/presetShare';
import { PedalNotice } from './board/PedalNotice';
import { playShows } from './board/pedals';
import { CreateNav } from './create/CreateNav';
import { useExtra } from './extras/extras';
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
import { PhoneShell } from './mobile/PhoneShell';
import { mobileMoreOpen } from './mobile/state';
import { useIsPhone } from './mobile/viewport';
import { PlayView } from './play/PlayView';
import { clearSelection, setSelection, useSelection } from './selection';
import { SongsSheet } from './songs/SongsSheet';
import { askPanel } from './store';

/** Lazily loaded secondary views to keep initial Play load fast. */
const [ArrangeView, loadArrange] = ahead(async () => (await import('./arrange/ArrangeView')).ArrangeView);
const CreateView = lazy(async () => ({ default: (await import('./create/CreateView')).CreateView }));
const [MixView, loadMix] = ahead(async () => (await import('./mix/MixView')).MixView);
const [TunerView, loadTuner] = ahead(async () => (await import('./tuner/TunerView')).TunerView);
const AskPanel = lazy(async () => ({ default: (await import('./ai/AskPanel')).AskPanel }));
const ControllerView = lazy(async () => ({ default: (await import('./controller')).ControllerView }));
const PlaySong = lazy(async () => ({ default: (await import('./songs/PlaySong')).PlaySong }));
const GuitarShowroom = lazy(async () => ({ default: (await import('./showroom')).GuitarShowroom }));

/**
 * Like `lazy`, and the second part fetches it before it is wanted. What is there by then is shown at once: React would
 * otherwise leave the place empty for a moment, and a finger that is quick would touch nothing.
 */
function ahead(load: () => Promise<ComponentType>): [ComponentType, () => Promise<unknown>] {
  let ready: { default: ComponentType } | undefined;
  const fetch = async () => (ready = { default: await load() });
  // React takes the answer of this one within the call.
  const now = { then: (done: (view: typeof ready) => void) => done(ready) } as unknown as ReturnType<typeof fetch>;
  return [lazy(() => (ready ? now : fetch())), fetch];
}

/** Top-level application frame switching cleanly between desktop, tablet, and phone workstation shells. */
export function App({ projectLink = null }: { projectLink?: string | null }) {
  const studio = useStudio();
  const layout = workspace.use();
  const jam = useJam();
  const [started, setStarted] = useState(() => {
    if (!studio.jam) return false;
    setSelection({ view: 'play' });
    // The tap on Join was the first one. After a reload there was none yet.
    return studio.audio.state !== 'off';
  });
  const wanted = useSelection((selection) => selection.view);
  // A guest has nothing to write in somebody else's song.
  const chosen = jam && wanted === 'create' ? 'play' : wanted;
  const tuning = useView((view) => view.tuner);
  const controlling = controllerOpen.use();
  const showroom = showroomOpen.use();
  const asking = askPanel.use();
  const graphite = useExtra('graphite');
  const view = tuning ? 'tuner' : controlling ? 'controller' : chosen;
  const open = sheet.use();
  const [playingSong, setPlayingSong] = useState(false);
  const moreOpen = mobileMoreOpen.use();
  const shows = playShows.use();
  const isPhone = useIsPhone();
  /** Create has a frame of its own: ways to go at the left, the song along the bottom. Phones keep theirs. */
  const hasOwnFrame = view === 'create' && !isPhone;
  const close = () => sheet.set(null);
  useShortcuts(playingSong);
  useNoBrowserGestures();
  useFreshSelection();
  useEffect(() => {
    if (studio.jam) return;
    // A pasted link can change just the fragment, without mounting the app again.
    const offerSound = () => {
      if (location.hash.startsWith(PRESET_FRAGMENT)) sheet.set('songs');
    };
    offerSound();
    window.addEventListener('hashchange', offerSound);
    return () => window.removeEventListener('hashchange', offerSound);
  }, [studio]);
  // A swipe shows the next pedal at once, so it has to be there. What fails now is asked for again when it is wanted.
  useEffect(() => {
    if (isPhone && started) void Promise.allSettled([loadArrange(), loadMix(), loadTuner()]);
  }, [isPhone, started]);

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
        {!started && <StartScreen projectLink={jam ? null : projectLink} onDone={() => setStarted(true)} />}
      </>
    );
  }
  const front = (
    <main className="view" data-board={(view === 'play' && shows === 'board') || undefined}>
      <div className="view-main">
        {/* Everything drawn on a canvas is drawn anew in another look. */}
        <Boundary key={graphite ? 'graphite' : 'slate'} resetKey={view}>
          <Suspense fallback={null}>
            {view === 'play' && (jam?.rights === 'listen' ? <Listening jam={jam} /> : <PlayView />)}
            {view === 'create' && <CreateView />}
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
  );
  return (
    <>
      <div className="app" inert={playingSong || undefined} data-phone={isPhone || undefined}
        data-create={hasOwnFrame || undefined}
        data-transport-bottom={layout.transportBottom || hasOwnFrame || undefined}
        data-views-bottom={layout.viewsBottom || undefined}
        data-instrument-top={layout.instrumentTop || undefined}
        data-panel-left={layout.panelLeft || undefined}
        data-controls-left={layout.controlsLeft || undefined}
        data-patch-bottom={layout.patchBottom || undefined}>
        <TopBar />
        {isPhone ? (
          <PhoneShell>{front}</PhoneShell>
        ) : (
          <div className="below" data-behind-sheets>
            {hasOwnFrame ? <CreateNav /> : <SecondRow />}
            {front}
          </div>
        )}
        <Notice beside={open} covered={!started} />
        <PedalNotice beside={open} />
        <Boundary resetKey={`${open ?? ''}-${moreOpen ? 'more' : ''}`} fallback={null}>
          {open === 'songs' && !jam && !playingSong && <SongsSheet onClose={close} onPlaySong={() => setPlayingSong(true)} />}
          {open === 'guitar' && <GuitarSheet onClose={close} />}
          {showroom && !jam && (
            <Suspense fallback={null}>
              <GuitarShowroom onClose={() => showroomOpen.set(false)} />
            </Suspense>
          )}
          {moreOpen && isPhone && <MobileMoreSheet onClose={() => mobileMoreOpen.set(false)} />}
        </Boundary>
        {!started && <StartScreen projectLink={jam ? null : projectLink} onDone={() => setStarted(true)} />}
      </div>
      {playingSong && !jam && (
        <Boundary fallback={<button type="button" onClick={() => setPlayingSong(false)}>Back to songs</button>}>
          <Suspense fallback={<p role="status">Opening Play a song…</p>}>
            <PlaySong onExit={() => {
              setPlayingSong(false);
              requestAnimationFrame(() => document.querySelector<HTMLElement>('.song-play-entry')?.focus());
            }} />
          </Suspense>
        </Boundary>
      )}
    </>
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
