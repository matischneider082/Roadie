/**
 * The sound designer as the player meets it: a wish goes out, and what comes back is on the armed track.
 *
 *     await studio.ai.open();                     // when the panel is shown
 *     studio.ai.designer?.setKey(key, false);     // which service: choose, setKey, setModel, test, models
 *     studio.ai.ask('darker, like a cellar', 3);  // the first idea is heard as soon as it is there
 *     studio.ai.preview(turn, 1);                 // another one
 *     studio.ai.keep(turn, 1);                    // into My sounds
 *     studio.ai.back();                           // the sound from before the wish
 *
 * Every sound goes through the same actions as everything else, so each one is a single step to undo.
 * `state` is replaced when it changes, never mutated.
 */
import { Designer, type DesignerOptions, type DesignerState } from './ai';
import type { Action, Patch, SessionView, Track } from './model';

export interface AiState {
  /** Null until `open` is done. */
  readonly designer: DesignerState | null;
  /** The idea that is on the armed track now: which of `designer.turns`, and which of its sounds. */
  readonly trying: { readonly turn: number; readonly idea: number } | null;
  /** The name of the sound `back` brings back, while there is a point in it. */
  readonly before: string | null;
}

/** What this needs from the studio. */
export interface AiStage {
  view(): SessionView;
  dispatch(action: Action): void;
  notify(notice: string): void;
}

const NO_TRACK = 'Add a track first, so there is something to put the sound on.';

export class Ai {
  state: AiState = { designer: null, trying: null, before: null };
  /** Settings and the conversation. Null until `open` is done. */
  designer: Designer | null = null;

  #module: WebAssembly.Module;
  #options: DesignerOptions;
  #stage: AiStage;
  #opening: Promise<void> | null = null;
  /** The id of the idea on the track. Another one there means that the player has moved on. */
  #trying: { turn: number; idea: number; track: number; id: string } | null = null;
  #before: { track: number; patch: Patch } | null = null;
  #kept = new Set<string>();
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

  /** Ask for one to three sounds. The first is put on the track, unless a recording is running. */
  async ask(wish: string, ideas = 1): Promise<void> {
    await this.open();
    const { designer } = this;
    const track = this.#armed();
    if (!track) return this.#stage.notify(NO_TRACK);
    if (!designer || !wish.trim()) return;
    const reply = await designer.ask(wish, track.patch, Math.min(3, Math.max(1, ideas)));
    // What was being tried before is still there, and so is the way back from it.
    if (!reply) return;
    // Unless the player has gone on to something else meanwhile.
    const now = this.#armed();
    const waiting = now?.id === track.id && now.patch.id === track.patch.id;
    if (!waiting || this.#stage.view().recording) return;
    // From here on "back" is about the sound this wish was made with.
    this.#trying = null;
    this.preview(designer.state.turns.length - 1, 0);
  }

  /** Stop waiting for the answer. */
  cancel(): void {
    this.designer?.cancel();
  }

  /** Put an idea on the armed track. */
  preview(turn: number, idea: number): void {
    const patch = this.#idea(turn, idea);
    const track = this.#armed();
    if (!patch || !track) return;
    if (!this.#trying) this.#before = { track: track.id, patch: track.patch };
    this.#setSound(track.id, patch);
    if (turn === this.designer!.state.turns.length - 1) this.designer!.pick(idea);
    this.#trying = { turn, idea, track: track.id, id: patch.id };
    this.#changed();
  }

  /** Keep an idea under My sounds; the one on the track with the player's changes to the knobs. */
  keep(turn: number, idea: number): void {
    const patch = this.#idea(turn, idea);
    if (!patch) return;
    const trying = this.#trying?.turn === turn && this.#trying.idea === idea ? this.#trying : null;
    const { mySounds } = this.#stage.view();
    this.#stage.dispatch({ type: 'saveSound', patch: trying ? (this.#armed()?.patch ?? patch) : patch });
    if (this.#stage.view().mySounds === mySounds) return;
    this.#kept.add(`${turn}/${idea}`);
    // Keeping gives the sound its final name and id, on the track too.
    const playing = this.#armed();
    if (trying && playing) this.#trying = { ...trying, id: playing.patch.id };
    this.#changed();
  }
  isKept(turn: number, idea: number): boolean {
    return this.#kept.has(`${turn}/${idea}`);
  }

  /** Bring back the sound from before the idea that is being tried. An answer on its way is not wanted any more. */
  back(): void {
    if (!this.#trying || !this.#before) return;
    this.#trying = null;
    this.#setSound(this.#before.track, this.#before.patch);
    this.#changed();
  }

  /** Forget the conversation. Sounds stay as they are. */
  startOver(): void {
    this.designer?.startOver();
    this.#kept.clear();
    this.#trying = null;
    this.#before = null;
    this.#changed();
  }

  /** For the studio: an undo, another sound or another track ends the trying of an idea. */
  songChanged(): void {
    if (!this.#trying) return;
    const track = this.#armed();
    if (track?.id === this.#trying.track && track.patch.id === this.#trying.id) return;
    this.#trying = null;
    this.#changed();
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
    return this.designer?.state.turns[turn]?.reply.sounds[idea];
  }

  /** As a step of its own, whatever was being dragged before or comes after. */
  #setSound(track: number, patch: Patch): void {
    // The trying of another idea is over, but not because the player went elsewhere.
    const trying = this.#trying;
    this.#trying = null;
    this.#stage.dispatch({ type: 'endGesture' });
    this.#stage.dispatch({ type: 'setSound', track, patch });
    this.#stage.dispatch({ type: 'endGesture' });
    this.#trying = trying;
  }

  #changed(): void {
    const trying = this.#trying && { turn: this.#trying.turn, idea: this.#trying.idea };
    const before = trying && this.#before ? this.#before.patch.name : null;
    this.state = { designer: this.designer?.state ?? null, trying, before };
    for (const listener of this.#listeners) listener();
  }
}
