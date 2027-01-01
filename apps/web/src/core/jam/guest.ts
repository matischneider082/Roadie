/**
 * A `Studio` whose song lives on somebody else's computer. The interface uses it like any other.
 *
 *     host --welcome, change--> song (this page's copy) --> view
 *                               SongPlayer ---------------> this guest's own engine
 *     host --transport--------> Follower, which keeps that engine at the host's position
 *     host --notes------------> the engine, as notes of another player
 *     guitar, fingers --------> the engine at once, and from there to the host
 *     dispatch ---------------> a wish to the host; harmless ones are done here before the answer
 *
 * A browser that offers no AudioWorklet, as on a plain http address, is a silent instrument: fingers go
 * to the host as notes and are heard there. Nothing here reads or writes this person's own songs.
 */
import { AudioHost, momentOfEvent, type AudioState } from '../audio';
import { Ai, type AiStage } from '../ideas';
import type { InstrumentState } from '../instruments';
import { MidiInputs, type MidiLink } from '../midi';
import type { Action, Bypass, Catalog, EngineCmd, EngineEvent, EngineStatus, Project, RemoteCommand, SessionView, Track } from '../model';
import { Playhead } from '../playhead';
import { packMidi } from '../protocol';
import { CoreCrash, PREVIEW_TOUCH, SessionCore } from '../session';
import type { Study } from '../harmony';
import { emptyStatus, readStatus } from '../status';
import type { SavedSong } from '../storage';
import type { StudioShape } from '../studio';
import { TunerHost, type TunerSource } from '../tuner';
import { decode, type Bytes } from '../wasm';
import { takeInvitation, type Entry } from './address';
import { applyEdits } from './copy';
import { Follower } from './follower';
import { granted, mayDo, type Jam } from './index';
import { borrowStorage } from './isolate';
import { HOST_ID, readCommands, songCheck, type Change, type JamPlayer, type PlayedNote, type Song, type Welcome } from './messages';
import { essential, HeldGuestNotes, NoteSender, performed, SilentInstrument, Strokes } from './playing';
import { isSame, SongPlayer, type OwnChoices } from './player';
import { advance, ticksBetween, ticksPerMs } from './position';
import { SpeakerClock } from './speaker';
import { Visit, type OpenSocket } from './visit';
import { isHarmless, rounded, Wishes } from './wishes';
import * as words from './words';

const PORT_KEY = 'roadie.port';
const NAMELESS = 'The host';
/** How often the screen follows the host while no engine does it. */
const TICKER_MS = 33;
/** The same advice again after this long at the earliest. */
const ADVICE_EVERY_MS = 6000;

/**
 * Browsers offer it on secure pages only. Elsewhere `AudioWorkletNode` may well be there, but not the way
 * to get code into it.
 */
const canMakeSound = (): boolean => typeof AudioContext === 'function' && 'audioWorklet' in AudioContext.prototype;

/** What the interface reads while this page has no sound or MIDI of its own: nothing is missing, and nothing can be started. */
const NO_AUDIO: AudioState = { state: 'running' };
const NO_MIDI: MidiLink = { state: 'unsupported', message: words.NO_GUITAR, ports: [] };

/** A footswitch of the pedalboard. The host's own pedals are not a guest's to press, but their sound is. */
const stomp = (part: keyof Bypass) => ({ id, patch }: Track): Action => {
  const bypass = { ...patch.bypass, [part]: !patch.bypass[part] };
  return { type: 'setSound', track: id, patch: { ...patch, bypass } };
};

/** What the fret remote and the keys do in somebody else's song, on the track that is on the screen. */
const REMOTE: Partial<Record<RemoteCommand, (track: Track, view: SessionView) => Action>> = {
  record: () => ({ type: 'toggleRecord' }),
  playStop: () => ({ type: 'playStop' }),
  undo: () => ({ type: 'undo' }),
  rewind: () => ({ type: 'rewind' }),
  nextTrack: () => ({ type: 'armNeighbour', offset: 1 }),
  prevTrack: () => ({ type: 'armNeighbour', offset: -1 }),
  tuner: (_, { tuner }) => ({ type: 'setTuner', open: !tuner }),
  toggleClick: (_, { project: { metronome } }) => ({ type: 'setMetronome', metronome: { ...metronome, on: !metronome.on } }),
  toggleCycle: (_, { project: { cycle } }) => ({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } }),
  stomp1: stomp('leveler'),
  stomp2: stomp('dirt'),
  stomp3: stomp('amp'),
  stomp4: stomp('motion'),
  stomp5: stomp('echo'),
  stomp6: stomp('space'),
};

interface Touch {
  key: number;
  vel: number;
  string: number;
  semis: number;
}

export class GuestStudio implements StudioShape {
  readonly practice = null;
  readonly catalog: Catalog;
  view: SessionView;
  readonly status: EngineStatus = emptyStatus();
  audio: AudioState = NO_AUDIO;
  link: MidiLink = NO_MIDI;
  said = 0;
  jam: Jam;
  readonly tuner: TunerHost;
  readonly ai: Ai;
  readonly live = null;

