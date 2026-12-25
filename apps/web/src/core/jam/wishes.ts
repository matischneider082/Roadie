/**
 * What this guest asks of the host's session, and the few things that need not wait for the answer.
 *
 * Dragging sends the last position twenty times a second and skips those in between. Turning a knob or
 * a fader of one's own track, or a pedal, is heard and shown at once. If the host refuses it, or never says
 * anything about it, it goes back.
 */
import type { Action, EngineCmd, Note, Project, Track } from '../model';
import { roundWhole } from '../session';
import { isSame } from './player';

const EVERY_MS = 50;
/** An accepted change is on its way. When it has not come by then, the host decided otherwise. */
const SETTLE_MS = 1000;
/** No word about it for this long: it was lost, or passed over because too much came at once. */
const ANSWER_MS = 4000;
const CLOSE = 1e-4;

/** The host takes this many notes in one wish, and hangs up on a message of more than 256 KB. */
const MOST_NOTES = 4096;
const MOST_BYTES = 200 * 1024;
/** Beyond this the host would call it a flood. */
const MOST_PORTIONS = 12;
/** The host lets about a megabyte a second pass. */
const BYTES_PER_MS = 700;

/** What a drag moves. Of several actions with the same key, only the last matters. */
function dragKey(action: Action): string | null {
  switch (action.type) {
    case 'setMacro':
      return `macro ${action.track} ${action.index}`;
    case 'setMix':
      return `mix ${action.track}`;
    case 'setSound':
      return `sound ${action.track}`;
    case 'setTempo':
    case 'setMaster':
    case 'setCycle':
    case 'setMetronome':
    case 'seek':
      return action.type;
    case 'moveRegion':
    case 'resizeRegion':
    case 'trimRegionStart':
    case 'quantizeRegion':
      return `${action.type} ${action.region}`;
    case 'updateNotes':
      return `notes ${action.region} ${action.notes.map((note) => note.id).join()}`;
    default:
      return null;
  }
}

/** Dragging produces fractions of a tick, which the host's computer would not understand. */
export const rounded = (action: Action): Action => JSON.parse(JSON.stringify(action, roundWhole)) as Action;

/** At most what a note takes as text. */
const noteBytes = ({ bends, expr }: Note): number => 160 + 48 * (bends.length + expr.length);

const sizeOf = (action: Action): number => {
  if (action.type === 'updateNotes') return action.notes.reduce((sum, note) => sum + noteBytes(note), 0);
  return action.type === 'deleteNotes' ? action.notes.length * 11 : 0;
};

/** The same in portions the host will take, or null when it is too much altogether. */
export function portions(action: Action): Action[] | null {
  if (action.type !== 'updateNotes' && action.type !== 'deleteNotes') return [action];
  if (action.notes.length <= MOST_NOTES && sizeOf(action) <= MOST_BYTES) return [action];
  const parts: Action[] =
    action.type === 'updateNotes'
      ? divided(action.notes, noteBytes).map((notes) => ({ ...action, notes }))
      : divided(action.notes, () => 11).map((notes) => ({ ...action, notes }));
  const isPossible = parts.length <= MOST_PORTIONS && parts.every((part) => sizeOf(part) <= MOST_BYTES);
  return isPossible ? parts : null;
}

function divided<T>(items: readonly T[], bytesOf: (item: T) => number): T[][] {
  const parts: T[][] = [];
  let bytes = Infinity;
  for (const item of items) {
    const more = bytesOf(item);
    if (bytes + more > MOST_BYTES || parts.at(-1)!.length >= MOST_NOTES) {
      parts.push([]);
      bytes = 0;
    }
    parts.at(-1)!.push(item);
    bytes += more;
  }
  return parts;
}

/** Something of one's own track that is safe to do before the host has said yes. */
type Harmless = Extract<Action, { type: 'setMacro' | 'setMix' | 'setSound' }>;

export const isHarmless = (action: Action, mine: number | null): action is Harmless =>
  mine !== null && /^set(Macro|Mix|Sound)$/.test(action.type) && (action as Harmless).track === mine;

interface Early {
  /** The last wish about it. */
  id: number;
  action: Harmless;
  since: number;
  acceptedAt: number | null;
}

interface Portion {
  id: number;
  action: Action;
}

export class Wishes {
  /** Goes up whenever `ahead` may have something different to say. */
  version = 0;
  #send: (id: number, action: Action) => void;
  #ids = 0;
  /** The latest position of every drag that waits for its turn, the one that moved last at the end. */
  #waiting = new Map<string, Portion[]>();
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** When each of them may be sent again. Several fingers share what the host lets pass. */
  #next = new Map<string, number>();
  #early = new Map<string, Early>();
  #lost = false;

  constructor(send: (id: number, action: Action) => void) {
    this.#send = send;
  }

