/**
 * Memory-safe access to one instance of `roadie.wasm`.
 *
 * Used on the page, in workers and in the AudioWorklet, so nothing here may rely on anything a
 * worklet lacks (`fetch`, `performance`). `TextEncoder` and `TextDecoder` are lacking there too:
 * the helpers that need one say so. The contract, including what each function does, is documented
 * in `crates/rh-wasm/src/lib.rs`.
 *
 * To call functions this file does not list, declare them where you use them and let a `Core` do
 * the rest:
 *
 *     declare module './wasm' {
 *       interface CoreExports {
 *         rh_tuner_read(tuner: number, len: number): number;
 *       }
 *     }
 *     const reading = core.json<Reading>((fn) => fn.rh_tuner_read(tuner, core.input(samples)));
 */

export interface CoreExports {
  memory: WebAssembly.Memory;
  rh_init(): void;
  rh_alloc(len: number): number;
  rh_free(): void;
  rh_out_ptr(): number;
  rh_out_len(): number;
  rh_commands_ptr(): number;
  rh_commands_len(): number;
  rh_panic_ptr(): number;
  rh_panic_len(): number;
  rh_debug_panic(): void;

  rh_engine_new(sampleRate: number): number;
  rh_engine_free(engine: number): void;
  rh_engine_commands(engine: number, len: number): number;
  rh_engine_midi(engine: number, status: number, data1: number, data2: number): void;
  rh_engine_midi_disconnected(engine: number): void;
  rh_engine_touch_on(engine: number, id: number, key: number, vel: number, string: number): void;
  rh_engine_touch_bend(engine: number, id: number, semis: number): void;
  rh_engine_touch_off(engine: number, id: number): void;
  rh_engine_process(engine: number, frames: number): number;
  rh_engine_left(engine: number): number;
  rh_engine_right(engine: number): number;
  rh_engine_events(engine: number): number;
  rh_engine_status(engine: number): number;
  rh_engine_set_load(engine: number, load: number): void;
  rh_status_len(): number;
  rh_status_json(len: number): number;

  rh_session_new(): number;
  rh_session_free(session: number): void;
  rh_session_live_plan(session: number, len: number): number;
  rh_session_live_apply(session: number, len: number): number;
  rh_session_transport(session: number): number;
  rh_session_dispatch(session: number, len: number): number;
  rh_session_roadie(session: number, run: number, ready: number, len: number): number;
  rh_session_events(session: number, len: number): number;
  rh_session_status(session: number, len: number): number;
  rh_session_full_sync(session: number): number;
  rh_session_full_view(session: number): number;
  rh_session_load_settings(session: number, len: number): number;
  rh_session_settings(session: number): number;
  rh_session_project_json(session: number): number;
  rh_session_export_midi(session: number): number;
  rh_session_export_wav(session: number, sampleRate: number): number;
  rh_session_track_files(session: number, sampleRate: number): number;
  rh_session_track_now(session: number): number;
  rh_session_track_make(session: number): number;
  rh_session_track_summary(session: number): number;
  rh_session_export_sounds(session: number, len: number): number;
  rh_session_instruments_needed(session: number): number;
  rh_session_refresh_instrument(session: number, len: number): number;
  rh_sanitize_sound(len: number): number;
  rh_preview_touch(): number;
  rh_catalog(): number;
  rh_sound(len: number): number;
  rh_chord_name(len: number): number;
  rh_styles(): number;
  rh_understand(len: number): number;
  rh_compose(len: number): number;
  rh_lesson(len: number): number;
  rh_practice(len: number): number;
  rh_place_on_neck(session: number, key: number, nearFret: number): number;
}

export type Bytes = Uint8Array<ArrayBuffer>;

/** The core hit a bug and stopped. Its instance is unusable; the message says what happened. */
export class CoreCrash extends Error {
  override name = 'CoreCrash';
}

// Made when first needed, because the AudioWorklet loads this file and has neither.
let encoder: TextEncoder | undefined;
let decoder: TextDecoder | undefined;
/** Not in an AudioWorklet. */
export const encode = (text: string): Bytes => (encoder ??= new TextEncoder()).encode(text) as Bytes;
/** Not in an AudioWorklet. */
export const decode = (bytes: Uint8Array): string => (decoder ??= new TextDecoder()).decode(bytes);

export class Core {
  readonly fn: CoreExports;
  #memory: Bytes = new Uint8Array(0);

  constructor(module: WebAssembly.Module) {
    this.fn = new WebAssembly.Instance(module, {}).exports as unknown as CoreExports;
    this.fn.rh_init();
  }

  /**
   * All of the instance's memory. Any call into the core may grow it, which detaches earlier
   * views, so read this property again after each call rather than keeping it.
   */
  get memory(): Bytes {
    const buffer = this.fn.memory.buffer as ArrayBuffer;
    if (this.#memory.buffer !== buffer) this.#memory = new Uint8Array(buffer);
    return this.#memory;
  }

  // ------------------------------------------------------------------ handing data in

  /** Copy bytes in for the next call and return their length, which that call takes. */
  input(data: Uint8Array): number {
    const at = this.fn.rh_alloc(data.length) >>> 0;
    this.memory.set(data, at);
    return data.length;
  }
  /** The same for text. Not in an AudioWorklet. */
  inputText(text: string): number {
    return this.input(encode(text));
  }
  /** The same for anything JSON can hold. Not in an AudioWorklet. */
  inputJson(value: unknown): number {
    return this.inputText(JSON.stringify(value));
  }

  // ------------------------------------------------------------------ calling (page and workers)

  /**
   * Make a call. A panic in the core reaches JavaScript as a bare "unreachable" trap; this throws a
   * `CoreCrash` with the panic's own message instead, after which the instance must not be used.
   */
  call<T>(f: (fn: CoreExports) => T): T {
    try {
      return f(this.fn);
    } catch (error) {
      if (error instanceof CoreCrash) throw error;
      throw new CoreCrash(decode(this.panicText()) || String(error), { cause: error });
    }
  }
  /** Make a call that returns 0 or 1, and return the bytes it produced. Throws the core's reason. */
  data(f: (fn: CoreExports) => number): Bytes {
    const failed = this.call(f) !== 0;
    const output = this.output();
    if (failed) throw new Error(`The core refused a call: ${decode(output)}`);
    return output;
  }
  text(f: (fn: CoreExports) => number): string {
    return decode(this.data(f));
  }
  /** `T` is the caller's promise about what the core writes. */
  json<T>(f: (fn: CoreExports) => number): T {
    return JSON.parse(this.text(f)) as T;
  }

  // ------------------------------------------------------------------ taking data out

  /** A copy of what the last call produced. */
  output(): Bytes {
    return this.#copy(this.fn.rh_out_ptr(), this.fn.rh_out_len());
  }

  /** A copy of the engine commands the last session call produced, or null if there were none. */
  commands(): Bytes | null {
    const len = this.fn.rh_commands_len();
    return len === 0 ? null : this.#copy(this.fn.rh_commands_ptr(), len);
  }

  /** UTF-8 text of the panic that ended this instance. Empty if it did not panic. */
  panicText(): Bytes {
    return this.#copy(this.fn.rh_panic_ptr(), this.fn.rh_panic_len());
  }

  #copy(ptr: number, len: number): Bytes {
    const at = ptr >>> 0;
    return this.memory.slice(at, at + len);
  }
}
