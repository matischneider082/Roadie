import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import type { DesignerState, Turn } from '../../core/ai';
import { useStudio, useView } from '../../core/react';
import { Button, Icon, Row } from '../controls';
import { askFocus } from '../frame/state';
import { arrowsScroll, startTyping } from './focus';
import { Idea } from './Idea';
import { askedBefore, askPage, ideaCount, keepWish, shortcut, wishDraft, type AskPage as PageName } from './state';
import { useAiState } from './useAiState';
import { WishField } from './WishField';
import { EXAMPLES, helpFor, phaseLine, STARTERS, waitedFor, whoAnswers, type Help } from './words';

type Ask = (wish: string, ideas?: number) => void;

/** From a button in the conversation, so that the arrow there leads straight back to it. */
const goTo = (page: PageName) => {
  shortcut.set(page);
  askPage.set(page);
};

/** The conversation, the way back, and the field for the next wish. */
export function AskPage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const { cleared } = useAiState();
  const { phase, problem, ready, turns } = designer;
  const busy = phase !== 'idle';
  const hasTrack = useView((view) => view.armed !== null);
  const talk = useRef<HTMLDivElement>(null);
  const newest = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (ready) askedBefore.set('yes');
  }, [ready]);

  const ask: Ask = (wish, ideas = Number(ideaCount.get())) => {
    if (wish.trim()) void studio.ai.ask(wish, ideas);
  };

  // What is new starts at the top, with earlier turns above it.
  const stage = busy ? 'busy' : problem ? 'problem' : 'answer';
  useLayoutEffect(() => {
    if (newest.current) talk.current!.scrollTop = newest.current.offsetTop - 8;
  }, [turns.length, stage]);

  const current = turns.length - 1;
  const isEmpty = turns.length === 0 && !busy && !problem;
  const canAsk = ready && !busy && hasTrack;
  /** It gets the keys when what had them is gone. */
  const block = { ref: newest, className: 'ask-answer', tabIndex: -1, 'data-newest': true };
  return (
    <>
      <div ref={talk} className="ask-talk scrolls" role="group" aria-label="Your conversation" tabIndex={0} onKeyDown={arrowsScroll}>
        {isEmpty && (
          <Welcome designer={designer} canAsk={canAsk} onAsk={ask}>
            {cleared && (
              <div className="ask-cleared">
                <p role="status">Conversation cleared.</p>
                <Button icon="undo" onClick={() => studio.ai.bringBack()}>
                  Bring it back
                </Button>
              </div>
            )}
          </Welcome>
        )}
        {turns.map((turn, i) =>
          i < current || busy || problem ? (
            <EarlierTurn key={i} turn={turn} index={i} />
          ) : (
            <div key={i} {...block}>
              <Answer turn={turn} index={i} />
              {ready && (
                <>
                  <h3>Go on from here</h3>
                  <QuickWishes canAsk={canAsk} onAsk={ask} />
                  <Who designer={designer} />
                  <Button edge="start" onClick={() => studio.ai.startOver()}>
                    Start over
                  </Button>
                </>
              )}
            </div>
          ),
        )}
        {busy && (
          <div key="busy" {...block}>
            <Waiting designer={designer} />
          </div>
        )}
        {problem && !busy && (
          <div key="problem" {...block}>
            <Trouble designer={designer} onAsk={ask} />
          </div>
        )}
      </div>
      <div className="composer">
        {!busy && <WaysBack />}
        {!hasTrack && <p className="hint">Add a track first, so there is something to put the sound on.</p>}
        {ready ? (
          <WishField
            draft={wishDraft}
            most={600}
            label="Your wish"
            placeholder="Say what you want to hear"
            verb="Ask"
            isTall
            isWaiting={!canAsk}
            onSend={ask}
            rest={talk}
          />
        ) : (
          <div className="ask-nobody">
            <p className="hint">To wish for more, choose who should answer first.</p>
            <Button variant="answer" onClick={() => askPage.set('services')}>
              Who should answer?
            </Button>
          </div>
        )}
      </div>
    </>
  );
}

