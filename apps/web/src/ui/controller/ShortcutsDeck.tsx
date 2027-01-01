/**
 * Everything on stage that is not a pedal: the sound and what else one may want to play next, then the transport, then
 * what is needed now and then. Panic stands apart, where nobody hits it for its neighbour.
 */
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { isControllerMode } from '../../core/jam';
import type { Action, Project, Track } from '../../core/model';
import { useJam, useStudio, useView } from '../../core/react';
import { Chooser, Icon, Lamp, LargeGlyph } from '../controls';
import { pressRecord } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { hostName } from '../jam/peopleWords';
import { buildRecallSlots, haptic, TAP_RESET_MS, TapTempo } from './logic';
import { NoTrack } from './NoTrack';
import { Pad } from './Pad';
import { useNumberKeys, usePress } from './press';
import { recall } from './state';

const RECALL_OPTIONS = [
  { value: 'tracks', label: 'Tracks' },
  { value: 'sounds', label: 'Sounds' },
] as const;

export interface ShortcutsDeckProps {
  track: Track | null;
}

export function ShortcutsDeck({ track }: ShortcutsDeckProps) {
  return (
    <div className="ctrl-shortcuts">
      <div className="ctrl-next">
        <SoundNow track={track} />
        <Recall track={track} />
      </div>
      <div className="ctrl-deeds">
        <Transport />
        <Utilities />
      </div>
    </div>
  );
}

/** Lets a hand feel that the press has counted, because the eyes are elsewhere. */
function useDeed() {
  const studio = useStudio();
  return (action: Action, buzz = 12) => {
    haptic(buzz);
    studio.dispatch(action);
  };
}

function SoundNow({ track }: ShortcutsDeckProps) {
  const deed = useDeed();
  const previous = usePress(() => deed({ type: 'runRemote', command: 'prevSound' }));
  const next = usePress(() => deed({ type: 'runRemote', command: 'nextSound' }));
  return (
    <section className="ctrl-sound" aria-label="Sound">
      <button type="button" className="ctrl-sound-arrow" aria-label="Previous sound" disabled={!track} {...previous}>
        <LargeGlyph name="previous" />
      </button>
      {track ? (
        <div className="ctrl-sound-now">
          <span className="ctrl-kicker">Sound</span>
          <h2 className="ctrl-sound-name">{track.patch.name}</h2>
        </div>
      ) : (
        <NoTrack />
      )}
      <button type="button" className="ctrl-sound-arrow" aria-label="Next sound" disabled={!track} {...next}>
        <LargeGlyph name="next" />
      </button>
    </section>
  );
}

/** Rows that are full where that can be, so that no pad is smaller than it has to be. */
const inRows = (count: number) =>
  ({
    '--on-tablets': count > 4 ? 3 : 2,
    '--on-desks': count > 6 ? Math.min(8, Math.ceil(count / 2)) : Math.max(4, count),
  }) as CSSProperties;

function Recall({ track }: ShortcutsDeckProps) {
  const studio = useStudio();
  const deed = useDeed();
  const { tracks, armed, mySounds } = useView((view) => ({
    tracks: view.project.tracks,
    armed: view.armed,
    mySounds: view.mySounds,
  }));
  const chosen = recall.use();
  const kind = chosen === 'auto' ? (tracks.length > 1 ? 'tracks' : 'sounds') : chosen;
  const slots = buildRecallSlots(tracks, armed, mySounds, studio.catalog.patches, kind);
  const press = (index: number) => {
    const slot = slots[index];
    if (!slot || !track) return;
    if (slot.kind === 'tracks') deed({ type: 'armTrack', track: slot.id as number });
    else deed({ type: 'setPreset', track: track.id, preset: slot.id as string });
  };
  useNumberKeys(press);
  return (
    <section className="ctrl-recall" aria-labelledby="ctrl-recall">
      <header>
        <h2 id="ctrl-recall">Quick recall</h2>
        <Chooser label="Quick recall of" options={RECALL_OPTIONS} value={kind} onChange={recall.set} />
      </header>
      <div className="ctrl-recall-grid" style={inRows(slots.length)}>
        {slots.map((slot, index) => (
          <RecallPad
            key={`${slot.kind}-${slot.id}`}
            number={slot.slot}
            title={slot.title}
            detail={slot.detail}
            on={slot.active}
            disabled={!track}
            onPress={() => press(index)}
          />
        ))}
      </div>
    </section>
  );
}

