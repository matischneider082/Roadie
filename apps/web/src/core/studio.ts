/**
 * Everything a user interface needs, in one object.
 *
 *     const studio = await Studio.create();          // no sound yet
 *     button.onclick = () => studio.start();         // first tap: sound and guitar
 *     studio.dispatch({ type: 'playStop' });         // every edit and button is an Action
 *     studio.subscribe(() => draw(studio.view));     // the song, link or audio state changed
 *     requestAnimationFrame(() => meters(studio.status));
 *
 * React components use the hooks in `react.tsx` instead of `subscribe`.
 *
 * Public interface:
 *   catalog, view, status, audio, link             what to draw
 *   said                                           the last notice, new each time that something is said
 *   subscribe(fn)                                  returns the function that unsubscribes
 *   dispatch(action)                               fractions of a tick are rounded for you
 *   start()                                        also resumes, and retries after a failure
 *   playheadTick()                                 `status.tick`, smoothed for drawing
 *   touchOn, touchBend, touchOff                   on-screen playing; starts the sound if needed
 *   choosePort(id | null)                          null = automatic
 *   chordName(keys), placeOnNeck(key, nearFret)
 *   openTuner(source?), closeTuner()               `tuner` has the rest: reading, state, settings
 *   playDemo(), stopDemo()                         a few notes, to hear a sound without the guitar
 *   styles(), understand(text), create(brief)      writing a new song on this device, see `compose.ts`
 *   replaceSong(action)                            another song, once the open one is safe; also create, openFile
 *                                                  and openSaved. True only when it is open; `said` tells why not
 *   ai                                             asking a language model for sounds, see `ideas.ts`
 *   instruments                                    how far each recorded instrument is, by id
 *   shareSounds(ids?), importSounds(file)          My sounds as a file
 *   saveFile, openFile, exportMidi, exportWav      browser downloads and uploads
 *   exportTracks(), cancelExport()                 a WAV file for each track, in one ZIP
 *   exporting                                      what of this is under way, and how far it is
 *   currentSong, listSaved, openSaved, deleteSaved songs kept in this browser, saved by themselves
 *   opened                                         another value for each song that is opened
 *   heldBack, dropHeldBack()                       the last song, if the page did not survive it
 *   broke()                                        the interface cannot go on; it may be the song
 *   dispose()
 *   jam                                            being a guest in somebody else's song, see `jam/index.ts`
 *
 * `view`, `link` and `audio` are replaced when they change and never mutated, and unchanged tracks,
 * regions and notes keep their identity. `status` is one object, mutated in place.
 */
import { LivePlayer } from './live';
import { AudioHost, type AudioState } from './audio';
import { download, fileName } from './download';
import { Library, type Restored } from './library';
import { MidiInputs, type MidiLink } from './midi';
import { Ai, type AiState } from './ideas';
import type { InstrumentState } from './instruments';
import type { Jam } from './jam';
import { isAtAHost, takeEntry, type Entry } from './jam/address';
import type { Action, Catalog, EngineCmd, EngineEvent, EngineStatus, SessionView } from './model';
import { Playhead } from './playhead';
import { Opening } from './opening';
import { packMidi } from './protocol';
import { KEEPS_NOTHING } from './siteData';
import { CoreCrash, PREVIEW_TOUCH, SessionCore, type RoadieEvent } from './session';
import type { Study } from './harmony';
import type { Brief, StyleInfo, Understood } from './compose';
import { emptyStatus, readStatus, STATUS_LEN } from './status';
import type { Elsewhere, SavedSong, StoredSong } from './storage';
import { TunerHost, type TunerSource, type TunerState } from './tuner';
import { gatherTracks, Refused, type TrackNow, type TracksZip } from './tracks';
import type { Bytes } from './wasm';
import type { ExportRequest, TrackReply, WavReply } from './export.worker';

export type { AiState, AudioState, InstrumentState, MidiLink, SavedSong, TunerSource, TunerState };

const PORT_KEY = 'roadie.port';
const WAV_SAMPLE_RATE = 48_000;
/** These do nothing without an engine, so they start one. */
const NEED_SOUND: ReadonlySet<Action['type']> = new Set(['playStop', 'toggleRecord', 'recordOnFirstNote']);

// Combined refusal/recovery message so both saved-song and crash-recovery checks match cleanly.
const RESTORED = 'Something went wrong with that, so your song was put back as it was. Earlier steps cannot be undone.';
/** The core crashes over the song itself, so it could not be opened or put back. */
const STARTED_NEW =
  'Roadie could not restore the open song, so a new one is open now. What was saved of it is still under Your songs. Recent edits may be lost.';
/** Songs and sounds are text, and far smaller. Reading something huge would only make the page give up. */
const LARGEST_FILE = 50 * 2 ** 20;
const TOO_LARGE = 'That file is larger than 50 MB, so it is not a song or a sound from this app. Choose another one.';
const NOTHING_TO_EXPORT = 'There is nothing in this song to export yet.';
const ONE_EXPORT = 'One export at a time. The current one is not finished yet.';

/** As much of the name of a song as there is room for in a notice. */
function called(name: string): string {
  const letters = [...name];
  return `"${letters.length > 32 ? `${letters.slice(0, 30).join('').trimEnd()}…` : name}"`;
}
const notSaved = (name: string) => `${called(name)} could not be saved in this browser. Save it as a file to be safe.`;
const staysOpen = (name: string) =>
  `${called(name)} could not be saved in this browser, so it stays open. Save it as a file, then open the other one again.`;