function Welcome({ designer, canAsk, onAsk, children }: { designer: DesignerState; canAsk: boolean; onAsk: Ask; children: ReactNode }) {
  return (
    <div className="ask-welcome">
      {children}
      <p>
        Describe a sound in your own words. It goes straight onto the track you are playing, and the one you have now
        stays one tap away.
      </p>
      <Who designer={designer} />
      <h3>For example</h3>
      {EXAMPLES.map((wish) => (
        <button key={wish} type="button" disabled={!canAsk} onClick={() => onAsk(wish)}>
          {wish}
        </button>
      ))}
      <h3>Or change the sound you have</h3>
      <QuickWishes canAsk={canAsk} onAsk={onAsk} />
    </div>
  );
}

function QuickWishes({ canAsk, onAsk }: { canAsk: boolean; onAsk: Ask }) {
  return (
    <div className="starters" role="group" aria-label="Quick wishes">
      {STARTERS.map((starter) => (
        <button key={starter} type="button" disabled={!canAsk} onClick={() => onAsk(starter)}>
          {starter}
        </button>
      ))}
    </div>
  );
}

/** Who gets the wish, and what else, said where it is typed. Leads to all who can answer. */
function Who({ designer }: { designer: DesignerState }) {
  const { name, gets } = whoAnswers(designer);
  return (
    <Row className="ask-who" detail={gets} end={<Icon name="right" size={18} />} onClick={() => askPage.set('services')}>
      {name} answers
    </Row>
  );
}

/** To the sound from before the last wish, and to the one from before all of them. */
function WaysBack() {
  const { ai } = useStudio();
  const { before, first } = useAiState();
  if (!before && !first) return null;
  return (
    <div className="ask-ways">
      <Button icon="undo" edge="start" onClick={() => (before ? ai.back() : ai.backToFirst())}>
        Back to {before ?? first}
      </Button>
      {before && first && (
        <>
          <span className="hint">or</span>
          <Button aria-label={`Back to ${first}`} onClick={() => ai.backToFirst()}>
            {first}
          </Button>
        </>
      )}
    </div>
  );
}

/** What was asked and what came of it, small. The sounds can still be tried. */
function EarlierTurn({ turn, index }: { turn: Turn; index: number }) {
  const studio = useStudio();
  const { trying } = useAiState();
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

function Answer({ turn, index }: { turn: Turn; index: number }) {
  const { trying } = useAiState();
  const several = turn.reply.sounds.length > 1;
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
        <span role="status">{phaseLine(designer.phase, whoAnswers(designer), designer.aguiStep)}</span>
        <span className="ask-waited">{waitedFor(waited)}</span>
      </p>
      <div className="ask-progress" role="progressbar" aria-label="Waiting for the answer" />
      <p className="hint">{waited > 20_000 ? 'This can take a minute or two. ' : ''}Your sound stays as it is until then.</p>
      <Button
        variant="second"
        onClick={() => {
          keepWish(designer);
          studio.ai.cancel();
          startTyping();
        }}
      >
        Cancel
      </Button>
    </div>
  );
}

function Trouble({ designer, onAsk }: { designer: DesignerState; onAsk: Ask }) {
  const [details, setDetails] = useState(false);
  const problem = designer.problem!;
  const { wish } = designer;
  const isPaired = Boolean(designer.subscription || designer.keychainApi);
  const help = helpFor(problem, Number(ideaCount.get()), isPaired);
  const more = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    if (details) more.current!.scrollIntoView({ block: 'nearest' });
  }, [details]);
  const act = ({ does }: Pick<Help, 'does'>) => {
    switch (does) {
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
      case 'signin':
        keepWish(designer);
        return goTo(does);
      case 'link':
        keepWish(designer);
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
        <Button variant="answer" onClick={() => act(help)}>
          {help.label}
        </Button>
        {help.does === 'signin' && <Button onClick={() => act({ does: 'again' })}>Try again</Button>}
        <Button
          onClick={() => {
            keepWish(designer);
            askPage.set('services');
          }}
        >
          Ask another service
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
