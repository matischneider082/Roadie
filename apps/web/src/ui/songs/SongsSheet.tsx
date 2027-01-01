import { useEffect, useRef, useState, type RefObject } from 'react';
import { useCurrentSong, useExporting, useLivePlayer, useStudio, useView } from '../../core/react';
import type { Template } from '../../core/model';
import type { SavedSong } from '../../core/studio';
import type { TrackNow } from '../../core/tracks';
import { Button, IconButton, Row, Sheet, useDraft } from '../controls';
import { openHelp } from '../frame/state';
import { guidePage } from '../jam/links';
import { AboutSounds } from './AboutSounds';
import { Practice, PracticeControls } from './Practice';
import { SharedPreset } from './SharedPreset';
import { savedWhen } from './savedWhen';
import './songs.css';

const TEMPLATES: readonly { template: Template; name: string; detail: string }[] = [
  { template: 'justPlay', name: 'Just play', detail: 'One track with warm soul keys' },
  { template: 'slowSoul', name: 'Slow soul', detail: 'Keys, bass, pad and drums, eight bars' },
  { template: 'empty', name: 'Empty', detail: 'No tracks yet' },
];

/** Everything about the song as a whole: its name, new ones, saved ones and files. */
export function SongsSheet({ onClose, onPlaySong }: { onClose: () => void; onPlaySong: () => void }) {
  return (
    <Sheet title="Song" side="left" onClose={onClose}>
      <SharedPreset />
      <section>
        <Row icon="play" className="song-play-entry" onClick={onPlaySong} detail="Play along with a song from this device">Play a song</Row>
      </section>
      <SongName />
      <LiveControl />
      <Files onOpened={onClose} />
      <details className="song-score-import">
        <summary>Import a score or tab</summary>
        <Practice onOpened={onClose} />
      </details>
      <NewSong onDone={onClose} />
      <SavedSongs onOpened={onClose} />
      <section>
        <h3>Help</h3>
        <Row detail="The words on this page, in one line each" onClick={() => openHelp('words')}>
          What is what
        </Row>
        <Row detail="And how to switch letters and digits off" onClick={() => openHelp('keys')}>
          Keyboard shortcuts
        </Row>
        <a className="button at-start" href={guidePage('arrange-and-mix', 'save-and-share')} target="_blank" rel="noopener noreferrer">
          Guide: how to save and share a song
        </a>
      </section>
      <details className="song-score-import">
        <summary>Bar and track controls</summary>
        <PracticeControls />
      </details>
      <AboutSounds />
    </Sheet>
  );
}

function LiveControl() {
  const { live } = useStudio();
  const state = useLivePlayer();
  if (!live || !state) return null;
  const enabled = state.status === 'connecting' || state.status === 'live';
  return (
    <section>
      <h3>Live MCP access</h3>
      <p className="hint">
        Allow AI apps connected to this Roadie server to read and edit this song and control playback.
        Access ends when you switch songs or close this tab.
      </p>
      <p role="status">
        {state.status === 'connecting' && 'Connecting…'}
        {state.status === 'live' && <>Connected · Tab code <b>{state.project.slice(-6)}</b></>}
        {state.status === 'lost' && 'Disconnected. Enable again to reconnect to the Roadie server.'}
      </p>
      <Button onClick={() => enabled ? live.disconnect() : live.connect()}>
        {enabled ? 'Disconnect MCP' : 'Enable live MCP'}
      </Button>
    </section>
  );
}

function SongName() {
  const studio = useStudio();
  const name = useView((view) => view.project.name);
  const draft = useDraft(name, (text) => {
    const next = text.trim();
    if (!next || next === name) return;
    studio.dispatch({ type: 'renameProject', name: next });
    studio.dispatch({ type: 'endGesture' });
  });
  return <input {...draft} className="text-field song-name" aria-label="Song name" maxLength={80} spellCheck={false} />;
}

function Files({ onOpened }: { onOpened: () => void }) {
  const studio = useStudio();
  const picker = useRef<HTMLInputElement>(null);
  const tracksButton = useRef<HTMLButtonElement>(null);
  const exporting = useExporting();
  /** Of the last export since this opened. */
  const [outcome, setOutcome] = useState<{ made: string } | { failed: string } | null>(null);

  const run = async (make: () => Promise<string | null | void>) => {
    setOutcome(null);
    try {
      const made = await make();
      setOutcome(made ? { made } : null);
    } catch (error) {
      setOutcome({ failed: error instanceof Error ? error.message : String(error) });
    }
  };
  const open = async (file: File | undefined) => {
    if (!file) return;
    // If it did not open, the notice says why and this stays open for another try. So it is with all songs below.
    if (await studio.openFile(file)) onOpened();
  };
  return (
    <section>
      <p className="hint">Songs are kept in this browser as you go. Save a file to back one up or open it in the desktop app.</p>
      <div className="song-actions">
        <Button icon="save" onClick={() => studio.saveFile()}>
          Save as a file
        </Button>
        <Button icon="folder" onClick={() => picker.current?.click()}>
          Open a file
        </Button>
        <Button icon="note" onClick={() => studio.exportMidi()}>
          Export MIDI
        </Button>
        <Button icon="wave" disabled={exporting !== null} onClick={() => void run(() => studio.exportWav())}>
          {exporting?.what === 'mix' ? 'Making the WAV' : 'Export WAV'}
        </Button>
        <Button
          ref={tracksButton}
          icon="layers"
          disabled={exporting !== null}
          onClick={() => void run(() => studio.exportTracks())}
        >
          Export separate tracks
        </Button>
      </div>
      {exporting?.what === 'mix' && <div className="busy-bar" role="progressbar" aria-label="Making the WAV file" />}
      {exporting?.what === 'tracks' && <MakingTracks now={exporting.now} back={tracksButton} />}
      {outcome && 'made' in outcome && <p className="hint made">{outcome.made}</p>}
      {outcome && 'failed' in outcome && (
        <p className="problem" role="alert">
          {outcome.failed}
        </p>
      )}
      <input
        ref={picker}
        type="file"
        hidden
        accept=".json,application/json"
        onChange={(event) => {
          void open(event.currentTarget.files?.[0]);
          event.currentTarget.value = '';
        }}
      />
    </section>
  );
}

