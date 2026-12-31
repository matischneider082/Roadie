/**
 * The document layer (`rh-session`) running in WebAssembly, with typed inputs and outputs.
 * Knows nothing about audio, storage or the page: `studio.ts` connects it to those.
 */
import type { Action, Catalog, Patch, SessionView, TransportState } from './model';
import type { Brief, StyleInfo, Understood } from './compose';
import type { Lesson, Study } from './harmony';
import { STATUS_LEN } from './status';
import type { TrackNow } from './tracks';
import { applyDelta, type ViewDelta } from './view';
import { Core, CoreCrash, decode, encode, type Bytes, type CoreExports } from './wasm';

export { CoreCrash };

/**
 * Touch ids from here up are for the editor to let notes be heard. They sound like any other touch
 * but are not music: neither Capture nor a recording takes notice of them. Fingers stay below.
 * The same number as `rh_session::PREVIEW_TOUCH`.
 */
export const PREVIEW_TOUCH = 0x0080_0000;

/** Whole numbers in the core. */
const WHOLE = new Set([
  'tick', 'start', 'end', 'len', 'at', 'grid', 'contentLen', 'key', 'vel', 'semitones', 'transpose',
]);
/** For `JSON.stringify`, so that a drag may pass fractions of a tick or semitone. */
export function roundWhole(this: unknown, field: string, value: unknown): unknown {
  if (field === 'drawbars' && Array.isArray(value)) return value.map(Math.round);
  return typeof value === 'number' && WHOLE.has(field) ? Math.round(value) : value;
}

/** Local AG-UI events from rh_ai::roadie. The panel displays results, never replays arguments. */
export type RoadieEvent =
  | { type: 'RUN_STARTED' | 'RUN_FINISHED'; threadId: string; runId: string }
  | { type: 'TOOL_CALL_START'; toolCallId: string; toolCallName: string }
  | { type: 'TOOL_CALL_ARGS'; toolCallId: string; delta: string }
  | { type: 'TOOL_CALL_END'; toolCallId: string }
  | { type: 'TOOL_CALL_RESULT'; toolCallId: string; messageId: string; role: 'tool'; content: string }
  | { type: 'TEXT_MESSAGE_START'; messageId: string; role: 'assistant' }
  | { type: 'TEXT_MESSAGE_CONTENT'; messageId: string; delta: string }
  | { type: 'TEXT_MESSAGE_END'; messageId: string };

export class SessionCore {
  /** Replaced, never mutated, when something changes. */
  view!: SessionView;
  /** What the core says at the moment. `view.notice` may come from the page instead. */
  notice: string | null = null;
  /** The instance the session lives in, for calls that need no session. */
  readonly core: Core;
  #session: number;

  constructor(module: WebAssembly.Module) {
    this.core = new Core(module);
    if (this.core.fn.rh_status_len() !== STATUS_LEN) {
      throw new Error('roadie.wasm does not match this page. Rebuild it with "npm run wasm".');
    }
    this.#session = this.core.call((fn) => fn.rh_session_new());
    this.fullSync();
  }

