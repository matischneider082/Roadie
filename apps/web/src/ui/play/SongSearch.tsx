import { useEffect, useEffectEvent, useId, useMemo, useRef, useState } from 'react';
import { useJam, useStudio, useView } from '../../core/react';
import { RoadiePick } from '../ai/Pick';
import { Button, Chooser, Field, IconButton, isKeyboardUser, Lamp, type ButtonProps } from '../controls';
import { isCovered, isField } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { chooseSound } from './chooseSound';
import { indexSongs, MOST_RESULTS, nextRow, searchSongs } from './findSongs';
import { indexSounds, isSpelled, searchSounds } from './findSounds';
import { lastStation } from './PlayAlong';
import { reveal } from './reveal';
import { askForSong, isDrummer, isSearching, openSearch, playableSongs, playPart, previewSong, sought, stopPreview, type Song, type Sought } from './songs';

/** What was typed last, so that looking again starts from there. */
let last: { what: Sought; typed: string } = { what: 'songs', typed: '' };

interface Result {
  key: string;
  name: string;
  detail: string;
  end: string;
  isCurrent?: boolean;
  choose: () => void;
}

/** Leads to the search. */
export function WhichSong(props: Pick<ButtonProps, 'edge' | 'disabled'>) {
  return (
    <Button {...props} className="which-song" icon="search" title="Find a song or a sound" onClick={() => openSearch('songs')}>
      Which song?
    </Button>
  );
}

/** What had the focus is gone. It goes on to the pinned song, or else to that way to the search which is in sight. */
export function focusSong(): void {
  if (document.activeElement !== document.body) return;
  [...document.querySelectorAll<HTMLElement>('.pinned-song, .which-song')].find((one) => one.getClientRects().length > 0)?.focus();
}

/**
 * "Which song?", which also finds sounds, with everything above the neck to itself, because the screen's keyboard covers
 * the rest. The cursor stays in the field: Enter takes the marked result, and the arrows move the mark.
 */
