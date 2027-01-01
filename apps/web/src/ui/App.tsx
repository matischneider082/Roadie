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
import { useEffect, useState } from 'react';
import './tokens.css';
import './App.css';
import { isControllerMode } from '../core/jam';
import { useJam, useStudio, useView } from '../core/react';
import { PRESET_FRAGMENT } from '../core/presetShare';
import { PedalNotice } from './board/PedalNotice';
import { playShows } from './board/pedals';
import { DarkScreen } from './controller/DarkScreen';
import { CreateNav } from './create/CreateNav';
import { useExtra } from './extras/extras';
import { Fetched } from './Fetched';
import { workspace } from './frame/workspace';
import { BackCloses } from './controls';
import { Boundary } from './frame/Boundary';
import './frame/devGuitar';
import './frame/frame.css';
import { HelpSheet } from './frame/HelpSheet';
import { Notice } from './frame/Notice';
import { RecordOverlay } from './frame/RecordOverlay';
import { SecondRow } from './frame/SecondRow';
import { useShortcuts } from './frame/shortcuts';
import { StartScreen } from './frame/StartScreen';
import { controllerOpen, sheet, showroomOpen } from './frame/state';
import { TopBar } from './frame/TopBar';
import { GuitarSheet } from './guitar/GuitarSheet';
import { LeaveButton } from './jam/LeaveButton';
import { Listening } from './jam/Listening';
import { Pocket } from './jam/Pocket';
import './mobile/mobile.css';
import { MobileMoreSheet } from './mobile/MobileMoreSheet';
import { paneOf } from './mobile/panes';
import { PhoneShell } from './mobile/PhoneShell';
import { mobileMoreOpen, phonePart } from './mobile/state';
import { useIsPhone } from './mobile/viewport';
import { arrange, askRoadie, controller, create, guitarShowroom, mix, playSong, tuner } from './parts';
import { lostChanges } from './play/chooseSound';
import { PlayView } from './play/PlayView';
import { clearSelection, setSelection, useSelection } from './selection';
import { SongsSheet } from './songs/SongsSheet';
import { askPanel } from './store';

