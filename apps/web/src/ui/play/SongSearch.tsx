import { useEffect, useEffectEvent, useId, useMemo, useRef, useState } from 'react';
import { useJam, useStudio } from '../../core/react';
import { Button, Field, Icon, IconButton, isKeyboardUser } from '../controls';
import { isCovered, isField } from '../frame/state';
import { indexSongs, MOST_RESULTS, nextRow, searchSongs } from './findSongs';
import { lastStation } from './PlayAlong';
import { askForSong, isSearching, playableSongs, playPart, previewSong, stopPreview, type Song } from './songs';

/** What was typed last, so that looking again starts from there. */
let lastTyped = '';

/**
 * "Which song?", with everything above the neck to itself, because the screen's keyboard covers the rest. The
 * cursor stays in the field: Enter takes the marked result, and the arrows move the mark.
 */
export function SongSearch() {
  const studio = useStudio();
  const jam = useJam();
  const { catalog } = studio;
  const songs = useMemo(() => playableSongs(catalog), [catalog]);
  const index = useMemo(() => indexSongs(songs), [songs]);
  const id = useId();
  const [typed, setTyped] = useState(lastTyped);
  const [moved, setMoved] = useState<number | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const found = useMemo(() => searchSongs(index, typed), [index, typed]);
  const isEmpty = typed.trim() === '';
  // Before anything is typed: something to look at, and for those who do not know what to type.
  const onAir = catalog.stations.filter(({ id }) => songs.some((song) => song.station === id));
  const station = onAir.find(({ id }) => id === lastStation.get()) ?? onAir[0];
  const shown = isEmpty ? songs.filter((song) => station !== undefined && song.station === station.id) : found;
  // The best one, until the arrows say otherwise.
  const marked = moved ?? (isEmpty || shown.length === 0 ? null : 0);

  useEffect(() => {
    if (studio.status.previewingGroove || studio.demoIsPlaying) stopPreview(studio);
    field.current!.focus();
    field.current!.select();
  }, []);
  useEffect(() => {
    lastTyped = typed;
    list.current!.scrollTop = 0;
  }, [typed]);
  useEffect(() => {
    list.current!.querySelector('[data-marked]')?.scrollIntoView({ block: 'nearest' });
  }, [marked]);

  const type = (text: string) => {
    setTyped(text);
    setMoved(null);
  };
  const close = () => isSearching.set(false);
  const choose = (song: Song) => {
    close();
    // A song that no station plays leaves the open one open.
    if (song.station !== null) lastStation.set(song.station);
    playPart(studio, song, 0);
    void previewSong(studio, song);
  };
  /** Returns whether the key was for the search. */
  const onKey = ({ key, target, ctrlKey, metaKey, altKey, isComposing }: KeyboardEvent): boolean => {
    if (isComposing || ctrlKey || metaKey || altKey || isCovered()) return false;
    if (isField(target) && target !== field.current) return false;
    if (key === 'Escape') {
      close();
      return true;
    }
    // A control that was reached with the Tab key keeps its keys.
    if (isKeyboardUser() && document.activeElement?.matches('button, [role=slider]')) return false;
    if (key === 'ArrowDown' || key === 'ArrowUp') {
      const down = key === 'ArrowDown';
      setMoved(marked === null ? (down && shown.length > 0 ? 0 : null) : nextRow(marked, columnsOf(list.current!), shown.length, down));
      return true;
    }
    if (key === 'Enter') {
      const song = marked === null ? undefined : shown[marked];
      if (song) choose(song);
      else if (!isEmpty && !jam) askForSong(typed);
      return true;
    }
    return false;
  };
  const onKeyDown = useEffectEvent((event: KeyboardEvent) => {
    if (onKey(event)) event.preventDefault();
    // Letters are for the field, even when a tap beside it has taken the cursor away. R would start a recording.
    else if (isTyping(event) && isForField(event) && !isCovered()) field.current!.focus();
    else return;
    event.stopPropagation();
  });
  useEffect(() => {
    // Before the shortcuts of the frame.
    const listener = (event: KeyboardEvent) => onKeyDown(event);
    window.addEventListener('keydown', listener, { capture: true });
    return () => window.removeEventListener('keydown', listener, { capture: true });
  }, []);
  return (
    <section className="song-search" aria-label="Which song?">
      <div className="song-field">
        <Field
          ref={field}
          icon="search"
          height="large"
          value={typed}
          placeholder="Which song?"
          aria-label="Title or artist of a song"
          spellCheck={false}
          enterKeyHint="search"
          aria-activedescendant={marked === null ? undefined : `${id}-${marked}`}
          maxLength={80}
          onChange={(event) => type(event.currentTarget.value)}
        >
          {!isEmpty && (
            <IconButton
              icon="close"
              label="Clear"
              onClick={() => {
                type('');
                field.current!.focus();
              }}
            />
          )}
        </Field>
        <Button size="large" edge="end" onClick={close}>
          Cancel
        </Button>
      </div>
      <p className="song-count" role="status">
        {countLine(isEmpty, found.length, songs.length, station?.name)}
      </p>
      <div ref={list} className="song-results scrolls">
        {shown.map((song, i) => (
          <button
            key={`${song.title} ${song.artist}`}
            id={`${id}-${i}`}
            type="button"
            data-marked={i === marked || undefined}
            onClick={() => choose(song)}
          >
            <b>{song.title}</b>
            <span>{song.artist}</span>
            <small>{[...new Set(song.parts.map(({ name }) => name.replace(/ \d$/, '')))].join(', ')}</small>
          </button>
        ))}
        {!isEmpty && !jam && (
          <button type="button" className="ask-for-song" onClick={() => askForSong(typed)}>
            <Icon name="speech" />
            <span>
              {found.length === 0 ? 'Not in the list. Ask for it' : 'Another song? Ask for it'}
              <small>A language model makes a sound for “{typed.trim()}”</small>
            </span>
          </button>
        )}
      </div>
    </section>
  );
}

/** Space belongs to a button that was reached with the Tab key, and otherwise to the title. */
const isTyping = ({ key }: KeyboardEvent): boolean => (key.length === 1 && !(key === ' ' && isKeyboardUser())) || key === 'Backspace';

const isForField = ({ target, ctrlKey, metaKey, altKey }: KeyboardEvent): boolean =>
  !isField(target) && !ctrlKey && !metaKey && !altKey;

/** How many results stand beside each other. */
function columnsOf(list: HTMLElement): number {
  const results = [...list.querySelectorAll<HTMLElement>('button')];
  return results.filter(({ offsetTop }) => offsetTop === results[0]?.offsetTop).length;
}

/** The same words as in the desktop app. */
export function countLine(isEmpty: boolean, found: number, all: number, station?: string): string {
  if (isEmpty) return `Type a title or an artist. ${all} songs are in the list.${station ? ` These are on ${station}:` : ''}`;
  if (found === 0) return 'No song like that in the list';
  if (found === MOST_RESULTS) return `The first ${MOST_RESULTS} songs`;
  return found === 1 ? '1 song' : `${found} songs`;
}
