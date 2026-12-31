/** The first line on a phone: the song, bar and beat, Undo, and everything else behind "More controls". */
import { useJam, useLivePlayer, useStudio, useView } from '../../core/react';
import { IconButton } from '../controls';
import { Position } from '../frame/Position';
import { sheet } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { mobileMoreOpen } from './state';

/** What starts and stops stands at the foot, under the thumb; see MobileFoot.tsx. */
export function MobileTopBar() {
  const studio = useStudio();
  const jam = useJam();
  const live = useLivePlayer();
  const recording = useStatus((status) => status.state === 'recording');
  const { name, canUndo, undoLabel } = useView((view) => ({
    name: view.project.name,
    canUndo: view.canUndo,
    undoLabel: view.undoLabel,
  }));
  const maySong = jam?.granted.song ?? true;
  const songsOpen = sheet.use() === 'songs';
  const moreOpen = mobileMoreOpen.use();
  const connection = live?.status === 'live' ? 'MCP live · ' + live.project.slice(-6)
    : live?.status === 'lost' ? 'MCP disconnected' : null;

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
          aria-description={connection ?? undefined}
          aria-expanded={songsOpen}
          onClick={() => {
            mobileMoreOpen.set(false);
            sheet.set(songsOpen ? null : 'songs');
          }}
        >
          <b>{name}</b>
          {connection && <small>{connection}</small>}
        </button>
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
