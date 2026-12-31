/**
 * The sound designer as the player meets it: a wish goes out, and what comes back is on the armed track.
 *
 *     await studio.ai.open();                     // when the panel is shown
 *     studio.ai.designer?.setKey(key, false);     // which service: choose, setKey, setModel, test, models
 *     studio.ai.ask('darker, like a cellar', 3);  // the first idea is heard as soon as it is there
 *     studio.ai.preview(turn, 1);                 // another one
 *     studio.ai.keep(turn, 1);                    // into My sounds
 *     studio.ai.back();                           // the sound from before the wish
 *     studio.ai.backToFirst();                    // the sound from before the conversation
 *     studio.ai.watch(null);                      // when the panel is closed: a wish goes on, but only waits then
 *
 * Every sound goes through the same actions as everything else, so each one is a single step to undo.
 * `state` is replaced when it changes, never mutated.
 */
import { Designer, type DesignerOptions, type DesignerState, type Turn } from './ai';
import type { Action, Patch, SessionView, Track } from './model';

export interface AiState {
  /** Null until `open` is done. */
  readonly designer: DesignerState | null;
  /** The idea that is on the armed track now: which of `designer.turns`, and which of its sounds. */
  readonly trying: { readonly turn: number; readonly idea: number } | null;
  /** The name of the sound `back` brings back, while there is a point in it. */
  readonly before: string | null;
  /** The name of the sound `backToFirst` brings back, unless it is on the track or `back` leads there. */
  readonly first: string | null;
  /** What became of a wish while nobody was looking. */
  readonly unseen: 'sounds' | 'trouble' | null;
  /** The conversation was cleared, and `bringBack` can still undo that. */
  readonly cleared: boolean;
}

/** The conversation, only the news of what came of a wish, or neither. */
export type Watched = 'conversation' | 'news' | null;

/** What this needs from the studio. */
export interface AiStage {
  view(): SessionView;
  dispatch(action: Action): void;
  notify(notice: string): void;
}

const NO_TRACK = 'Add a track first, so there is something to put the sound on.';
const NOT_ANSWERED = 'Your wish for a sound could not be answered. Open Roadie to see why.';

/** "Low Lamp, Wet Brick and Cellar Keys are" */
export function namesOf(sounds: readonly Pick<Patch, 'name'>[]): string {
  const names = sounds.map(({ name }) => name);
  const last = names.pop();
  return names.length ? `${names.join(', ')} and ${last} are` : `${last} is`;
}

interface Tried {
  turn: number;
  idea: number;
  track: number;
  id: string;
}
interface Conversation {
  kept: Set<string>;
  /** Ideas as the player has made them, by the same names as `kept`. */
  tuned: Map<string, Patch>;
  /** The id of the idea on the track. Another one there means that the player has moved on. */
  trying: Tried | null;
  before: { track: number; patch: Patch } | null;
}
const nothingYet = (): Conversation => ({ kept: new Set(), tuned: new Map(), trying: null, before: null });

export class Ai {
  state: AiState = { designer: null, trying: null, before: null, first: null, unseen: null, cleared: false };
  /** Settings and the conversation. Null until `open` is done. */
  designer: Designer | null = null;

  #module: WebAssembly.Module;
  #options: DesignerOptions;
  #stage: AiStage;
  #opening: Promise<void> | null = null;
  #talk = nothingYet();
  /** What was on each track before the first idea of this conversation. */
  #first = new Map<number, Patch>();
  #cleared: (Conversation & { turns: readonly Turn[] }) | null = null;
  #watched: Watched = 'conversation';
  #unseen: AiState['unseen'] = null;
  #listeners = new Set<() => void>();

