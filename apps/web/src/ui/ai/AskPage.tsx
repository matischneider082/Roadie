import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import type { DesignerState, Turn } from '../../core/ai';
import { useAi, useStudio, useView } from '../../core/react';
import { Button } from '../controls';
import { askFocus } from '../frame/state';
import { GearCard } from './GearCard';
import { Idea } from './Idea';
import { askedBefore, askPage, ideaCount, wishDraft } from './state';
import { EXAMPLES, helpFor, phaseLine, STARTERS, waitedFor } from './words';

/** The conversation, the way back, and the field for the next wish. */
export function AskPage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const { before } = useAi();
  const { phase, problem, turns } = designer;
  const busy = phase !== 'idle';
  const hasTrack = useView((view) => view.armed !== null);
  const talk = useRef<HTMLDivElement>(null);
  const newest = useRef<HTMLDivElement>(null);
  useEffect(() => askedBefore.set('yes'), []);

  const ask = (wish: string, ideas = Number(ideaCount.get())) => {
    if (wish.trim()) void studio.ai.ask(wish, ideas);
  };

  // What is new starts at the top, with earlier turns above it.
  const stage = busy ? 'busy' : problem ? 'problem' : 'answer';
  useLayoutEffect(() => {
    if (newest.current) talk.current!.scrollTop = newest.current.offsetTop - 8;
  }, [turns.length, stage]);

  const current = turns.length - 1;
  const isEmpty = turns.length === 0 && !busy && !problem;
  return (
    <>
      <div ref={talk} className="ask-talk scrolls">
        {isEmpty && <Welcome canAsk={hasTrack} onAsk={ask} />}
        {turns.map((turn, i) =>
          i < current || busy || problem ? (
            <EarlierTurn key={i} turn={turn} index={i} />
          ) : (
            <div key={i} ref={newest} className="ask-answer">
              <Answer turn={turn} index={i} designer={designer} />
            </div>
          ),
        )}
        {busy && (
          <div ref={newest}>
            <Waiting designer={designer} />
          </div>
        )}
        {problem && !busy && (
          <div ref={newest}>
            <Trouble designer={designer} onAsk={ask} />
          </div>
        )}
      </div>
      {!isEmpty && !busy && (
        <div className="ask-ways">
          {before && (
            <Button icon="undo" edge="start" className="ask-back" onClick={() => studio.ai.back()}>
              Back to {before}
            </Button>
          )}
          {turns.length > 0 && (
            <Button className="ask-over" onClick={() => studio.ai.startOver()}>
              Start over
            </Button>
          )}
        </div>
      )}
      <Composer canAsk={!busy && hasTrack} onAsk={ask}>
        {!hasTrack && <p className="hint">Add a track first, so there is something to put the sound on.</p>}
      </Composer>
    </>
  );
}

function Welcome({ canAsk, onAsk }: { canAsk: boolean; onAsk: (wish: string) => void }) {
  return (
    <div className="ask-welcome">
      <p>
        Describe a sound in your own words. It goes straight onto the track you are playing, and the one you have now
        stays one tap away.
      </p>
      <h3>For example</h3>
      {EXAMPLES.map((wish) => (
        <button key={wish} type="button" disabled={!canAsk} onClick={() => onAsk(wish)}>
          {wish}
        </button>
      ))}
    </div>
  );
}

/** What was asked and what came of it, small. The sounds can still be tried. */
function EarlierTurn({ turn, index }: { turn: Turn; index: number }) {
  const studio = useStudio();
  const { trying } = useAi();
  return (
    <div className="ask-earlier">
      <p className="ask-wish">{turn.wish}</p>
      {turn.reply.sounds.map((sound, i) => (
        <button
          key={sound.id}
          type="button"
          aria-pressed={trying?.turn === index && trying.idea === i}
          onClick={() => studio.ai.preview(index, i)}
        >
          {sound.name}
        </button>
      ))}
    </div>
  );
}

function Answer({ turn, index, designer }: { turn: Turn; index: number; designer: DesignerState }) {
  const { trying } = useAi();
  const several = turn.reply.sounds.length > 1;
  const shown =
    trying && trying.turn === index
      ? (turn.reply.sounds[trying.idea] ?? turn.reply.sounds[0])
      : turn.reply.sounds[0];
  return (
    <>
      <p className="ask-wish">{turn.wish}</p>
      <p className="ask-say" role="status">
        {turn.reply.say}
      </p>
      <div className="ideas">
        {turn.reply.sounds.map((sound, i) => (
          <Idea key={sound.id} sound={sound} turn={index} idea={i} current={trying?.turn === index && trying.idea === i} />
        ))}
      </div>
      {shown && <GearCard sound={shown} cards={designer.cards} deltas={designer.lastDeltas} />}
      {!trying && <p className="hint">{several ? 'Tap one to put it on your track.' : 'Tap it to put it on your track.'}</p>}
    </>
  );
}

