/**
 * The host's song in this guest's own engine: loading it, keeping it as the host has it, and this
 * guest's own choices on top, which are nobody else's business: the volume and the click.
 */
import type { EngineCmd, Metronome, Project } from '../model';
import type { ToEngine } from '../protocol';
import { decode, encode, type Bytes } from '../wasm';

/** This guest's own, for as long as they are here. */
export interface OwnChoices {
  masterVolume?: number;
  metronome?: Metronome;
}

type Load = Extract<EngineCmd, { type: 'load' }>;

export class SongPlayer {
  #own: OwnChoices = {};
  #send: (message: ToEngine, transfer?: Transferable[]) => void;
  /** Turns a song into commands for an engine that knows nothing. Null when it cannot be read. */
  #compile: (project: Project) => Bytes | null;
  #bpm = 120;
  #click: Metronome | null = null;
  #recording = false;

  constructor(
    compile: (project: Project) => Bytes | null,
    send: (message: ToEngine, transfer?: Transferable[]) => void,
  ) {
    this.#compile = compile;
    this.#send = send;
  }

  /** The tempo of the song as the engine has it. */
  get bpm(): number {
    return this.#bpm;
  }

  /** Everything, for an engine that has just begun. False when the song makes no sense. */
  load(project: Project, armed: number | null): boolean {
    const load = this.#compiled(project);
    if (!load) return false;
    this.#bpm = load.project.tempo;
    this.#click = project.metronome;
    const all = { ...load.project, armed, masterVolume: this.#own.masterVolume ?? project.masterVolume };
    this.tell([{ type: 'load', project: { ...all, metronome: this.#clickNow() } }]);
    return true;
  }

  /** Go over to another state of the song without stopping. Tracks that are the same are left alone. */
  replace(before: Project, after: Project): boolean {
    const load = this.#compiled(after);
    if (!load) return false;
    const { tempo, timeSig, cycle, metronome, masterVolume, tracks } = load.project;
    const gone = before.tracks.filter(({ id }) => !tracks.some((track) => track.id === id));
    const old = new Map(before.tracks.map((track) => [track.id, track]));
    const different = after.tracks.filter((track) => !isSame(old.get(track.id), track)).map(({ id }) => id);
    this.change([
      ...gone.map(({ id }): EngineCmd => ({ type: 'removeTrack', id })),
      { type: 'setTempo', bpm: tempo },
      { type: 'setTimeSig', sig: timeSig },
      { type: 'setCycle', cycle },
      { type: 'setMetronome', metronome },
      { type: 'setMaster', volume: masterVolume },
      ...tracks.filter(({ id }) => different.includes(id)).map((track): EngineCmd => ({ type: 'putTrack', track })),
    ]);
    return true;
  }

  /** What the host's own engine was told. */
  change(commands: readonly EngineCmd[]): void {
    const mine: EngineCmd[] = [];
    for (const command of commands) {
      if (command.type === 'setTempo') this.#bpm = command.bpm;
      if (command.type === 'setMetronome') {
        this.#click = command.metronome;
        mine.push({ type: 'setMetronome', metronome: this.#clickNow() });
      } else if (command.type !== 'setMaster' || this.#own.masterVolume === undefined) mine.push(command);
    }
    this.tell(mine);
  }

  choose(own: OwnChoices): void {
    this.#own = own;
    const { masterVolume: volume } = own;
    if (volume !== undefined) this.tell([{ type: 'setMaster', volume }]);
    if (own.metronome) this.tell([{ type: 'setMetronome', metronome: this.#clickNow() }]);
  }

  /** The engine here only ever plays along, so it has to be told when a click for recording is due. */
  hostRecords(recording: boolean): void {
    if (recording === this.#recording) return;
    this.#recording = recording;
    if (this.#click) this.tell([{ type: 'setMetronome', metronome: this.#clickNow() }]);
  }

  tell(commands: readonly EngineCmd[]): void {
    if (commands.length === 0) return;
    const json = encode(JSON.stringify(commands));
    this.#send({ type: 'foreignCommands', json }, [json.buffer]);
  }

  #clickNow(): Metronome {
    const click = this.#own.metronome ?? this.#click!;
    return { ...click, on: click.on || (this.#recording && click.onWhileRecording) };
  }

  #compiled(project: Project): Load | null {
    const json = this.#compile(project);
    if (!json) return null;
    const load = (JSON.parse(decode(json)) as EngineCmd[]).find((command) => command.type === 'load');
    // The host's commands name tracks by number, so the numbers have to be the same.
    const same = load?.project.tracks.every(({ id }, i) => id === project.tracks[i]?.id);
    return load && same && load.project.tracks.length === project.tracks.length ? load : null;
  }
}

/** Equal all the way down, whatever the order of the fields. For JSON only. */
export function isSame(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const [mine, yours] = [Object.entries(a), Object.keys(b)];
  return mine.length === yours.length && mine.every(([key, value]) => Object.hasOwn(b, key) && isSame(value, (b as Record<string, unknown>)[key]));
}
