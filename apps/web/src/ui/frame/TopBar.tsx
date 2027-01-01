import { isSilent } from '../../core/jam';
import { useJam, useStudio, useView } from '../../core/react';
import { Button, Caret, IconButton } from '../controls';
import { MobileTopBar } from '../mobile/MobileTopBar';
import { useIsPhone } from '../mobile/viewport';
import { Master } from './Master';
import { Position } from './Position';
import { FrameNews, SongHome, useAiApp } from './SongHome';
import { redo, sheet, undo } from './state';
import { TempoButton } from './TempoButton';
import { Transport } from './Transport';
import { useStatus } from './useStatus';
import { BARS } from './words';

/** The first line of the window: compact single-row bar on phones, full 6-column workstation bar on desktop. */
export function TopBar() {
  return useIsPhone() ? <MobileTopBar /> : <DesktopTopBar />;
}

/** Desktop and tablet top bar where each section holds its fixed place even when guest items are omitted. */
function DesktopTopBar() {
  const recording = useStatus((status) => status.state === 'recording');
  const jam = useJam();
  const app = useAiApp();
  return (
    <header className="top-bar" data-recording={recording || undefined}>
      <FrameNews app={app} />
      {jam ? <HostsSong host={jam.host} /> : <SongButton />}
      <Transport />
      <Position />
      <div className="tempo-place">
        <TempoButton />
      </div>
      <Toggles />
      {!isSilent(jam) && <Master />}
    </header>
  );
}

/** A guest sees whose song it is. Its files are none of their business. */
function HostsSong({ host }: { host: string | null }) {
  const name = useView((view) => view.project.name);
  return (
    <p className="song hosts-song" title={name}>
      <b>{name}</b>
      <small>{host ? `${host}'s song` : 'Somebody else\'s song'}</small>
    </p>
  );
}

function SongButton() {
  const app = useAiApp();
  const name = useView((view) => view.project.name);
  const isOpen = sheet.use() === 'songs';
  return (
    <button
      type="button"
      className="song song-button"
      title={`${name}: open, save and export${app ? `. ${app.sentence}` : ''}`}
      aria-label={`Song: ${name}. Open, save and export.`}
      aria-description={app?.sentence}
      aria-expanded={isOpen}
      onClick={() => sheet.set(isOpen ? null : 'songs')}
    >
      <span className="song-line">
        <b>{name}</b>
        <Caret />
      </span>
      <SongHome app={app}>In this browser</SongHome>
    </button>
  );
}

function Toggles() {
  const studio = useStudio();
  const jam = useJam();
  /** What only somebody who may change the song has any use for. */
  const maySong = jam?.granted.song ?? true;
  const { cycle, metronome, canUndo, canRedo, undoLabel } = useView((view) => ({
    cycle: view.project.cycle,
    metronome: view.project.metronome,
    canUndo: view.canUndo,
    canRedo: view.canRedo,
    undoLabel: view.undoLabel,
  }));
  return (
    <div className="toggles">
      {maySong && (
        <Button
          variant="switch"
          on={cycle.on}
          title={BARS.Cycle}
          onClick={() => studio.dispatch({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } })}
        >
          Cycle
        </Button>
      )}
      {!isSilent(jam) && (
        <Button
          variant="switch"
          on={metronome.on}
          title={jam ? `${BARS.Click}. Only you hear it.` : BARS.Click}
          onClick={() => studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, on: !metronome.on } })}
        >
          Click
        </Button>
      )}
      {maySong && (
        <>
          {/* Never `disabled`: after the last step the focus would be gone. */}
          <IconButton
            icon="undo"
            label="Undo"
            aria-disabled={!canUndo || undefined}
            title={canUndo ? `Undo${undoLabel ? `: ${undoLabel}` : ''}` : 'Nothing to undo'}
            onClick={() => undo(studio)}
          />
          <IconButton
            icon="redo"
            label="Redo"
            aria-disabled={!canRedo || undefined}
            title={canRedo ? 'Redo' : 'Nothing to redo'}
            onClick={() => redo(studio)}
          />
        </>
      )}
    </div>
  );
}