/** Which track it is making, and the way out. `back` is where the keyboard goes on afterwards. */
function MakingTracks({ now, back }: { now: TrackNow | null; back: RefObject<HTMLButtonElement | null> }) {
  const studio = useStudio();
  const cancel = useRef<HTMLButtonElement>(null);
  const words = now?.words ?? 'Getting ready';
  // The button that began this is disabled now, which would leave the keyboard nowhere. So would Cancel when it
  // is gone.
  useEffect(() => {
    const nowhere = () => (document.activeElement ?? document.body).matches('body, :disabled');
    if (nowhere()) cancel.current?.focus();
    return () => void setTimeout(() => nowhere() && back.current?.focus());
  }, [back]);
  return (
    <div className="making-tracks">
      <div className="making-now">
        <p>{words}</p>
        <Button ref={cancel} edge="end" onClick={() => studio.cancelExport()}>
          Cancel
        </Button>
      </div>
      <div
        className="busy-bar"
        role="progressbar"
        aria-label="Making separate tracks"
        aria-valuemin={0}
        aria-valuemax={now?.of}
        aria-valuenow={now ? now.number - 1 : undefined}
        aria-valuetext={words}
      />
      {now?.note && <p className="hint">{now.note}</p>}
    </div>
  );
}

function NewSong({ onDone }: { onDone: () => void }) {
  const studio = useStudio();
  const { name, hasWork } = useView((view) => ({
    name: view.project.name,
    hasWork: view.project.tracks.some((track) => track.regions.length > 0),
  }));
  const [asking, setAsking] = useState<Template | null>(null);
  const create = async (template: Template) => {
    if (await studio.replaceSong({ type: 'newProject', template })) onDone();
  };
  /** The open song stays, even after "Start new" as long as it is still being saved. */
  const keep = () => {
    setAsking(null);
    void studio.openSaved(studio.currentSong);
  };
  return (
    <section>
      <h3>Start a new song</h3>
      <div className="templates">
        {TEMPLATES.map(({ template, name: label, detail }) => (
          <Row
            key={template}
            aria-pressed={asking === template}
            detail={detail}
            onClick={() => (hasWork ? setAsking(template) : void create(template))}
          >
            {label}
          </Row>
        ))}
      </div>
      {asking && (
        <div className="confirm" role="alertdialog" aria-label="Start a new song">
          <p>
            Close <b>{name}</b>? It stays under Your songs, but its undo steps are lost.
          </p>
          <Button variant="second" onClick={keep}>
            Keep playing
          </Button>
          <Button variant="answer" onClick={() => void create(asking)}>
            Start new
          </Button>
        </div>
      )}
    </section>
  );
}

function SavedSongs({ onOpened }: { onOpened: () => void }) {
  const studio = useStudio();
  const current = useCurrentSong();
  const [songs, setSongs] = useState<SavedSong[] | null>(null);
  const [deleting, setDeleting] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const refresh = async () => {
    try {
      setSongs(await studio.listSaved());
      setFailed(false);
    } catch (error) {
      console.error(error);
      setFailed(true);
    }
  };
  // The open song can get a place of its own while this is on the screen.
  useEffect(() => void refresh(), [current]);

  const open = async (id: string) => {
    if (await studio.openSaved(id)) onOpened();
  };
  const remove = async (id: string) => {
    await studio.deleteSaved(id);
    setDeleting(null);
    await refresh();
  };
  return (
    <section>
      <h3>Your songs</h3>
      {failed && <p className="problem">The songs in this browser could not be read. Reload the page to try again.</p>}
      {songs?.length === 0 && <p className="hint">Nothing saved yet. A song appears here once you change something in it.</p>}
      <ul className="saved-songs">
        {songs?.map((song) =>
          deleting === song.id ? (
            <li key={song.id} className="confirm">
              <p>
                Delete <b>{song.name}</b>? This cannot be undone.
              </p>
              <Button variant="second" onClick={() => setDeleting(null)}>
                Keep
              </Button>
              <Button variant="answer" onClick={() => void remove(song.id)}>
                Delete
              </Button>
            </li>
          ) : (
            <li key={song.id}>
              <Row
                className="saved-song"
                current={song.id === current}
                aria-current={song.id === current || undefined}
                detail={song.id === current ? 'Open now' : savedWhen(song.savedAt, Date.now())}
                onClick={() => void open(song.id)}
              >
                {song.name}
              </Row>
              <IconButton icon="trash" label={`Delete ${song.name}`} onClick={() => setDeleting(song.id)} />
            </li>
          ),
        )}
      </ul>
    </section>
  );
}