interface RecallPadProps {
  number: number;
  title: string;
  detail: string;
  on: boolean;
  disabled: boolean;
  onPress: () => void;
}

function RecallPad({ number, title, detail, on, disabled, onPress }: RecallPadProps) {
  return (
    <button
      type="button"
      className="ctrl-recall-pad"
      data-on={on || undefined}
      aria-pressed={on}
      aria-keyshortcuts={number < 10 ? String(number) : undefined}
      disabled={disabled}
      {...usePress(onPress)}
    >
      <span className="ctrl-recall-num" aria-hidden="true">
        {number}
      </span>
      <span className="ctrl-recall-words">
        <b>{title}</b>
        {detail && <small>{detail}</small>}
      </span>
      {on && <Lamp on />}
    </button>
  );
}

function Transport() {
  const studio = useStudio();
  const deed = useDeed();
  const state = useStatus((status) => status.state);
  const canCapture = useView((view) => view.canCapture);
  const [isCaptured, capture] = useCapture();
  const isRunning = state !== 'stopped';
  const isWaiting = state === 'waiting';
  const isTaking = state === 'recording' || state === 'countIn';
  return (
    <section className="ctrl-pads ctrl-transport" aria-label="Transport and recording">
      <div className="ctrl-row" data-of="3">
        <Pad sign={<LargeGlyph name="rewind" />} onPress={() => deed({ type: 'rewind' })}>
          Rewind
        </Pad>
        <Pad
          className="ctrl-pad-play"
          data-on={isRunning || undefined}
          sign={<LargeGlyph name={isRunning ? 'stop' : 'play'} />}
          onPress={() => deed({ type: 'playStop' }, 14)}
        >
          {isRunning ? 'Stop' : 'Play'}
        </Pad>
        <Pad
          className="ctrl-pad-record"
          data-recording={state === 'recording' || undefined}
          data-armed={state === 'countIn' || undefined}
          aria-pressed={isTaking}
          sign={<LargeGlyph name={isTaking ? 'recording' : 'record'} />}
          onPress={() => {
            haptic(16);
            pressRecord(studio);
          }}
        >
          {state === 'recording' ? 'Recording' : state === 'countIn' ? 'Counting in' : 'Record'}
        </Pad>
      </div>
      <div className="ctrl-row" data-of="2">
        <Pad
          className="ctrl-pad-record"
          data-armed={isWaiting || undefined}
          aria-pressed={isWaiting}
          aria-label={isWaiting ? 'Waiting. Start when I play' : undefined}
          sign={<Icon name="note" />}
          onPress={() => deed({ type: 'recordOnFirstNote' }, 14)}
        >
          {isWaiting ? 'Waiting' : 'Start when I play'}
        </Pad>
        <Pad title="Keep what you just played" disabled={!canCapture} sign={<Icon name="capture" />} onPress={capture}>
          {isCaptured ? 'Captured' : 'Capture'}
        </Pad>
      </div>
    </section>
  );
}

const notesIn = ({ tracks }: Project): number =>
  tracks.reduce((sum, { regions }) => regions.reduce((all, { notes }) => all + notes.length, sum), 0);

/** A host across the room has this long to answer. */
const ANSWER_MS = 4000;
const NEWS_MS = 3000;

/** Keeps what was just played, and is true for a moment once that has worked. A paired computer does not say it. */
function useCapture(): [boolean, () => void] {
  const studio = useStudio();
  const deed = useDeed();
  const { notes, last } = useView((view) => ({ notes: notesIn(view.project), last: view.undoLabel }));
  const asked = useRef<{ notes: number; at: number } | null>(null);
  const [isKept, setKept] = useState(false);
  useEffect(() => {
    const before = asked.current;
    if (!before || notes <= before.notes || last !== 'Capture') return;
    asked.current = null;
    if (performance.now() - before.at < ANSWER_MS) setKept(true);
  }, [notes, last]);
  useEffect(() => {
    if (!isKept) return;
    const timer = setTimeout(() => setKept(false), NEWS_MS);
    return () => clearTimeout(timer);
  }, [isKept]);
  const capture = () => {
    asked.current = { notes: notesIn(studio.view.project), at: performance.now() };
    deed({ type: 'capture' }, 14);
  };
  return [isKept, capture];
}

