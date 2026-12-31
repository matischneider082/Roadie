/** What a guest is told, and what guests can never do. Everything else is for the host to decide. */
import type { Action } from '../model';

/** The host's computer speaks of "the host", and so do the sentences here. A guest knows who that is. */
export const byName = (text: string, host: string | null): string =>
  host ? text.replace(/\bthe host\b/gi, host) : text;

export const LISTENING = 'You are listening. The host can let you play.';
export const MUTED = 'The host has muted you for now. You hear yourself, the others do not.';
export const NOT_CONNECTED = 'Not connected at the moment, so nothing can be changed.';
export const HOSTS_SONG = 'This song belongs to the host. Only they can save or export it.';
export const NO_SONGS = 'Your own songs are not part of this session. They are safe where they are.';
export const NO_DESIGNER = 'Asking for a sound works in your own Roadie, not in somebody else\'s session.';
export const NO_DEMO = 'Play a note to hear this sound.';
export const NO_GUITAR = 'A guitar can only be plugged in through the "Anywhere" link. Ask the host for it.';

export const TOO_MUCH = 'That is too much to change at once in a session. Select fewer notes and try again.';
export const NO_ANSWER = 'The host\'s computer did not answer, so that went back to how it was. Try it again.';

export const SOLO = 'Solo silences everybody else, so it is for people who may change the song.';

/** Said once to a guest whose browser has no sound of its own. */
export const silentHere = (host: string | null): string =>
  `You will hear yourself through ${host ? `${host}'s` : "the host's"} speakers.`;

export const looksElsewhere = (track: string): string =>
  `This is ${track}. What you play still goes to your own track.`;

const OWN_SOUNDS = 'My sounds are kept in your own Roadie, not in somebody else\'s session.';
const PEDALS = 'Pedals and knobs are taught in your own Roadie, not in somebody else\'s session.';
export const OTHER_SONG = 'Only the host can open another song.';

const NEVER: Partial<Record<Action['type'], string>> = {
  newProject: OTHER_SONG,
  loadProject: OTHER_SONG,
  saveSound: OWN_SOUNDS,
  renameSound: OWN_SOUNDS,
  deleteSound: OWN_SOUNDS,
  importSounds: OWN_SOUNDS,
  learn: PEDALS,
  removeMapping: PEDALS,
};

/** Why nobody can do this from another computer, or null. */
export const whyNever = (action: Action): string | null => NEVER[action.type] ?? null;
