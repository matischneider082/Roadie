import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useStudio, useView } from '../../core/react';
import { openHelp } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { createStore } from '../store';
import { arrowsScroll } from './focus';
import { Meanwhile } from './Meanwhile';
import { PickChooser, RoadiePick } from './Pick';
import { moodAfter, pickHears, showMood } from './pickLook';
import { Reply } from './Reply';
import { WishField } from './WishField';

interface Turn {
  run: number;
  request: string;
  answer: string;
}

// Private to this tab. Never feed local questions or tool results to the sound designer.
const history = createStore<Turn[]>([]);
const draft = createStore('');
const starters = [
  ['How do I loop?', 'Find the steps in the guide'],
  ['Play backing', 'Cue your drums or add eight bars'],
  ['Fix my timing', 'Finds the rhythm you played in, and keeps your playing'],
  ['Warm tape echo with a little spring reverb', 'Describe an effect and it is built on the pedalboard'],
  ['Check my mix', 'Find muted tracks and solos'],
] as const;

/** What it looks like, the talk with it, and the field. All of it stays on this device. */
export function Roadie() {
  const studio = useStudio();
  const canUndo = useView((view) => view.canUndo);
  const isPlaying = useStatus((status) => status.state) !== 'stopped';
  const turns = history.use();
  const isTyping = draft.use().trim() !== '';
  const [choosing, setChoosing] = useState(false);
  const look = useRef<HTMLButtonElement>(null);
  const talk = useRef<HTMLDivElement>(null);
  const newest = useRef<HTMLDivElement>(null);
  /** A button in the talk was pressed, which is about to be far above the answer. */
  const isFromTalk = useRef(false);

  // An answer is read from its beginning, with what was said before above it.
  useLayoutEffect(() => {
    if (!talk.current || !newest.current) return;
    talk.current.scrollTop = newest.current.offsetTop - 8;
    if (isFromTalk.current) newest.current.focus({ preventScroll: true });
    isFromTalk.current = false;
  }, [turns, choosing]);

  useEffect(() => {
    pickHears.set(isTyping);
    return () => pickHears.set(false);
  }, [isTyping]);

  const send = (request: string) => {
    const run = (history.get().at(-1)?.run ?? 0) + 1;
    const before = studio.view.revision;
    const events = studio.roadie(run, request);
    showMood(moodAfter(events, studio.view.revision !== before));
    const answer = events
      .flatMap((event) => {
        if (event.type === 'TEXT_MESSAGE_CONTENT') return [event.delta];
        if (event.type === 'TOOL_CALL_RESULT') return [event.content];
        return [];
      })
      .join('\n');
    isFromTalk.current = Boolean(talk.current?.contains(document.activeElement));
    setChoosing(false);
    history.set([
      ...history.get().slice(-11),
      { run, request, answer: answer || 'I couldn’t complete that. Check the song before trying again.' },
    ]);
  };

  const closeLooks = () => {
    setChoosing(false);
    look.current!.focus();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.defaultPrevented || !choosing) return;
    event.preventDefault();
    closeLooks();
  };

  return (
    <div className="roadie-body" onKeyDown={onKeyDown}>
      <header className="roadie-head">
        <button
          ref={look}
          type="button"
          className="roadie-look"
          aria-label="Change how Roadie looks"
          title="Change how Roadie looks"
          aria-expanded={choosing}
          onClick={() => setChoosing(!choosing)}
        >
          <RoadiePick size={72} />
          Change
        </button>
        <div>
          <p>Ask me, or tell me what to change.</p>
          <Context />
        </div>
      </header>
      <Meanwhile />
      {choosing ? (
        <div className="roadie-looks scrolls">
          <PickChooser onDone={closeLooks} />
        </div>
      ) : (
        <div
          ref={talk}
          className="ask-talk scrolls roadie-talk"
          role="log"
          aria-label="Roadie conversation"
          tabIndex={0}
          onKeyDown={arrowsScroll}
        >
          <div className="ask-welcome">
            <button type="button" onClick={() => openHelp('words')}>
              What is what on this page
              <span className="hint">Each word in one line</span>
            </button>
            {starters.map(([request, detail]) => (
              <button type="button" key={request} onClick={() => send(request)}>
                {request}
                <span className="hint">{detail}</span>
              </button>
            ))}
          </div>
          {turns.map(({ run, request, answer }, i) => {
            const isNewest = i === turns.length - 1;
            return (
              <div key={run} ref={isNewest ? newest : undefined} className="roadie-turn" tabIndex={-1} data-newest={isNewest || undefined}>
                <p className="ask-wish">{request}</p>
                <Reply answer={answer} onSend={send} />
              </div>
            );
          })}
        </div>
      )}
      <div className="composer roadie-controls">
        <div className="starters" role="group" aria-label="Studio commands">
          <button type="button" onClick={() => send('Commands')}>
            Commands
          </button>
          <button type="button" onClick={() => send('The guide')}>
            Guide
          </button>
          <button type="button" onClick={() => send('Undo')} disabled={!canUndo}>
            Undo
          </button>
          {isPlaying && (
            <button type="button" onClick={() => send('Stop')}>
              Stop the song
            </button>
          )}
        </div>
        <WishField draft={draft} most={300} label="Ask Roadie" placeholder="Ask or give a command" verb="Send" onSend={send} rest={talk} />
      </div>
    </div>
  );
}

/** Which track will change, while asking from any view. */
function Context() {
  const track = useView((view) => view.project.tracks.find(({ id }) => id === view.armed)?.name);
  const tempo = useView((view) => view.project.tempo);
  return (
    <div className="roadie-context">
      {track ?? 'No track selected'} · {Math.round(tempo)} bpm · On this device
    </div>
  );
}
