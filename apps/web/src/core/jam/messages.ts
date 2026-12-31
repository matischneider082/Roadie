/**
 * What travels between this page and the host's computer, and the checks for everything that arrives.
 * The other side of `crates/rh-jam/src/messages.rs`, which says what each message is for.
 *
 * Times called `t0`, `t1` and `at` are milliseconds on the steady clock of the computer they come from.
 */
import type { Action, EngineCmd, PerfEvent, Project, RecordingPreview, SeqEvent, TransportState } from '../model';
import { any, bool, list, maybe, number, object, oneOf, orNull, tagged, text, whole, type Check, type Checked } from './check';

export const PROTOCOL = 1;
export const HOST_ID = 1;

/** Longer than any song in text form. */
const LONGEST_MESSAGE = 32 * 2 ** 20;
const MAX_TICK = 2 ** 40;

// ------------------------------------------------------------------------------------ small parts

const anything: Check<unknown> = (value): value is unknown => value !== undefined;
const tick = number(-MAX_TICK, MAX_TICK);
const id = whole(0, 2 ** 32 - 1);

const perfEvent = tagged<PerfEvent>('type', {
  on: object({ note: id, key: whole(0, 127), vel: whole(0, 127), string: whole(0, 6) }),
  off: object({ note: id }),
  bend: object({ note: id, semis: number(-96, 96) }),
  expr: object({ note: id, value: number(0, 1) }),
});
const playedNote = object({ tick, ev: perfEvent });
export type PlayedNote = Checked<typeof playedNote>;

const seqEvents = list<SeqEvent>(object({ tick, ev: perfEvent }) as Check<SeqEvent>, 2 ** 20);

const rights = oneOf('listen', 'control', 'play', 'change');
export type Rights = Checked<typeof rights>;
const timing = oneOf('auto', 'rightAway', 'oneLoopLater');
export type Timing = Checked<typeof timing>;
const linkQuality = oneOf('new', 'good', 'fair', 'poor', 'away');
export type LinkQuality = Checked<typeof linkQuality>;

const jamPlayer = object({
  id: whole(1, 15),
  name: text(80),
  color: ((value) => typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value)) as Check<string>,
  track: orNull(id),
  rights,
  muted: bool,
  makesSound: bool,
  link: linkQuality,
  delayMs: orNull(number(0, 60_000)),
  later: bool,
});
export type JamPlayer = Readonly<Checked<typeof jamPlayer>>;
const players = list(jamPlayer, 16);

const jamSettings = object({ rights, everyoneTransport: bool, timing });
export type JamSettings = Readonly<Checked<typeof jamSettings>>;

const cycle = object({ on: bool, start: whole(0, MAX_TICK), end: whole(0, MAX_TICK) });
const timeSig = object({ num: whole(1, 64), den: whole(1, 64) });
const metronome = object({ on: bool, onWhileRecording: bool, countInBars: whole(0, 8), volume: number(0, 1) });
const mix = object({ volume: number(0, 1), pan: number(-1, 1), mute: bool, solo: bool });

const jamTransport = object({
  state: oneOf<TransportState>('stopped', 'countIn', 'playing', 'recording', 'waiting'),
  at: number(),
  tick,
  tempo: number(1, 1000),
  timeSig,
  cycle,
  run: whole(),
});
export type JamTransport = Readonly<Checked<typeof jamTransport>>;

// ------------------------------------------------------------------------------------ the song

const points = list(object({ at: tick, value: number() }), 2 ** 17);
const note = object({ id, start: tick, len: tick, key: whole(0, 127), vel: whole(0, 127), string: whole(0, 6), bends: points, expr: points });
const notes = list(note, 2 ** 17);
const region = object({
  id,
  start: tick,
  len: tick,
  contentLen: tick,
  name: text(200),
  muted: bool,
  quantize: object({ grid: tick, strength: number(), swing: number() }),
  transpose: whole(-128, 127),
  notes,
});
const recording: Check<RecordingPreview | null> = orNull(object({ track: id, start: tick, notes }) as Check<RecordingPreview>);

/** `isPatch` is the core's own opinion about a sound. */
const trackWith = (isPatch: Check<unknown>) => object({ id, name: text(200), patch: isPatch, mix, regions: list(region, 2 ** 15) });

const projectHead = object({
  version: whole(),
  name: text(200),
  tempo: number(1, 1000),
  timeSig,
  cycle,
  metronome,
  masterVolume: number(0, 1),
  sections: list(object({ id, start: tick, name: text(200) }), 2 ** 10),
  nextId: whole(),
});

const guestView = object({
  canUndo: bool,
  canRedo: bool,
  undoLabel: text(200),
  recording,
  armed: maybe(id),
  tuner: maybe(bool),
});
export type GuestView = Readonly<{
  canUndo: boolean;
  canRedo: boolean;
  undoLabel: string;
  recording: RecordingPreview | null;
  armed?: number | null;
  tuner?: boolean | null;
}>;

/** What a guest keeps a copy of. */
export interface Song {
  readonly project: Project;
  readonly view: GuestView;
}

/**
 * Checks copies of a song. Parts that were checked before and are still the same object are not looked
 * at again, so a fader being dragged costs nothing in a long song.
 */
