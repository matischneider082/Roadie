import { useRef, useState, type FormEvent } from 'react';
import type { Brief } from '../../core/compose';
import { useOpened, useStudio, useView } from '../../core/react';
import { Button, Chooser, Icon } from '../controls';
import { AdvancedForm } from './AdvancedForm';
import './create.css';
import { SimpleForm } from './SimpleForm';
import { SongList } from './SongList';
import { createMode, description, fields, lastMade, losesWork, trackToPlay } from './state';

const MODES = [
  { value: 'simple', label: 'Simple' },
  { value: 'advanced', label: 'Advanced' },
] as const;

/**
 * Write a song from a few words, or from fields for everything the words can mean. What comes out are real tracks,
 * so the rest of the app can do with them what it always does. The forms are at the left, the songs at the right.
 */
export function CreateView() {
  const studio = useStudio();
  const mode = createMode.use();
  const recording = useView((view) => view.recording !== null);
  /** A song that waits for an answer, because the open one has undo steps to lose. */
  const [waiting, setWaiting] = useState<Brief | null>(null);
  /** Read aloud, and shown under the button. It is about the song that was open then. */
  const [news, setNews] = useState({ text: '', opened: '' });
  const opened = useOpened();
  const tell = (text: string) => setNews({ text, opened: studio.opened });

  /** Goes up with each try, and when the player wants none any more. */
  const tries = useRef(0);
  const make = async (brief: Brief) => {
    const mine = ++tries.current;
    tell('');
    if (!(await studio.create(brief))) {
      // The notice says why, and a question that was asked stays for another try.
      if (mine === tries.current) tell('That did not work. Your song is as it was.');
      return;
    }
    setWaiting(null);
    lastMade.set({ song: studio.currentSong, brief });
    const { name, tracks, tempo } = studio.view.project;
    tell(`${name} is ready: ${tracks.length} ${tracks.length === 1 ? 'track' : 'tracks'} at ${tempo} bpm.`);
    const track = trackToPlay(studio.view.project);
    if (track !== undefined) studio.dispatch({ type: 'armTrack', track });
    // The tap on Create allows sound, so the song starts by itself.
    studio.dispatch({ type: 'playStop' });
  };
  /** The open song stays, even after "Create anyway" as long as it is still being saved. */
  const keep = () => {
    tries.current++;
    setWaiting(null);
    void studio.openSaved(studio.currentSong);
  };
  const ask = (brief: Brief) => {
    if (!losesWork(studio.view)) return void make(brief);
    tell('');
    setWaiting(brief);
  };
  const wanted = (): Brief => {
    const written = mode === 'advanced' ? fields.get() : null;
    return written ?? studio.understand(description.get())!.brief;
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    ask(wanted());
  };

  return (
    <div className="create">
      <section className="create-main scrolls" aria-labelledby="create-title">
        <form onSubmit={submit}>
          <header className="create-head">
            <h1 id="create-title">Create</h1>
            <Chooser label="Form" options={MODES} value={mode} onChange={createMode.set} />
          </header>
          {mode === 'simple' ? <SimpleForm onSubmit={() => ask(wanted())} /> : <AdvancedForm />}
          <div className="create-finish">
            {waiting ? (
              <div
                className="create-ask"
                role="alertdialog"
                aria-labelledby="create-ask"
                onKeyDown={(event) => {
                  if (event.key !== 'Escape') return;
                  event.stopPropagation();
                  keep();
                }}
              >
                <p id="create-ask">
                  Close <b>{studio.view.project.name}</b>? It stays under Your songs, but its undo steps are lost.
                </p>
                <Button variant="second" autoFocus onClick={keep}>
                  Keep it open
                </Button>
                <Button variant="answer" onClick={() => void make(waiting)}>
                  Create anyway
                </Button>
              </div>
            ) : (
              <button type="submit" className="create-go" disabled={recording}>
                <Icon name="sparkle" />
                Create
              </button>
            )}
          </div>
          <p className="create-news" role="status">
            {recording ? 'Stop recording first. Creating opens a new song.' : news.opened === opened && news.text}
          </p>
          <p className="create-note">
            Roadie writes the notes on this device, from patterns of its own. Nothing is sent anywhere. It cannot sing
            or write lyrics.
          </p>
        </form>
      </section>
      <SongList onAnother={ask} />
    </div>
  );
}
