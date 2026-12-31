import { useRef, useState, type ButtonHTMLAttributes } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import { Button, IconButton, LargeGlyph, Menu, useLongPress, type LargeGlyphName, type MenuItem } from '../controls';
import { pressRecord, recordMode, type RecordMode } from './state';
import { useStatus } from './useStatus';

export function Transport() {
  const studio = useStudio();
  const state = useStatus((status) => status.state);
  const canCapture = useView((view) => view.canCapture);
  const jam = useJam();
  const running = state !== 'stopped';
  // Beside a guest's name it says who starts and stops.
  if (jam && !jam.granted.transport) return null;
  return (
    <div className="transport" role="group" aria-label="Transport">
      <TransportButton glyph="rewind" label="Back to the start" onClick={() => studio.dispatch({ type: 'rewind' })} />
      <TransportButton
        className="play-button"
        glyph={running ? 'stop' : 'play'}
        label={running ? 'Stop' : 'Play'}
        aria-pressed={state === 'playing'}
        data-running={running || undefined}
        onClick={() => studio.dispatch({ type: 'playStop' })}
      />
      {(!jam || jam.granted.record) && <RecordButton state={state} />}
      {!jam && (
        <Button className="capture-button" title="Keep what you just played" disabled={!canCapture} onClick={() => studio.dispatch({ type: 'capture' })}>
          Capture
        </Button>
      )}
    </div>
  );
}

interface TransportButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  glyph: LargeGlyphName;
  label: string;
}

/** 64 x 64 px, because it is hit without looking. */
function TransportButton({ glyph, label, className = '', ...rest }: TransportButtonProps) {
  return (
    <button type="button" title={label} aria-label={label} {...rest} className={`transport-button ${className}`}>
      <LargeGlyph name={glyph} />
    </button>
  );
}

function RecordButton({ state }: { state: string }) {
  const studio = useStudio();
  const [isOpen, setOpen] = useState(false);
  const place = useRef<HTMLSpanElement>(null);
  const isGuest = studio.jam !== null;
  // How recording starts is for the host to choose.
  const press = useLongPress(
    () => (isGuest ? pressRecord(studio) : setOpen(true)),
    () => pressRecord(studio),
  );
  const mode = recordMode.use();
  const bars = useView((view) => view.project.metronome.countInBars);
  const items = useRecordChoices();
  const { now, short } = recordStartWords(mode, bars);
  const recording = state === 'recording';
  const armed = state === 'countIn' || state === 'waiting';
  return (
    <span ref={place} className="record-place">
      <TransportButton
        className="record-button"
        glyph={recording || armed ? 'recording' : 'record'}
        label={recording || armed ? 'Stop recording' : 'Record'}
        aria-pressed={recording}
        data-armed={armed || undefined}
        aria-haspopup={isGuest ? undefined : 'menu'}
        {...press}
      />
      {!isGuest && (
        // The same choice as a long press on Record, where everyone can see it.
        <IconButton
          className="record-start"
          icon="chevron"
          label={`How recording starts. Now: ${short}`}
          title={`Recording starts ${now}`}
          aria-haspopup="menu"
          aria-expanded={isOpen}
          onClick={() => setOpen(!isOpen)}
        />
      )}
      {isOpen && <Menu label="How recording starts" items={items} anchor={place} onClose={() => setOpen(false)} />}
    </span>
  );
}

/** After "Recording starts", and by itself where there is no room for that. */
export function recordStartWords(mode: RecordMode, bars: number): { now: string; short: string } {
  if (mode === 'firstNote') return { now: 'when you play', short: 'Starts when you play' };
  if (bars === 0) return { now: 'at once', short: 'No count-in' };
  const count = `${bars} ${bars === 1 ? 'bar' : 'bars'}`;
  return { now: `after ${count}`, short: `Count-in: ${count}` };
}

/** What a long press on Record offers, and whatever says so beside it. */
export function useRecordChoices(): MenuItem[] {
  const studio = useStudio();
  const mode = recordMode.use();
  const metronome = useView((view) => view.project.metronome);
  const countIn = (countInBars: number, label: string, detail: string): MenuItem => ({
    label,
    detail,
    checked: mode === 'countIn' && metronome.countInBars === countInBars,
    onSelect: () => {
      recordMode.set('countIn');
      if (metronome.countInBars === countInBars) return;
      studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, countInBars } });
      studio.dispatch({ type: 'endGesture' });
    },
  });
  return [
    countIn(1, 'Count me in', 'One bar of clicks first'),
    countIn(2, 'Count me in for two bars', 'More time to get your hands ready'),
    {
      label: 'Start when I play',
      detail: 'No clicks; your first note starts it',
      checked: mode === 'firstNote',
      onSelect: () => recordMode.set('firstNote'),
    },
    countIn(0, 'Start at once', 'No count-in'),
  ];
}