  #module: WebAssembly.Module;
  /** Turns songs into commands, names chords, and knows this guest's guitar. Its own song is of no interest. */
  #desk: SessionCore;
  #isSong: ReturnType<typeof songCheck>;
  /** As the host has it. Null until let in. */
  #song: Song | null = null;
  #revision = 1;
  /** What `#refresh` last made of the host's song, so that it is made anew only when it has to be. */
  #shown: { from: Project; version: number; project: Project } | null = null;
  /** The volume and the click this guest has chosen for themselves. */
  #own: OwnChoices = {};
  #notice: string | null = null;
  #adviceAt = -Infinity;
  /** Something was asked for since the last drag ended. */
  #dragging = false;
  /** The track on the screen when it is not this guest's own. */
  #looking: number | null = null;
  /** The sounds of the song that is pinned on this screen, and the one to come back to. As `SoundRow` in crates/rh-session. */
  #row: { presets: readonly string[]; last: number } = { presets: [], last: 0 };
  /** What the engine and the host were told about this guest. */
  #armed: number | null = null;
  #soundTold = false;

  #visit: Visit;
  #wishes: Wishes;
  #player: SongPlayer;
  #follower: Follower;
  #speaker = new SpeakerClock();
  #silent: SilentInstrument;
  #strokes = new Strokes();
  #sender = new NoteSender((notes, run) => this.#sendNotes(notes, run));
  #audio: AudioHost | null = null;
  /** An engine is listening, though perhaps not sounding yet. */
  #hasEngine = false;
  /** It did not take something in, so it no longer has the song that is on the screen. */
  #engineAstray = false;
  #midi: MidiInputs | null = null;
  #playhead = new Playhead();
  #touches = new Map<number, Touch>();
  #heldGuests = new HeldGuestNotes();
  #listeners = new Set<() => void>();
  #ticker: ReturnType<typeof setInterval>;
  #giveBackStorage: () => void;

