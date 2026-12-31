/**
 * Playing in somebody else's song, through a link: the browser side of docs/develop/live-session-protocol.md.
 *
 *     https://host/#join=<secret>       the link the host shares
 *
 * `Studio.create()` looks for the secret. When there is one, the studio it returns is a guest: the same
 * object for the interface, but the song lives on the host's computer. What is special about it is in
 * `studio.jam`, which is null everywhere else:
 *
 *     const jam = useJam();                         // null unless this page is a guest
 *     if (jam?.state === 'naming') jam.join('Ana'); // type a name, then wait for the host's yes
 *     jam?.players                                  // everybody, the host first
 *     studio.dispatch(...)                          // as always; what is not allowed says why in view.notice
 *
 * A `Jam` is replaced when something in it changes and never mutated.
 *
 * While a guest: the volume, the click, the tuner and the guitar's settings are the guest's own and change
 * nothing for others. `view.armed` is the track on the screen; what is played always goes to `me.track`.
 */
import type { JamPlayer, JamSettings, Rights } from './messages';
import type { ClosedWhy } from '../types/ClosedWhy';

export type { JamPlayer, JamSettings, LinkQuality, Rights, Timing } from './messages';

export type JamState =
  /** The link is good; who is it? Call `join`. */
  | 'naming'
  /** The host has been asked and has not answered yet. With a `message`, their computer is out of reach and being tried again. */
  | 'waiting'
  | 'joined'
  /** The connection is gone and being tried again. The song plays on, and nothing can be changed. */
  | 'reconnecting'
  /** The host said no, or cannot be reached. `message` says which. `join` tries again. */
  | 'refused'
  /** Over: the host ended the session or removed this guest, or the guest left. `message` says which. */
  | 'ended';

/** Why there is no session, for choosing the button that helps. The first line is what the host's computer says. */
export type JamWhy =
  | ClosedWhy
  /** Only a part of the link arrived. */
  | 'noSecret'
  | 'unreachable'
  /** The connection broke and could not be made again. */
  | 'lost'
  /** This page and the host's computer do not understand each other. */
  | 'mismatch'
  /** This guest has left. */
  | 'left';

export interface JamMay {
  /** Be heard by the others. */
  readonly play: boolean;
  /** Control the host's rig, pedalboard and transport as a companion controller. */
  readonly control: boolean;
  /** Start, stop and move the playhead, for everybody. */
  readonly transport: boolean;
  readonly record: boolean;
  /** Change what belongs to nobody in particular: tempo, cycle, new tracks, undo. */
  readonly song: boolean;
  /** Change the sound, the level and the notes of this track. */
  track(id: number): boolean;
}

export interface Jam {
  readonly state: JamState;
  /** Plain words for the user, when there is something to say. */
  readonly message: string | null;
  /** Set while `refused` or `ended`. */
  readonly why: JamWhy | null;
  /** The host's name, once known. Null for one who has not given any. Before the first answer it is only what the link says, if it says so. */
  readonly host: string | null;
  /** What this guest called themselves, empty before that. The host may have added a number; see `me`. */
  readonly name: string;
  /** Null until let in. */
  readonly me: JamPlayer | null;
  /** Everybody in the session, the host first and this guest included. */
  readonly players: readonly JamPlayer[];
  /** What the host has set for everybody. */
  readonly settings: JamSettings;
  readonly rights: Rights;
  /** The same in detail, as it is right now. The host checks every wish again. */
  readonly may: JamMay;
  /**
   * The same again, leaving aside that the connection is gone or that the host has muted them for a while.
   * It says what to show, so that buttons do not come and go; one that cannot be used says why.
   */
  readonly granted: JamMay;
  /** Milliseconds a note takes to the host, or null while that is not known yet. */
  readonly delay: number | null;
  /** How the host hears this guest: at once, or one round of the cycle later and exactly in time. */
  readonly mode: 'rightAway' | 'oneLoopLater';
  /** Where this guest's notes sound: in this browser too, or only at the host's computer. */
  readonly sound: 'here' | 'atTheHost';
  /** True when pairing as a companion controller or admitted with `control` rights. */
  readonly controller: boolean;
  /** `join` will ask the host. False while in, and without the whole link. */
  readonly canAsk: boolean;
  /** False when this page came back with only its place, as after a reload. Whoever leaves then needs the link to come back. */
  readonly hasLink?: boolean;
  /** Only before `join`: what has been typed and chosen so far, for a page that is reloaded. Asks nobody. */
  draft?(name: string, options?: { controller?: boolean }): void;
  /**
   * Ask to be let in under this name, or to come back. While that is being tried again and again, try it now.
   * Call it from a tap: it starts the sound unless joining as a controller.
   */
  join(name: string, options?: { controller?: boolean }): void;
  /** Leave for good. While waiting it takes back the question. */
  leave(): void;
}

/** What `crates/rh-jam/src/rights.rs` will say yes to. */
export function mayDo(state: JamState, me: JamPlayer | null, settings: JamSettings): JamMay {
  const active = state === 'joined' && me !== null && !me.muted;
  const control = active && me.rights === 'control';
  const play = active && (me.rights === 'play' || me.rights === 'change');
  const song = play && me.rights === 'change';
  const transport = control || (play && settings.everyoneTransport);
  const record = control || (transport && song);
  return {
    play,
    control,
    transport,
    record,
    song,
    track: (id) => control || song || (play && me.track === id),
  };
}

/** What the host has allowed, whether or not it works at this moment. */
export const granted = (me: JamPlayer | null, settings: JamSettings): JamMay =>
  mayDo('joined', me && { ...me, muted: false }, settings);

/** True when this session is running in companion controller mode (granted `control` rights). */
export const isControllerMode = (jam: Jam | null): boolean =>
  jam !== null && (jam.me ? jam.me.rights === 'control' : jam.rights === 'control');

/** This browser makes no sound: what the guest plays is heard at the host's computer. */
export const isSilent = (jam: Pick<Jam, 'sound'> | null): boolean => jam?.sound === 'atTheHost';

/**
 * A guest on a plain http address, which is what the "Same Wi-Fi" link is. No browser gives such a page a guitar
 * or a microphone, whatever its player does.
 */
export const isWithoutInputs = (jam: Jam | null): boolean => jam !== null && globalThis.isSecureContext === false;

/** The song is there to be seen and played: in, or only briefly cut off. */
export const isIn = ({ state, me }: Jam): boolean => state === 'joined' || (state === 'reconnecting' && me !== null);
