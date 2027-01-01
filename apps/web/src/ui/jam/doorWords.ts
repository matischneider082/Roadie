/** What a guest reads before they are in and after it is over: what happened, what follows from it, and what helps. */
import type { Jam } from '../../core/jam';

export interface DoorWords {
  heading: string;
  text: string;
  /**
   * `join` asks the host under the name in the field, `cancel` stops asking, `now` does not wait for the next attempt,
   * `back` takes the place back from another window, `reload` fetches the page anew, `own` leads to the browser version.
   * Without one there is nothing this page can do.
   */
  action: { label: string; does: 'join' | 'cancel' | 'now' | 'back' | 'reload' | 'own' } | null;
  /** How warm the valves of the picture are: they light up on the way in. */
  heat: 'cold' | 'warming' | 'hot';
}

type Known = Pick<Jam, 'state' | 'message' | 'why' | 'host' | 'name' | 'canAsk'> & {
  controller?: boolean;
  /** Until when the host's computer says no by itself; see `isNo`. */
  turnedAwayUntil?: number | null;
};

const WHAT_IT_IS = 'Roadie is a free music workstation. Nothing to install, no account.';
/** Whoever is outside for good can still do this. */
export const PLAY_ON = 'Play on by yourself';

export function doorWords(jam: Known): DoorWords {
  const { state, name, message, controller } = jam;
  const host = jam.host ?? 'the host';
  switch (state) {
    case 'naming':
      if (controller) {
        return {
          heading: jam.host ? `Connect to ${host} as a controller` : 'Connect as a controller',
          text: `${WHAT_IT_IS} Type a name, so that ${host} knows which device is at the door.`,
          action: null,
          heat: 'cold',
        };
      }
      return {
        heading: jam.host ? `${host} invites you to play` : 'You are invited to play',
        text: `${WHAT_IT_IS} Type a name, so that ${host} knows who is at the door.`,
        action: null,
        heat: 'cold',
      };
    case 'waiting':
      if (message !== null) {
        return {
          heading: `Trying to reach ${host}'s computer again`,
          text: `There is no connection at the moment. As soon as there is one, ${host} sees that ${name} is at the door.`,
          action: { label: 'Try now', does: 'now' },
          heat: 'warming',
        };
      }
      if (controller) {
        return {
          heading: jam.host ? `Waiting for ${host} to let this controller in` : 'Knocking as a controller',
          text: `You asked as ${name}. Keep this page open. Once ${host} lets it in, it becomes a pedalboard.`,
          action: { label: 'Never mind', does: 'cancel' },
          heat: 'warming',
        };
      }
      return {
        heading: jam.host ? `Waiting for ${host} to let you in` : 'Knocking',
        text: `You asked as ${name}. Keep this page open, it goes on by itself.`,
        action: { label: 'Never mind', does: 'cancel' },
        heat: 'warming',
      };
    case 'joined':
    case 'reconnecting':
      return {
        heading: 'Connecting again',
        text: `The connection to ${host}'s computer is being made again. Your place is kept for ten minutes.`,
        action: { label: 'Try now', does: 'now' },
        heat: 'warming',
      };
    case 'refused':
    case 'ended':
      return { ...outside(jam), heat: 'cold' };
  }
}

/**
 * What happened, what follows from it, and the button. The host's computer has words of its own for the rest.
 * A page that was reloaded inside no longer has the link, so it cannot ask again and says how to.
 */
function outside({ why, canAsk, host, message, turnedAwayUntil }: Known): Omit<DoorWords, 'heat'> {
  const who = host ?? 'The host';
  const from = turnedAwayUntil ? ` from ${timeOf(turnedAwayUntil)} on` : '';
  const openLink = `open the link you were sent once more${from && `,${from}`}.`;
  const again = canAsk ? from && `This device can ask again${from}.` : `To try again, ${openLink}`;
  const said = [message, again].filter(Boolean).join(' ');
  const back = canAsk ? '' : ' To come back, open the link you were sent once more.';
  const thanks = `Thanks for playing. What was recorded stays in ${host ?? 'the host'}'s song. Ask ${host ?? 'the host'} for a copy.`;
  const join = (label: string) => (canAsk ? ({ label, does: 'join' } as const) : null);
  const reload = { label: 'Reload the page', does: 'reload' } as const;
  const own = { label: PLAY_ON, does: 'own' } as const;
  switch (why) {
    case 'notNow':
      return { heading: 'Not yet', text: said, action: join('Ask again') };
    case 'full':
      return { heading: 'You cannot come in yet', text: said, action: join('Try again') };
    case 'unreachable':
      return { heading: 'Nobody answers', text: said, action: join('Try again') };
    case 'lost':
      return { heading: 'The connection is gone', text: `It could not be made again.${back}`, action: join('Try again') };
    case 'removed': {
      const way = canAsk ? `${from ? 'this device' : 'you'} can ask to come back${from}.` : openLink;
      return { heading: `${who} took you out of the session`, text: `If that was a mistake, ${way}`, action: join('Ask to come back') };
    }
    case 'left':
      return { heading: 'You have left the session', text: thanks + back, action: join('Come back') ?? own };
    case 'sessionEnded':
      return { heading: 'The session is over', text: `${who} has ended it. ${thanks}`, action: own };
    case 'movedElsewhere':
      return {
        heading: 'You are playing in another window',
        text: 'Go on there. This one can be closed.',
        action: canAsk ? { label: 'Play here instead', does: 'back' } : null,
      };
    case 'wrongLink':
      return { heading: 'This link no longer works', text: `Ask ${host ?? 'the host'} for a new one.`, action: null };
    case 'noSecret':
      return {
        heading: 'Open the invitation once more',
        text: 'This page does not have the whole link. Open the link you were sent, or ask for a new one.',
        action: null,
      };
    case 'otherVersion':
    case 'mismatch':
    case 'misbehaved':
      return { heading: 'This page needs a fresh start', text: 'Reload it. If that does not help, ask for a new link.', action: reload };
    default:
      return { heading: `${who} is not there`, text: said, action: join('Try again') };
  }
}

const MINUTE = 60_000;
/** The next full minute, so that it is not too early. */
const timeOf = (ms: number): string => new Date(Math.ceil(ms / MINUTE) * MINUTE).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

/** After a no the host's computer repeats it to a device of the same network for this long, and the host does not hear of it. */
const TURNED_AWAY_MS = 10 * MINUTE;

/** The host said no, unlike when nobody has answered. */
export const isNo = ({ why, message }: Pick<Jam, 'why' | 'message'>): boolean =>
  why === 'removed' || (why === 'notNow' && Boolean(message?.includes('says not now')));

/** From a no that was heard just now. Asking in the meantime does not make it longer. */
export const turnedAwayUntil = (before: number | null, now: number): number =>
  before !== null && before > now ? before : now + TURNED_AWAY_MS;

/** As on a clock: 1:05. */
export function waitedFor(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}