export function SongSearch() {
  const studio = useStudio();
  const jam = useJam();
  const { catalog } = studio;
  const mySounds = useView((view) => view.mySounds);
  const track = useView((view) => view.project.tracks.find(({ id }) => id === view.armed));
  const songs = useMemo(() => playableSongs(catalog), [catalog]);
  const songIndex = useMemo(() => indexSongs(songs), [songs]);
  const soundIndex = useMemo(() => indexSounds({ catalog, mySounds }, catalog.instruments), [catalog, mySounds]);
  const id = useId();
  const [first] = useState(sought.get);
  const [typed, setTyped] = useState(last.what === first ? last.typed : '');
  /** The kind of result that was tapped. */
  const [asked, setAsked] = useState<Sought | null>(null);
  const [moved, setMoved] = useState<number | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const foundSongs = useMemo(() => searchSongs(songIndex, typed, Infinity), [songIndex, typed]);
  const { found: foundSounds, isSure } = useMemo(() => searchSounds(soundIndex, typed), [soundIndex, typed]);
  const isEmpty = typed.trim() === '';
  // Before anything is typed: something to look at, and for those who do not know what to type.
  const onAir = catalog.stations.filter(({ id }) => songs.some((song) => song.station === id));
  const station = onAir.find(({ id }) => id === lastStation.get()) ?? onAir[0];
  const count = { songs: isEmpty ? songs.length : foundSongs.length, sounds: foundSounds.length };
  const [best] = foundSongs;
  const isSureOf = { songs: best !== undefined && isSpelled(typed, `${best.title} ${best.artist}`), sounds: isSure };
  const order: Sought[] = first === 'songs' ? ['songs', 'sounds'] : ['sounds', 'songs'];
  const what = asked && (isEmpty || count[asked]) ? asked : isEmpty ? first : order.find((one) => isSureOf[one]) ?? order.find((one) => count[one]) ?? first;
  const isStopped = useStatus((status) => status.state === 'stopped');
  const hasExample = !jam && isStopped && track !== undefined && !isDrummer(track.patch);

  const close = () => isSearching.set(false);
  const chooseSong = (song: Song) => {
    close();
    // A song that no station plays leaves the open one open.
    if (song.station !== null) lastStation.set(song.station);
    playPart(studio, song, 0);
    void previewSong(studio, song);
  };
  const results: Result[] = what === 'songs'
    ? (isEmpty ? songs.filter((song) => station !== undefined && song.station === station.id) : foundSongs.slice(0, MOST_RESULTS)).map((song) => ({
        key: `${song.title} ${song.artist}`,
        name: song.title,
        detail: song.artist,
        end: [...new Set(song.parts.map(({ name }) => name.replace(/ \d$/, '')))].join(', '),
        choose: () => chooseSong(song),
      }))
    : foundSounds.map(({ sound, what: made, shelf }) => ({
        key: sound.id,
        name: sound.name,
        detail: made,
        end: made === shelf ? '' : shelf,
        isCurrent: sound.id === track?.patch.id,
        choose: () => {
          close();
          if (track) chooseSound(studio, track, sound.id);
        },
      }));
  // The best one, until the arrows say otherwise.
  const marked = moved ?? (isEmpty || results.length === 0 ? null : 0);

  useEffect(() => {
    if (studio.status.previewingGroove || studio.demoIsPlaying) stopPreview(studio);
    field.current!.focus();
    field.current!.select();
    return () => {
      sought.set('songs');
      focusSong();
    };
  }, []);
  useEffect(() => {
    last = { what: first, typed };
    list.current!.scrollTop = 0;
  }, [typed, what]);
  useEffect(() => {
    // What the arrows have marked comes into sight, and before that the sound that is on, but not in place of the field.
    if (moved === null) reveal(list.current!, list.current!.querySelector('[data-current]'));
    else list.current!.querySelector('[data-marked]')?.scrollIntoView({ block: 'nearest' });
  }, [moved, what]);

  const type = (text: string) => {
    setTyped(text);
    setMoved(null);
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
      setMoved(marked === null ? (down && results.length > 0 ? 0 : null) : nextRow(marked, columnsOf(list.current!), results.length, down));
      return true;
    }
    if (key === 'Enter') {
      const result = marked === null ? undefined : results[marked];
      if (result) result.choose();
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
          placeholder="Song, artist or sound"
          aria-label="Title or artist of a song, or name of a sound"
          role="combobox"
          aria-expanded={results.length > 0}
          aria-controls={`${id}-results`}
          aria-autocomplete="list"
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
      <div className="song-found">
        <Chooser<Sought>
          label="What to look for"
          options={(['songs', 'sounds'] as const).map((value) => ({ value, label: countOf(value, count[value]), disabled: count[value] === 0 }))}
          value={what}
          onChange={(next) => {
            setAsked(next);
            setMoved(null);
          }}
        />
        <p className="song-count">{what === 'songs' && aboutSongs(count.songs, hasExample, isEmpty ? station?.name : undefined)}</p>
      </div>
      <p className="place-news" role="status">
        {countOf('songs', count.songs)}, {countOf('sounds', count.sounds)}
      </p>
      <div ref={list} className="song-results scrolls">
        <div role="listbox" id={`${id}-results`} aria-label={what === 'songs' ? 'Songs' : 'Sounds'}>
          {results.map(({ key, name, detail, end, isCurrent, choose }, i) => (
            <button
              key={key}
              id={`${id}-${i}`}
              type="button"
              role="option"
              tabIndex={-1}
              aria-selected={i === marked}
              data-marked={i === marked || undefined}
              data-current={isCurrent || undefined}
              onClick={choose}
            >
              {isCurrent && <Lamp on />}
              <b>{name}</b>
              <span>{detail}</span>
              <small>{end}</small>
            </button>
          ))}
        </div>
        {what === 'songs' && !isEmpty && count.songs > MOST_RESULTS && (
          <p>{`${MOST_RESULTS} of ${count.songs} songs. Type more to narrow it down.`}</p>
        )}
        {!isEmpty && !jam && (
          <button type="button" className="ask-for-song" onClick={() => askForSong(typed)}>
            <RoadiePick size={34} />
            <span>
              {results.length === 0 ? 'Not in the list. Ask for it' : what === 'songs' ? 'Another song? Ask for it' : 'Another sound? Ask for it'}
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
  const results = [...list.querySelectorAll<HTMLElement>('[role=option]')];
  return results.filter(({ offsetTop }) => offsetTop === results[0]?.offsetTop).length;
}

export function countOf(what: Sought, count: number): string {
  return `${count || 'No'} ${count === 1 ? what.slice(0, -1) : what}`;
}

/** What a song leads to, before it is tapped. */
export function aboutSongs(count: number, hasExample: boolean, station?: string): string {
  if (count === 0) return 'Nothing like that in the list.';
  return `${station ? `These are on ${station}. ` : ''}Unofficial tones.${hasExample ? ' A tap plays a short example.' : ''}`;
}
