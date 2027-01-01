/**
 * The controller: pads for the feet and the fingers, for the song on this device or, once a computer has let it in, for
 * the one there. What it controls and whether that still holds is always in sight.
 */
import { useEffect, useLayoutEffect, useRef } from 'react';
import type { Jam } from '../../core/jam';
import { barBeat } from '../../core/music';
import { useFrame, useJam, useStudio, useView } from '../../core/react';
import { Button, Chooser, Icon } from '../controls';
import { Fetched } from '../Fetched';
import { Notice } from '../frame/Notice';
import { useStatus } from '../frame/useStatus';
import { LeaveButton } from '../jam/LeaveButton';
import { hostName } from '../jam/peopleWords';
import { useIsPhone } from '../mobile/viewport';
import { tuner } from '../parts';
import '../tokens.css';
import '../jam/jam.css';
import { Connection } from './Connection';
import './controller.css';
import { DarkScreen } from './DarkScreen';
import { haptic, whyStopped } from './logic';
import { NoTrack } from './NoTrack';
import { PedalsDeck } from './PedalsDeck';
import { useNumberKeys, usePress } from './press';
import { ShortcutsDeck } from './ShortcutsDeck';
import { page } from './state';
import { XYPadDeck } from './XYPadDeck';

const PAGES = [
  { value: 'pedals', label: 'Pedals' },
  { value: 'shortcuts', label: 'Shortcuts' },
  { value: 'xy', label: 'XY pad' },
] as const;

export interface ControllerViewProps {
  /** Back to the song, where the controller is one of many views. Without it, it is all this device shows. */
  onExit?: () => void;
}

export function ControllerView({ onExit }: ControllerViewProps) {
  const studio = useStudio();
  const jam = useJam();
  const isRecording = useStatus((status) => status.state === 'recording');
  const { tracks, armed, isTuning } = useView((view) => ({
    tracks: view.project.tracks,
    armed: view.armed,
    isTuning: view.tuner,
  }));
  const shown = page.use();
  const stopped = whyStopped(jam);
  /** The tuner of a computer shows on its own screen. */
  const isTunerHere = isTuning && !jam;
  const track = tracks.find(({ id }) => id === armed) ?? tracks[0] ?? null;
  useNumberKeys();

  return (
    <div className="controller" data-recording={isRecording || undefined}>
      <header className="ctrl-header">
        <Connection jam={jam} />
        <TrackSwitch isStopped={stopped !== null} />
        <Clock isRecording={isRecording} />
        {onExit ? (
          <Button icon="close" className="ctrl-exit" aria-label="Exit controller mode" onClick={onExit}>
            Exit
          </Button>
        ) : (
          jam && <LeaveButton jam={jam} />
        )}
      </header>

      <nav className="ctrl-tabs" aria-label="Pages of the controller" data-behind-sheets>
        <Chooser
          label="Page of the controller"
          size="large"
          options={PAGES}
          value={shown}
          onChange={(next) => {
            haptic(8);
            if (isTunerHere) studio.closeTuner();
            page.set(next);
          }}
        />
      </nav>

      <DarkScreen />

      <main className="ctrl-body" data-behind-sheets>
        <Heading
          jam={jam}
          page={isTunerHere ? 'Tuner' : PAGES.find(({ value }) => value === shown)!.label}
          isStopped={stopped !== null}
        />
        <div className="ctrl-deck scrolls" inert={stopped !== null}>
          {isTunerHere ? (
            <Tuning />
          ) : shown === 'shortcuts' ? (
            <ShortcutsDeck track={track} />
          ) : !track ? (
            <div className="ctrl-none">
              <NoTrack />
            </div>
          ) : shown === 'pedals' ? (
            <PedalsDeck track={track} />
          ) : (
            <XYPadDeck track={track} />
          )}
        </div>
        {stopped && (
          <div className="ctrl-stopped">
            <strong>{stopped.title}</strong>
            <p>{stopped.text}</p>
          </div>
        )}
        <p className="ctrl-spoken" role="status">
          {stopped ? `${stopped.title}. ${stopped.text}` : jam && `Connected to ${hostName(jam)}.`}
        </p>
      </main>

      <Notice beside={null} />
    </div>
  );
}

