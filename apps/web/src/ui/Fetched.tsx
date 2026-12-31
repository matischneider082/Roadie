/**
 * A part of the app that is fetched when it is wanted, so that the first screen is there sooner. Until it is there, and
 * when it gets lost on the way, its place says so: a file that never came must not look like a button that does nothing.
 *
 *     export const showroom = part(async () => (await import('./showroom/GuitarShowroom')).GuitarShowroom);
 *
 *     <Fetched part={showroom} name="the showroom" place="window" out="Close" onOut={close}>
 *       {(Showroom) => <Showroom onClose={close} />}
 *     </Fetched>
 *
 * React's own `lazy` keeps a failure for good, so nothing but a reload would help after a moment without a network.
 */
import { useEffect, useId, useLayoutEffect, useRef, useState, type ComponentType, type KeyboardEvent, type ReactNode } from 'react';
import { useJam } from '../core/react';
import { Button, SidePanel } from './controls';
import './fetched.css';
import { Boundary } from './frame/Boundary';
import { RestingStrings } from './frame/StartScreen';

export interface Part<P> {
  /** Null until it is there. */
  view: ComponentType<P> | null;
  /** Fetches it, also ahead of time, and again after it got lost. */
  fetch: () => Promise<void>;
}

export function part<P = object>(load: () => Promise<ComponentType<P>>): Part<P> {
  const it: Part<P> = {
    view: null,
    fetch: async () => {
      it.view ??= await load();
    },
  };
  return it;
}

interface FetchedProps<P> {
  part: Part<P>;
  /** As it is called within a sentence, e.g. "the showroom". */
  name: string;
  /** The whole window, where a view is, or beside the view. */
  place?: 'window' | 'view' | 'panel';
  /** The other way on: a word for a button that does `onOut`, or without it a button of its own. */
  out?: ReactNode;
  onOut?: () => void;
  children: (View: ComponentType<P>) => ReactNode;
}

export function Fetched<P>({ part, name, place = 'view', out, onOut, children }: FetchedProps<P>) {
  const isGuest = useJam() !== null;
  const [state, setState] = useState<'coming' | 'lost' | 'there'>(part.view ? 'there' : 'coming');
  /** Goes up whenever it is to be shown again after it broke. */
  const [round, setRound] = useState(0);
  useEffect(() => {
    if (state !== 'coming') return;
    let isWanted = true;
    part.fetch().then(
      () => isWanted && setState('there'),
      (error: unknown) => {
        console.warn(error);
        if (isWanted) setState('lost');
      },
    );
    return () => {
      isWanted = false;
    };
  }, [part, state]);

  const Name = name[0]!.toUpperCase() + name.slice(1);
  const say = (title: string, text = '', actions: ReactNode = null) => (
    <Message title={title} name={Name} place={place} isWaiting={!text} onOut={onOut}>
      {text && <p>{isGuest ? text : `${text} Your song is safe.`}</p>}
      {(actions || out) && (
        <div className="start-actions">
          {actions}
          {onOut ? place !== 'panel' && <Button size="large" variant="second" onClick={onOut}>{out}</Button> : out}
        </div>
      )}
    </Message>
  );

  if (state === 'coming') return say(`Opening ${name}…`);
  if (state === 'lost' || !part.view) {
    return say(`${Name} could not be loaded`, 'Check your connection, then try again.', (
      <Button size="large" variant="answer" onClick={() => setState('coming')}>Try again</Button>
    ));
  }
  // Where a view is, the frame round all of them says it.
  if (place === 'view') return children(part.view);
  const broken = say(`${Name} stopped working`, 'Show it again. If that does not help, reload the app.', (
    <Button size="large" variant="answer" onClick={() => setRound(round + 1)}>Show it again</Button>
  ));
  return <Boundary resetKey={String(round)} fallback={broken}>{children(part.view)}</Boundary>;
}

interface MessageProps {
  title: string;
  /** Of the part. */
  name: string;
  place: 'window' | 'view' | 'panel';
  isWaiting: boolean;
  onOut?: () => void;
  children: ReactNode;
}

function Message({ title, name, place, isWaiting, onOut, children }: MessageProps) {
  const id = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const page = useRef<HTMLDialogElement>(null);
  // Nothing behind it can be reached. Without a way out of its own nothing is behind it, and that way may open a question.
  const isModal = onOut !== undefined;
  useLayoutEffect(() => {
    const element = page.current;
    if (!element) return;
    if (isModal) element.showModal();
    else element.show();
    return () => element.close();
  }, [isModal]);
  // The button that was just pressed is gone, or the part is. A view is only asked for while other keys are in use.
  useEffect(() => {
    if (place === 'window' || document.activeElement === document.body) heading.current?.focus({ preventScroll: true });
  }, [place, title]);

  const words = (
    <div className="start-text" role={isWaiting ? 'status' : 'alert'} data-waiting={isWaiting || undefined}>
      <h1 ref={heading} id={id} tabIndex={-1}>{title}</h1>
      {children}
    </div>
  );
  if (place === 'panel') return <SidePanel title={name} className="fetched-panel" onClose={() => onOut?.()}>{words}</SidePanel>;
  if (place === 'view') return <div className="fetched-view">{words}</div>;
  const onKeyDown = (event: KeyboardEvent) => {
    // They would play, record and change views behind it.
    event.stopPropagation();
    if (event.key !== 'Escape') return;
    event.preventDefault();
    onOut?.();
  };
  return (
    <dialog
      ref={page}
      className="fetched-page start-screen"
      aria-labelledby={id}
      onKeyDown={onKeyDown}
      onCancel={(event) => {
        event.preventDefault();
        onOut?.();
      }}
    >
      <RestingStrings />
      {words}
    </dialog>
  );
}
