import { useLayoutEffect, useRef, useState } from 'react';
import type { Jam, JamPlayer } from '../../core/jam';
import { useView } from '../../core/react';
import { Popover } from '../controls';
import './jam.css';
import { connection, detailOf, hostName, ownRights, ownRightsInFull, timing } from './peopleWords';
import { PlayerDot } from './PlayerDot';

/** Who is in the session; while the connection is gone, that it is being made again. */
export function People({ jam }: { jam: Jam }) {
  return jam.state === 'reconnecting' ? <ConnectingAgain jam={jam} /> : <Line jam={jam} />;
}

function ConnectingAgain({ jam }: { jam: Jam }) {
  return (
    <p className="people-lost" role="status">
      <span className="people-lost-mark" />
      <span>
        <b>Connecting again</b>
        <small>The song plays on. Nothing can be changed until {hostName(jam)} is back.</small>
      </span>
    </p>
  );
}

/**
 * Everybody in one line: this guest first, with what they may do, then the host and the others. Those who do
 * not fit are counted. A tap lists them all.
 */
function Line({ jam }: { jam: Jam }) {
  const [isOpen, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const row = useRef<HTMLSpanElement>(null);
  const others = jam.players.filter(({ id }) => id !== jam.me?.id);
  const { shown, end } = useRoom(row, others);
  const isListed = shown < others.length;
  return (
    <>
      <button
        ref={button}
        type="button"
        className="people"
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        aria-label={`${jam.players.length} people in this session. ${ownRights(jam)}.`}
        onClick={() => setOpen(!isOpen)}
      >
        {jam.me && <Person player={jam.me} detail={ownRights(jam)} own />}
        <span ref={row} className="people-others">
          {others.map((player, i) => (
            <Person key={player.id} player={player} detail={detailOf(player)} hidden={i >= shown} />
          ))}
          {isListed && (
            <span className="people-more" style={{ left: end }}>
              +{others.length - shown}
            </span>
          )}
        </span>
      </button>
      {isOpen && (
        <Popover anchor={button} label="People in this session" className="people-list" onClose={() => setOpen(false)}>
          <PeopleList jam={jam} />
        </Popover>
      )}
    </>
  );
}

interface PersonProps {
  player: JamPlayer;
  detail: string;
  own?: boolean;
  /** There is no room for it, but it has to be measured. */
  hidden?: boolean;
}

function Person({ player, detail, own, hidden }: PersonProps) {
  return (
    <span className="person" data-own={own || undefined} data-hidden={hidden || undefined} data-away={player.link === 'away' || undefined}>
      <PlayerDot player={player} size={30} />
      <span className="person-text">
        <b>{player.name}</b>
        {detail && <small>{detail}</small>}
      </span>
    </span>
  );
}

/** Kept free for "+5". */
const MORE_PX = 48;

/** How many of them fit beside each other, and where the last of those ends. */
function useRoom(row: { readonly current: HTMLElement | null }, people: readonly JamPlayer[]): { shown: number; end: number } {
  const [room, setRoom] = useState({ shown: people.length, end: 0 });
  const key = people.map(({ name, link, muted, rights }) => `${name} ${link} ${muted} ${rights}`).join();
  useLayoutEffect(() => {
    const element = row.current;
    if (!element) return;
    const measure = () => {
      const { left, width } = element.getBoundingClientRect();
      const ends = [...element.querySelectorAll('.person')].map((person) => person.getBoundingClientRect().right - left);
      const all = (ends.at(-1) ?? 0) <= width + 1;
      const shown = all ? ends.length : ends.filter((end) => end <= width - MORE_PX).length;
      const end = ends[shown - 1] ?? 0;
      setRoom((before) => (before.shown === shown && before.end === end ? before : { shown, end }));
    };
    measure();
    const resized = new ResizeObserver(measure);
    resized.observe(element);
    return () => resized.disconnect();
  }, [row, key]);
  return { ...room, shown: Math.min(room.shown, people.length) };
}

function PeopleList({ jam }: { jam: Jam }) {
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
                {player.name}
                {player.id === jam.me?.id && ' (you)'}
              </b>
              <small>{about(player)}</small>
            </span>
            <span className="person-link">{connection(player)}</span>
          </li>
        ))}
      </ul>
      <p>{ownRightsInFull(jam)}</p>
      <p>{timing(jam)}</p>
    </>
  );
}