  constructor(module: WebAssembly.Module, entry: Entry, open?: OpenSocket) {
    this.#giveBackStorage = borrowStorage();
    this.#module = module;
    this.#desk = this.#newDesk();
    this.catalog = this.#desk.catalog();
    this.#isSong = songCheck((patch): patch is unknown => this.#understands(patch));
    // They hear the host's speakers, so what the host said last is what they hear.
    this.#silent = new SilentInstrument((ev) => {
      this.#play([{ tick: this.#follower.positionAt(performance.now()), ev }], this.#follower.transport?.run);
    });
    this.#player = new SongPlayer(
      (project) => this.#onDesk((desk) => desk.dispatch({ type: 'loadProject', json: JSON.stringify(project) })) ?? null,
      (message, transfer) => this.#audio?.send(message, transfer),
    );
    this.#wishes = new Wishes((id, action) => void this.#visit.send({ type: 'wish', id, action }));
    if (!entry.controller) this.#plugIn();
    this.tuner = new TunerHost(module);
    this.tuner.subscribe(() => this.#changed());
    this.ai = new NoAi(module, {
      view: () => this.view,
      dispatch: (action) => this.dispatch(action),
      notify: (notice) => this.#notify(notice),
    });
    this.#visit = this.#newVisit(entry, open);
    this.#follower = new Follower({
      clock: this.#visit.clock,
      speaker: this.#speaker,
      bpm: () => this.#player.bpm,
      send: (message) => this.#audio?.send(message),
    });
    this.view = this.#desk.view;
    this.jam = this.#jamNow();
    this.#refresh();
    this.#ticker = setInterval(() => this.#tick(), TICKER_MS);
    window.addEventListener('hashchange', this.#otherLink);
    this.#visit.begin();
  }

  // ------------------------------------------------------------------ parts

  #newDesk(): SessionCore {
    const desk = new SessionCore(this.#module);
    desk.dispatch({ type: 'newProject', template: 'empty' });
    return desk;
  }

  #newAudio(): AudioHost {
    return new AudioHost(this.#module, {
      ready: () => this.#engineReady(),
      tick: (events, status, at) => this.#engineTick(events, status, at),
      lost: () => {
        this.#hasEngine = false;
        this.#speaker.reset();
      },
      change: (audio) => {
        this.audio = audio;
        this.#tellAboutSound();
        this.#jamChanged();
      },
      instrumentReady: (id) => this.#rebuild(id),
      instrumentsChanged: () => this.#changed(),
      idle: () => this.status.state === 'stopped' && this.status.voices === 0 && this.#touches.size === 0,
      // The address of a session is never used again, so nothing is kept for it.
      keepInstruments: false,
      refused: (reason) => {
        this.#engineAstray = true;
        this.#visit.repair(`the engine refused: ${reason}`);
      },
    });
  }

  #newMidi(): MidiInputs {
    return new MidiInputs(
      {
        message: (status, data1, data2, at) => {
          const kind = status & 0xf0;
          if (kind === 0x90 || kind === 0x80) {
            const key = data1 + this.#desk.view.input.transpose;
            this.#strokes.add(key, kind === 0x90 && data2 > 0, momentOfEvent(at));
          }
          this.#audio?.send(packMidi(status, data1, data2), undefined, at);
        },
        lost: () => this.#audio?.send({ type: 'midiLost' }),
        change: (link) => {
          this.link = link;
          this.#changed();
        },
      },
      localStorage.getItem(PORT_KEY) ?? undefined,
    );
  }

  #newVisit(entry: Entry, open?: OpenSocket): Visit {
    return new Visit(
      entry,
      {
        welcome: (welcome) => this.#welcome(welcome),
        change: (change) => this.#change(change),
        transport: (transport) => {
          this.#follower.hostSays(transport);
          this.#player.hostRecords(transport.state === 'recording');
        },
        notes: (player, track, notes, later) => {
          const commands = this.#heldGuests.hear(player, track, notes, later, (tick) => this.#age(tick));
          if (this.#hasEngine) this.#player.tell(commands);
        },
        silence: (player) => {
          this.#heldGuests.silence(player);
          if (this.#hasEngine) this.#player.tell([{ type: 'guestLeft', player }]);
        },
        answer: (id, refused) => this.#answered(id, refused),
        changed: () => this.#visitChanged(),
        introduction: () => {
          this.#soundTold = this.#soundsHere;
          return { makesSound: this.#soundTold, controller: this.#visit.controller };
        },
      },
      open,
    );
  }

  // ------------------------------------------------------------------ state

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  get instruments(): ReadonlyMap<string, InstrumentState> {
    return this.#audio?.instruments.states ?? new Map();
  }

  playheadTick(): number {
    const now = performance.now();
    if (!this.#engineRuns) return this.#follower.positionAt(now);
    const { tempo, cycle } = this.view.project;
    return this.#playhead.read(this.status, tempo, cycle, now / 1000);
  }

  /** True when admitted as a companion controller (or knocking as one before admission). */
  get #isController(): boolean {
    return this.#me ? this.#me.rights === 'control' : this.#visit.controller;
  }

  /** Notes of this guest sound in this browser, or will after the next tap. Controllers stay silent. */
  get #soundsHere(): boolean {
    return !this.#isController && this.#audio !== null && this.audio.state !== 'failed';
  }
  get #engineRuns(): boolean {
    return this.#audio !== null && this.audio.state === 'running';
  }
  get #me(): JamPlayer | null {
    return this.#visit.players.find(({ id }) => id === this.#visit.me) ?? null;
  }

  /** What to call the host. One without a name says "The host", which is no name to put into a sentence. */
  get #host(): string | null {
    const { host } = this.#visit;
    return host === NAMELESS ? null : host;
  }

  #jamNow(): Jam {
    const { state, message, why, name, players, settings, clock } = this.#visit;
    const host = this.#host;
    const me = this.#me;
    return {
      state,
      message: message && words.byName(message, host),
      why,
      host,
      name,
      me,
      players,
      settings,
      rights: me?.rights ?? settings.rights,
      may: mayDo(state, me, settings),
      granted: granted(me, settings),
      delay: clock.delay === null ? null : Math.round(clock.delay),
      mode: me?.later ? 'oneLoopLater' : 'rightAway',
      sound: this.#soundsHere ? 'here' : 'atTheHost',
      controller: this.#isController,
      canAsk: this.#visit.canAsk,
      hasLink: this.#visit.hasLink,
      ...(this.#visit.canAsk && { draft: this.#draft }),
      join: this.#join,
      leave: this.#leave,
    };
  }

  #draft = (name: string, options?: { controller?: boolean }): void => {
    // Whoever is not going to be a controller after all wants to know where they will be heard.
    if (options?.controller === false) this.#plugIn();
    this.#visit.draft(name, options);
  };
  #join = (name: string, options?: { controller?: boolean }): void => {
    const asController = options?.controller ?? this.#visit.controller;
    if (!asController) {
      this.#plugIn();
      // This is a tap, which is what browsers want before they allow sound.
      void this.start();
    }
    this.#visit.join(name, { controller: asController });
  };
  #leave = (): void => this.#visit.leave();

  /** Sound and MIDI of this browser. False when they are there already, or it has none to offer. */
  #plugIn(): boolean {
    if (this.#audio || !canMakeSound()) return false;
    this.#audio = this.#newAudio();
    this.audio = this.#audio.state;
    this.#midi = this.#newMidi();
    this.link = this.#midi.link;
    return true;
  }

  /** And without them again. Where the host's song is stays known: this page may be an instrument again in a moment. */
  #unplug(): void {
    if (!this.#audio) return;
    this.#touches.clear();
    this.#midi?.dispose();
    this.#audio.dispose();
    this.#midi = this.#audio = null;
    this.#hasEngine = false;
    this.audio = NO_AUDIO;
    this.link = NO_MIDI;
    Object.assign(this.status, emptyStatus());
  }

  /** The host decides who plays, who listens and who only controls their rig, and may change their mind at any time. */
  #fitToRole(): void {
    if (this.#isController) return this.#unplug();
    if (!this.#me || !this.#plugIn()) return;
    this.#askForInstruments();
    // No tap came with this. Where the browser insists on one, the next one brings the sound.
    void this.#midi?.connectIfAllowed();
    void this.#audio?.start();
  }

  // ------------------------------------------------------------------ doing things

  dispatch(action: Action): void {
    this.#notice = null;
    this.#do(action);
    this.#refresh();
  }

  #do(action: Action): void {
    const never = words.whyNever(action);
    if (never) return this.#say(never);
    // Companion controllers forward rig, track arming, tuner, click and remote actions straight to the host.
    if (this.#me?.rights === 'control') {
      switch (action.type) {
        case 'setInput':
          return this.#mine(action);
        case 'setMaster':
          return this.#choose({ masterVolume: Math.min(1, Math.max(0, action.volume || 0)) });
        default:
          return this.#ask(action);
      }
    }
    switch (action.type) {
      case 'setInput':
      case 'setTuner':
        return this.#mine(action);
      case 'setSoundRow':
        this.#row = { presets: action.presets, last: 0 };
        return;
      case 'setMaster':
        return this.#choose({ masterVolume: Math.min(1, Math.max(0, action.volume || 0)) });
      case 'setMetronome':
        return this.#choose({ metronome: action.metronome });
      case 'armTrack':
        return this.#look(action.track);
      case 'armNeighbour':
        return this.#look(this.#neighbour(action.offset));
      case 'runRemote':
        return this.#remote(action.command);
      default:
        this.#ask(action);
    }
  }

  #ask(action: Action): void {
    // Every finger that is lifted says so. The host only cares when it had moved something.
    const over = action.type === 'endGesture';
    const mayAct = this.#mayPlay || this.#mayControl;
    if (over && !(this.#dragging && mayAct)) return;
    if (this.#visit.state !== 'joined') return this.#say(words.NOT_CONNECTED);
    if (action.type === 'setMix' && !this.jam.may.song && !this.#mayControl && this.#wouldSolo(action.track, action.mix.solo)) {
      return this.#say(words.SOLO);
    }
    this.#dragging = !over;
    const earlyTarget = this.#mayControl ? ('track' in action ? action.track : null) : (this.#me?.track ?? null);
    const early = isHarmless(action, earlyTarget) && mayAct;
    if (!this.#wishes.wish(this.#tidied(action), early)) return this.#say(words.TOO_MUCH);
    if (early) this.#player.tell(this.#wishes.commands());
  }

  /** As the host will have it, so that this page knows its own wish again when it comes back. */
  #tidied(action: Action): Action {
    if (action.type !== 'setSound') return rounded(action);
    return { ...action, patch: this.#onDesk((desk) => desk.sanitize(action.patch)) ?? action.patch };
  }

  #remote(command: RemoteCommand): void {
    const track = this.view.project.tracks.find(({ id }) => id === this.view.armed);
    if (!track) return;
    const action =
      command === 'nextSound' ? this.#stepSound(track, 1)
      : command === 'prevSound' ? this.#stepSound(track, -1)
      : REMOTE[command]?.(track, this.view);
    if (action) this.#do(action);
  }

  /** Round and round the parts of the pinned song, and back to the last one from any other sound. Drummers keep to drums. */
  #stepSound({ id, patch }: Track, offset: 1 | -1): Action {
    const { presets } = this.#row;
    const here = presets.indexOf(patch.id);
    if (here >= 0) this.#row.last = (here + offset + presets.length) % presets.length;
    const preset = patch.category === 'drums' ? undefined : presets[this.#row.last];
    return preset === undefined ? { type: 'stepPreset', track: id, offset } : { type: 'setPreset', track: id, preset };
  }

  #wouldSolo(track: number, solo: boolean): boolean {
    return this.#song?.project.tracks.some(({ id, mix }) => id === track && mix.solo !== solo) ?? false;
  }

  /** Nobody else's business. */
  #choose(choice: OwnChoices): void {
    this.#own = { ...this.#own, ...choice };
    this.#player.choose(this.#own);
    this.#shown = null;
  }

  /** Settings of this guest's own guitar and tuner. */
  #mine(action: Action): void {
    const before = this.#desk.view;
    const commands = this.#onDesk((desk) => desk.dispatch(action));
    if (commands) this.#audio?.send({ type: 'commands', json: commands }, [commands.buffer]);
    const { input, tuner } = this.#desk.view;
    if (input !== before.input) this.tuner.configure({ tuning: input.tuning });
    if (tuner !== before.tuner) {
      if (!tuner) this.tuner.close();
      else if (!this.tuner.state.open) void this.tuner.open(this.tuner.state.source);
    }
  }

  /** Show another track. What is played stays on this guest's own. */
  #look(track: number | undefined): void {
    const found = this.#song?.project.tracks.find(({ id }) => id === track);
    if (!found) return;
    const mine = this.#me?.track ?? null;
    this.#looking = found.id === mine ? null : found.id;
    if (this.#looking !== null && mine !== null) this.#say(words.looksElsewhere(found.name));
  }

  #neighbour(offset: number): number | undefined {
    const tracks = this.#song?.project.tracks ?? [];
    const at = tracks.findIndex(({ id }) => id === this.view.armed);
    return tracks.at((at + offset) % (tracks.length || 1))?.id;
  }

  #answered(id: number, refused: string | null): void {
    if (!this.#song) return;
    const commands = this.#wishes.answered(id, refused !== null, this.#song.project);
    if (commands) this.#player.tell(commands);
    if (refused) this.#say(refused);
    if (commands || refused) this.#refresh();
  }

  // ------------------------------------------------------------------ sound and guitar

  start(): Promise<void> {
    void this.#midi?.connect();
    return this.#audio?.start() ?? Promise.resolve();
  }

  choosePort(id: string | null): void {
    // Into the copy that is forgotten with the page; see isolate.ts.
    if (id === null) localStorage.removeItem(PORT_KEY);
    else localStorage.setItem(PORT_KEY, id);
    this.#midi?.choose(id);
  }

  touchOn(id: number, key: number, vel: number, string = 0): void {
    this.#adviseWhoCannotPlay();
    // Auditions of the editor are for one's own ears only.
    if (!this.#soundsHere && id >= PREVIEW_TOUCH) return;
    if (!this.#soundsHere) return this.#silent.touchOn(id, key, vel, string);
    if (this.audio.state === 'off') void this.start();
    this.#touches.set(id, { key, vel, string, semis: 0 });
    if (id < PREVIEW_TOUCH) this.#strokes.add(key, true, performance.now());
    this.#audio?.send({ type: 'touchOn', id, key, vel, string });
  }
  touchBend(id: number, semis: number): void {
    this.#silent.touchBend(id, semis);
    const touch = this.#touches.get(id);
    if (!touch) return;
    touch.semis = semis;
    this.#audio?.send({ type: 'touchBend', id, semis });
  }
  touchOff(id: number): void {
    this.#silent.touchOff(id);
    const touch = this.#touches.get(id);
    if (!touch) return;
    this.#touches.delete(id);
    if (id < PREVIEW_TOUCH) this.#strokes.add(touch.key, false, performance.now());
    this.#audio?.send({ type: 'touchOff', id });
  }

  readonly demoIsPlaying = false;

  playDemo(): void {
    this.#notify(words.NO_DEMO);
  }
  stopDemo(): void {}

  get #mayPlay(): boolean {
    return this.jam.may.play;
  }

  get #mayControl(): boolean {
    return this.jam.may.control;
  }

  #adviseWhoCannotPlay(): void {
    if (this.#visit.state !== 'joined' || this.#mayPlay) return;
    const now = performance.now();
    if (now - this.#adviceAt < ADVICE_EVERY_MS) return;
    this.#adviceAt = now;
    this.#notify(this.#me?.muted ? words.MUTED : words.LISTENING);
  }

  // ------------------------------------------------------------------ tuner and theory

  openTuner(source: TunerSource = this.tuner.state.source, listen = true): void {
    if (this.#me?.rights === 'control') {
      if (!this.view.tuner) this.dispatch({ type: 'setTuner', open: true });
      return;
    }
    if (source === 'guitar' && this.audio.state === 'off') void this.start();
    void this.tuner.open(source, listen);
    if (!this.view.tuner) this.dispatch({ type: 'setTuner', open: true });
  }
  closeTuner(): void {
    this.dispatch({ type: 'setTuner', open: false });
  }
  lesson(study: Study) {
    const { tuning, transpose } = this.view.input;
    return this.#onDesk((desk) => desk.lesson(study, tuning, transpose)) ?? null;
  }
  feedback(study: Study, keys: number[]): string {
    return this.#onDesk((desk) => desk.feedback(study, keys, this.view.input.transpose)) ?? '';
  }
  chordName(keys: readonly number[]): string | null {
    return this.#onDesk((desk) => desk.chordName(keys)) ?? null;
  }
  placeOnNeck(key: number, nearFret = 5): { string: number; fret: number } | null {
    return this.#onDesk((desk) => desk.placeOnNeck(key, nearFret)) ?? null;
  }

  // ------------------------------------------------------------------ what only works at home

  /** Selections of the interface belong to a song by this name. */
  readonly currentSong = 'jam';
  readonly heldBack = null;
  readonly exporting = null;
  dropHeldBack(): void {}
  broke(): void {}
  goRound(): void {}

  styles(): never[] {
    return [];
  }
  understand(): null {
    return null;
  }
  // Templates and imported scores may never replace a live session.
  async replaceSong(): Promise<boolean> {
    this.#notify(words.HOSTS_SONG);
    return false;
  }
  // Guests cannot replace the host's song, including through the async Create control.
  async create(): Promise<boolean> {
    this.#notify(words.HOSTS_SONG);
    return false;
  }

  captureMix(): never {
    throw new Error(words.HOSTS_SONG);
  }

  roadie(): never[] {
    return [];
  }
  saveFile(): void {
    this.#notify(words.HOSTS_SONG);
  }
  exportMidi(): void {
    this.#notify(words.HOSTS_SONG);
  }
  exportWav(): Promise<void> {
    return Promise.reject(new Error(words.HOSTS_SONG));
  }
  exportTracks(): Promise<never> {
    return Promise.reject(new Error(words.HOSTS_SONG));
  }
  cancelExport(): void {}
  // Keep the guest outside the local library and leave the current view in place.
  async openFile(_file: File): Promise<boolean> {
    this.#notify(words.NO_SONGS);
    return false;
  }
  shareSounds(_ids: readonly string[] = []): void {
    this.#notify(words.NO_SONGS);
  }
  async importSounds(_file: File): Promise<void> {
    this.#notify(words.NO_SONGS);
  }
  async listSaved(): Promise<SavedSong[]> {
    return [];
  }
  // Keep the guest outside the local library and leave the current view in place.
  async openSaved(_id: string): Promise<boolean> {
    this.#notify(words.NO_SONGS);
    return false;
  }
  async deleteSaved(_id: string): Promise<void> {
    this.#notify(words.NO_SONGS);
  }

  /** The place in the session stays free for a while, as after a lost connection. */
  async dispose(): Promise<void> {
    clearInterval(this.#ticker);
    window.removeEventListener('hashchange', this.#otherLink);
    this.#visit.dispose();
    this.tuner.dispose();
    this.ai.dispose();
    this.#heldGuests.clear();
    this.#midi?.dispose();
    this.#audio?.dispose();
    this.#listeners.clear();
    this.#giveBackStorage();
  }

  // ------------------------------------------------------------------ the host's song

  #welcome({ project, view, transport }: Welcome): boolean {
    const song = { project, view };
    if (!this.#isSong(song)) return false;
    this.#fitToRole();
    const before = this.#song;
    const known = before !== null && isSame(before.project, song.project);
    if (!before) this.#looking = null;
    // The same song again keeps its parts, so that the screen has nothing to draw anew.
    this.#song = known ? { project: before.project, view: song.view } : song;
    const anew = before === null || this.#engineAstray;
    if (this.#hasEngine && (anew || !known)) {
      const loaded = anew ? this.#loadEngine() : this.#player.replace(before.project, song.project);
      if (!loaded) return false;
      this.#follower.tempoChanged();
    }
    this.#player.tell(this.#wishes.forget(song.project));
    // Whatever others were holding when the connection broke has ended long ago.
    this.#heldGuests.clear();
    this.#player.tell(this.#visit.players.map(({ id }): EngineCmd => ({ type: 'guestLeft', player: id })));
    this.#follower.hostSays(transport);
    this.#player.hostRecords(transport.state === 'recording');
    this.#askForInstruments();
    if (!before && !this.#soundsHere && !this.#isController) this.#say(words.silentHere(this.#host));
    return true;
  }

  #change({ cmds, edits }: Change): boolean {
    const before = this.#song;
    const commands = readCommands(cmds);
    if (!before || !commands) return false;
    let song: unknown;
    try {
      song = applyEdits<unknown>(before, edits);
    } catch (error) {
      console.warn('An edit does not fit the song', error);
      return false;
    }
    if (!this.#isSong(song)) return false;
    this.#song = song;
    this.#player.change(commands.filter((command) => !this.#wishes.overrules(command)));
    if (song.project.tempo !== before.project.tempo) this.#follower.tempoChanged();
    this.#player.tell(this.#wishes.settle(song.project) ?? []);
    this.#player.tell(this.#wishes.commands());
    if (song.project !== before.project) this.#askForInstruments();
    this.#refresh();
    return true;
  }

  /** This computer's core can read the sound. */
  #understands(patch: unknown): boolean {
    try {
      this.#desk.sanitize(patch as Track['patch']);
      return true;
    } catch (error) {
      if (error instanceof CoreCrash) this.#desk = this.#newDesk();
      return false;
    }
  }

  /** How long ago somebody heard this position, or null while the song stands still. */
  #age(tick: number): number | null {
    const { transport } = this.#follower;
    if (transport?.state !== 'playing' && transport?.state !== 'recording') return null;
    const { tempo: bpm, cycle, timeSig } = transport;
    const now = this.#follower.positionAt(performance.now());
    return ticksBetween(tick, now, { bpm, cycle, timeSig }) / ticksPerMs(bpm);
  }

  // ------------------------------------------------------------------ the engine

  #engineReady(): void {
    this.#hasEngine = true;
    this.#audio?.send({ type: 'eager' });
    this.#loadEngine();
    this.#player.tell(this.#heldGuests.commands());
    for (const [id, { key, vel, string, semis }] of this.#touches) {
      this.#audio?.send({ type: 'touchOn', id, key, vel, string });
      if (semis !== 0) this.#audio?.send({ type: 'touchBend', id, semis });
    }
  }

  #loadEngine(): boolean {
    this.#engineAstray = false;
    this.#follower.engineReset();
    this.#armed = this.#me?.track ?? null;
    const input: EngineCmd = { type: 'setInput', config: this.#desk.view.input };
    if (this.#song && !this.#player.load(this.#song.project, this.#armed)) return false;
    this.#player.tell([input, { type: 'setTuner', on: this.#desk.view.tuner }, ...this.#wishes.commands()]);
    return true;
  }

  #engineTick(events: Bytes | null, block: Float64Array | null, at: number): void {
    const now = performance.now();
    if (events) this.#hearMyself(JSON.parse(decode(events)) as EngineEvent[], at, now);
    // Bends that waited for company go now.
    else this.#play([]);
    if (!block) return;
    this.#visit.beat();
    this.#speaker.read(this.#audio?.heardNow() ?? null);
    readStatus(block, this.status);
    this.#follower.engineAt(this.status, at, now);
    this.#playhead.update(this.status.tick, now / 1000);
    this.tuner.hearGuitar(block);
    this.#showHostState();
  }

  /** The engine here only plays along; whether it is a recording, and the beats before one, are known at the host's. */
  #showHostState(): void {
    const { transport } = this.#follower;
    if (!transport) return;
    this.status.state = transport.state;
    this.status.countIn = this.#follower.countAt(performance.now(), this.#song?.project.metronome.countInBars ?? 0);
  }

  #hearMyself(events: readonly EngineEvent[], at: number, now: number): void {
    if (events.some(({ type }) => type === 'performed')) this.#speaker.played(at, now);
    // Together as they came, except where the song stopped or jumped in between.
    const runs: (number | undefined)[] = [];
    const notes = performed(events, (tick, ev) => {
      const place = this.#heardAt(tick, this.#strokes.momentOf(ev, now), now);
      runs.push(place.run);
      return place.tick;
    });
    for (let from = 0, to = 1; from < notes.length; from = to++) {
      while (to < notes.length && runs[to] === runs[from]) to++;
      this.#play(notes.slice(from, to), runs[from]);
    }
    for (const event of events) {
      if (event.type === 'remote') this.dispatch({ type: 'runRemote', command: event.command });
    }
  }

  /**
   * Where the song was in the player's ears when they played, and in which run of the host's transport.
   * `moment` is when that was, if it is known. Otherwise it was just now, and the place follows from the
   * engine's position, which is ahead of the ear by the time sound takes.
   */
  #heardAt(tick: number, moment: number | null, now: number): { tick: number; run: number | undefined } {
    const latency = this.#speaker.latency ?? this.audio.latencyMs ?? 0;
    const transport = this.#follower.heardIn(moment ?? now, latency);
    const run = transport?.run;
    if (transport?.state !== 'playing' && transport?.state !== 'recording') return { tick, run };
    // The engine is somewhere else already when this run is over.
    if (moment !== null || transport !== this.#follower.transport) {
      return { tick: this.#follower.positionAt(moment ?? now, transport), run };
    }
    const { tempo: bpm, cycle, timeSig } = transport;
    return { tick: advance(tick, -latency, { bpm, cycle, timeSig }), run };
  }

  #play(notes: readonly PlayedNote[], run?: number): void {
    if (this.#mayPlay) this.#sender.add(notes, performance.now(), run);
    else this.#sender.forget();
  }

  #sendNotes(notes: PlayedNote[], run: number | undefined): void {
    const track = this.#me?.track;
    if (track === null || track === undefined) return;
    const going = this.#visit.clogged ? essential(notes) : notes;
    if (going.length > 0) this.#visit.send({ type: 'notes', track, notes: going, run });
  }

  /** Recordings have arrived: build the sounds that use them again. */
  #rebuild(instrument: string): void {
    const tracks = this.view.project.tracks.filter(({ patch }) => instrumentsOf(patch).includes(instrument));
    this.#player.tell(tracks.map(({ id, patch }): EngineCmd => ({ type: 'setPatch', id, patch })));
  }

  /** This guest's own sound first, then what can be heard, then the rest. */
  #askForInstruments(): void {
    const mine = this.#me?.track;
    const rank = ({ id, mix }: Track) => (id === mine ? 0 : mix.mute ? 2 : 1);
    const tracks = [...(this.#song?.project.tracks ?? [])].sort((a, b) => rank(a) - rank(b));
    this.#audio?.instruments.need([...new Set(tracks.flatMap(({ patch }) => instrumentsOf(patch)))]);
  }

  // ------------------------------------------------------------------ inside

  /** What the engine does sixty times a second when it runs, for a page without one. */
  #tick(): void {
    const settled = this.#song && this.#wishes.settle(this.#song.project);
    if (settled) {
      this.#player.tell(settled);
      if (this.#wishes.takeLost()) this.#say(words.NO_ANSWER);
      this.#refresh();
    }
    const delay = this.#visit.clock.delay;
    if (delay !== null && Math.abs(delay - (this.jam.delay ?? -10)) > 1.5) this.#jamChanged();
    if (this.#engineRuns) return;
    this.#play([]);
    this.status.tick = this.#follower.positionAt(performance.now());
    this.#showHostState();
    this.#silent.fill(this.status, this.view.input.tuning);
  }

  #visitChanged(): void {
    const track = this.#me?.track ?? null;
    if (track !== this.#armed) {
      this.#armed = track;
      this.#looking = null;
      this.#player.tell([{ type: 'setArmed', id: track }]);
      this.#askForInstruments();
    }
    this.#fitToRole();
    if (this.#visit.state === 'ended' || this.#visit.state === 'refused') this.#goSilent();
    if (this.#visit.state === 'joined') {
      const present = new Set(this.#visit.players.map(({ id }) => id));
      present.add(HOST_ID);
      this.#heldGuests.keepOnly(present);
      this.#tellAboutSound();
    } else this.#heldGuests.clear();
    this.#refresh();
    this.#jamChanged();
  }

  /** The session is over. */
  #goSilent(): void {
    this.#silent.allOff();
    this.#follower.transport = null;
    this.#audio?.send({ type: 'standStill', tick: 0 });
    this.#player.tell([{ type: 'panic' }]);
    Object.assign(this.status, { state: 'stopped', countIn: 0 });
  }

  #tellAboutSound(): void {
    const on = this.#soundsHere;
    // `hello` said it for the first time.
    if (on === this.#soundTold || this.#visit.state !== 'joined') return;
    if (this.#visit.send({ type: 'makesSound', on })) this.#soundTold = on;
  }

  /** Work with the core on this page. A crash there costs nothing but the settings of the guitar. */
  #onDesk<T>(f: (desk: SessionCore) => T): T | undefined {
    try {
      return f(this.#desk);
    } catch (error) {
      console.error(error);
      if (error instanceof CoreCrash) this.#desk = this.#newDesk();
      return undefined;
    }
  }

  /** Put together what the interface draws. */
  #refresh(): void {
    const desk = this.#desk.view;
    const project = this.#projectNow(this.#song?.project ?? desk.project);
    const looking = project.tracks.some(({ id }) => id === this.#looking) ? this.#looking : null;
    const hostTrack = this.#visit.players.find(({ id }) => id === HOST_ID)?.track ?? null;
    const hostArmed = this.#song?.view.armed !== undefined ? this.#song.view.armed : (hostTrack ?? project.tracks[0]?.id ?? null);
    const isController = this.#me?.rights === 'control';
    this.view = {
      project,
      revision: this.#revision,
      armed: isController ? hostArmed : (looking ?? this.#me?.track ?? null),
      canUndo: this.#song?.view.canUndo ?? false,
      canRedo: this.#song?.view.canRedo ?? false,
      undoLabel: this.#song?.view.undoLabel ?? '',
      recording: this.#song?.view.recording ?? null,
      canCapture: isController,
      input: desk.input,
      mappings: desk.mappings,
      learning: null,
      tuner: isController ? (this.#song?.view.tuner ?? false) : desk.tuner,
      mySounds: desk.mySounds,
      // Guests do not arrange whole sections yet.
      sections: [],
      clip: null,
      made: null,
      notice: this.#notice,
    };
    this.#changed();
  }

  /** The host's song with what was done here before the answer, and this guest's own choices. */
  #projectNow(from: Project): Project {
    const { version } = this.#wishes;
    if (this.#shown?.from === from && this.#shown.version === version) return this.#shown.project;
    const ahead = this.#wishes.ahead(from);
    const project = Object.keys(this.#own).length === 0 ? ahead : { ...ahead, ...this.#own };
    this.#shown = { from, version, project };
    this.#revision++;
    return project;
  }

  #say(notice: string): void {
    this.#notice = words.byName(notice, this.#host);
    this.said++;
  }
  #notify(notice: string | null): void {
    if (notice) this.#say(notice);
    else this.#notice = null;
    this.#refresh();
  }

  #jamChanged(): void {
    this.jam = this.#jamNow();
    this.#changed();
  }

  #changed(): void {
    for (const listener of this.#listeners) listener();
  }

  /** Another invitation was opened in this same tab, which does not load the page again. */
  #otherLink = (): void => {
    const invitation = takeInvitation();
    if (!invitation) return;
    this.#goSilent();
    this.#song = null;
    this.#looking = null;
    this.#visit.startOver(invitation);
  };
}

const instrumentsOf = (patch: Track['patch']): string[] =>
  patch.layers.flatMap(({ voice }) => (voice.type === 'sampled' ? [voice.instrument] : []));

/** Language models are asked at home. */
class NoAi extends Ai {
  #stage: AiStage;
  constructor(module: WebAssembly.Module, stage: AiStage) {
    super(module, stage, { shelf: null });
    this.#stage = stage;
  }
  override async open(): Promise<void> {
    this.#stage.notify(words.NO_DESIGNER);
  }
  override async ask(): Promise<void> {
    this.#stage.notify(words.NO_DESIGNER);
  }
}
