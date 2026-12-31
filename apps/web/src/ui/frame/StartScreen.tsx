import { useState, useSyncExternalStore, type CSSProperties } from 'react';
import { fetchProject } from '../../core/projectLink';
import { useAudio, useJam, useLink, useStudio, useView } from '../../core/react';
import { AT_REST, Button, GAUGES } from '../controls';

const STRINGS = [1, 2, 3, 4, 5, 6];

/** On the neck string 1 lies on top. */
const lying = (string: number) =>
  ({ '--at': string - 1, stroke: AT_REST[string], strokeWidth: GAUGES[string] }) as CSSProperties;

/** The six strings at rest, where the neck will be. */
export const RestingStrings = () => (
  <svg className="start-strings" aria-hidden="true">
    {STRINGS.map((string) => (
      <line key={string} x2="100%" style={lying(string)} />
    ))}
  </svg>
);

/**
 * Browsers allow sound only after a tap, so the first thing on the screen is one big button. Words and strings are
 * where the sound's name and the neck will be, so that starting only brings in the rest.
 */
export function StartScreen({ onDone, projectLink = null }: { onDone: () => void; projectLink?: string | null }) {
  const studio = useStudio();
  const audio = useAudio();
  const link = useLink();
  const jam = useJam();
  const song = useView((view) => view.project.name);
  const [plucked, setPlucked] = useState(false);
  /** The page did not survive the last song. Asked once: whatever is chosen is a tap too. */
  const held = useSyncExternalStore(studio.subscribe, () => studio.heldBack);

  const openAnyway = async (id: string) => {
    await studio.openSaved(id);
    // It is gone, or the core would not open it. The notice says so.
    if (studio.heldBack) studio.dropHeldBack();
    await start();
  };
  const start = async () => {
    setPlucked(true);
    await studio.start();
    setPlucked(false);
    if (studio.audio.state !== 'failed') onDone();
  };

  const [copy, setCopy] = useState<'ask' | 'opening' | 'failed' | null>(projectLink === null ? null : 'ask');
  const importCopy = async () => {
    if (!projectLink || copy !== 'ask') return setCopy('failed');
    setCopy('opening');
    try {
      const file = await fetchProject(projectLink);
      // Not `openFile`: the link works once, so the player does not have this one as a file.
      if (!(await studio.replaceSong({ type: 'loadProject', json: await file.text() }))) return setCopy('failed');
      if (studio.heldBack) studio.dropHeldBack();
      setCopy(null);
    } catch {
      setCopy('failed');
    }
  };

  const failed = audio.state === 'failed';
  return (
    <div className="start-screen" data-plucked={plucked || undefined}>
      <RestingStrings />
      {copy ? (
        <div className="start-text" role="dialog" aria-labelledby="copy-title">
          <h1 id="copy-title">{copy === 'failed' ? 'This link could not open' : 'Open an arrangement?'}</h1>
          <p role="status">
            {copy === 'failed'
              ? 'Check your connection and ask for a new link. Each link works once and expires after 15 minutes or a change to the project.'
              : 'Roadie will save a new song in this browser. Your edits here stay separate from the server project.'}
          </p>
          <div className="start-actions">
            {copy !== 'failed' && (
              <Button size="large" variant="answer" disabled={copy === 'opening'} onClick={() => void importCopy()}>
                {copy === 'opening' ? 'Opening…' : 'Open a copy'}
              </Button>
            )}
            <Button size="large" variant="second" disabled={copy === 'opening'} onClick={() => setCopy(null)}>
              {copy === 'failed' ? 'Continue to Roadie' : 'Cancel'}
            </Button>
          </div>
        </div>
      ) : held && !plucked ? (
        <div className="start-text" role="alertdialog" aria-labelledby="held-title" aria-describedby="held-text">
          <h1 id="held-title">Your last song stayed closed</h1>
          <p id="held-text">
            The app stopped working while it opened <b>{held.name}</b>. The song is safe and in your list.
          </p>
          <div className="start-actions">
            <Button
              size="large"
              variant="answer"
              onClick={() => {
                studio.dropHeldBack();
                void start();
              }}
            >
              Start empty
            </Button>
            <Button size="large" variant="second" onClick={() => void openAnyway(held.id)}>
              Open it anyway
            </Button>
          </div>
        </div>
      ) : failed ? (
        <div className="start-text" role="alert">
          <h1>There is no sound</h1>
          <p>{audio.message}</p>
          <div className="start-actions">
            <Button size="large" variant="answer" onClick={() => void start()}>
              Try again
            </Button>
            <Button size="large" variant="second" onClick={onDone}>
              Carry on without sound
            </Button>
          </div>
        </div>
      ) : (
        <button type="button" className="start-button" onClick={() => void start()}>
          <span className="start-text">
            <strong>{plucked ? 'Starting' : jam ? 'Tap to play on' : 'Tap to start'}</strong>
            <span>{jam ? `You are back in ${jam.host ?? 'the host'}'s song` : song === 'Untitled' ? 'Roadie' : song}</span>
          </span>
          {link.state === 'askPermission' && (
            <span className="start-hint">If the browser asks about MIDI devices, choose Allow. That is your guitar.</span>
          )}
          {(link.state === 'denied' || link.state === 'unsupported') && <span className="start-hint">{link.message}</span>}
        </button>
      )}
    </div>
  );
}
