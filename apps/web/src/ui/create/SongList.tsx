import { useEffect, useRef, useState, type ReactNode, type Ref } from 'react';
import type { Category } from '../../core/model';
import { useStudio, useView } from '../../core/react';
import type { SavedSong } from '../../core/studio';
import { Button, Icon, isKeyboardUser, type IconName } from '../controls';
import { sheet, showView } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { savedWhen } from '../songs/savedWhen';
import { coverOf } from './state';

const GLYPHS: Record<Category, IconName> = {
  keys: 'keys', organ: 'organ', guitar: 'guitar', bass: 'bass', pads: 'pads', leads: 'leads', drums: 'drum',
};
/** A song that was just closed or opened takes a moment to be written down. */
const WRITTEN_BY_MS = [150, 1600];

interface SongListProps {
  /** While something is recorded no other song can be opened. */
  isOff: boolean;
  /** On the card of the open song, or the id of another one: where the question stands, and what else there is to say. */
  questionAt?: string;
  question: ReactNode;
  news: { at: string; text: string } | null;
  onAnother?: (from: HTMLElement) => void;
  onOpen: (song: SavedSong, from: HTMLElement) => void;
}

/** The open song with its tracks, and under it the others in this browser. */
export function SongList({ isOff, questionAt, question, news, onAnother, onOpen }: SongListProps) {
  const { songs, failed, lookAgain } = useSavedSongs();
  const open = useView((view) => view.project);
  const id = useStudio().currentSong;
  const others = songs?.filter((song) => song.id !== id) ?? [];
  const cover = useRef<HTMLButtonElement>(null);
  const answer = useRef<HTMLParagraphElement>(null);

  // The row that was pressed is gone, so the keyboard goes on at the song it opened.
  const last = useRef(id);
  useEffect(() => {
    if (last.current === id) return;
    last.current = id;
    if (isKeyboardUser() && document.activeElement === document.body) cover.current?.focus();
  }, [id]);
  // It stands under what was tapped, and that may be where a phone's window ends.
  useEffect(() => {
    answer.current?.scrollIntoView({ block: 'nearest' });
  }, [news]);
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
          <OpenCover ref={cover} id={id} name={open.name} />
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
        <Deeds isOff={isOff} onAnother={onAnother} />
        {questionAt === 'card' && question}
        <p ref={news?.at === 'card' ? answer : undefined} className="create-news" role="status">
          {news?.at === 'card' && news.text}
        </p>
      </article>

      {failed && (
        <div className="create-trouble">
          <p>The songs in this browser could not be read.</p>
          <Button icon="reset" edge="start" onClick={lookAgain}>
            Try again
          </Button>
        </div>
      )}
      {!songs && !failed && <p className="create-note create-looking">Looking for your songs…</p>}
      {songs && others.length === 0 && !failed && <p className="create-note">Songs you make or play are kept here, in this browser.</p>}
      {isOff && others.length > 0 && <p className="create-why">Stop recording first. Opening another song closes this one.</p>}
      <ul className="create-others">
        {others.map((song) => (
          <li key={song.id}>
            <button
              type="button"
              className="create-song"
              disabled={isOff}
              onClick={(event) => onOpen(song, event.currentTarget)}
              aria-label={`Open and play ${song.name}`}
            >
              <Cover id={song.id} glyph="play" />
              <span>
                <b>{song.name}</b>
                <small>{savedWhen(song.savedAt, Date.now())}</small>
              </span>
            </button>
            {questionAt === song.id && question}
            {news?.at === song.id && (
              <p ref={answer} role="alert">
                {news.text}
              </p>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

interface DeedsProps {
  isOff: boolean;
  onAnother?: (from: HTMLElement) => void;
}

/** What to do with the open song: change it, or have other notes from the same wish if it was written here. */
export function Deeds({ isOff, onAnother }: DeedsProps) {
  const studio = useStudio();
  return (
    <div className="create-deeds">
      <Button icon="pencil" onClick={() => showView(studio, 'arrange')}>
        Edit the tracks
      </Button>
      {onAnother && (
        <Button icon="duplicate" disabled={isOff} onClick={(event) => onAnother(event.currentTarget)}>
          Another take
        </Button>
      )}
    </div>
  );
}

/** The cover of the open song is also its Play button. */
function OpenCover({ ref, id, name }: { ref: Ref<HTMLButtonElement>; id: string; name: string }) {
  const studio = useStudio();
  const running = useStatus((status) => status.state !== 'stopped');
  return (
    <button
      ref={ref}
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

/** Looks again when another song is opened or this one is renamed, after a visit to Manage, and on request. */
function useSavedSongs(): { songs: SavedSong[] | null; failed: boolean; lookAgain: () => void } {
  const studio = useStudio();
  const name = useView((view) => view.project.name);
  const [songs, setSongs] = useState<SavedSong[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [requests, setRequests] = useState(0);
  const id = studio.currentSong;
  const isManaged = sheet.use() === 'songs';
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
  }, [studio, id, name, isManaged, requests]);
  return { songs, failed, lookAgain: () => setRequests((count) => count + 1) };
}
