/** The people of a session, in the words of a guest. */
import type { Jam, JamPlayer } from '../../core/jam';
import { HOST_ID } from '../../core/jam/messages';

type Known = Pick<Jam, 'state' | 'host' | 'me' | 'settings'>;

export const hostName = ({ host }: Pick<Jam, 'host'>): string => host ?? 'the host';

const atStart = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/** What this guest may do, short enough to stand under their name. */
export function ownRights({ me, settings }: Known): string {
  if (!me) return '';
  if (me.muted) return 'Muted for now';
  switch (me.rights) {
    case 'listen':
      return 'You can listen';
    case 'control':
      return 'Control rig';
    case 'play':
      return settings.everyoneTransport ? 'You can play, start and stop' : 'You can play';
    case 'change':
      return 'You can change the song';
  }
}

/** The same with what it means, for the list of people. */
export function ownRightsInFull(jam: Known): string {
  const { me, settings } = jam;
  const host = hostName(jam);
  if (!me) return '';
  if (me.muted) return `${atStart(host)} has muted you for now. You hear yourself, the others do not.`;
  if (me.rights === 'listen') return `You can listen. ${atStart(host)} can let you play.`;
  if (me.rights === 'control') {
    return `You control ${host}'s pedalboard, sounds and transport without a track of your own.`;
  }
  const start = settings.everyoneTransport ? 'You can start and stop it too.' : `${atStart(host)} starts and stops it.`;
  return me.rights === 'change'
    ? `You can play and change the whole song. ${start}`
    : `You can play, and change your own track. The rest of the song is ${host}'s. ${start}`;
}

/** What stands under somebody else's name, or empty when there is nothing special about them. */
export function detailOf(player: Pick<JamPlayer, 'id' | 'name' | 'link' | 'muted' | 'rights'>): string {
  if (player.id !== HOST_ID) return shortState(player);
  return player.name === 'The host' ? '' : 'Host';
}
export function shortState(player: Pick<JamPlayer, 'link' | 'muted' | 'rights'>): string {
  if (player.link === 'away') return 'Away';
  if (player.muted) return 'Muted';
  if (player.rights === 'listen') return 'Listening';
  if (player.rights === 'control') return 'Control rig';
  return player.link === 'poor' ? 'Slow connection' : '';
}

/** The connection of somebody to the host's computer. The host has none. */
export function connection({ id, link }: Pick<JamPlayer, 'id' | 'link'>): string {
  if (id === HOST_ID) return 'Host';
  switch (link) {
    case 'new':
      return 'Just came in';
    case 'good':
      return 'Good connection';
    case 'fair':
      return 'Fair connection';
    case 'poor':
      return 'Slow connection';
    case 'away':
      return 'Away. Their place is kept for ten minutes';
  }
}

/** How others hear this guest, and the other way round. */
export const timing = ({ mode }: Pick<Jam, 'mode'>): string =>
  mode === 'oneLoopLater'
    ? 'You are far apart, so while the cycle runs you hear each other one round later, exactly in time.'
    : 'You hear each other right away.';
