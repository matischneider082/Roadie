import { useEffect, useState } from 'react';
import type { Brief } from '../../core/compose';
import type { Category } from '../../core/model';
import { useCurrentSong, useStudio, useView } from '../../core/react';
import type { SavedSong } from '../../core/studio';
import { Button, Icon, type IconName } from '../controls';
import { sheet, showView } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { savedWhen } from '../songs/savedWhen';
import { coverOf, lastMade, nextTake } from './state';

const GLYPHS: Record<Category, IconName> = {
  keys: 'keys', organ: 'organ', guitar: 'guitar', bass: 'bass', pads: 'pads', leads: 'leads', drums: 'drum',
};
/** A song that was just closed or opened takes a moment to be written down. */
const WRITTEN_BY_MS = [150, 1600];

/** The open song with its tracks, and under it the others in this browser. */
export function SongList({ onAnother }: { onAnother: (brief: Brief) => void }) {
  const studio = useStudio();
  const { songs, failed } = useSavedSongs();
  const open = useView((view) => view.project);
  const id = useCurrentSong();
  const made = lastMade.use();
  const others = songs?.filter((song) => song.id !== id) ?? [];

  const play = async (song: SavedSong) => {
    if (await studio.openSaved(song.id)) studio.dispatch({ type: 'playStop' });
  };
  return (
    <section className="create-songs scrolls" aria-labelledby="create-songs">
      <header className="create-head">
        <h2 id="create-songs">Your songs</h2>
        <Button icon="folder" edge="end" onClick={() => sheet.set('songs')}>
          Manage
        </Button>
      </header>

      <article className="create-open" aria-label={`Open now: ${open.name}`}>
        <div className="create-song">
          <OpenCover id={id} name={open.name} />
          <div>
            <h3>{open.name}</h3>
            <p>
              Open now, {Math.round(open.tempo)} bpm, {open.tracks.length} {open.tracks.length === 1 ? 'track' : 'tracks'}
            </p>
          </div>
        </div>
        <ul className="create-tracks" aria-label="Tracks">
          {open.tracks.map(({ id: track, name, patch }) => (
            <li key={track}>
              <Icon name={GLYPHS[patch.category]} size={20} />
              {name}
            </li>
          ))}
        </ul>
        <div className="create-deeds">
          <Button icon="layers" onClick={() => showView(studio, 'arrange')}>
            Edit the tracks
          </Button>
          {made?.song === id && (
            <Button icon="duplicate" onClick={() => onAnother(nextTake(made.brief))}>
              Another take
            </Button>
          )}
        </div>
      </article>

      {failed && <p className="problem">The songs in this browser could not be read. Reload the page to try again.</p>}
      {songs && others.length === 0 && !failed && <p className="create-note">Songs you make or play are kept here, in this browser.</p>}
      <ul className="create-others">
        {others.map((song) => (
          <li key={song.id}>
            <button type="button" className="create-song" onClick={() => void play(song)} aria-label={`Open and play ${song.name}`}>
              <Cover id={song.id} glyph="play" />
              <span>
                <b>{song.name}</b>
                <small>{savedWhen(song.savedAt, Date.now())}</small>
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The cover of the open song is also its Play button. */
function OpenCover({ id, name }: { id: string; name: string }) {
  const studio = useStudio();
  const running = useStatus((status) => status.state !== 'stopped');
  return (
    <button
      type="button"
      className="create-cover-button"
      aria-label={running ? `Stop ${name}` : `Play ${name}`}
      onClick={() => studio.dispatch({ type: 'playStop' })}
    >
      <Cover id={id} glyph={running ? 'stop' : 'play'} />
    </button>
  );
}

function Cover({ id, glyph }: { id: string; glyph: IconName }) {
  return (
    <span className="create-cover" data-cover={coverOf(id)} aria-hidden="true">
      <Icon name={glyph} />
    </span>
  );
}

/** Looks again when another song is opened or this one is renamed. */
function useSavedSongs(): { songs: SavedSong[] | null; failed: boolean } {
  const studio = useStudio();
  const name = useView((view) => view.project.name);
  const [songs, setSongs] = useState<SavedSong[] | null>(null);
  const [failed, setFailed] = useState(false);
  const id = useCurrentSong();
  useEffect(() => {
    let isGone = false;
    const look = () =>
      studio.listSaved().then(
        (list) => {
          if (isGone) return;
          setSongs(list);
          setFailed(false);
        },
        (error: unknown) => {
          console.error('The saved songs could not be read', error);
          if (!isGone) setFailed(true);
        },
      );
    void look();
    const timers = WRITTEN_BY_MS.map((ms) => setTimeout(() => void look(), ms));
    return () => {
      isGone = true;
      timers.forEach(clearTimeout);
    };
  }, [studio, id, name]);
  return { songs, failed };
}
