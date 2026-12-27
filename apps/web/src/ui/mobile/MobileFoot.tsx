/** The foot of the pedal: what has to be hit without looking, always in the same place, whichever pedal is above it. */
import { useRef, useState } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import { Button, LargeGlyph, Menu, useLongPress, type MenuItem } from '../controls';
import { pressRecord, recordMode } from '../frame/state';
import { useStatus } from '../frame/useStatus';

export function MobileFoot() {
  const studio = useStudio();
  const jam = useJam();
  const state = useStatus((status) => status.state);
  const canCapture = useView((view) => view.canCapture);
  const running = state !== 'stopped';
  if (jam && !jam.granted.transport) return null;
  return (
    <div className="pedal-foot" role="group" aria-label="Transport">
      {!jam && (
        <Button
          className="pedal-capture"
          icon="capture"
          title="Keep what you just played"
          disabled={!canCapture}
          onClick={() => studio.dispatch({ type: 'capture' })}
        >
          Capture
        </Button>
      )}
      <button
        type="button"
        className="transport-button play-button pedal-switch"
        aria-label={running ? 'Stop' : 'Play'}
        aria-pressed={state === 'playing'}
        data-running={running || undefined}
        onClick={() => studio.dispatch({ type: 'playStop' })}
      >
        <LargeGlyph name={running ? 'stop' : 'play'} />
      </button>
      {(!jam || jam.granted.record) && <RecordSwitch isRecording={state === 'recording'} isArmed={state === 'countIn' || state === 'waiting'} />}
    </div>
  );
}

/** A long press chooses how recording starts; so does "Recording starts" in the Controls sheet. */
function RecordSwitch({ isRecording, isArmed }: { isRecording: boolean; isArmed: boolean }) {
  const stops = isRecording || isArmed;
  const studio = useStudio();
  const [menuOpen, setMenuOpen] = useState(false);
  const place = useRef<HTMLSpanElement>(null);
  const isGuest = studio.jam !== null;
  const mode = recordMode.use();
  const metronome = useView((view) => view.project.metronome);
  const press = useLongPress(
    () => (isGuest ? pressRecord(studio) : setMenuOpen(true)),
    () => pressRecord(studio),
  );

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
  const items: MenuItem[] = [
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

  return (
    <span ref={place} className="pedal-record">
      <button
        type="button"
        className="transport-button record-button pedal-switch"
        aria-label={stops ? 'Stop recording' : 'Record'}
        aria-pressed={isRecording}
        data-armed={isArmed || undefined}
        aria-haspopup={isGuest ? undefined : 'menu'}
        {...press}
      >
        <LargeGlyph name={stops ? 'recording' : 'record'} />
      </button>
      {menuOpen && <Menu label="How recording starts" items={items} anchor={place} onClose={() => setMenuOpen(false)} />}
    </span>
  );
}
