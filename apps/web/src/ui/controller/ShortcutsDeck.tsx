/**
 * Shortcuts Deck surface: giant stage-ready transport, Capture, Rewind, Undo/Redo, Cycle, Click,
 * Tap Tempo, Tuner, Panic, huge current Sound Name with Prev/Next arrows, and 6 quick Recall Slots.
 */
import { useRef, useState } from 'react';
import type { Track } from '../../core/model';
import { useStudio, useView } from '../../core/react';
import { Chooser, Icon, Lamp, LargeGlyph } from '../controls';
import { useStatus } from '../frame/useStatus';
import { buildRecallSlots, haptic, TapTempo, type RecallKind } from './logic';

const RECALL_OPTIONS = [
  { value: 'tracks', label: 'Tracks' },
  { value: 'sounds', label: 'Sounds' },
] as const;

export interface ShortcutsDeckProps {
  track: Track | null;
}

/** Performance deck with large stage targets, live sound stepper, tap tempo, and 6 quick recall pads. */
export function ShortcutsDeck({ track }: ShortcutsDeckProps) {
  const studio = useStudio();
  const state = useStatus((status) => status.state);
  const { tracks, armed, tempo, cycle, metronome, canUndo, canRedo, undoLabel, tuner, mySounds } = useView((view) => ({
    tracks: view.project.tracks,
    armed: view.armed,
    tempo: view.project.tempo,
    cycle: view.project.cycle,
    metronome: view.project.metronome,
    canUndo: view.canUndo,
    canRedo: view.canRedo,
    undoLabel: view.undoLabel,
    tuner: view.tuner,
    mySounds: view.mySounds,
  }));

  const [recallKind, setRecallKind] = useState<RecallKind>(() => (tracks.length > 1 ? 'tracks' : 'sounds'));
  const [tapCount, setTapCount] = useState(0);
  const tapper = useRef(new TapTempo());

  const running = state !== 'stopped';
  const recording = state === 'recording';
  const waitingRec = state === 'countIn' || state === 'waiting';
  const slots = buildRecallSlots(tracks, armed, mySounds, studio.catalog.patches, recallKind);

  /** Record a tap and push the averaged tempo to the host or local session. */
  const onTapTempo = () => {
    haptic(10);
    const bpm = tapper.current.tap(performance.now());
    setTapCount(tapper.current.count);
    if (bpm !== null) {
      studio.dispatch({ type: 'setTempo', bpm });
      studio.dispatch({ type: 'endGesture' });
    }
  };

  /** Toggle the tuner on the host (in companion controller mode) or locally (in standalone mode). */
  const onToggleTuner = () => {
    haptic(12);
    if (studio.jam) {
      studio.dispatch({ type: 'setTuner', open: !tuner });
    } else if (tuner) {
      studio.closeTuner();
    } else {
      studio.openTuner();
    }
  };

  /** Step to previous or next sound on the armed track, respecting pinned song rows. */
  const stepSound = (offset: -1 | 1) => {
    haptic(12);
    studio.dispatch({ type: 'runRemote', command: offset > 0 ? 'nextSound' : 'prevSound' });
  };

  return (
    <div className="ctrl-shortcuts">
      <section className="ctrl-sound-banner" aria-label="Current sound">
        <button
          type="button"
          className="ctrl-sound-arrow"
          aria-label="Previous sound"
          disabled={!track}
          onClick={() => stepSound(-1)}
        >
          <LargeGlyph name="previous" />
        </button>
        <div className="ctrl-sound-center">
          <span className="ctrl-sound-kicker">{track ? track.name : 'No track'}</span>
          <h2 className="ctrl-sound-name">{track ? track.patch.name : 'Add a track'}</h2>
        </div>
        <button
          type="button"
          className="ctrl-sound-arrow"
          aria-label="Next sound"
          disabled={!track}
          onClick={() => stepSound(1)}
        >
          <LargeGlyph name="next" />
        </button>
      </section>

      <section className="ctrl-transport-row" role="group" aria-label="Transport and recording">
        <button
          type="button"
          className="ctrl-pad ctrl-pad-transport"
          aria-label="Rewind"
          onClick={() => {
            haptic(12);
            studio.dispatch({ type: 'rewind' });
          }}
        >
          <LargeGlyph name="rewind" />
          <span>Rewind</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-transport ctrl-pad-play"
          data-on={running || undefined}
          aria-pressed={running}
          aria-label={running ? 'Stop' : 'Play'}
          onClick={() => {
            haptic(14);
            studio.dispatch({ type: 'playStop' });
          }}
        >
          <LargeGlyph name={running ? 'stop' : 'play'} />
          <span>{running ? 'Stop' : 'Play'}</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-transport ctrl-pad-record"
          data-recording={recording || undefined}
          data-armed={waitingRec || undefined}
          aria-pressed={recording || waitingRec}
          aria-label={recording || waitingRec ? 'Stop recording' : 'Record'}
          onClick={() => {
            haptic(16);
            studio.dispatch({ type: 'toggleRecord' });
          }}
        >
          <LargeGlyph name={recording || waitingRec ? 'recording' : 'record'} />
          <span>{recording ? 'Recording' : waitingRec ? 'Waiting' : 'Record'}</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-transport"
          data-armed={state === 'waiting' || undefined}
          aria-label="Start recording on first note"
          onClick={() => {
            haptic(14);
            studio.dispatch({ type: 'recordOnFirstNote' });
          }}
        >
          <Icon name="note" size={26} />
          <span>On note</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-transport"
          aria-label="Capture what was just played"
          onClick={() => {
            haptic(14);
            studio.dispatch({ type: 'capture' });
          }}
        >
          <Icon name="capture" size={26} />
          <span>Capture</span>
        </button>
      </section>

      <section className="ctrl-utility-grid" role="group" aria-label="Performance utilities">
        <button
          type="button"
          className="ctrl-pad ctrl-pad-switch"
          aria-pressed={cycle.on}
          data-on={cycle.on || undefined}
          onClick={() => {
            haptic(10);
            studio.dispatch({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } });
            studio.dispatch({ type: 'endGesture' });
          }}
        >
          <Lamp on={cycle.on} />
          <span>Cycle</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-switch"
          aria-pressed={metronome.on}
          data-on={metronome.on || undefined}
          onClick={() => {
            haptic(10);
            studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, on: !metronome.on } });
            studio.dispatch({ type: 'endGesture' });
          }}
        >
          <Lamp on={metronome.on} />
          <span>Click</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-tap"
          aria-label={`Tap tempo, currently ${Math.round(tempo)} BPM`}
          onClick={onTapTempo}
        >
          <strong className="ctrl-tap-bpm">{Math.round(tempo)}</strong>
          <span>{tapCount > 1 ? 'Tap · locked' : 'Tap tempo'}</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-switch"
          aria-pressed={tuner}
          data-on={tuner || undefined}
          onClick={onToggleTuner}
        >
          <Lamp on={tuner} />
          <Icon name="tuningFork" size={20} />
          <span>Tuner</span>
        </button>

        <button
          type="button"
          className="ctrl-pad"
          disabled={!canUndo}
          title={undoLabel ? `Undo: ${undoLabel}` : 'Nothing to undo'}
          onClick={() => {
            haptic(10);
            studio.dispatch({ type: 'undo' });
          }}
        >
          <Icon name="undo" size={22} />
          <span>Undo</span>
        </button>

        <button
          type="button"
          className="ctrl-pad"
          disabled={!canRedo}
          onClick={() => {
            haptic(10);
            studio.dispatch({ type: 'redo' });
          }}
        >
          <Icon name="redo" size={22} />
          <span>Redo</span>
        </button>

        <button
          type="button"
          className="ctrl-pad ctrl-pad-panic"
          aria-label="Panic, stop all sounding notes"
          onClick={() => {
            haptic(18);
            studio.dispatch({ type: 'panic' });
          }}
        >
          <Icon name="mute" size={22} />
          <span>Panic</span>
        </button>
      </section>

      <section className="ctrl-recall" aria-label="Quick recall slots">
        <div className="ctrl-recall-head">
          <span className="ctrl-section-label">Quick recall</span>
          <Chooser label="Recall slot type" size="dense" options={RECALL_OPTIONS} value={recallKind} onChange={setRecallKind} />
        </div>
        <div className="ctrl-recall-grid">
          {slots.map((slot) => (
            <button
              key={`${slot.kind}-${slot.id}`}
              type="button"
              className="ctrl-recall-pad"
              data-on={slot.active || undefined}
              aria-pressed={slot.active}
              onClick={() => {
                haptic(12);
                if (slot.kind === 'tracks') {
                  studio.dispatch({ type: 'armTrack', track: slot.id as number });
                } else if (track) {
                  studio.dispatch({ type: 'setPreset', track: track.id, preset: slot.id as string });
                }
              }}
            >
              <span className="ctrl-recall-top">
                <span className="ctrl-stomp-num">{slot.slot}</span>
                <Lamp on={slot.active} />
              </span>
              <span className="ctrl-recall-title">{slot.title}</span>
              <span className="ctrl-recall-detail">{slot.detail}</span>
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