function Waiting({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const [now, setNow] = useState(() => performance.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(performance.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const waited = now - (designer.since ?? now);
  return (
    <div className="ask-waiting">
      <p className="ask-wish">{designer.wish}</p>
      <p className="ask-phase">
        <span role="status">
          {designer.aguiStep ? `AG-UI: ${designer.aguiStep.replace(/_/g, ' ')}` : phaseLine(designer.phase, designer.provider)}
        </span>
        <span className="ask-waited">{waitedFor(waited)}</span>
      </p>
      <div className="ask-progress" role="progressbar" aria-label="Waiting for the answer" />
      <p className="hint">{waited > 20_000 ? 'This can take a minute or two. ' : ''}Your sound stays as it is until then.</p>
      <Button variant="second" onClick={() => studio.ai.cancel()}>
        Cancel
      </Button>
    </div>
  );
}

function Trouble({ designer, onAsk }: { designer: DesignerState; onAsk: (wish: string, ideas?: number) => void }) {
  const [details, setDetails] = useState(false);
  const problem = designer.problem!;
  const { wish } = designer;
  const help = helpFor(problem, Number(ideaCount.get()));
  const more = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    if (details) more.current!.scrollIntoView({ block: 'nearest' });
  }, [details]);
  /** So that it waits in the field when the player comes back. */
  const keepWish = () => {
    if (!wishDraft.get()) wishDraft.set(wish);
  };
  const act = () => {
    switch (help.does) {
      case 'again':
        return onAsk(wish);
      case 'one':
        ideaCount.set('1');
        return onAsk(wish, 1);
      case 'reword':
        wishDraft.set(wish);
        return askFocus.set(true);
      case 'service':
      case 'models':
        keepWish();
        return askPage.set(help.does);
      case 'link':
        keepWish();
        window.open(problem.link, '_blank', 'noopener,noreferrer');
    }
  };
  return (
    <div className="ask-problem">
      <p className="ask-wish">{wish}</p>
      <p className="ask-trouble" role="alert">
        {problem.say}
      </p>
      <div className="ask-row">
        <Button variant="answer" onClick={act}>
          {help.label}
        </Button>
        {problem.detail && (
          <Button aria-expanded={details} onClick={() => setDetails(!details)}>
            Details
          </Button>
        )}
      </div>
      {details && (
        <p ref={more} className="ask-detail">
          {problem.detail}
        </p>
      )}
    </div>
  );
}

/** Enter sends. A plain field, so that Windows can write down what is said. */
function Composer({ canAsk, onAsk, children }: { canAsk: boolean; onAsk: (wish: string) => void; children?: ReactNode }) {
  const wish = wishDraft.use();
  const wanted = askFocus.use();
  const field = useRef<HTMLTextAreaElement>(null);
  const canSend = canAsk && wish.trim() !== '';
  useEffect(() => {
    if (!wanted) return;
    askFocus.set(false);
    field.current!.focus();
    field.current!.select();
  }, [wanted]);

  const send = () => {
    if (!canSend) return;
    onAsk(wish);
    wishDraft.set('');
    // The touch keyboard goes away, and Space plays again.
    field.current!.blur();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    send();
  };
  return (
    <div className="composer">
      {children}
      <div className="starters" role="group" aria-label="Quick wishes">
        {STARTERS.map((starter) => (
          <button key={starter} type="button" disabled={!canAsk} onClick={() => onAsk(starter)}>
            {starter}
          </button>
        ))}
      </div>
      <div className="wish">
        <textarea
          ref={field}
          className="text-field"
          value={wish}
          maxLength={600}
          aria-label="Your wish"
          placeholder="Say what you want to hear"
          enterKeyHint="send"
          onChange={(event) => wishDraft.set(event.currentTarget.value)}
          onKeyDown={onKeyDown}
        />
        <Button variant="answer" disabled={!canSend} onClick={send}>
          Ask
        </Button>
      </div>
    </div>
  );
}
