import { isSilent } from '../../core/jam';
import { useLivePlayer, useJam, useStudio, useView } from '../../core/react';
import { Button, IconButton } from '../controls';
import { Master } from './Master';
import { Position } from './Position';
import { sheet } from './state';
import { TempoButton } from './TempoButton';
import { Transport } from './Transport';
import { useStatus } from './useStatus';

/** The first line of the window. Each part has a place of its own, so what is left out for a guest moves nothing. */
export function TopBar() {
  const recording = useStatus((status) => status.state === 'recording');
  const jam = useJam();
  return (
    <header className="top-bar" data-recording={recording || undefined}>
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
    <p className="song hosts-song">
      <b>{name}</b>
      <small>{host ? `${host}'s song` : 'Somebody else\'s song'}</small>
    </p>
  );
}

function SongButton() {
  const live = useLivePlayer();
  const name = useView((view) => view.project.name);
  const isOpen = sheet.use() === 'songs';
  const connection = live?.status === 'live' ? 'MCP live · ' + live.project.slice(-6)
    : live?.status === 'lost' ? 'MCP disconnected' : null;
  return (
    <button
      type="button"
      className="song song-button"
      aria-label={`Song: ${name}. Open, save and export.`}
      aria-description={connection ?? undefined}
      aria-expanded={isOpen}
      onClick={() => sheet.set(isOpen ? null : 'songs')}
    >
      <b>{name}</b>
      <small>{connection ?? 'In this browser'}</small>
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
          title="Repeat the marked part"
          onClick={() => studio.dispatch({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } })}
        >
          Cycle
        </Button>
      )}
      {!isSilent(jam) && (
        <Button
          variant="switch"
          on={metronome.on}
          title="Click on every beat"
          onClick={() => studio.dispatch({ type: 'setMetronome', metronome: { ...metronome, on: !metronome.on } })}
        >
          Click
        </Button>
      )}
      {maySong && (
        <>
          <IconButton
            icon="undo"
            label="Undo"
            disabled={!canUndo}
            title={undoLabel ? `Undo: ${undoLabel}` : 'Nothing to undo'}
            onClick={() => studio.dispatch({ type: 'undo' })}
          />
          <IconButton icon="redo" label="Redo" disabled={!canRedo} onClick={() => studio.dispatch({ type: 'redo' })} />
        </>
      )}
    </div>
  );
}
