/** What a guest reads before they are in and after it is over: one sentence, and the one button that helps. */
import type { Jam } from '../../core/jam';

export interface DoorWords {
  heading: string;
  text: string;
  /**
   * `join` asks the host under the name that was typed, `cancel` stops asking, `reload` fetches the page
   * anew, `own` leads to the browser version. Without one there is nothing this page can do.
   */
  action: { label: string; does: 'join' | 'cancel' | 'reload' | 'own' } | null;
  /** How warm the valves of the picture are: they light up on the way in. */
  heat: 'cold' | 'warming' | 'hot';
}

type Known = Pick<Jam, 'state' | 'message' | 'why' | 'host' | 'name' | 'canAsk'> & { controller?: boolean };

export function doorWords(jam: Known): DoorWords {
  const { state, host, name, controller } = jam;
  switch (state) {
    case 'naming':
      if (controller) {
        return {
          heading: host ? `Connect to ${host} as a controller` : 'Connect as a controller',
          text: `Type a name, so that ${host ?? 'the host'} knows which device is at the door. This device stays silent and controls the rig.`,
          action: null,
          heat: 'cold',
        };
      }
      return {
        heading: host ? `${host} invites you to play` : 'You are invited to play',
        text: `Type a name, so that ${host ?? 'the host'} knows who is at the door.`,
        action: null,
        heat: 'cold',
      };
    case 'waiting':
      if (controller) {
        return {
          heading: host ? `Waiting for ${host} to let this controller in` : 'Knocking as a controller',
          text: `You asked as ${name}. Once approved, this screen becomes your pedalboard and shortcut deck.`,
          action: { label: 'Never mind', does: 'cancel' },
          heat: 'warming',
        };
      }
      return {
        heading: host ? `Waiting for ${host} to let you in` : 'Knocking',
        text: `You asked as ${name}. This page opens by itself.`,
        action: { label: 'Never mind', does: 'cancel' },
        heat: 'warming',
      };
    case 'joined':
    case 'reconnecting':
      return {
        heading: 'Coming back',
        text: `The connection to ${host ?? 'the host'} is being made again.`,
        action: { label: 'Never mind', does: 'cancel' },
        heat: 'warming',
      };
    case 'refused':
    case 'ended':
      return { ...outside(jam), heat: 'cold' };
  }
}

/**
 * What happened, what follows from it, and the button. The host's computer has words of its own for the rest.
 * A page that was reloaded no longer has the link, so it cannot ask again and says how to.
 */
function outside({ why, canAsk, host, message }: Known): Omit<DoorWords, 'heat'> {
  const who = host ?? 'The host';
  const said = [message, !canAsk && 'To try again, open the link you were sent once more.'].filter(Boolean).join(' ');
  const join = (label: string) => (canAsk ? ({ label, does: 'join' } as const) : null);
  const reload = { label: 'Reload the page', does: 'reload' } as const;
  const own = { label: 'Play on by yourself', does: 'own' } as const;
  switch (why) {
    case 'notNow':
      return { heading: 'Not yet', text: said, action: join('Ask again') };
    case 'full':
      return { heading: 'No room at the moment', text: said, action: join('Try again') };
    case 'unreachable':
      return { heading: 'Nobody answers', text: said, action: join('Try again') };
    case 'lost':
      return {
        heading: 'The connection is gone',
        text: canAsk ? 'It could not be made again.' : 'To come back, open the link you were sent once more.',
        action: join('Try again'),
      };
    case 'removed':
      return {
        heading: `${who} took you out of the session`,
        text: `If that was a mistake, ${canAsk ? 'you can ask to come back' : 'open the link you were sent once more'}.`,
        action: join('Ask to come back'),
      };
    case 'left':
      return { heading: 'You have left the session', text: 'Thanks for playing.', action: join('Come back') ?? own };
    case 'sessionEnded':
      return { heading: 'The session is over', text: `${who} has ended it. Thanks for playing.`, action: own };
    case 'movedElsewhere':
      return { heading: 'You are playing in another window', text: 'Go on there. This one can be closed.', action: null };
    case 'wrongLink':
      return { heading: 'This link no longer works', text: `Ask ${host ?? 'the host'} for a new one.`, action: null };
    case 'noSecret':
      return { heading: 'Part of the link is missing', text: 'Open the whole link once more, or ask for a new one.', action: null };
    case 'otherVersion':
    case 'mismatch':
    case 'misbehaved':
      return { heading: 'This page needs a fresh start', text: 'Reload it. If that does not help, ask for a new link.', action: reload };
    default:
      return { heading: `${who} is not there`, text: said, action: join('Try again') };
  }
}
