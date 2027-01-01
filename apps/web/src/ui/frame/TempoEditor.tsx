import { useEffect, useId, useRef, useState } from 'react';
import { isSilent } from '../../core/jam';
import { useJam, useStudio, useView } from '../../core/react';
import { Chooser, Fader, IconButton, Popover, Switch, useDraft, useRepeat, type Anchor } from '../controls';
import { clampTempo, FASTEST, formatTempo, readTempo, SLOWEST, TapTempo } from './tapTempo';

interface EditorProps {
  anchor: Anchor;
  /** Whether the click is switched on here. In a large window it stands beside the tempo. */
  withClick?: boolean;
  onClose: () => void;
}

/** How fast the song goes, how its bars are counted, and the click that says so. */
export function TempoEditor({ anchor, withClick, onClose }: EditorProps) {
  const studio = useStudio();
  const jam = useJam();
  const { tempo, metronome } = useView((view) => ({ tempo: view.project.tempo, metronome: view.project.metronome }));
  const setTempo = (bpm: number) => studio.dispatch({ type: 'setTempo', bpm: clampTempo(bpm) });
  // Everything done while this is open is one step for Undo.
  useEffect(() => () => studio.dispatch({ type: 'endGesture' }), [studio]);

  const slower = useRepeat(() => setTempo(Math.ceil(tempo) - 1));
  const faster = useRepeat(() => setTempo(Math.floor(tempo) + 1));
  return (
    <Popover anchor={anchor} label="Tempo and time signature" onClose={onClose} className="tempo-editor">
      <div className="tempo-row">
        <IconButton icon="minus" label="Slower" size="large" {...slower} />
        <TempoField tempo={tempo} onChange={setTempo} />
        <IconButton icon="plus" label="Faster" size="large" {...faster} />
      </div>
      <TapPad onTempo={setTempo} />
      <TimeSignature />
      {!isSilent(jam) && (
        <div className="click-settings">
          {withClick && (
            <Switch
              label="Click"
              on={metronome.on}
              onChange={(on) => studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, on } })}
            />
          )}
          <Switch
            label="Click while recording"
            on={metronome.onWhileRecording}
            onChange={(onWhileRecording) => {
              studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, onWhileRecording } });
            }}
          />
          <span>Click volume</span>
          <div className="click-volume">
            <Fader
              label="Click volume"
              orientation="horizontal"
              value={metronome.volume}
              defaultValue={0.6}
              onChange={(volume) => studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, volume } })}
            />
          </div>
        </div>
      )}
    </Popover>
  );
}

const RANGE = `${SLOWEST} to ${FASTEST}`;

/** Below it stands what can be typed there, and why something was not taken as it was typed. */
function TempoField({ tempo, onChange }: { tempo: number; onChange: (bpm: number) => void }) {
  const [hint, setHint] = useState(RANGE);
  const hintId = useId();
  const draft = useDraft(formatTempo(tempo), (text) => {
    const bpm = readTempo(text);
    if (bpm === null) {
      setHint(`Type a number from ${RANGE}.`);
      return false;
    }
    onChange(bpm);
    setHint(bpm === clampTempo(bpm) ? RANGE : `${formatTempo(bpm)} is too ${bpm < SLOWEST ? 'slow' : 'fast'}. The tempo goes from ${RANGE}.`);
  });
  return (
    <span className="tempo-typed">
      <input {...draft} className="text-field tempo-field" aria-label="Beats per minute" aria-describedby={hintId} inputMode="decimal" />
      <span id={hintId} className="tempo-hint" role="status">
        {hint}
      </span>
    </span>
  );
}

function TapPad({ onTempo }: { onTempo: (bpm: number) => void }) {
  const taps = useRef(new TapTempo());
  const [count, setCount] = useState(0);
  const tap = (now: number) => {
    const bpm = taps.current.tap(now);
    setCount(taps.current.count);
    if (bpm !== null) onTempo(bpm);
  };
  const hint = count === 0 || count > 2 ? 'Tap the beat here' : 'Keep going';
  return (
    <button
      type="button"
      className="tap-pad"
      // On the way down: that is when a foot or finger means the beat.
      onPointerDown={(event) => tap(event.timeStamp)}
      onClick={(event) => event.detail === 0 && tap(event.timeStamp)}
    >
      {hint}
    </button>
  );
}

const TIME_SIGS = ['2/4', '3/4', '4/4', '5/4', '6/8', '7/8', '9/8', '12/8'].map((name) => ({ value: name, label: name }));

function TimeSignature() {
  const studio = useStudio();
  const { num, den } = useView((view) => view.project.timeSig);
  const choose = (name: string) => {
    const [beats, beat] = name.split('/').map(Number) as [number, number];
    // A step of its own for Undo, before and after the tempo.
    studio.dispatch({ type: 'endGesture' });
    studio.dispatch({ type: 'setTimeSig', sig: { num: beats, den: beat } });
    studio.dispatch({ type: 'endGesture' });
  };
  return (
    <div className="time-signature">
      <h3>Time signature</h3>
      <Chooser label="Time signature" size="dense" options={TIME_SIGS} value={`${num}/${den}`} onChange={choose} />
    </div>
  );
}