  /** Validate a live MCP operation against the open song without mutating it, returning read data or planned edits. */
  livePlan(operation: object) {
    return this.core.json<{ data: object } | { actions: Action[]; level: boolean }>(
      (fn) => fn.rh_session_live_plan(this.#session, this.core.inputJson(operation)),
    );
  }

  /** Read expected transport position and recording state so live MCP sees queued commands. */
  transport() {
    const [[state, tick], recording] = this.core.json<[[TransportState, number], boolean]>(
      (fn) => fn.rh_session_transport(this.#session),
    );
    return { state, tick, recording };
  }

  /** Commit pre-validated live MCP edits as a single undo step and return engine commands. */
  applyEdits(actions: Action[]): Bytes | null {
    return this.#update((fn) => fn.rh_session_live_apply(this.#session, this.core.inputJson(actions)));
  }

  // Each of these returns commands to pass on to the engine, already encoded, or null.

  dispatch(action: Action): Bytes | null {
    const json = encode(JSON.stringify(action, roundWhole));
    return this.#update((fn) => fn.rh_session_dispatch(this.#session, this.core.input(json)));
  }
  roadie(run: number, request: string, ready: boolean): { events: RoadieEvent[]; commands: Bytes | null } {
    const [events, delta] = this.core.json<[RoadieEvent[], ViewDelta | null]>((fn) =>
      fn.rh_session_roadie(this.#session, run, Number(ready), this.core.inputJson(request)),
    );
    if (delta) this.#take(delta);
    return { events, commands: this.core.commands() };
  }

  /** Takes events exactly as the engine encoded them. */
  events(json: Uint8Array): Bytes | null {
    return this.#update((fn) => fn.rh_session_events(this.#session, this.core.input(json)));
  }
  status(block: Float64Array): Bytes | null {
    const bytes = new Uint8Array(block.buffer, block.byteOffset, block.byteLength);
    return this.#update((fn) => fn.rh_session_status(this.#session, this.core.input(bytes)));
  }
  loadSettings(json: string): Bytes | null {
    return this.#update((fn) => fn.rh_session_load_settings(this.#session, this.core.inputText(json)));
  }
  /** Everything a fresh engine needs to know. */
  fullSync(): Bytes | null {
    return this.#update((fn) => fn.rh_session_full_sync(this.#session));
  }
  /** Call once the engine has a recorded instrument, so that sounds using it are built again. */
  refreshInstrument(id: string): Bytes | null {
    return this.#update((fn) => fn.rh_session_refresh_instrument(this.#session, this.core.inputText(id)));
  }

  /** Ids of the recorded instruments this song uses, the most urgent first. */
  instrumentsNeeded(): string[] {
    return this.core.json<string[]>((fn) => fn.rh_session_instruments_needed(this.#session));
  }
  /** Input set-up, learned controls and own sounds. Save it when `input`, `mappings` or `mySounds` change. */
  settingsJson(): string {
    return this.core.text((fn) => fn.rh_session_settings(this.#session));
  }
  projectJson(): string {
    return this.core.text((fn) => fn.rh_session_project_json(this.#session));
  }
  /** Text of a `.rhsound.json` file with these own sounds, or all of them. */
  soundsJson(ids: readonly string[] = []): string {
    return this.core.text((fn) => fn.rh_session_export_sounds(this.#session, this.core.inputJson(ids)));
  }
  /** The view as the core sees it, for checking `view` against. */
  fullView(): SessionView {
    return this.core.json<SessionView>((fn) => fn.rh_session_full_view(this.#session));
  }
  exportMidi(): Bytes {
    return this.core.data((fn) => fn.rh_session_export_midi(this.#session));
  }
  /** Takes seconds for a long song. Empty if there is nothing in it to hear. */
  exportWav(sampleRate: number): Bytes {
    return this.core.data((fn) => fn.rh_session_export_wav(this.#session, sampleRate));
  }

  /**
   * Begin to make a file for each track that can be heard. Go on with `makeTrack` until `trackNow` is null;
   * `makeTracks` in `tracks.ts` does all of it.
   */
  trackFiles(sampleRate: number): { folder: string; names: string[]; fileBytes: number } | { refused: string } {
    return this.core.json((fn) => fn.rh_session_track_files(this.#session, sampleRate));
  }
  trackNow(): TrackNow | null {
    return this.core.json<TrackNow | null>((fn) => fn.rh_session_track_now(this.#session));
  }
  /** The next WAV file. Empty when a track is too loud, so that none of those made before can be used. */
  makeTrack(): Bytes {
    return this.core.data((fn) => fn.rh_session_track_make(this.#session));
  }
  trackSummary(): string {
    return this.core.text((fn) => fn.rh_session_track_summary(this.#session));
  }

  catalog(): Catalog {
    return this.core.json<Catalog>((fn) => fn.rh_catalog());
  }
  /** Resolve a factory sound or song-tuned variation by id so practice loads the exact patch. */
  sound(id: string): Patch | null {
    return this.core.json<Patch | null>((fn) => fn.rh_sound(this.core.inputText(id)));
  }
  /** The sound with every number in range, as it would be after `setSound`. */
  sanitize(patch: Patch): Patch {
    const json = encode(JSON.stringify(patch, roundWhole));
    return this.core.json<Patch>((fn) => fn.rh_sanitize_sound(this.core.input(json)));
  }
  chordName(keys: readonly number[]): string | null {
    const bytes = Uint8Array.from(keys, (key) => Math.min(127, Math.max(0, key)));
    return this.core.text((fn) => fn.rh_chord_name(this.core.input(bytes))) || null;
  }
  styles(): StyleInfo[] {
    return this.core.json<StyleInfo[]>((fn) => fn.rh_styles());
  }
  understand(description: string): Understood {
    return this.core.json<Understood>((fn) => fn.rh_understand(this.core.inputText(description)));
  }
  /** A whole song as text, for `loadProject`. The same brief always gives the same one. */
  compose(brief: Brief): string {
    return this.core.text((fn) => fn.rh_compose(this.core.inputJson(brief)));
  }
  lesson(study: Study, tuning: readonly number[], transpose: number): Lesson {
    return this.core.json<Lesson>((fn) => fn.rh_lesson(this.core.inputJson([study, tuning, transpose])));
  }
  feedback(study: Study, keys: number[], transpose: number): string {
    return this.core.text((fn) => fn.rh_practice(this.core.inputJson([study, keys, transpose])));
  }
  placeOnNeck(key: number, nearFret: number): { string: number; fret: number } | null {
    const place = this.core.call((fn) => fn.rh_place_on_neck(this.#session, key, nearFret));
    return place === 0 ? null : { string: place >> 8, fret: place & 255 };
  }

  /** For tests: make the core panic. */
  crash(): void {
    this.core.call((fn) => fn.rh_debug_panic());
  }

  #update(f: (fn: CoreExports) => number): Bytes | null {
    const changes = this.core.data(f);
    if (changes.length > 0) {
      this.#take(JSON.parse(decode(changes)) as ViewDelta);
    }
    return this.core.commands();
  }
  #take(delta: ViewDelta): void {
    this.view = applyDelta(this.view ?? null, delta);
    this.notice = delta.notice;
  }
}