const changedMeanwhile = (name: string) => `${called(name)} was changed just now, so it stays open. Open the other one again.`;
const KEPT_APART: Record<Elsewhere, (name: string) => string> = {
  changed: (name) => `${called(name)} was also changed in another tab. Both are kept under Your songs.`,
  deleted: (name) => `${called(name)} was deleted in another tab. You changed it here, so this one is kept under Your songs.`,
};
const FILE_UNREAD = 'That song could not be read. Try opening it again.';
const GONE = 'That song is no longer there.';
/** As the core says it. It does not know of the take yet while the first press of Record waits for the sound. */
const TAKE_WOULD_BE_LOST = 'Finish recording first. Opening another song would lose what you are recording.';
const PRACTISING = 'Finish practising first, then open the other song again.';
const unreadable = (name: string, unnamed: string) =>
  `This browser could not read ${name ? called(name) : unnamed}, so it stayed closed. It is still under Your songs.`;
const SETTINGS_NOT_SAVED = 'Your settings and My sounds could not be saved in this browser. There may be no room left.';
const SETTINGS_UNREAD = 'Your settings and My sounds could not be read. Reload the page to try again.';
const SETTINGS_WAIT =
  'Your settings and My sounds are not saved, because the ones from before could not be read. Reload the page to get them back.';

/** Beyond the touches the editor uses to let notes be heard. */
const FIRST_DEMO_ID = PREVIEW_TOUCH + 0x10_0000;
/** Seconds from the start, seconds held, key, velocity: a chord spread out, then two notes above it. */
const DEMO = [
  [0, 1.9, 45, 62],
  [0.12, 1.8, 52, 54],
  [0.24, 1.7, 60, 58],
  [0.36, 1.6, 64, 62],
  [0.95, 0.4, 67, 70],
  [1.4, 1.2, 69, 76],
] as const;

interface Touch {
  key: number;
  vel: number;
  string: number;
  semis: number;
}

/** Sound being made into files. `now` is null until the first track is on its way. */
export type Exporting = { what: 'mix' } | { what: 'tracks'; now: TrackNow | null };

/** Something the player was told. A new one each time, so that the same words said twice are not taken for one. */
export interface Said {
  readonly text: string;
  /** Only true as long as this song is open, by what `opened` is then. */
  readonly song?: string;
}

/** What takes the place of the open song. */
type SongChange = Extract<Action, { type: 'newProject' | 'loadProject' }>;
interface Found {
  action: SongChange;
  /** Where it is kept in this browser, and what was read there. */
  saved?: Pick<SavedSong, 'id'> & StoredSong;
  /** The player has it as a file. */
  isFile?: boolean;
}
interface Wish {
  opened: string;
  changes: number;
}

export interface PracticeAccess {
  module: WebAssembly.Module;
  startAudio(): Promise<void>;
  context(): AudioContext | null;
  time(): number;
  file(id: string): Promise<string | undefined>;
  begin(preset: string | undefined, key: ((at: number, key: number) => void) | null, lost: () => void): () => void;
}

// Loading can return a notice without opening a song, so confirm the revision in the same core.
function loadSnapshot(session: SessionCore, json: string): boolean {
  const { revision } = session.view;
  session.dispatch({ type: 'loadProject', json });
  return session.view.revision !== revision;
}

export class Studio {
  readonly catalog: Catalog;
  view: SessionView;
  readonly status: EngineStatus = emptyStatus();
  audio: AudioState = { state: 'off' };
  link: MidiLink;
  /** Its `state` changes tell `subscribe` too. */
  readonly tuner: TunerHost;
  readonly ai: Ai;
  readonly live: LivePlayer | null;
  /** Null, unless this page was opened through somebody's invitation. */
  readonly jam: Jam | null = null;
  /**
   * The song that was open when the page last stopped working. It is not opened by itself; `openSaved`
   * opens it all the same, and `dropHeldBack` goes on without it.
   */
  heldBack: SavedSong | null = null;
  /** Replaced when it changes, and tells `subscribe`. */
  exporting: Exporting | null = null;
  /** What was said last, until the player does the next thing. `view.notice` has only the words. */
  said: Said | null = null;

  #stopExport: (() => void) | null = null;
  #module: WebAssembly.Module;
  #practice: { key: ((at: number, key: number) => void) | null; lost: () => void; tick: number } | null = null;
  #session: SessionCore;
  #settings: string;
  #audio: AudioHost;
  #midi: MidiInputs;
  #library: Library;
  #opening = new Opening();
  /** This browser was told to keep nothing for the page. Then that is all there is to say about the settings. */
  #keepsNothing = false;
  /** An old page must not open anything once another one has taken over. */
  #disposed = false;
  /** How many presses of Record still wait for the sound, which a browser may ask permission for. */
  #startingTakes = 0;
  /**
   * When another song was asked for last: what was open then, and how often it had been changed. Opening one takes a
   * moment, and only the latest wish still counts. Null when the player wants to stay.
   */
  #wish: Wish | null = null;
  #playhead = new Playhead();
  #touches = new Map<number, Touch>();
  /** Timers of the notes of `playDemo` that have not started or ended yet. */
  #demo = new Set<ReturnType<typeof setTimeout>>();
  #listeners = new Set<() => void>();
  /** `view.notice` came from here, so the session does not know it has to go. */
  #ownNotice = false;
  /** Told again to a session that takes the place of a crashed one. */
  #soundRow: Extract<Action, { type: 'setSoundRow' }> | null = null;
  #lastChord: { keys: string; name: string | null } = { keys: '', name: null };