export function songCheck(isPatch: Check<unknown>): Check<Song> {
  const good = new WeakSet<object>();
  const once = (inner: Check<unknown>): Check<unknown> => (value): value is unknown => {
    if (typeof value !== 'object' || value === null) return false;
    if (good.has(value)) return true;
    if (!inner(value)) return false;
    good.add(value);
    return true;
  };
  const tracks = list(once(trackWith(once(isPatch))), 16);
  return (value): value is Song => {
    const { project, view } = (value ?? {}) as { project?: Project; view?: unknown };
    return projectHead(project) && tracks(project.tracks) && guestView(view);
  };
}

// ------------------------------------------------------------------------------------ changes

const step = any<string | number>(whole(0, 2 ** 24), text(100));
const path = list(step, 12);
export type Edit =
  | { op: 'set'; path: (string | number)[]; value: unknown }
  | { op: 'remove'; path: (string | number)[] }
  | { op: 'splice'; path: (string | number)[]; at: number; remove: number; insert: unknown[] };
const edit = tagged<Edit>('op', {
  set: object({ path, value: anything }),
  remove: object({ path }),
  splice: object({ path, at: whole(0, 2 ** 24), remove: whole(0, 2 ** 24), insert: list(anything, 2 ** 20) }),
});

const command = object({ type: text(40) });

/** The commands of a host that concern the song. Everything else a guest decides for themselves. */
const songCommands: Record<string, Check<unknown>> = {
  putTrack: object({ track: object({ id, patch: anything, mix, events: seqEvents }) }),
  removeTrack: object({ id }),
  setPatch: object({ id, patch: anything }),
  setEvents: object({ id, events: seqEvents }),
  setMix: object({ id, mix }),
  setMacro: object({ id, index: whole(0, 255), value: number(0, 1) }),
  setTempo: object({ bpm: number(1, 1000) }),
  setTimeSig: object({ sig: timeSig }),
  setCycle: object({ cycle }),
  setMetronome: object({ metronome }),
  setMaster: object({ volume: number(0, 1) }),
  panic: object({}),
};
/** Null for one that is about the song and broken. */
export function readCommands(commands: readonly unknown[]): EngineCmd[] | null {
  const read: EngineCmd[] = [];
  for (const cmd of commands) {
    const { type } = cmd as { type: string };
    if (!Object.hasOwn(songCommands, type)) continue;
    if (!songCommands[type]!(cmd)) return null;
    read.push(cmd as EngineCmd);
  }
  return read;
}

// ------------------------------------------------------------------------------------ messages

const change = object({ seq: whole(), by: whole(0, 15), cmds: list(command, 4096), edits: list(edit, 65_536) });
export type Change = Checked<typeof change>;

const ticket = text(200);
const refusal = object({ why: text(40), text: text(500) });
const closed = object({ why: text(40), text: text(500), comeBack: bool });

/** The song itself is checked by `songCheck`, which knows what was checked before. */
const welcome = object({
  protocol: whole(),
  you: whole(1, 15),
  ticket,
  players,
  settings: jamSettings,
  seq: whole(),
  project: anything,
  view: anything,
  transport: jamTransport,
});
export type Welcome = Checked<typeof welcome>;

export type HostMsg =
  | { type: 'waiting'; host: string }
  | ({ type: 'welcome' } & Welcome)
  | { type: 'players'; players: JamPlayer[]; settings: JamSettings }
  | { type: 'answer'; id: number; refused?: { why: string; text: string } | null }
  | ({ type: 'change' } & Change)
  | { type: 'transport'; transport: JamTransport }
  | { type: 'notes'; player: number; track: number; later: boolean; notes: PlayedNote[] }
  | { type: 'silence'; player: number }
  | { type: 'pong'; n: number; t0: number; t1: number; t2: number }
  | { type: 'closed'; why: string; text: string; comeBack: boolean };

const kinds = {
  waiting: object({ host: text(80) }),
  welcome,
  players: object({ players, settings: jamSettings }),
  answer: object({ id: whole(), refused: maybe(refusal) }),
  change,
  transport: object({ transport: jamTransport }),
  notes: object({ player: whole(1, 15), track: id, later: bool, notes: list(playedNote, 4096) }),
  silence: object({ player: whole(1, 15) }),
  pong: object({ n: whole(), t0: number(), t1: number(), t2: number() }),
  closed,
};
const hostMsg = tagged<HostMsg>('type', kinds);
const anyMsg = object({ type: text(40) });

/**
 * `unknown` is a kind of message only newer pages know, which is safe to pass over. Null is broken: the
 * two sides no longer understand each other.
 */
export function readHostMsg(data: unknown): HostMsg | 'unknown' | null {
  if (typeof data !== 'string' || data.length > LONGEST_MESSAGE) return null;
  try {
    const message: unknown = JSON.parse(data);
    if (hostMsg(message)) return message;
    return anyMsg(message) && !Object.hasOwn(kinds, message.type) ? 'unknown' : null;
  } catch {
    return null;
  }
}

export interface Hello {
  protocol: number;
  secret: string;
  name: string;
  /** `Patch::id` of the sound they would like. */
  sound: string | null;
  app: string;
  makesSound: boolean;
  ticket: string | null;
  /** True when pairing as a companion controller instead of a player. */
  controller?: boolean;
}

export type GuestMsg =
  | ({ type: 'hello' } & Hello)
  | { type: 'wish'; id: number; action: Action }
  /** `run` is the one of the transport their player was hearing. */
  | { type: 'notes'; track: number; notes: PlayedNote[]; run?: number }
  | { type: 'ping'; n: number; t0: number; link: { delayMs: number; jitterMs: number } | null }
  | { type: 'makesSound'; on: boolean }
  | { type: 'leave' };

