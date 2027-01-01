/**
 * Pure controller logic: tap tempo averaging, XY pad geometry & presets, dynamic pedal subtitles
 * (future-proofed for optional amp cab/mic fields), quick recall slot building, what the connection means for the pads,
 * and safe haptics.
 */
import type { Jam } from '../../core/jam';
import type { Patch, RemoteCommand, Track } from '../../core/model';
import { MACRO_NAMES } from '../../core/music';
import { AMPS, CABS, DIRTS, kindOf, MICS, MOTIONS } from '../board/kinds';
import { isEmptyPlace, MACRO, resolvedCab, switchedOff, type Pedal } from '../board/pedals';
import { connection, hostName, ownRights, waitingFor } from '../jam/peopleWords';

/** The three large-target surfaces of the companion controller. */
export type ControllerSurface = 'pedals' | 'shortcuts' | 'xy';

/** Whether the XY pad holds its position on release or springs back to neutral. */
export type XYMode = 'latch' | 'spring';

/** Whether the quick recall pads switch tracks or load presets on the armed track. */
export type RecallKind = 'tracks' | 'sounds';

/** A pair of macro indices controlled simultaneously on the XY pad. */
export interface XYPair {
  readonly id: string;
  readonly label: string;
  readonly x: number;
  readonly y: number;
}

/** What a finger moves sideways, and what upwards. */
export type Knobs = Pick<XYPair, 'x' | 'y'>;

/** Quick dual-axis presets for the XY expression pad. */
export const XY_PRESETS: readonly XYPair[] = [
  { id: 'drive-tone', label: 'Drive × Tone', x: MACRO.drive, y: MACRO.tone },
  { id: 'motion-space', label: 'Motion × Space', x: MACRO.motion, y: MACRO.space },
  { id: 'echo-space', label: 'Echo × Space', x: MACRO.echo, y: MACRO.space },
  { id: 'tone-sustain', label: 'Tone × Sustain', x: MACRO.tone, y: MACRO.sustain },
] as const;

/** Safe tempo range matching `crates/rh-jam/src/rights.rs`. */
export const MIN_BPM = 30;
export const MAX_BPM = 300;
/** Gaps longer than this reset the tap streak (slower than ~27 BPM). */
export const TAP_RESET_MS = 2200;
/** Faster taps than this are bounce noise (faster than 400 BPM). */
const TAP_MIN_MS = 150;
/** Number of recent taps retained for the moving average. */
const TAP_WINDOW = 7;

/** Multi-tap moving average tempo calculator with automatic timeout reset. */
export class TapTempo {
  #taps: number[] = [];

  /** Number of taps in the current streak. */
  get count(): number {
    return this.#taps.length;
  }

  /** Clear the tap history. */
  reset(): void {
    this.#taps = [];
  }

