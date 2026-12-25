import { existsSync, readFileSync } from 'node:fs';
import type { EngineCmd } from '../../src/core/model';
import { SessionCore } from '../../src/core/session';
import { emptyStatus, readStatus, STATUS_LEN } from '../../src/core/status';
import { Core } from '../../src/core/wasm';

const file = new URL('../../public/roadie.wasm', import.meta.url);

/** The real core, compiled. */
export function coreBytes(): Uint8Array<ArrayBuffer> {
  if (!existsSync(file)) throw new Error('No roadie.wasm to test. Run "npm run wasm" first.');
  return new Uint8Array(readFileSync(file));
}
export const coreModule = new WebAssembly.Module(coreBytes());

/** An engine called the way the worklet calls it, one block at a time. */
export class TestEngine {
  readonly core = new Core(coreModule);
  readonly handle: number;
  readonly status = emptyStatus();

  constructor(readonly sampleRate = 48_000) {
    this.handle = this.core.fn.rh_engine_new(sampleRate);
  }
  send(commands: Uint8Array | EngineCmd[] | null): void {
    if (!commands) return;
    const json = Array.isArray(commands) ? new TextEncoder().encode(JSON.stringify(commands)) : commands;
    const code = this.core.fn.rh_engine_commands(this.handle, this.core.input(json));
    if (code !== 0) throw new Error(new TextDecoder().decode(this.core.output()));
  }
  /** Render whole blocks and return the loudest sample and whether all were finite. */
  render(seconds: number, block = 128): { peak: number; finite: boolean } {
    let peak = 0;
    let finite = true;
    for (let done = 0; done < seconds * this.sampleRate; done += block) {
      this.core.fn.rh_engine_process(this.handle, block);
      for (const at of [this.core.fn.rh_engine_left(this.handle), this.core.fn.rh_engine_right(this.handle)]) {
        for (const sample of new Float32Array(this.core.fn.memory.buffer, at, block)) {
          finite &&= Number.isFinite(sample);
          peak = Math.max(peak, Math.abs(sample));
        }
      }
    }
    return { peak, finite };
  }
  /** Everything queued, as JSON bytes, or null. */
  events(): Uint8Array | null {
    if (this.core.fn.rh_engine_events(this.handle) !== 0) throw new Error('events failed');
    return this.core.fn.rh_out_len() > 0 ? this.core.output() : null;
  }
  statusBlock(): Float64Array {
    const at = this.core.fn.rh_engine_status(this.handle);
    const block = new Float64Array(this.core.fn.memory.buffer, at, STATUS_LEN).slice();
    readStatus(block, this.status);
    return block;
  }
}

/** A session and an engine connected as they are in the app, without a browser. */
export class TestRig {
  readonly session = new SessionCore(coreModule);
  readonly engine = new TestEngine();

  constructor() {
    this.engine.send(this.session.fullSync());
  }
  dispatch(action: Parameters<SessionCore['dispatch']>[0]): void {
    this.engine.send(this.session.dispatch(action));
  }
  /** Run both for a while, ticking 60 times a second. Returns the loudest sample. */
  run(seconds: number): number {
    let peak = 0;
    for (let i = 0; i < Math.round(seconds * 60); i++) {
      peak = Math.max(peak, this.engine.render(1 / 60).peak);
      const events = this.engine.events();
      if (events) this.engine.send(this.session.events(events));
      this.engine.send(this.session.status(this.engine.statusBlock()));
    }
    return peak;
  }
}
