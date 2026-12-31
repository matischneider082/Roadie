import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { isSilent, type Jam, type JamPlayer } from '../../core/jam';
import { useView } from '../../core/react';
import { Button, Popover } from '../controls';
import { useStatus } from '../frame/useStatus';
import { useIsPhone } from '../mobile/viewport';
import './jam.css';
import { keysFor } from './keys';
import { ABOUT_SESSIONS } from './links';
import { connection, detailOf, inOrder, news, ownRights, ownRightsInFull, timing, waitingFor, whoIsHere } from './peopleWords';
import { PlayerDot } from './PlayerDot';
import { roomFor, type Room } from './room';

/** Who is in the session; while the connection is gone, that it is being made again. */
export function People({ jam }: { jam: Jam }) {
  return (
    <>
      <News jam={jam} />
      {jam.state === 'reconnecting' ? <ConnectingAgain jam={jam} /> : <Line jam={jam} />}
    </>
  );
}

/** For those who do not see that the door has opened, that somebody lets them do more, or that the connection is gone. */
function News({ jam }: { jam: Jam }) {
  const words = news(jam, useIsPhone());
  // What a status says from the start is not read aloud, so it comes a moment later.
  const [said, setSaid] = useState('');
  useEffect(() => setSaid(words), [words]);
  // The field with the name had the focus, and it is gone.
  useEffect(() => {
    const heading = document.querySelector<HTMLElement>('main h1');
    if (!heading || document.activeElement !== document.body) return;
    heading.tabIndex = -1;
    heading.focus({ preventScroll: true });
  }, []);
  return <p className="people-news" role="status">{said}</p>;
}

function ConnectingAgain({ jam }: { jam: Jam }) {
  const isPhone = useIsPhone();
  // What the host's speakers do is not known now.
  const playsOn = useStatus((status) => status.state === 'playing' || status.state === 'recording') && !isSilent(jam);
  return (
    <p className="people-lost">
      <span className="people-lost-mark" />
      <span>
        <b>Connecting again</b>
        <small>
          {playsOn && !isPhone && 'The song plays on. '}
          {waitingFor(jam, isPhone)}
        </small>
      </span>
    </p>
  );
}

/**
 * Everybody in one line: this guest first, with what they may do, then the host and the others. Where there is no room
 * for names there are rings, and those who do not fit are counted. A tap lists them all.
 */
function Line({ jam }: { jam: Jam }) {
  const isPhone = useIsPhone();
  const [shown, setShown] = useState<'people' | 'keys' | null>(null);
  const close = () => setShown(null);
  const button = useRef<HTMLButtonElement>(null);
  const people = inOrder(jam).map((player) => ({
    player,
    own: player.id === jam.me?.id,
    detail: player.id === jam.me?.id ? ownRights(jam, isPhone) : detailOf(player),
  }));
  const { named, shown: fitting } = useRoom(button, people.map(({ player, detail }) => `${player.id} ${player.name} ${detail}`).join());
  const line = people.map(({ player, own, detail }, i) => (
    <Person key={player.id} player={player} detail={detail} own={own} words={i < named} hidden={i >= fitting} />
  ));
  if (fitting < people.length) {
    line.splice(fitting, 0, (
      <span key="more" className="people-more">
        +{people.length - fitting}
      </span>
    ));
  }
  return (
    <>
      <button
        ref={button}
        type="button"
        className="people"
        aria-haspopup="dialog"
        aria-expanded={shown !== null}
        aria-label={whoIsHere(jam, isPhone)}
        onClick={() => setShown(shown ? null : 'people')}
      >
        {line}
      </button>
      {shown === 'people' && (
        <Popover anchor={button} label="People in this session" className="people-list" onClose={close}>
          <PeopleList jam={jam} />
          <p className="people-help">
            {!isPhone && <Button onClick={() => setShown('keys')}>Keyboard shortcuts</Button>}
            <a className="button" href={ABOUT_SESSIONS} target="_blank" rel="noopener noreferrer">How sessions work</a>
          </p>
        </Popover>
      )}
      {shown === 'keys' && (
        <Popover anchor={button} label="Keyboard shortcuts" className="people-list" onClose={close}>
          <Keys jam={jam} />
        </Popover>
      )}
    </>
  );
}

interface PersonProps {
  player: JamPlayer;
  detail: string;
  own: boolean;
  /** Name and detail stand beside the ring. */
  words: boolean;
  hidden: boolean;
}

/** What there is no room for is still there, unseen, to be measured. */
function Person({ player, detail, own, words, hidden }: PersonProps) {
  return (
    <span className="person" data-own={own || undefined} data-words={words || undefined} data-hidden={hidden || undefined} data-away={player.link === 'away' || undefined}>
      <PlayerDot player={player} size={30} />
      <span className="person-text">
        <b>{player.name}</b>
        {detail && <small>{detail}</small>}
      </span>
    </span>
  );
}

/** `key` says when somebody else is there, or somebody is called something else. */
function useRoom(line: { readonly current: HTMLElement | null }, key: string): Room {
  const [room, setRoom] = useState<Room>({ named: Infinity, shown: Infinity });
  useLayoutEffect(() => {
    const element = line.current!;
    // In the second line of the frame it is only as wide as its people, and could never find out that there is more room.
    const place = element.closest('.notice-place') ?? element;
    const texts = [...element.querySelectorAll<HTMLElement>('.person-text')];
    const measure = () => {
      const { paddingLeft, paddingRight } = getComputedStyle(element);
      const words = texts.map((text) =>
        // The width of what is cut off counts too. It is a whole number, and the letters may be half a pixel wider.
        Math.min(parseFloat(getComputedStyle(text).maxWidth), 1 + Math.max(...[...text.children].map((one) => one.scrollWidth))),
      );
      const next = roomFor(place.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight), words);
      setRoom((before) => (before.named === next.named && before.shown === next.shown ? before : next));
    };
    measure();
    // The words change their width when the letters arrive.
    const resized = new ResizeObserver(measure);
    for (const one of [place, ...texts]) resized.observe(one);
    return () => resized.disconnect();
  }, [line, key]);
  return room;
}

function PeopleList({ jam }: { jam: Jam }) {
  const isPhone = useIsPhone();
  const tracks = useView((view) => view.project.tracks);
  const about = (player: JamPlayer): string => {
    if (player.rights === 'control') return player.muted ? 'Control rig, muted' : 'Control rig';
    const sound = tracks.find(({ id }) => id === player.track)?.patch.name;
    if (player.rights === 'listen' || !sound) return 'Listening';
    return player.muted ? `${sound}, muted` : sound;
  };
  return (
    <>
      <ul>
        {jam.players.map((player) => (
          <li key={player.id}>
            <PlayerDot player={player} size={32} />
            <span className="person-text">
              <b>
                <span>{player.name}</span>
                {player.id === jam.me?.id && <i>(you)</i>}
              </b>
              <small>{about(player)}</small>
            </span>
            <span className="person-link">{connection(player)}</span>
          </li>
        ))}
      </ul>
      <p>{ownRightsInFull(jam, isPhone)}</p>
      <p>{timing(jam)}</p>
      {!isPhone && !isSilent(jam) && <p>Volume, Main and Click change only what you hear yourself.</p>}
    </>
  );
}

function Keys({ jam }: { jam: Jam }) {
  return (
    <>
      <h2>Keyboard shortcuts</h2>
      <dl>
        {keysFor(jam).map(([keys, does]) => (
          <div key={keys}>
            <dt>{keys}</dt>
            <dd>{does}</dd>
          </div>
        ))}
      </dl>
    </>
  );
}