  /**
   * Loads the core, the last open song and this device's settings; or somebody else's song, for a guest.
   * `notice` is something to tell the player that happened before. `keepsNothing`: see `standInForSiteData`.
   */
  static async create(notice: string | null = null, keepsNothing = false): Promise<Studio> {
    await current?.dispose();
    // Start downloading the shared core while the server identifies itself, even on a slow network.
    const entry = takeEntry();
    if (entry) return asGuest(entry, loadCore());
    const [host, module] = await Promise.all([isAtAHost(), loadCore()]);
    if (host) return asGuest({ secret: null }, module);
    const studio = new Studio(module);
    current = studio;
    studio.#keepsNothing = keepsNothing;
    await studio.#restore();
    // The core may have something to say about the last song.
    if (notice) studio.#notify([notice, studio.view.notice].filter(Boolean).join(' '));
    void studio.#midi.connectIfAllowed();
    return studio;
  }

  private constructor(module: WebAssembly.Module) {
    this.#module = module;
    this.#session = new SessionCore(module);
    this.live = globalThis.location?.pathname.startsWith('/app/') ? new LivePlayer(
      this, module, () => this.#session,
      (actions) => { if (!this.#practice) this.#update((session) => session.applyEdits(actions)); },
      () => this.#changed(),
      () => this.#practice !== null,
    ) : null;
    this.#settings = this.#session.settingsJson();
    this.view = this.#session.view;
    this.catalog = this.#session.catalog();
    this.#library = new Library({
      name: () => this.view.project.name,
      projectJson: () => this.#session.projectJson(),
      settingsJson: () => this.#settings,
      failed: (song) => {
        if (song !== null) return this.#notify(notSaved(song), true);
        this.#notify(this.#keepsNothing ? KEEPS_NOTHING : this.#library.settingsUnread ? SETTINGS_WAIT : SETTINGS_NOT_SAVED);
      },
      copied: (name, elsewhere, from, to) => {
        this.#opening.moved(from, to);
        this.#notify(KEPT_APART[elsewhere](name));
      },
    });
    this.#audio = new AudioHost(module, {
      ready: () => {
        // It begins at bar 1, wherever the one before it was.
        const { tick } = this.status;
        this.#engineReady();
        if (tick > 0) this.#update((session) => session.dispatch({ type: 'seek', tick }));
      },
      tick: (events, status, _at, origin) => this.#engineTick(events, status, origin),
      lost: () => this.#engineLost(),
      change: (audio) => {
        this.audio = audio;
        this.#changed();
      },
      instrumentReady: (id) => { if (!this.#practice) this.#update((session) => session.refreshInstrument(id)); },
      instrumentsChanged: () => this.#changed(),
      idle: () => !this.#practice && this.status.state === 'stopped' && this.status.voices === 0 && this.#touches.size === 0,
    });
    this.#midi = new MidiInputs(
      {
        message: (status, data1, data2, at) => this.#audio.send(packMidi(status, data1, data2), undefined, at),
        lost: () => this.#audio.send({ type: 'midiLost' }),
        change: (link) => {
          this.link = link;
          this.#changed();
        },
      },
      localStorage.getItem(PORT_KEY) ?? undefined,
    );
    this.link = this.#midi.link;
    this.tuner = new TunerHost(module);
    this.tuner.subscribe(() => this.#changed());
    this.ai = new Ai(module, {
      view: () => this.view,
      dispatch: (action) => this.dispatch(action),
      notify: (notice) => this.#notify(notice),
    });
    document.addEventListener('visibilitychange', this.#saveWhenHidden);
    window.addEventListener('pagehide', this.#saveNow);
    if (this.live) window.addEventListener('pagehide', this.live.disconnect);
  }

  // ------------------------------------------------------------------ state

  /** `listener` runs after `view`, `link` or `audio` was replaced. Returns how to stop that. */
  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /** Recorded instruments that were asked for so far, by id. Until one is ready a modelled voice plays. */
  get instruments(): ReadonlyMap<string, InstrumentState> {
    return this.#audio.instruments.states;
  }

  /** Where to draw the playhead right now: `status.tick`, gliding between snapshots. */
  playheadTick(): number {
    const { tempo, cycle } = this.view.project;
    return this.#playhead.read(this.status, tempo, cycle, performance.now() / 1000);
  }

  captureMix() {
    return this.#audio.captureMix();
  }

  /** Guests may only edit through the host's permission checks. */
  roadie(run: number, request: string): RoadieEvent[] {
    if (this.jam || this.#practice) return [];
    let events: RoadieEvent[] = [];
    this.#update((session) => {
      const reply = session.roadie(run, request, this.audio.state === 'running');
      events = reply.events;
      return reply.commands;
    });
    return events;
  }

  // Keep ordinary controls synchronous and guard replacements requested by generic action senders.
  dispatch(action: Action): void {
    if (action.type === 'newProject' || action.type === 'loadProject') return void this.replaceSong(action);
    if (NEED_SOUND.has(action.type) && this.audio.state !== 'running') {
      // Preserve the take even before the audio engine can arm it.
      const recording = action.type === 'toggleRecord' || action.type === 'recordOnFirstNote';
      if (recording) this.#startingTakes++;
      void this.start().then(() => {
        if (!this.#disposed && this.audio.state === 'running') this.#dispatch(action);
      }).finally(() => {
        if (recording) this.#startingTakes--;
      });
    } else {
      this.#dispatch(action);
    }
  }

  // A private backing never replaces the editable Session. Only this temporary, empty
  // performance track reaches the live engine. Record, Capture and remote control stay out.
  get practice(): PracticeAccess | null {
    return {
      module: this.#module,
      startAudio: () => this.#audio.start(),
      context: () => this.#audio.playbackContext,
      time: () => this.#audio.practiceTime(),
      file: id => this.#library.load(id).catch(() => { throw new Error('This browser could not read that song.'); }),
      begin: (preset, key, lost) => this.#beginPractice(preset, key, lost),
    };
  }

  /** Switch the engine to a clean practice track while keeping live sessions, recording, and live MCP out. */
  #beginPractice(preset: string | undefined, key: ((at: number, key: number) => void) | null, lost: () => void): () => void {
    if (this.#practice || this.jam || this.view.tuner || this.status.state !== 'stopped' || this.view.recording
      || this.live?.state.status === 'live' || this.live?.state.status === 'connecting') {
      throw new Error('Stop playback, recording, the tuner or the live session before practising.');
    }
    this.stopDemo();
    const { project, armed, input } = this.view;
    const patch = (preset ? this.catalog.patches.find(p => p.id === preset) ?? this.#try((session) => session.sound(preset)) : undefined)
      ?? project.tracks.find(t => t.id === armed)?.patch ?? this.catalog.patches[0]!;
    const send = (commands: EngineCmd[]) => {
      const json = new TextEncoder().encode(JSON.stringify(commands));
      this.#audio.send({ type: 'commands', json }, [json.buffer]);
    };
    const run = this.#practice = { key, lost, tick: Math.round(this.status.tick) };
    this.#audio.send({ type: 'practice', active: true });
    send([{ type: 'stopGroove' }, { type: 'panic' }, { type: 'load', project: {
      tempo: project.tempo, cycle: { ...project.cycle, on: false }, timeSig: project.timeSig,
      metronome: { ...project.metronome, on: false }, masterVolume: project.masterVolume, input, armed: key ? 1 : null,
      tracks: [{ id: 1, events: [], patch, mix: { volume: 0.72, pan: 0, mute: false, solo: false } }],
    } }]);
    return () => {
      if (this.#practice !== run) return;
      this.#practice = null;
      this.#touches.clear();
      send([{ type: 'panic' }]);
      this.#audio.send({ type: 'practice', active: false });
      this.#update(session => session.fullSync());
      send([{ type: 'seek', tick: run.tick }]);
    };
  }

  // ------------------------------------------------------------------ sound and guitar

  /**
   * Start sound and look for the guitar. Must be called from a tap or key press the first time.
   * Never rejects: `audio` and `link` tell how it went. Harmless when already running.
   */
  start(): Promise<void> {
    // Not awaited: the user may take their time over the browser's MIDI question.
    void this.#midi.connect();
    return this.#audio.start();
  }

  choosePort(id: string | null): void {
    if (id === null) localStorage.removeItem(PORT_KEY);
    else localStorage.setItem(PORT_KEY, id);
    this.#midi.choose(id);
  }

  /** `id` identifies the finger, e.g. `event.pointerId`. `string` is 1..=6, or 0 for none. */
  touchOn(id: number, key: number, vel: number, string = 0): void {
    if (this.audio.state === 'off') void this.start();
    this.#touches.set(id, { key, vel, string, semis: 0 });
    this.#audio.send({ type: 'touchOn', id, key, vel, string });
  }
  touchBend(id: number, semis: number): void {
    const touch = this.#touches.get(id);
    if (!touch) return;
    touch.semis = semis;
    this.#audio.send({ type: 'touchBend', id, semis });
  }
  touchOff(id: number): void {
    if (this.#touches.delete(id)) this.#audio.send({ type: 'touchOff', id });
  }

  /** Hear the armed track's sound without picking up the guitar; blocked while practising. */
  playDemo(): void {
    if (this.#practice) return;
    this.stopDemo();
    if (this.audio.state === 'off') void this.start();
    const after = (secs: number, act: () => void) => {
      const timer = setTimeout(() => {
        this.#demo.delete(timer);
        act();
      }, secs * 1000);
      this.#demo.add(timer);
    };
    for (const [i, [at, secs, key, vel]] of DEMO.entries()) {
      const id = FIRST_DEMO_ID + i;
      after(at, () => this.touchOn(id, key, vel));
      after(at + secs, () => this.touchOff(id));
    }
  }
  get demoIsPlaying(): boolean {
    return this.#demo.size > 0;
  }

  stopDemo(): void {
    for (const timer of this.#demo) clearTimeout(timer);
    this.#demo.clear();
    for (const i of DEMO.keys()) this.touchOff(FIRST_DEMO_ID + i);
  }

  // ------------------------------------------------------------------ tuner

  /**
   * Show the tuner. Playing is not heard until it is closed. For the microphone, call it from a tap;
   * without a source it listens to the same one as last time.
   */
  openTuner(source: TunerSource = this.tuner.state.source): void {
    if (source === 'guitar' && this.audio.state === 'off') void this.start();
    void this.tuner.open(source);
    if (!this.view.tuner) this.#dispatch({ type: 'setTuner', open: true });
  }
  closeTuner(): void {
    this.#dispatch({ type: 'setTuner', open: false });
  }

  lesson(study: Study) {
    const { tuning, transpose } = this.view.input;
    return this.#try((session) => session.lesson(study, tuning, transpose)) ?? null;
  }
  feedback(study: Study, keys: number[]): string {
    return this.#try((session) => session.feedback(study, keys, this.view.input.transpose)) ?? '';
  }

  // ------------------------------------------------------------------ writing a song

  /** The kinds of music `create` knows. */
  styles(): StyleInfo[] {
    return this.#try((session) => session.styles()) ?? [];
  }
  /** What the words mean to Roadie. Worked out on this device, quickly enough to do while somebody types. */
  understand(description: string): Understood | null {
    return this.#try((session) => session.understand(description)) ?? null;
  }
  /**
   * A new song, or one from its text that is not kept here yet. As with `create`, `openFile` and `openSaved` it is true
   * only when that song is open. If not, the open one stays and `said` tells why, so whatever has asked can stay too.
   */
  replaceSong(action: SongChange): Promise<boolean> {
    return this.#replace(() => ({ action }));
  }

  /** Write a new song and open it. The one that was open stays under Your songs, but its undo steps are lost. */
  create(brief: Brief): Promise<boolean> {
    return this.#replace(() => {
      const json = this.#try((session) => session.compose(brief));
      return json === undefined ? null : { action: { type: 'loadProject', json } };
    });
  }

  chordName(keys: readonly number[]): string | null {
    const cacheKey = keys.join();
    if (cacheKey !== this.#lastChord.keys) {
      const name = this.#try((session) => session.chordName(keys)) ?? null;
      this.#lastChord = { keys: cacheKey, name };
    }
    return this.#lastChord.name;
  }

  /** Where to show a key that did not come from a string, with the current tuning. */
  placeOnNeck(key: number, nearFret = 5): { string: number; fret: number } | null {
    return this.#try((session) => session.placeOnNeck(key, nearFret)) ?? null;
  }

  // ------------------------------------------------------------------ files

  saveFile(): void {
    const json = this.#try((session) => session.projectJson());
    // After a crash the player has been told about that. They have no file.
    if (json === undefined) return;
    download(this.#file('roadie.json'), json, 'application/json');
    this.#library.savedAsFile();
  }
  /**
   * A file that is not a song leaves the open one alone and says so in `view.notice`. `isKept` is false when the player
   * does not have this file, for example when it came through a link that works once.
   */
  async openFile(file: File, isKept = true): Promise<boolean> {
    if (file.size > LARGEST_FILE) {
      this.#notify(TOO_LARGE);
      return false;
    }
    return this.#replace(async () => ({ action: { type: 'loadProject', json: await file.text() }, isFile: isKept }));
  }
  /** Own sounds as a file to give to someone else; all of them unless some are named. */
  shareSounds(ids: readonly string[] = []): void {
    const { mySounds } = this.view;
    if (mySounds.length === 0) return this.#notify('There is no sound of your own to share yet.');
    const only = ids.length === 1 ? mySounds.find((sound) => sound.id === ids[0]) : undefined;
    download(fileName(only?.name ?? 'My sounds', 'rhsound.json'), this.#session.soundsJson(ids), 'application/json');
  }
  /** Add the sounds of such a file to My sounds. `view.notice` says how it went. */
  async importSounds(file: File): Promise<void> {
    if (file.size > LARGEST_FILE) return this.#notify(TOO_LARGE);
    this.#dispatch({ type: 'importSounds', json: await file.text() });
  }
  exportMidi(): void {
    download(this.#file('mid'), this.#session.exportMidi(), 'audio/midi');
  }
  /** Resolves when the download starts, which can take a while. Rejects with a readable message. */
  async exportWav(): Promise<void> {
    const name = this.#file('wav');
    const wav = await this.#export<WavReply, Bytes>({ what: 'mix' }, (reply) => ('wav' in reply ? reply.wav : null)).catch(
      (error: unknown) => {
        if (error instanceof Refused) throw error;
        console.error('WAV export failed', error);
        throw new Error('The song could not be turned into a WAV file.');
      },
    );
    if (wav?.length === 0) throw new Refused(NOTHING_TO_EXPORT);
    if (wav) download(name, wav, 'audio/wav');
  }
  /**
   * A WAV file for each track that can be heard, all in one ZIP. For a long song this takes minutes; `exporting`
   * tells how far it is. Resolves when the download starts, with words about what is in it, or with null after
   * `cancelExport`. Rejects with a readable message, and then there is no download.
   */
  async exportTracks(): Promise<string | null> {
    let making: TrackNow | null = null;
    const gather = gatherTracks((now) => {
      making = now;
      this.#setExporting({ what: 'tracks', now });
    });
    let made: TracksZip | null;
    try {
      made = await this.#export<TrackReply, TracksZip>({ what: 'tracks', now: null }, (reply) =>
        'error' in reply ? null : gather(reply),
      );
    } catch (error) {
      if (error instanceof Refused) {
        // After minutes of work the sheet may be closed.
        if (making) this.#notify(error.message);
        throw error;
      }
      console.error('Exporting tracks failed', error);
      const what = (making as TrackNow | null)?.file;
      const message = `${what ? `"${what}"` : 'The tracks'} could not be made, so nothing was saved.`;
      // Whoever has closed the sheet meanwhile should know as well.
      this.#notify(message);
      throw new Error(message);
    }
    if (!made) return null;
    download(made.name, made.zip, 'application/zip');
    this.#notify(`Exported "${made.name}". ${made.summary}`);
    return made.summary;
  }
  /** Nothing is left of it. */
  cancelExport(): void {
    this.#stopExport?.();
  }

  /**
   * Let a worker render until `take` has made something of its replies, at once or a little later. Null after
   * `cancelExport`.
   */
  async #export<Reply extends object, Result>(
    exporting: Exporting,
    take: (reply: Reply) => Result | null | Promise<Result | null>,
  ): Promise<Result | null> {
    if (this.view.project.tracks.every((track) => track.regions.length === 0)) throw new Refused(NOTHING_TO_EXPORT);
    if (this.exporting) throw new Refused(ONE_EXPORT);
    const request: ExportRequest = {
      module: this.#module,
      projectJson: this.#session.projectJson(),
      sampleRate: WAV_SAMPLE_RATE,
      what: exporting.what,
    };
    const worker = new Worker(new URL('./export.worker.ts', import.meta.url), { type: 'module' });
    this.#setExporting(exporting);
    try {
      return await new Promise<Result | null>((resolve, reject) => {
        this.#stopExport = () => resolve(null);
        worker.onerror = (event) => reject(new Error(event.message));
        worker.onmessage = ({ data }: MessageEvent<Reply | { error: string }>) => {
          try {
            if ('error' in data) throw new Error(data.error);
            Promise.resolve(take(data)).then((result) => result !== null && resolve(result), reject);
          } catch (error) {
            reject(error);
          }
        };
        worker.postMessage(request);
      });
    } finally {
      // Something it said before may still be on its way.
      worker.onmessage = null;
      worker.terminate();
      this.#stopExport = null;
      this.#setExporting(null);
    }
  }
  #setExporting(exporting: Exporting | null): void {
    this.exporting = exporting;
    this.#changed();
  }

  // ------------------------------------------------------------------ songs kept in this browser

  /**
   * Id of the open song. `listSaved` only has it once something in it was changed. The song gets another one when it
   * was also changed in another tab, or deleted there.
   */
  get currentSong(): string {
    return this.#library.current;
  }
  /** Changes when another song is opened, and only then. For what belongs to the song on the screen. */
  get opened(): string {
    return this.#library.opened;
  }
  /** Newest first. */
  listSaved(): Promise<SavedSong[]> {
    return this.#library.list();
  }
  async openSaved(id: string): Promise<boolean> {
    if (id === this.#library.current) {
      // Staying is a choice too.
      this.#wish = null;
      return true;
    }
    return this.#replace(async () => {
      try {
        const song = await this.#library.open(id);
        return song ? { action: { type: 'loadProject', json: song.project }, saved: { id, ...song } } : GONE;
      } catch (error) {
        console.error('A song could not be read', error);
        return unreadable(await this.#library.nameOf(id), 'that song');
      }
    });
  }
  /** Go on with a new song. The one that was held back stays in the list. */
  dropHeldBack(): void {
    this.heldBack = null;
    this.#opening.forget();
    void this.#library.forgetLast();
    this.#changed();
  }
  /** The interface has given up. If a song was just opened, it is held back next time. */
  broke(): void {
    this.#opening.failed();
  }
  /** Deleting the open song keeps it open; it is saved again when it changes. */
  deleteSaved(id: string): Promise<void> {
    return this.#library.delete(id);
  }

  /** Save, stop the sound and let go of the guitar. */
  async dispose(): Promise<void> {
    document.removeEventListener('visibilitychange', this.#saveWhenHidden);
    window.removeEventListener('pagehide', this.#saveNow);
    if (this.live) {
      window.removeEventListener('pagehide', this.live.disconnect);
      this.live.disconnect();
    }
    this.#disposed = true;
    this.#opening.dispose();
    this.cancelExport();
    this.stopDemo();
    this.tuner.dispose();
    this.ai.dispose();
    this.#midi.dispose();
    this.#audio.dispose();
    this.#listeners.clear();
    await this.#library.close();
  }

  // ------------------------------------------------------------------ inside

  /**
   * Another song takes the place of the open one. True when it is open. `find` gets it, or words that say why there is
   * none, or null if those have been said.
   *
   * Saving the open song and reading the other one take a moment. The open one stays when it is not safe by then, when
   * something in it was changed or a take was begun meanwhile, and when the player has asked for yet another one.
   */
  async #replace(find: () => Found | string | null | Promise<Found | string | null>): Promise<boolean> {
    const library = this.#library;
    const wish = { opened: library.opened, changes: library.changes };
    this.#wish = wish;
    if (this.#disposed || this.#isBusy()) return false;
    // What is safe already is left at once, within the same tap.
    if (!library.isSaved) {
      await library.flush(true);
      if (!this.#mayLeave(wish)) return false;
    }
    let found: Found | string | null;
    try {
      const finding = find();
      if (finding instanceof Promise) {
        found = await finding;
        if (!this.#mayLeave(wish)) return false;
      } else {
        found = finding;
      }
    } catch (error) {
      console.error('A file could not be read', error);
      if (this.#mayLeave(wish)) this.#notify(FILE_UNREAD);
      return false;
    }
    if (found === null) return false;
    if (typeof found === 'string') {
      this.#notify(found);
      return false;
    }

    const { action, saved, isFile } = found;
    let arrived: string | undefined;
    if (saved) this.#opening.begin(saved.id);
    this.#dispatch(action, () => {
      library.startNew(saved?.id, saved?.project, saved?.savedAt);
      if (!saved) this.#opening.begin(library.current);
      // One from a template is only worth keeping once something is in it.
      if (!saved && action.type === 'loadProject') library.songChanged();
      if (isFile) library.savedAsFile();
      this.heldBack = null;
      arrived = library.opened;
    });
    // The core refuses what is not a song. It can also crash over one that it has just taken, and then `#recover` may
    // have gone on with a new one.
    if (library.opened !== arrived) {
      // What did not open is not to blame for what happens from here on.
      if (saved) this.#opening.begin(library.current);
      return false;
    }
    this.live?.disconnect();
    if (saved) void library.remember();
    return true;
  }

  /** Nothing opens during a take or while practising. Then the player hears why. */
  #isBusy(): boolean {
    if (this.#practice) {
      this.#notify(PRACTISING);
      return true;
    }
    if (this.#startingTakes > 0) {
      this.#notify(TAKE_WOULD_BE_LOST);
      return true;
    }
    // Asked of the core, because the view shows neither a count-in nor the wait for the first note.
    const recording = this.#try((session) => session.transport().recording);
    // It refuses whatever song it is given now, and says why.
    if (recording) this.#dispatch({ type: 'loadProject', json: '' });
    // Unknown after a crash, which the player has been told about.
    return recording !== false;
  }

  /** Asked whenever a moment has passed. If the open song has to stay the player has heard why. */
  #mayLeave(wish: Wish): boolean {
    const library = this.#library;
    // After a crash another song may be open, which the player knows.
    if (this.#disposed || library.opened !== wish.opened) return false;
    // They will hear about the one they have asked for since.
    if (this.#wish !== null && this.#wish !== wish) return false;
    const { name } = this.view.project;
    // Even if they want to stay by now, nobody else has told them this.
    if (!library.isSafe(wish.changes)) {
      library.told();
      this.#notify(staysOpen(name), true);
      return false;
    }
    if (this.#wish === null || this.#isBusy()) return false;
    if (library.changes === wish.changes) return true;
    this.#notify(changedMeanwhile(name), true);
    return false;
  }

  /**
   * Applies an action at once, so that no control waits for the browser's storage. `opens` is called when the core has
   * taken another song, before anybody sees it.
   */
  #dispatch(action: Action, opens?: () => void): void {
    if (this.#practice) return;
    if (this.#ownNotice) this.#notify(null);
    this.said = null;
    if (action.type === 'setSoundRow') this.#soundRow = action;
    this.#update((session) => {
      // Asked of the same session: one that takes over after a crash counts from the start.
      const { revision } = session.view;
      const commands = session.dispatch(action);
      if (session.view.revision !== revision) opens?.();
      return commands;
    }, true);
  }

  /**
   * Let the session do something, then pass on its commands and show what changed. An action of the player takes away
   * what the session said before it, so whatever it says then is news, even in the same words. It does not tell of
   * those, because nothing in the view is different. Anything else leaves the old words where they are.
   */
  #update(f: (session: SessionCore) => Bytes | null, isAction = false): void {
    const known = this.#session.notice;
    const { opened } = this.#library;
    let isDone = false;
    const commands = this.#try((session) => {
      const made = f(session);
      isDone = true;
      return made;
    });
    if (commands) this.#audio.send({ type: 'commands', json: commands }, [commands.buffer]);
    const before = this.view;
    const { notice } = this.#session;
    const isNews = isDone && notice !== null && (isAction || notice !== known);
    if (isNews) {
      this.said = { text: notice };
      if (this.#session.view.notice !== notice) this.#session.view = { ...this.#session.view, notice };
    }
    const { view } = this.#session;
    // After a crash the session is a new one and has nothing in common with the old view.
    if (view === before && !isNews) return;
    this.view = view;
    // Another song is not a change of the one before it.
    if (view.project !== before.project && opened === this.#library.opened) this.#library.songChanged();
    if (view.project !== before.project || view.armed !== before.armed) {
      this.#askForInstruments();
      this.ai.songChanged();
    }
    if (view.input !== before.input) this.tuner.configure({ tuning: view.input.tuning });
    if (view.tuner !== before.tuner) {
      // A pedal or the frets can open and close it too.
      if (view.tuner) void this.tuner.open(this.tuner.state.source);
      else this.tuner.close();
    }
    if (view.input !== before.input || view.mappings !== before.mappings || view.mySounds !== before.mySounds) {
      this.#settings = this.#try((session) => session.settingsJson()) ?? this.#settings;
      this.#library.settingsChanged();
    }
    this.#changed();
  }

  /** Recordings the song needs, then those of the sounds before and after the current one. */
  #askForInstruments(): void {
    const needed = this.#try((session) => session.instrumentsNeeded()) ?? [];
    const { project, armed, mySounds } = this.view;
    const sounds = [...this.catalog.patches, ...mySounds];
    const at = sounds.findIndex(({ id }) => id === project.tracks.find((track) => track.id === armed)?.patch.id);
    const near = at < 0 ? [] : [sounds[(at + 1) % sounds.length]!, sounds.at(at - 1)!];
    for (const { voice } of near.flatMap((sound) => sound.layers)) {
      if (voice.type === 'sampled') needed.push(voice.instrument);
    }
    this.#audio.instruments.need([...new Set(needed)]);
  }

  /** Log rejected calls and try to restore the latest visible state after a crash. */
  #try<T>(f: (session: SessionCore) => T): T | undefined {
    try {
      return f(this.#session);
    } catch (error) {
      console.error(error);
      if (error instanceof CoreCrash) this.#recover();
      return undefined;
    }
  }

  // Detach a blank recovery session before an engine update or pending save can replace the old song.
  #recover(): void {
    this.live?.disconnect();
    const restored = this.#rebuild(JSON.stringify(this.view.project));
    // Another song is open now, which must not be saved over the one that is lost to this page.
    if (!restored) this.#library.startNew();
    this.#session = restored ?? this.#rebuild() ?? new SessionCore(this.#module);
    this.view = this.#session.view;
    this.#engineReady();
    this.#notify(restored ? RESTORED : STARTED_NEW);
  }

  /** What takes the place of a crashed session, with this song or a new one. Null if that does not work. */
  #rebuild(song?: string): SessionCore | null {
    try {
      const session = new SessionCore(this.#module);
      session.loadSettings(this.#settings);
      if (song !== undefined && !loadSnapshot(session, song)) return null;
      if (this.#soundRow) session.dispatch(this.#soundRow);
      return session;
    } catch (error) {
      console.error(song === undefined ? 'The settings cannot be put back' : 'The song cannot be put back', error);
      return null;
    }
  }

  /** What was kept from last time. A song that does not open keeps its place, and what is played now gets another. */
  async #restore(): Promise<void> {
    const suspect = await this.#opening.suspect();
    const { settings, id, project, savedAt, held, songUnread }: Restored = await this.#library.restore(suspect);
    this.heldBack = held ?? null;
    if (settings) this.#try((session) => session.loadSettings(settings));
    // Before the song: should the core crash over that, `#recover` puts these back.
    this.#settings = this.#session.settingsJson();
    if (settings) this.#library.settingsTaken(settings);
    if (id && project) {
      this.#opening.begin(id);
      const opened = this.#try((session) => loadSnapshot(session, project));
      if (opened) this.#library.startNew(id, project, savedAt);
      else this.#opening.begin(this.#library.current);
      if (opened === undefined) this.#notify(STARTED_NEW);
    }
    this.view = this.#session.view;
    // Beside what the core has to say about the song.
    const { notice } = this.view;
    const words = [
      this.#keepsNothing ? KEEPS_NOTHING : this.#library.settingsUnread && SETTINGS_UNREAD,
      songUnread !== undefined && unreadable(songUnread, 'your last song'),
      notice,
    ];
    if (notice || words.some(Boolean)) this.#notify(words.filter(Boolean).join(' '));
    this.tuner.configure({ tuning: this.view.input.tuning });
    this.#askForInstruments();
  }

  /** Bring a new engine up to date, including keys held on the screen right now. */
  #engineReady(): void {
    this.#update((session) => session.fullSync());
    for (const [id, { key, vel, string, semis }] of this.#touches) {
      this.#audio.send({ type: 'touchOn', id, key, vel, string });
      if (semis !== 0) this.#audio.send({ type: 'touchBend', id, semis });
    }
  }

  #engineTick(events: Bytes | null, status: Float64Array | null, origin?: number): void {
    // A final worklet message can arrive after leaving. Never feed it into Capture.
    if (origin !== undefined && !this.#practice) return;
    if (this.#practice) {
      if (events && origin !== undefined) {
        const batch: EngineEvent[] = JSON.parse(new TextDecoder().decode(events));
        for (const e of batch) {
          if (e.type === 'performed' && e.ev.type === 'on' &&
              (e.ev.note < 0x8000_0000 + PREVIEW_TOUCH || e.ev.note >= 0xc000_0000)) {
            this.#practice.key?.(origin + e.time, e.ev.key);
          }
        }
      }
      if (status) readStatus(status, this.status);
      return;
    }
    if (events) this.#update((session) => session.events(events));
    if (status) this.#setStatus(status);
  }

  /** The session learns that the transport stopped, and keeps what was recorded so far. */
  #engineLost(): void {
    this.#practice?.lost();
    const { tick } = this.status;
    if (this.view.recording) {
      const stopped = new TextEncoder().encode(JSON.stringify([{ type: 'recordStopped', tick: Math.round(tick) }]));
      this.#update((session) => session.events(stopped));
    }
    const silent = new Float64Array(STATUS_LEN);
    silent[1] = tick;
    this.#setStatus(silent);
  }

  #setStatus(block: Float64Array): void {
    readStatus(block, this.status);
    this.#playhead.update(this.status.tick, performance.now() / 1000);
    this.tuner.hearGuitar(block);
    this.#update((session) => session.status(block));
  }

