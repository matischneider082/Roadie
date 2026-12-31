/** The foot of the pedal: what has to be hit without looking, always in the same place, whichever pedal is above it. */
import { useRef, useState } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import { Button, LargeGlyph, Menu, useLongPress } from '../controls';
import { pressRecord } from '../frame/state';
import { useRecordChoices } from '../frame/Transport';
import { useStatus } from '../frame/useStatus';
import { BARS } from '../frame/words';

export function MobileFoot() {
  const studio = useStudio();
  const jam = useJam();
  const state = useStatus((status) => status.state);
  const canCapture = useView((view) => view.canCapture);
  const running = state !== 'stopped';
  if (jam && !jam.granted.transport) return null;
  return (
    <div className="pedal-foot" role="group" aria-label="Transport" data-stays-free>
      {!jam && (
        <Button
          className="pedal-capture"
          icon="capture"
          title={canCapture ? BARS.Capture : 'Play something first, then keep it'}
          // It can still be tapped, and then says what has to come first.
          aria-disabled={!canCapture}
          onClick={() => studio.dispatch({ type: 'capture' })}
        >
          Capture
        </Button>
      )}
      <button
        type="button"
        className="transport-button play-button pedal-switch"
        aria-label={running ? 'Stop' : 'Play'}
        data-running={running || undefined}
        onClick={() => studio.dispatch({ type: 'playStop' })}
      >
        <LargeGlyph name={running ? 'stop' : 'play'} />
      </button>
      {(!jam || jam.granted.record) && <RecordSwitch isRecording={state === 'recording'} isArmed={state === 'countIn' || state === 'waiting'} />}
    </div>
  );
}

/** A long press chooses how recording starts; so does "Recording starts" in the menu. */
function RecordSwitch({ isRecording, isArmed }: { isRecording: boolean; isArmed: boolean }) {
  const stops = isRecording || isArmed;
  const studio = useStudio();
  const [menuOpen, setMenuOpen] = useState(false);
  const place = useRef<HTMLSpanElement>(null);
  const isGuest = studio.jam !== null;
  const items = useRecordChoices();
  const press = useLongPress(
    () => (isGuest ? pressRecord(studio) : setMenuOpen(true)),
    () => pressRecord(studio),
  );

  return (
    <span ref={place} className="pedal-record">
      <button
        type="button"
        className="transport-button record-button pedal-switch"
        aria-label={stops ? 'Stop recording' : 'Record'}
        data-armed={isArmed || undefined}
        data-recording={isRecording || undefined}
        {...press}
      >
        <LargeGlyph name={stops ? 'recording' : 'record'} />
      </button>
      {menuOpen && <Menu label="How recording starts" items={items} anchor={place} onClose={() => setMenuOpen(false)} />}
    </span>
  );
}