/** Says where one has come to, and takes the focus, so that the next Tab is the first pad. */
function Heading({ jam, page, isStopped }: { jam: Jam | null; page: string; isStopped: boolean }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    heading.current?.focus({ preventScroll: true });
    // Back to the way in, when nothing else has taken the focus. The song draws its lines anew once it has a neck.
    return () => {
      requestAnimationFrame(() => {
        if (document.activeElement !== document.body) return;
        document.querySelector<HTMLElement>('.mobile-more-button, .guitar-button')?.focus({ preventScroll: true });
      });
    };
  }, []);
  // What had it is gone with its page or with a sheet, or it cannot be reached any more.
  useLayoutEffect(() => {
    const has = document.activeElement;
    const isLost = has === document.body || (isStopped && has?.closest('.ctrl-deck, .ctrl-track-switch'));
    if (isLost) heading.current?.focus({ preventScroll: true });
  }, [isStopped, page]);
  const what = jam && !(jam.me && jam.me.rights !== 'control') ? `Controller for ${hostName(jam)}` : 'Controller';
  return (
    <h1 ref={heading} className="ctrl-spoken" tabIndex={-1}>
      {what}, {page === 'XY pad' ? page : page.toLowerCase()}
    </h1>
  );
}

/** The track that the pads act on. */
function TrackSwitch({ isStopped }: { isStopped: boolean }) {
  const studio = useStudio();
  const { tracks, armed } = useView((view) => ({ tracks: view.project.tracks, armed: view.armed }));
  const step = (offset: -1 | 1) => () => {
    haptic(12);
    studio.dispatch({ type: 'armNeighbour', offset });
  };
  const previous = usePress(step(-1));
  const next = usePress(step(1));
  const at = Math.max(0, tracks.findIndex(({ id }) => id === armed));
  const isAlone = tracks.length < 2 || isStopped;
  return (
    <div className="ctrl-track-switch" role="group" aria-label="Track">
      <button type="button" className="ctrl-track-btn" aria-label="Previous track" disabled={isAlone} {...previous}>
        <Icon name="left" />
      </button>
      <span className="ctrl-track-now">
        <b>{tracks[at]?.name ?? 'No track yet'}</b>
        {tracks.length > 0 && (
          <small>
            Track {at + 1} of {tracks.length}
          </small>
        )}
      </span>
      <button type="button" className="ctrl-track-btn" aria-label="Next track" disabled={isAlone} {...next}>
        <Icon name="right" />
      </button>
    </div>
  );
}

function Clock({ isRecording }: { isRecording: boolean }) {
  const tempo = useView((view) => Math.round(view.project.tempo));
  return (
    <div className="ctrl-clock">
      {isRecording && <span className="ctrl-rec-dot" role="img" aria-label="Recording" />}
      <BarBeat />
      <span className="ctrl-tempo">
        {tempo} <small>bpm</small>
      </span>
    </div>
  );
}

/** Written past React, which would have to draw everything anew sixty times a second. */
function BarBeat() {
  const studio = useStudio();
  const ref = useRef<HTMLSpanElement>(null);
  const shown = useRef('');
  useFrame((_, playhead) => {
    const { bar, beat } = barBeat(playhead, studio.view.project.timeSig);
    const text = `${bar}.${beat}`;
    if (text !== shown.current && ref.current) {
      shown.current = text;
      ref.current.textContent = text;
    }
  });
  return (
    <span ref={ref} className="ctrl-bar-beat" role="timer" aria-label="Bar and beat">
      1.1
    </span>
  );
}

/** The tuner in place of the pads. On a phone it has no way out of its own, because there it is one of the pedals. */
function Tuning() {
  const studio = useStudio();
  const isPhone = useIsPhone();
  return (
    <div className="ctrl-tuning">
      <Fetched part={tuner} name="the tuner">
        {(Tuner) => <Tuner />}
      </Fetched>
      {isPhone && (
        <Button size="large" variant="second" onClick={() => studio.closeTuner()}>
          Done
        </Button>
      )}
    </div>
  );
}
