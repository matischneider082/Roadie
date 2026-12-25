/**
 * Reads the engine's flat status block into an `EngineStatus`.
 * The layout is documented in `crates/rh-wasm/src/status.rs`.
 */
import type { EngineStatus, GuitarMode, StringLive, TrackMeter, TransportState } from './model';

export const STATUS_LEN = 84;

const STATES: readonly TransportState[] = ['stopped', 'countIn', 'playing', 'recording', 'waiting'];
const MODES: readonly GuitarMode[] = ['single', 'multi', 'mpe'];
const TRACKS_AT = 13;
const STRINGS_AT = 45;
const INPUT_AT = 81;

export function emptyStatus(): EngineStatus {
  const track = (): TrackMeter => ({ id: 0, peak: 0 });
  const string = (): StringLive => ({ on: false, key: 0, fret: 0, vel: 0, bend: 0, level: 0 });
  return {
    state: 'stopped',
    tick: 0,
    countIn: 0,
    masterPeak: [0, 0],
    tracks: Array.from({ length: 16 }, track) as EngineStatus['tracks'],
    strings: Array.from({ length: 6 }, string) as EngineStatus['strings'],
    keys: [0, 0, 0, 0],
    mode: 'single',
    modeKnown: false,
    bendRange: 2,
    highFirst: false,
    previewingGroove: false,
    load: 0,
    voices: 0,
  };
}

/** Overwrites `into`, creating nothing: this runs 60 times a second. */
export function readStatus(block: Float64Array, into: EngineStatus): void {
  const at = (i: number) => block[i] ?? 0;
  into.state = STATES[at(0)] ?? 'stopped';
  into.tick = at(1);
  into.countIn = at(2);
  into.masterPeak[0] = at(3);
  into.masterPeak[1] = at(4);
  for (let i = 0; i < 4; i++) into.keys[i] = at(5 + i);
  into.mode = MODES[at(9)] ?? 'single';
  into.modeKnown = at(10) !== 0;
  into.load = at(11);
  into.voices = at(12);
  into.bendRange = at(INPUT_AT);
  into.previewingGroove = at(INPUT_AT + 2) !== 0;
  into.highFirst = at(INPUT_AT + 1) !== 0;
  for (let i = 0; i < into.tracks.length; i++) {
    const track = into.tracks[i]!;
    track.id = at(TRACKS_AT + i * 2);
    track.peak = at(TRACKS_AT + i * 2 + 1);
  }
  for (let i = 0; i < into.strings.length; i++) {
    const string = into.strings[i]!;
    const from = STRINGS_AT + i * 6;
    string.on = at(from) !== 0;
    string.key = at(from + 1);
    string.fret = at(from + 2);
    string.vel = at(from + 3);
    string.bend = at(from + 4);
    string.level = at(from + 5);
  }
}

/** Every key sounding from live input, lowest first, for `Studio.chordName`. */
export function heldKeys(status: EngineStatus): number[] {
  const held: number[] = [];
  status.keys.forEach((word, i) => {
    for (let bit = 0; bit < 32; bit++) if ((word >>> bit) & 1) held.push(i * 32 + bit);
  });
  return held;
}