  constructor(module: WebAssembly.Module, stage: AiStage, options: DesignerOptions = {}) {
    this.#module = module;
    this.#stage = stage;
    this.#options = options;
  }

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /** Get ready to ask. Harmless when already done. */
  open(): Promise<void> {
    this.#opening ??= Designer.create(this.#module, this.#options).then((designer) => {
      this.designer = designer;
      designer.subscribe(() => this.#changed());
      this.#changed();
    });
    return this.#opening;
  }

  /**
   * What the player looks at. Unless it is the conversation, nothing that arrives touches the song by itself, and
   * whoever sees not even the news of it gets a notice.
   */
  watch(what: Watched): void {
    this.#watched = what;
    if (what !== 'conversation' || !this.#unseen) return;
    this.#unseen = null;
    this.#changed();
  }

  /** Ask for one to three sounds. The first is put on the track, unless a recording is running. */
  async ask(wish: string, ideas = 1): Promise<void> {
    await this.open();
    const { designer } = this;
    const track = this.#armed();
    if (!track) return this.#stage.notify(NO_TRACK);
    if (!designer || !wish.trim()) return;
    const reply = await designer.ask(wish, track.patch, Math.min(3, Math.max(1, ideas)));
    // What was being tried before is still there, and so is the way back from it.
    if (!reply) {
      if (this.#watched !== 'conversation' && designer.state.problem) this.#tell('trouble', NOT_ANSWERED);
      return;
    }
    this.#cleared = null;
    if (designer.state.turns.length === 1) this.#first.clear();
    if (this.#watched !== 'conversation') {
      return this.#tell('sounds', `${namesOf(reply.sounds)} ready. Open Roadie to try ${reply.sounds.length > 1 ? 'them' : 'it'}.`);
    }
    // Unless the player has gone on to something else meanwhile.
    const now = this.#armed();
    const waiting = now?.id === track.id && now.patch.id === track.patch.id;
    if (!waiting || this.#stage.view().recording) return this.#changed();
    // From here on "back" is about the sound this wish was made with.
    this.#talk.trying = null;
    this.preview(designer.state.turns.length - 1, 0);
  }

  #tell(unseen: AiState['unseen'], notice: string): void {
    this.#unseen = unseen;
    this.#changed();
    if (!this.#watched) this.#stage.notify(notice);
  }

  /** Stop waiting for the answer. */
  cancel(): void {
    this.designer?.cancel();
  }

  /** Put an idea on the armed track, as the player has left it. */
  preview(turn: number, idea: number): void {
    const patch = this.#idea(turn, idea);
    const track = this.#armed();
    if (!patch || !track) return;
    if (!this.#first.has(track.id)) this.#first.set(track.id, track.patch);
    if (!this.#talk.trying) this.#talk.before = { track: track.id, patch: track.patch };
    this.#setSound(track.id, patch);
    if (turn === this.designer!.state.turns.length - 1) this.designer!.pick(idea);
    this.#talk.trying = { turn, idea, track: track.id, id: patch.id };
    this.#changed();
  }

  /** Keep an idea under My sounds; the one on the track with the player's changes to the knobs. */
  keep(turn: number, idea: number): void {
    const patch = this.#idea(turn, idea);
    if (!patch) return;
    const { trying: tried, kept, tuned } = this.#talk;
    const trying = tried?.turn === turn && tried.idea === idea ? tried : null;
    const { mySounds } = this.#stage.view();
    this.#stage.dispatch({ type: 'saveSound', patch: trying ? (this.#armed()?.patch ?? patch) : patch });
    if (this.#stage.view().mySounds === mySounds) return;
    kept.add(nameOf(turn, idea));
    // Keeping gives the sound its final name and id, on the track too.
    const playing = this.#armed();
    if (trying && playing) {
      this.#talk.trying = { ...trying, id: playing.patch.id };
      tuned.set(nameOf(turn, idea), playing.patch);
    }
    this.#changed();
  }
  isKept(turn: number, idea: number): boolean {
    return this.#talk.kept.has(nameOf(turn, idea));
  }

  /** Bring back the sound from before the idea that is being tried. An answer on its way is not wanted any more. */
  back(): void {
    const { trying, before } = this.#talk;
    if (!trying || !before) return;
    this.#talk.trying = null;
    this.#setSound(before.track, before.patch);
    this.#changed();
  }

  /** Bring back the sound from before the conversation. */
  backToFirst(): void {
    const track = this.#armed();
    const first = track && this.#first.get(track.id);
    if (!first) return;
    this.#talk.trying = null;
    this.#setSound(track.id, first);
    this.#changed();
  }

  /** Clear the conversation. Sounds stay as they are, and until the next answer all of it can be brought back. */
  startOver(): void {
    const turns = this.designer?.state.turns ?? [];
    if (turns.length) this.#cleared = { ...this.#talk, turns };
    this.#talk = nothingYet();
    this.designer?.startOver();
    this.#changed();
  }
  bringBack(): void {
    if (!this.#cleared) return;
    const { turns, ...talk } = this.#cleared;
    this.#cleared = null;
    this.#talk = talk;
    this.designer!.bringBack(turns);
    this.songChanged();
    this.#changed();
  }

  /** For the studio: an undo, another sound or another track ends the trying of an idea. */
  songChanged(): void {
    // Everything is undone, or this is another song: there is nothing to go back to.
    if (!this.#stage.view().canUndo) this.#first.clear();
    const { trying, tuned } = this.#talk;
    const track = this.#armed();
    if (trying && track?.id === trying.track && track.patch.id === trying.id) tuned.set(nameOf(trying.turn, trying.idea), track.patch);
    else this.#talk.trying = null;
    if (trying !== this.#talk.trying || this.state.first !== this.#nameOfFirst()) this.#changed();
  }

  dispose(): void {
    this.#listeners.clear();
    this.designer?.dispose();
  }

  #armed(): Track | undefined {
    const { project, armed } = this.#stage.view();
    return project.tracks.find((track) => track.id === armed);
  }

  #idea(turn: number, idea: number): Patch | undefined {
    return this.#talk.tuned.get(nameOf(turn, idea)) ?? this.designer?.state.turns[turn]?.reply.sounds[idea];
  }

  #nameOfFirst(): string | null {
    const track = this.#armed();
    const first = track && this.#first.get(track.id);
    if (!first || track.patch.id === first.id) return null;
    const { trying, before } = this.#talk;
    return trying && before?.patch.id === first.id ? null : first.name;
  }

  /** As a step of its own, whatever was being dragged before or comes after. */
  #setSound(track: number, patch: Patch): void {
    // The trying of another idea is over, but not because the player went elsewhere.
    const { trying } = this.#talk;
    this.#talk.trying = null;
    this.#stage.dispatch({ type: 'endGesture' });
    this.#stage.dispatch({ type: 'setSound', track, patch });
    this.#stage.dispatch({ type: 'endGesture' });
    this.#talk.trying = trying;
  }

  #changed(): void {
    const { trying, before } = this.#talk;
    this.state = {
      designer: this.designer?.state ?? null,
      trying: trying && { turn: trying.turn, idea: trying.idea },
      before: trying && before ? before.patch.name : null,
      first: this.#nameOfFirst(),
      unseen: this.#unseen,
      cleared: this.#cleared !== null,
    };
    for (const listener of this.#listeners) listener();
  }
}

const nameOf = (turn: number, idea: number): string => `${turn}/${idea}`;