/** Top-level application frame switching cleanly between desktop, tablet, and phone workstation shells. */
export function App({ projectLink = null }: { projectLink?: string | null }) {
  const studio = useStudio();
  const layout = workspace.use();
  const jam = useJam();
  const [started, setStarted] = useState(() => {
    // Whoever comes for a song sees the song.
    if (studio.jam || projectLink) controllerOpen.set(false);
    if (!studio.jam) return false;
    setSelection({ view: 'play' });
    // The tap on Join was the first one. After a reload there was none yet.
    return studio.audio.state !== 'off';
  });
  const wanted = useSelection((selection) => selection.view);
  // A guest has nothing to write in somebody else's song.
  const chosen = jam && wanted === 'create' ? 'play' : wanted;
  const tuning = useView((view) => view.tuner);
  // The first tap belongs to the sound.
  const controlling = controllerOpen.use() && started;
  const showroom = showroomOpen.use();
  const asking = askPanel.use();
  const graphite = useExtra('graphite');
  // The controller shows the tuner itself, where its pads are.
  const view = controlling ? 'controller' : tuning ? 'tuner' : chosen;
  const open = sheet.use();
  const [playingSong, setPlayingSong] = useState(false);
  const moreOpen = mobileMoreOpen.use();
  const shows = playShows.use();
  const isPhone = useIsPhone();
  const part = phonePart.use();
  /** Create has a frame of its own: ways to go at the left, the song along the bottom. Phones keep theirs. */
  const hasOwnFrame = view === 'create' && !isPhone;
  const close = () => sheet.set(null);
  const leaveShowroom = () => showroomOpen.set(false);
  const leaveSong = () => {
    setPlayingSong(false);
    requestAnimationFrame(() => document.querySelector<HTMLElement>('.song-play-entry')?.focus());
  };
  useShortcuts(playingSong, jam !== null && isPhone && !isControllerMode(jam));
  const start = !started && <StartScreen projectLink={jam ? null : projectLink} onDone={() => setStarted(true)} />;
  useNoBrowserGestures();
  useFreshSelection();
  useEffect(() => {
    if (studio.jam) return;
    // A pasted link can change just the fragment, without mounting the app again.
    const offerSound = () => {
      if (!location.hash.startsWith(PRESET_FRAGMENT)) return;
      controllerOpen.set(false);
      sheet.set('songs');
    };
    offerSound();
    window.addEventListener('hashchange', offerSound);
    return () => window.removeEventListener('hashchange', offerSound);
  }, [studio]);
  // A swipe shows the next pedal at once, so it has to be there. What fails now is asked for again when it is wanted.
  useEffect(() => {
    if (isPhone && started) void Promise.allSettled([arrange.fetch(), mix.fetch(), tuner.fetch()]);
  }, [isPhone, started]);
  const isController = isControllerMode(jam);
  useEffect(() => {
    if (isController) void controller.fetch().catch(() => {});
  }, [isController]);

  // Phones of guests have one page of their own, which has no frame to stand behind this.
  if (start && jam && (isController || isPhone)) return start;
  if (jam && isController) {
    return (
      <Fetched part={controller} name="the controller" place="window" out={<LeaveButton jam={jam} />}>
        {(Controller) => <Controller />}
      </Fetched>
    );
  }
  if (jam && isPhone) return <Pocket jam={jam} />;
  if (view === 'controller') {
    const exit = () => {
      if (studio.view.tuner) studio.closeTuner();
      controllerOpen.set(false);
    };
    return (
      <>
        <BackCloses onClose={exit} />
        <Fetched part={controller} name="the controller" place="window" out="Exit" onOut={exit}>
          {(Controller) => <Controller onExit={exit} />}
        </Fetched>
      </>
    );
  }
  const front = (
    <main className="view" data-board={(view === 'play' && shows === 'board') || undefined}>
      <div className="view-main">
        {/* Everything drawn on a canvas is drawn anew in another look. */}
        <Boundary key={graphite ? 'graphite' : 'slate'} resetKey={view}>
          {view === 'play' && (jam?.rights === 'listen' ? <Listening jam={jam}><DarkScreen /></Listening> : <PlayView />)}
          {view === 'create' && <Fetched part={create} name="Create">{(Create) => <Create />}</Fetched>}
          {view === 'arrange' && <Fetched part={arrange} name="Arrange">{(Arrange) => <Arrange />}</Fetched>}
          {view === 'mix' && <Fetched part={mix} name="Mix">{(Mix) => <Mix />}</Fetched>}
          {view === 'tuner' && <Fetched part={tuner} name="the tuner">{(Tuner) => <Tuner />}</Fetched>}
        </Boundary>
      </div>
      {/* On a phone it lies over the pedal, elsewhere it stands beside the view. */}
      {asking && !jam && isPhone && <BackCloses onClose={() => askPanel.set(false)} />}
      {asking && !jam && (
        <Fetched part={askRoadie} name="Roadie" place="panel" onOut={() => askPanel.set(false)}>
          {(Panel) => <Panel />}
        </Fetched>
      )}
      <RecordOverlay overNeck={isPhone ? paneOf(tuning, chosen, shows, part) === 'play' : view === 'play'} />
    </main>
  );
  return (
    <>
      {/* In front, so that the Tab key goes on with the first control of the studio once this is gone. */}
      {start}
      <div className="app" inert={playingSong || !started || undefined} data-phone={isPhone || undefined}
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
        {/* What there is to say from before the start waits until it can be read, and so does the sheet that a link opens. */}
        {started && <Notice beside={open} />}
        <PedalNotice beside={open} />
        {started && (
          <Boundary resetKey={`${open ?? ''}-${moreOpen ? 'more' : ''}`} fallback={null}>
            {open === 'songs' && !jam && !playingSong && <SongsSheet onClose={close} onPlaySong={() => setPlayingSong(true)} />}
            {open === 'guitar' && <GuitarSheet onClose={close} />}
            {open === 'help' && !playingSong && <HelpSheet onClose={close} />}
            {moreOpen && isPhone && <MobileMoreSheet onClose={() => mobileMoreOpen.set(false)} />}
          </Boundary>
        )}
        {showroom && !jam && (
          <>
            <BackCloses onClose={leaveShowroom} />
            <Fetched part={guitarShowroom} name="the showroom" place="window" out="Close" onOut={leaveShowroom}>
              {(Showroom) => <Showroom onClose={leaveShowroom} />}
            </Fetched>
          </>
        )}
      </div>
      {playingSong && !jam && (
        <>
          {/* It leads back to the sheet it was opened from. */}
          {open && <BackCloses onClose={close} />}
          <BackCloses onClose={leaveSong} />
          <Fetched part={playSong} name="Play a song" place="window" out="Back to songs" onOut={leaveSong}>
            {(PlaySong) => <PlaySong onExit={leaveSong} />}
          </Fetched>
        </>
      )}
    </>
  );
}

/** A long press must not open the browser's menu, nor a mouse drag a picture away. */
function useNoBrowserGestures(): void {
  useEffect(() => {
    const onContextMenu = (event: Event) => {
      // Fields keep it: that is how a finger pastes.
      if (!(event.target as Element).closest('input, textarea')) event.preventDefault();
    };
    const onDrag = (event: DragEvent) => event.preventDefault();
    document.addEventListener('contextmenu', onContextMenu);
    document.addEventListener('dragstart', onDrag);
    return () => {
      document.removeEventListener('contextmenu', onContextMenu);
      document.removeEventListener('dragstart', onDrag);
    };
  }, []);
}

/** What is selected means nothing in another song, nor does a sound whose changes were lost. */
function useFreshSelection(): void {
  const studio = useStudio();
  // `currentSong` is replaced after the view, so this looks one step later.
  const project = useView((view) => view.project);
  const [song, setSong] = useState(studio.currentSong);
  useEffect(() => {
    if (studio.currentSong === song) return;
    setSong(studio.currentSong);
    clearSelection();
    lostChanges.set(null);
  }, [project, song, studio]);
}
