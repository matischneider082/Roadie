/**
 * Dedicated Companion Device Controller UI.
 * Works both when connected to a desktop host with `Rights::Control` and standalone locally (`jam === null`).
 */
import { useRef, useState } from 'react';
import { barBeat } from '../../core/music';
import { useFrame, useJam, useStudio, useView } from '../../core/react';
import { Button, Chooser, Icon, Lamp } from '../controls';
import { Notice } from '../frame/Notice';
import { useStatus } from '../frame/useStatus';
import { LeaveButton } from '../jam/LeaveButton';
import '../tokens.css';
import '../jam/jam.css';
import './controller.css';
import { connectionSummary, haptic, type ControllerSurface } from './logic';
import { PedalsDeck } from './PedalsDeck';
import { ShortcutsDeck } from './ShortcutsDeck';
import { useWakeLock } from './useWakeLock';
import { XYPadDeck } from './XYPadDeck';

const SURFACES = [
  { value: 'pedals', label: 'Pedals' },
  { value: 'shortcuts', label: 'Shortcuts' },
  { value: 'xy', label: 'XY Pad' },
] as const;

export interface ControllerViewProps {
  /** Optional exit handler (for example returning from standalone controller mode to the full workstation). */
  onExit?: () => void;
}

/** Full-viewport companion pedalboard, performance shortcuts deck, and XY expression surface. */
export function ControllerView({ onExit }: ControllerViewProps) {
  const studio = useStudio();
  const jam = useJam();
  const state = useStatus((status) => status.state);
  const { tracks, armed, tempo } = useView((view) => ({
    tracks: view.project.tracks,
    armed: view.armed,
    tempo: view.project.tempo,
  }));
  const [surface, setSurface] = useState<ControllerSurface>('pedals');

  useWakeLock(true);

  const recording = state === 'recording';
  const activeIndex = tracks.findIndex(({ id }) => id === armed);
  const activeTrack = (activeIndex >= 0 ? tracks[activeIndex] : tracks[0]) ?? null;
  const trackPosition = activeIndex >= 0 ? activeIndex + 1 : tracks.length > 0 ? 1 : 0;
  const conn = connectionSummary(jam);

  /** Step armed track backwards or forwards on the host or local session. */
  const stepTrack = (offset: -1 | 1) => {
    haptic(12);
    studio.dispatch({ type: 'armNeighbour', offset });
  };

  return (
    <div className="controller" data-recording={recording || undefined}>
      <header className="ctrl-header">
        <div className="ctrl-conn" role="status" aria-label={`Connection: ${conn.label}, ${conn.detail}`}>
          <Lamp on={conn.live} />
          <span className="ctrl-conn-text">
            <b>{conn.label}</b>
            <small data-warning={conn.warning || undefined}>{conn.detail}</small>
          </span>
        </div>

        <div className="ctrl-track-switch" role="group" aria-label="Active track">
          <button
            type="button"
            className="ctrl-track-btn"
            aria-label="Previous track"
            disabled={tracks.length < 2}
            onClick={() => stepTrack(-1)}
          >
            <Icon name="left" size={22} />
          </button>
          <span className="ctrl-track-now">
            <b>{activeTrack?.name ?? 'No track'}</b>
            {tracks.length > 0 && (
              <small>
                {trackPosition} / {tracks.length}
              </small>
            )}
          </span>
          <button
            type="button"
            className="ctrl-track-btn"
            aria-label="Next track"
            disabled={tracks.length < 2}
            onClick={() => stepTrack(1)}
          >
            <Icon name="right" size={22} />
          </button>
        </div>

        <div className="ctrl-clock">
          {recording && <span className="ctrl-rec-dot" aria-label="Recording" />}
          <BarBeat />
          <span className="ctrl-tempo" aria-label={`${Math.round(tempo)} beats per minute`}>
            {Math.round(tempo)} <small>BPM</small>
          </span>
        </div>

        <div className="ctrl-header-end">
          {jam && <LeaveButton jam={jam} />}
          {onExit && (
            <Button
              icon="close"
              className="ctrl-exit"
              aria-label="Exit controller mode"
              onClick={() => {
                haptic(10);
                onExit();
              }}
            >
              Exit
            </Button>
          )}
        </div>
      </header>

      <nav className="ctrl-tabs" aria-label="Controller surfaces">
        <Chooser
          label="Controller surface"
          size="large"
          options={SURFACES}
          value={surface}
          onChange={(next) => {
            haptic(8);
            setSurface(next);
          }}
        />
      </nav>

      <main className="ctrl-body">
        {surface === 'pedals' &&
          (activeTrack ? <PedalsDeck track={activeTrack} /> : <EmptyTrack />)}
        {surface === 'shortcuts' && <ShortcutsDeck track={activeTrack} />}
        {surface === 'xy' &&
          (activeTrack ? <XYPadDeck track={activeTrack} /> : <EmptyTrack />)}
      </main>

      <Notice beside={null} />
    </div>
  );
}

/** Smooth 60 fps Bar.Beat readout updated directly through a ref to avoid React re-renders. */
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

/** Calm fallback when a song currently has zero tracks. */
function EmptyTrack() {
  return (
    <div className="ctrl-empty" role="status">
      <p>No track is open on the rig yet.</p>
    </div>
  );
}