  /**
   * Ask for it. With `early` it counts as done until the host says otherwise. False when it is more than the
   * host would take, and then nothing was asked.
   */
  wish(action: Action, early = false): boolean {
    const parts = portions(action)?.map((part): Portion => ({ id: ++this.#ids, action: part }));
    if (!parts) return false;
    const key = dragKey(action);
    const now = performance.now();
    if (early && key) {
      // The latest goes last, since a sound also says where its knobs are.
      this.#early.delete(key);
      this.#early.set(key, { id: this.#ids, action: action as Harmless, since: now, acceptedAt: null });
      this.version++;
    }
    if (!key) {
      this.#flush();
      for (const { id, action: part } of parts) this.#send(id, part);
      return true;
    }
    this.#waiting.delete(key);
    this.#waiting.set(key, parts);
    const pause = (this.#next.get(key) ?? 0) - now;
    if (pause <= 0) this.#flush();
    else this.#timer ??= setTimeout(() => this.#flush(), pause);
    return true;
  }

  #flush(): void {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    if (this.#waiting.size === 0) return;
    const [keys, parts] = [[...this.#waiting.keys()], [...this.#waiting.values()].flat()];
    this.#waiting.clear();
    const now = performance.now();
    for (const [key, at] of this.#next) if (at <= now) this.#next.delete(key);
    const bytes = parts.reduce((sum, { action }) => sum + sizeOf(action), 0);
    const fingers = new Set([...this.#next.keys(), ...keys]).size;
    const pause = Math.max(EVERY_MS * fingers, bytes / BYTES_PER_MS);
    for (const key of keys) this.#next.set(key, now + pause);
    for (const { id, action } of parts) this.#send(id, action);
  }

  /** The host has decided. Returns like `settle`. */
  answered(id: number, refused: boolean, truth: Project): EngineCmd[] | null {
    for (const [key, early] of this.#early) {
      if (early.id !== id) continue;
      if (refused) {
        this.#early.delete(key);
        this.version++;
        return commandsOf(early.action, truth);
      }
      early.acceptedAt = performance.now();
    }
    return this.settle(truth);
  }

  /**
   * Go over to the host's song where it has caught up. Returns what to tell the engine, so that it is as
   * the host has it, or null when nothing is different.
   */
  settle(truth: Project): EngineCmd[] | null {
    const now = performance.now();
    const over: Harmless[] = [];
    for (const [key, { action, since, acceptedAt }] of this.#early) {
      if (acceptedAt === null ? now - since <= ANSWER_MS : now - acceptedAt <= SETTLE_MS && !isDone(action, truth)) continue;
      if (acceptedAt === null) this.#lost = true;
      this.#early.delete(key);
      over.push(action);
    }
    if (over.length === 0) return null;
    this.version++;
    return over.flatMap((action) => commandsOf(action, truth));
  }

  /** True once after something went back because no answer came. */
  takeLost(): boolean {
    const lost = this.#lost;
    this.#lost = false;
    return lost;
  }

  /**
   * The host's own idea of something that is being turned here: an older position, on its way back. It is
   * heard once this guest lets go.
   */
  overrules(command: EngineCmd): boolean {
    return [...this.#early.values()].some(({ action }) => {
      if (!('id' in command) || command.id !== action.track) return false;
      if (action.type === 'setMix') return command.type === 'setMix';
      if (action.type === 'setSound') return command.type === 'setPatch' || command.type === 'setMacro';
      return command.type === 'setMacro' && command.index === action.index;
    });
  }

  /** The song as it will be, for the screen. The same object when nothing was done early. */
  ahead(project: Project): Project {
    if (this.#early.size === 0) return project;
    const actions = [...this.#early.values()].map(({ action }) => action);
    const tracks = project.tracks.map((track) => actions.filter((a) => a.track === track.id).reduce(apply, track));
    return { ...project, tracks };
  }

  /** The same for the engine, to be sent after anything that may have overwritten it. */
  commands(): EngineCmd[] {
    return [...this.#early.values()].map(({ action }) => commandFor(action));
  }

  /** The connection is gone, and with it whatever was asked. Returns what to tell the engine. */
  forget(truth: Project): EngineCmd[] {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    this.#waiting.clear();
    const over = [...this.#early.values()].flatMap(({ action }) => commandsOf(action, truth));
    this.#early.clear();
    this.version++;
    return over;
  }
}

function apply(track: Track, action: Harmless): Track {
  if (action.type === 'setMix') return { ...track, mix: action.mix };
  if (action.type === 'setSound') return { ...track, patch: action.patch };
  const macros = track.patch.macros.map((value, i) => (i === action.index ? action.value : value));
  return { ...track, patch: { ...track.patch, macros: macros as Track['patch']['macros'] } };
}

function commandFor(action: Harmless): EngineCmd {
  switch (action.type) {
    case 'setMix':
      return { type: 'setMix', id: action.track, mix: action.mix };
    case 'setSound':
      return { type: 'setPatch', id: action.track, patch: action.patch };
    case 'setMacro':
      return { type: 'setMacro', id: action.track, index: action.index, value: action.value };
  }
}

/** What the action is about, as the host has it. */
function commandsOf(action: Harmless, truth: Project): EngineCmd[] {
  const track = truth.tracks.find(({ id }) => id === action.track);
  if (!track) return [];
  if (action.type === 'setMix') return [{ type: 'setMix', id: track.id, mix: track.mix }];
  if (action.type === 'setSound') return [{ type: 'setPatch', id: track.id, patch: track.patch }];
  const value = track.patch.macros[action.index];
  return value === undefined ? [] : [{ type: 'setMacro', id: track.id, index: action.index, value }];
}

function isDone(action: Harmless, truth: Project): boolean {
  const track = truth.tracks.find(({ id }) => id === action.track);
  if (!track) return true;
  if (action.type === 'setMacro') return Math.abs((track.patch.macros[action.index] ?? 0) - action.value) < CLOSE;
  if (action.type === 'setSound') return isSame(track.patch, action.patch);
  const { volume, pan, mute, solo } = action.mix;
  const { mix } = track;
  return Math.abs(mix.volume - volume) < CLOSE && Math.abs(mix.pan - pan) < CLOSE && mix.mute === mute && mix.solo === solo;
}