  /** Show a message the way the session shows its own. */
  #notify(notice: string | null, isAboutSong = false): void {
    this.#ownNotice = notice !== null;
    if (notice !== null) this.said = { text: notice, ...(isAboutSong && { song: this.opened }) };
    this.view = { ...this.view, notice };
    this.#session.view = this.view;
    this.#changed();
  }

  #changed(): void {
    for (const listener of this.#listeners) listener();
  }

  #file(extension: string): string {
    return fileName(this.view.project.name, extension);
  }

  #saveNow = (): void => void this.#library.flush();
  #saveWhenHidden = (): void => {
    if (document.visibilityState === 'hidden') this.#saveNow();
  };
}

/** What an interface sees of a `Studio`. */
export type StudioShape = { [K in keyof Studio]: Studio[K] };

/** The studio of this page. There can be only one: it owns the sound output and the MIDI port. */
let current: Pick<Studio, 'dispose'> | undefined;

/** A guest has the same shape, which its class promises, but not the same insides. */
async function asGuest(entry: Entry, core: WebAssembly.Module | Promise<WebAssembly.Module>): Promise<Studio> {
  const [module, { GuestStudio }] = await Promise.all([core, import('./jam/guest')]);
  const guest = new GuestStudio(module, entry);
  current = guest;
  return guest as StudioShape as Studio;
}

/** Compiled once; the page, the worklet and the export worker each make their own instance. */
async function loadCore(): Promise<WebAssembly.Module> {
  const version = import.meta.env.PROD ? `?v=${__CORE_VERSION__}` : '';
  const response = await fetch(`${import.meta.env.BASE_URL}roadie.wasm${version}`, { cache: 'no-cache' });
  if (!response.ok || !response.headers.get('content-type')?.includes('wasm')) {
    throw new Error('roadie.wasm is missing. Build it with "npm run wasm".');
  }
  // Stream correctly served WASM, keeping the buffered path for older engines and alternate MIME types.
  if (response.body && response.headers.get('content-type') === 'application/wasm' && WebAssembly.compileStreaming) {
    return WebAssembly.compileStreaming(response);
  }
  return WebAssembly.compile(await response.arrayBuffer());
}