function Utilities() {
  const studio = useStudio();
  const jam = useJam();
  const deed = useDeed();
  const { tempo, cycle, metronome, canUndo, canRedo, undoLabel, tuner } = useView((view) => ({
    tempo: view.project.tempo,
    cycle: view.project.cycle,
    metronome: view.project.metronome,
    canUndo: view.canUndo,
    canRedo: view.canRedo,
    undoLabel: view.undoLabel,
    tuner: view.tuner,
  }));
  const [isTapping, tap] = useTapTempo();
  /** Switches are a step of their own in Undo. */
  const flip = (action: Action) => {
    deed(action, 10);
    studio.dispatch({ type: 'endGesture' });
  };
  /** That of the computer, when this device controls one. */
  const toggleTuner = () => {
    haptic(12);
    if (tuner) studio.closeTuner();
    else studio.openTuner();
  };
  return (
    <section className="ctrl-pads ctrl-utilities" aria-label="Tempo, tuner and undo">
      <div className="ctrl-row" data-of="tap">
        <Pad
          aria-pressed={cycle.on}
          data-on={cycle.on || undefined}
          sign={<Lamp on={cycle.on} />}
          onPress={() => flip({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } })}
        >
          Cycle
        </Pad>
        <Pad
          aria-pressed={metronome.on}
          data-on={metronome.on || undefined}
          sign={<Lamp on={metronome.on} />}
          onPress={() => flip({ type: 'setMetronome', metronome: { ...metronome, on: !metronome.on } })}
        >
          Click
        </Pad>
        <Pad className="ctrl-pad-tap" sign={<strong>{Math.round(tempo)}</strong>} onPress={tap}>
          {isTapping ? 'Tap again' : 'Tap tempo'}
        </Pad>
      </div>
      <div className="ctrl-row" data-of="panic">
        <Pad
          aria-pressed={tuner}
          data-on={tuner || undefined}
          sign={
            <>
              <Lamp on={tuner} />
              <Icon name="tuningFork" />
            </>
          }
          detail={isControllerMode(jam) && `On ${hostName(jam!)}'s screen`}
          onPress={toggleTuner}
        >
          Tuner
        </Pad>
        <Pad
          className="ctrl-pad-undo"
          disabled={!canUndo}
          sign={<Icon name="undo" />}
          detail={canUndo && undoLabel}
          onPress={() => deed({ type: 'undo' }, 10)}
        >
          Undo
        </Pad>
        <Pad disabled={!canRedo} sign={<Icon name="redo" />} onPress={() => deed({ type: 'redo' }, 10)}>
          Redo
        </Pad>
        <Pad
          className="ctrl-pad-panic"
          title="Stop every note that sounds"
          sign={<Icon name="mute" />}
          onPress={() => deed({ type: 'panic' }, 18)}
        >
          Panic
        </Pad>
      </div>
    </section>
  );
}

/** All taps of one go are one step of Undo, which ends when another tap would start anew. */
function useTapTempo(): [boolean, (at: number) => void] {
  const studio = useStudio();
  const taps = useRef(new TapTempo());
  const pause = useRef<ReturnType<typeof setTimeout>>(undefined);
  const [isTapping, setTapping] = useState(false);
  useEffect(
    () => () => {
      if (pause.current === undefined) return;
      clearTimeout(pause.current);
      studio.dispatch({ type: 'endGesture' });
    },
    [studio],
  );
  const tap = (at: number) => {
    haptic(10);
    const bpm = taps.current.tap(at);
    if (bpm !== null) studio.dispatch({ type: 'setTempo', bpm });
    setTapping(true);
    clearTimeout(pause.current);
    pause.current = setTimeout(() => {
      pause.current = undefined;
      setTapping(false);
      studio.dispatch({ type: 'endGesture' });
    }, TAP_RESET_MS);
  };
  return [isTapping, tap];
}