  /** Record a tap at `nowMs` and return the averaged BPM (clamped 30–300), or null on the first tap. */
  tap(nowMs: number): number | null {
    if (!Number.isFinite(nowMs)) return null;
    const last = this.#taps.at(-1);
    if (last !== undefined) {
      const gap = nowMs - last;
      if (gap < 0 || gap > TAP_RESET_MS) {
        this.#taps = [nowMs];
        return null;
      }
      if (gap < TAP_MIN_MS) return this.#average();
    }
    this.#taps.push(nowMs);
    if (this.#taps.length > TAP_WINDOW) this.#taps.shift();
    return this.#average();
  }

  /** Compute the rounded BPM from the intervals between recorded taps. */
  #average(): number | null {
    if (this.#taps.length < 2) return null;
    const span = this.#taps.at(-1)! - this.#taps[0]!;
    const avgMs = span / (this.#taps.length - 1);
    if (avgMs <= 0) return null;
    const bpm = Math.round(60_000 / avgMs);
    return Math.min(MAX_BPM, Math.max(MIN_BPM, bpm));
  }
}

/** Live amp subtitle using canonical cab and mic names, hiding inactive mics on direct cabs. */
export function formatAmpRig(shape: Patch['shape']): string {
  const parts: string[] = [kindOf(AMPS, shape.amp).name];
  if (shape.cab !== 'matched') {
    parts.push(kindOf(CABS, shape.cab).name);
  }
  if (resolvedCab(shape) !== 'direct') {
    parts.push(kindOf(MICS, shape.mic).name);
  }
  return parts.join(' · ');
}

/** A pedal can be on and still change nothing. Beside its lamp, 0% would look like a fault. */
function howMuch(value: number | undefined, words?: string): string {
  const percent = Math.round(clamp01(value ?? 0) * 100);
  return percent === 0 ? 'Turned down' : (words ?? `${percent}%`);
}

/** Live secondary label displayed on each of the 6 stompbox pads. */
export function pedalSubtitle(patch: Patch, pedal: Pedal): string {
  if (isEmptyPlace(patch, pedal)) return `Add ${pedal}`;
  switch (pedal) {
    case 'leveler':
      return howMuch(patch.shape.squash);
    case 'dirt':
      return kindOf(DIRTS, patch.dirt.kind).name;
    case 'amp':
      return kindOf(AMPS, patch.shape.amp).name;
    case 'motion':
      return howMuch(patch.macros[MACRO.motion], kindOf(MOTIONS, patch.motion).name);
    case 'echo':
      return howMuch(patch.macros[MACRO.echo]);
    case 'space':
      return howMuch(patch.macros[MACRO.space]);
  }
}

/** Clamp a floating-point control value to the unit interval `[0, 1]`. */
export const clamp01 = (value: number): number => (Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : 0);

/** Map a pointer coordinate inside a bounding box to normalized `{ x, y }` (Y increases upwards). */
export function xyValuesFromPoint(
  clientX: number,
  clientY: number,
  rect: Pick<DOMRect, 'left' | 'top' | 'width' | 'height'>,
): { x: number; y: number } {
  if (rect.width <= 0 || rect.height <= 0) return { x: 0.5, y: 0.5 };
  const x = clamp01((clientX - rect.left) / rect.width);
  const y = clamp01(1 - (clientY - rect.top) / rect.height);
  return { x, y };
}

/**
 * Return the resting `(x, y)` macro values used when releasing the XY pad in Spring mode: those of the sound itself, or
 * where the finger found them when nobody knows these.
 */
export function xySpringNeutral(
  usualMacros: readonly number[] | null | undefined,
  pair: Knobs,
  before?: { x: number; y: number },
): { x: number; y: number } {
  return {
    x: clamp01(usualMacros?.[pair.x] ?? before?.x ?? 0.5),
    y: clamp01(usualMacros?.[pair.y] ?? before?.y ?? 0.5),
  };
}

/** Another knob for one of the two axes. The one that is on the other axis already changes places with it. */
export function chooseAxis({ x, y }: Knobs, axis: 'x' | 'y', macro: number): Knobs {
  if (axis === 'x') return { x: macro, y: macro === y ? x : y };
  return { x: macro === x ? y : x, y: macro };
}

/** Why moving a knob changes nothing one can hear: what to switch on, or the place that is empty. */
export function whatStops(sound: Patch, macro: number): { command: RemoteCommand } | { empty: 'motion' } | null {
  if (macro === MACRO.motion && isEmptyPlace(sound, 'motion')) return { empty: 'motion' };
  const off = switchedOff(sound, macro);
  return off && { command: off.command };
}

/** Format a macro index and unit value as a compact readout, e.g. `"Drive 64"`. */
export function formatMacroReadout(index: number, value: number): string {
  const name = MACRO_NAMES[index] ?? `Macro ${index + 1}`;
  return `${name} ${Math.round(clamp01(value) * 100)}`;
}

/** One of the quick recall pads on the Shortcuts deck. */
export interface RecallSlot {
  readonly slot: number;
  readonly id: string | number;
  readonly title: string;
  /** Empty when it would only say the title again. */
  readonly detail: string;
  readonly active: boolean;
  readonly kind: RecallKind;
}

/** Number of sounds offered on the Shortcuts deck. */
export const RECALL_SLOT_COUNT = 6;

/** Build a slot for every track, or for 6 saved and factory sounds, for stage switching. */
export function buildRecallSlots(
  tracks: readonly Track[],
  armedId: number | null,
  mySounds: readonly Patch[],
  catalogPatches: readonly Patch[],
  kind: RecallKind,
): RecallSlot[] {
  if (kind === 'tracks') {
    return tracks.map((track, i) => ({
      slot: i + 1,
      id: track.id,
      title: track.name,
      detail: track.patch.name === track.name ? '' : track.patch.name,
      active: track.id === armedId,
      kind: 'tracks',
    }));
  }
  const armedPatchId = tracks.find(({ id }) => id === armedId)?.patch.id ?? null;
  const chosen: Patch[] = [];
  const seen = new Set<string>();
  const add = (patch: Patch) => {
    if (chosen.length >= RECALL_SLOT_COUNT || seen.has(patch.id)) return;
    seen.add(patch.id);
    chosen.push(patch);
  };
  // User's own sounds come first; fill remaining slots with varied factory sounds.
  for (const patch of mySounds) add(patch);
  const categories = new Set<string>();
  for (const patch of catalogPatches) {
    if (patch.category === 'drums') continue;
    if (!categories.has(patch.category)) {
      categories.add(patch.category);
      add(patch);
    }
  }
  for (const patch of catalogPatches) {
    if (patch.category !== 'drums') add(patch);
  }
  for (const patch of catalogPatches) add(patch);
  return chosen.map((patch, i) => ({
    slot: i + 1,
    id: patch.id,
    title: patch.name,
    detail: patch.category.charAt(0).toUpperCase() + patch.category.slice(1),
    active: patch.id === armedPatchId,
    kind: 'sounds',
  }));
}

/** Connection state summary shown in the controller header strip. */
export interface ConnectionSummary {
  readonly label: string;
  readonly detail: string;
  readonly live: boolean;
  readonly warning: boolean;
}

const atStart = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/** What this screen controls, and whether that still holds. */
export function connectionSummary(jam: Jam | null): ConnectionSummary {
  if (!jam) return { label: 'This device only', detail: 'How to connect', live: false, warning: false };
  const label = atStart(hostName(jam));
  if (jam.state === 'reconnecting') return { label, detail: 'Connecting again', live: false, warning: true };
  if (jam.me?.muted) return { label, detail: ownRights(jam), live: false, warning: true };
  // Under the host's name, "Just came in" would be about them.
  const isMeasured = jam.me !== null && jam.me.link !== 'new' && jam.me.link !== 'away';
  return { label, detail: isMeasured ? connection(jam.me!) : 'Connected', live: jam.state === 'joined', warning: false };
}

/** Why no pad answers at the moment, or null while they do. */
export function whyStopped(jam: Jam | null): { title: string; text: string } | null {
  if (!jam) return null;
  if (jam.state === 'reconnecting') return { title: 'Connecting again', text: waitingFor(jam) };
  if (!jam.me?.muted) return null;
  const host = hostName(jam);
  return { title: `${atStart(host)} has muted you for now`, text: `Nothing can be changed until ${host} takes that back.` };
}

/** Trigger subtle tactile haptic feedback when the browser supports Vibration API. */
export function haptic(ms = 12): void {
  try {
    globalThis.navigator?.vibrate?.(ms);
  } catch {
    // Vibration is optional; ignore blocked or unsupported environments.
  }
}
