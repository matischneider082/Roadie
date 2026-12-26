import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { useStudio, useView } from '../../core/react';
import { Button } from '../controls';
import { askFocus } from '../frame/state';
import { createStore } from '../store';
import { moodAfter, pickHears, showMood } from './pickLook';
import { PickChooser, RoadiePick } from './Pick';

interface Turn {
  run: number;
  request: string;
  lines: string[];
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

export function Roadie() {
  const studio = useStudio();
  const track = useView((v) => v.project.tracks.find((t) => t.id === v.armed)?.name);
  const tempo = useView((v) => v.project.tempo);
  const canUndo = useView((v) => v.canUndo);
  const turns = history.use();
  const text = draft.use();
  const wanted = askFocus.use();
  const [choosing, setChoosing] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const talk = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!wanted) return;
    askFocus.set(false);
    field.current?.focus();
  }, [wanted]);
  useLayoutEffect(() => {
    const box = talk.current!;
    box.scrollTop = box.scrollHeight;
  }, [turns]);

  useEffect(() => {
    pickHears.set(text.trim() !== '');
    return () => pickHears.set(false);
  }, [text]);

  const send = (request: string) => {
    const run = (history.get().at(-1)?.run ?? 0) + 1;
    const before = studio.view.revision;
    const events = studio.roadie(run, request);
    showMood(moodAfter(events, studio.view.revision !== before));
    const lines = events.flatMap((event) => {
      if (event.type === 'TEXT_MESSAGE_CONTENT') return [event.delta];
      if (event.type === 'TOOL_CALL_RESULT') return [event.content];
      return [];
    });
    if (!lines.length) lines.push('I couldn’t complete that. Check the song before trying again.');
    history.set([...history.get().slice(-11), { run, request, lines }]);
  };

  return (
    <>
      <header className="roadie-head">
        <button type="button" className="roadie-look" aria-label="Change how Roadie looks" title="Change how Roadie looks"
          aria-expanded={choosing} onClick={() => setChoosing(!choosing)}>
          <RoadiePick size={84} />
        </button>
        <div>
          <p>Ask me, or tell me what to change.</p>
          <div className="roadie-context">{track ?? 'No track selected'} · {Math.round(tempo)} bpm · On this device</div>
        </div>
      </header>
      {choosing && <PickChooser />}
      <div className="ask-talk scrolls roadie-talk" ref={talk} role="log" aria-label="Roadie conversation">
        {!turns.length && (
          <div className="ask-welcome">
            {starters.map(([request, detail]) => (
              <button type="button" key={request} onClick={() => send(request)}>
                {request}<span className="hint">{detail}</span>
              </button>
            ))}
          </div>
        )}
        {turns.map(({ run, request, lines }) => (
          <div key={run} className="roadie-turn">
            <p className="ask-wish">{request}</p>
            <p className="ask-say">{lines.join('\n')}</p>
          </div>
        ))}
      </div>
      <div className="composer roadie-controls">
        <div className="starters" role="group" aria-label="Studio commands">
          <button type="button" onClick={() => send('Commands')}>Commands</button>
          <button type="button" onClick={() => send('Undo')} disabled={!canUndo}>Undo</button>
          <button type="button" onClick={() => send('Stop')}>Stop</button>
        </div>
        <form className="wish" onSubmit={(event) => {
          event.preventDefault();
          if (!text.trim()) return;
          send(text.trim());
          draft.set('');
          field.current?.blur();
        }}>
          <input ref={field} className="text-field" value={text} maxLength={300} aria-label="Ask Roadie"
            placeholder="Ask or give a command" enterKeyHint="send" autoComplete="off"
            onChange={(event) => draft.set(event.currentTarget.value)} />
          <Button type="submit" variant="answer" disabled={!text.trim()}>Send</Button>
        </form>
      </div>
    </>
  );
}
