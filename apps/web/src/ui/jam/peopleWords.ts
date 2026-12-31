/** The people of a session, in the words of a guest. */
import type { Jam, JamPlayer } from '../../core/jam';
import { HOST_ID } from '../../core/jam/messages';
import { byName, MUTED } from '../../core/jam/words';

type Known = Pick<Jam, 'state' | 'host' | 'me' | 'settings'>;

export const hostName = ({ host }: Pick<Jam, 'host'>): string => host ?? 'the host';

const atStart = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/**
 * What this guest may do, short enough to stand under their name. A phone has an instrument and no song to change, and
 * whoever may start and stop has the buttons for it there.
 */
export function ownRights({ me, settings }: Known, onPhone = false): string {
  if (!me) return '';
  if (me.muted) return 'Muted for now';
  switch (me.rights) {
    case 'listen':
      return 'You can listen';
    case 'control':
      return 'Control rig';
    case 'play':
      return settings.everyoneTransport && !onPhone ? 'You can play, start and stop' : 'You can play';
    case 'change':
      return onPhone ? 'You can play' : 'You can change the song';
  }
}

/** The same with what it means, for the list of people. */
export function ownRightsInFull(jam: Known, onPhone = false): string {
  const { me, settings } = jam;
  const host = hostName(jam);
  if (!me) return '';
  if (me.muted) return atStart(byName(MUTED, host));
  if (me.rights === 'listen') return `You can listen. ${atStart(host)} can let you play.`;
  if (me.rights === 'control') {
    return `You control ${host}'s pedalboard, sounds and transport without a track of your own.`;
  }
  const all = me.rights === 'change';
  if (onPhone) {
    const elsewhere = all ? ' On a tablet or a computer you can change the whole song.' : '';
    return settings.everyoneTransport
      ? `You can play, choose your sound, and ${all ? 'start, stop and record' : 'start and stop'} the song.${elsewhere}`
      : `You can play and choose your sound. ${atStart(host)} starts and stops the song.${elsewhere}`;
  }
  const start = settings.everyoneTransport ? 'You can start and stop it too.' : `${atStart(host)} starts and stops it.`;
  return all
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

/** Everybody in one line: this guest, the host, and the others in the order they came. */
export const inOrder = ({ me, players }: Pick<Jam, 'me' | 'players'>): JamPlayer[] => {
  const rank = ({ id }: JamPlayer) => (id === me?.id ? 0 : id === HOST_ID ? 1 : 2);
  return [...players].sort((a, b) => rank(a) - rank(b));
};

/** So many are read aloud by name. */
const NAMED = 4;

/** What the line of people says to somebody who does not see it. Whoever needs attention comes before those who do not. */
export function whoIsHere(jam: Known & Pick<Jam, 'players'>, onPhone = false): string {
  const state = (player: JamPlayer) => {
    if (player.id === jam.me?.id) return 'you';
    return player.id === HOST_ID ? 'the host' : shortState(player).toLowerCase();
  };
  const all = inOrder(jam);
  const others = all.filter(({ id }) => id !== jam.me?.id && id !== HOST_ID);
  const people = [...all.filter((player) => !others.includes(player)), ...others.filter(state), ...others.filter((one) => !state(one))];
  const names = people.map((player) => `${player.name}${state(player) && ` (${state(player)})`}`);
  const left = names.length - NAMED;
  const named = left > 1 ? `${names.slice(0, NAMED).join(', ')} and ${left} more` : names.join(', ');
  return `${people.length} people in this session: ${named}. ${ownRights(jam, onPhone)}.`;
}

/** What can be done while the connection is made again. */
export const waitingFor = (jam: Pick<Jam, 'host'>, onPhone = false): string =>
  onPhone ? `Waiting for ${hostName(jam)}'s computer.` : `Nothing can be changed until ${hostName(jam)} is back.`;

/** Read aloud whenever it changes: that somebody is in, what they may do, and that the connection is gone. */
export const news = (jam: Known, onPhone = false): string =>
  jam.state === 'reconnecting'
    ? `Connecting again. ${waitingFor(jam, onPhone)}`
    : `You are in ${hostName(jam)}'s song. ${ownRights(jam, onPhone)}.`;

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
