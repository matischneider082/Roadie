/** Compact mobile top bar replacing the 6-column desktop transport grid on phones. */
import { useRef, useState } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import { IconButton, LargeGlyph, Menu, useLongPress, type MenuItem } from '../controls';
import { Position } from '../frame/Position';
import { pressRecord, recordMode, sheet } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { mobileMoreOpen } from './state';

/** Renders song title, Play/Stop, Record (with long-press start options), Capture, Bar.Beat, Undo, and More. */
export function MobileTopBar() {
  const studio = useStudio();
  const jam = useJam();
  const state = useStatus((status) => status.state);
  const { name, canCapture, canUndo, undoLabel } = useView((view) => ({
    name: view.project.name,
    canCapture: view.canCapture,
    canUndo: view.canUndo,
    undoLabel: view.undoLabel,
  }));
  const recording = state === 'recording';
  const running = state !== 'stopped';
  const armed = state === 'countIn' || state === 'waiting';
  const mayTransport = jam?.granted.transport ?? true;
  const mayRecord = !jam || jam.granted.record;
  const maySong = jam?.granted.song ?? true;
  const songsOpen = sheet.use() === 'songs';
  const moreOpen = mobileMoreOpen.use();

  return (
    <header className="top-bar mobile-top-bar" data-recording={recording || undefined}>
      {jam ? (
        <p className="song hosts-song mobile-song">
          <b>{name}</b>
        </p>
      ) : (
        <button
          type="button"
          className="song song-button mobile-song"
          aria-label={`Song: ${name}. Open, save and export.`}
          aria-expanded={songsOpen}
          onClick={() => {
            mobileMoreOpen.set(false);
            sheet.set(songsOpen ? null : 'songs');
          }}
        >
          <b>{name}</b>
        </button>
      )}
      {mayTransport && (
        <div className="mobile-transport" role="group" aria-label="Transport">
          <button
            type="button"
            className="transport-button play-button mobile-transport-button"
            aria-label={running ? 'Stop' : 'Play'}
            title={running ? 'Stop' : 'Play'}
            aria-pressed={state === 'playing'}
            data-running={running || undefined}
            onClick={() => studio.dispatch({ type: 'playStop' })}
          >
            <LargeGlyph name={running ? 'stop' : 'play'} />
          </button>
          {mayRecord && <MobileRecordButton recording={recording} armed={armed} />}
          {!jam && (
            <IconButton
              className="mobile-capture-button"
              icon="capture"
              label="Capture"
              title="Keep what you just played"
              disabled={!canCapture}
              onClick={() => studio.dispatch({ type: 'capture' })}
            />
          )}
        </div>
      )}
      <Position />
      {maySong && (
        <IconButton
          className="mobile-undo-button"
          icon="undo"
          label="Undo"
          disabled={!canUndo}
          title={undoLabel ? `Undo: ${undoLabel}` : 'Nothing to undo'}
          onClick={() => studio.dispatch({ type: 'undo' })}
        />
      )}
      <IconButton
        className="mobile-more-button"
        icon="more"
        label="More controls"
        aria-haspopup="dialog"
        aria-expanded={moreOpen}
        onClick={() => {
          sheet.set(null);
          mobileMoreOpen.set(!moreOpen);
        }}
      />
    </header>
  );
}

/** Compact record button keeping long-press access to count-in and start-on-first-note choices. */
function MobileRecordButton({ recording, armed }: { recording: boolean; armed: boolean }) {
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

  /** Builds menu items matching desktop Transport record-start choices. */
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
    <span ref={place} className="mobile-record-place">
      <button
        type="button"
        className="transport-button record-button mobile-transport-button"
        aria-label={recording || armed ? 'Stop recording' : 'Record'}
        title={recording || armed ? 'Stop recording' : 'Record'}
        aria-pressed={recording}
        data-armed={armed || undefined}
        aria-haspopup={isGuest ? undefined : 'menu'}
        {...press}
      >
        <LargeGlyph name={recording || armed ? 'recording' : 'record'} />
      </button>
      {menuOpen && <Menu label="How recording starts" items={items} anchor={place} onClose={() => setMenuOpen(false)} />}
    </span>
  );
}
