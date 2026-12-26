/**
 * Pure controller logic: tap tempo averaging, XY pad geometry & presets, dynamic pedal subtitles
 * (future-proofed for optional amp cab/mic fields), quick recall slot building, and safe haptics.
 */
import type { Jam } from '../../core/jam';
import type { Patch, Track } from '../../core/model';
import { MACRO_NAMES } from '../../core/music';
import { AMPS, DIRTS, kindOf, MOTIONS } from '../board/kinds';
import { isEmptyPlace, MACRO, type Pedal } from '../board/pedals';

/** The three large-target surfaces of the companion controller. */
export type ControllerSurface = 'pedals' | 'shortcuts' | 'xy';

/** Whether the XY pad holds its position on release or springs back to neutral. */
export type XYMode = 'latch' | 'spring';

/** Whether the 6 quick recall pads switch tracks or load presets on the armed track. */
export type RecallKind = 'tracks' | 'sounds';

/** A pair of macro indices controlled simultaneously on the XY pad. */
export interface XYPair {
  readonly id: string;
  readonly label: string;
  readonly x: number;
  readonly y: number;
}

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
const TAP_RESET_MS = 2200;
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

/** Optional future Wave-2 amp cabinet/mic metadata read dynamically without breaking current TS types. */
interface AmpShapeWithRig {
  readonly amp: Patch['shape']['amp'];
  readonly cab?: string | null;
  readonly mic?: string | null;
}

/** Turn a slug or camelCase rig identifier like `"open1x12"` or `"ribbon-121"` into a readable label. */
function formatRigToken(raw: string): string {
  const spaced = raw
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .replace(/([a-z]{2,})([0-9])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .trim();
  if (!spaced) return '';
  return spaced.charAt(0).toUpperCase() + spaced.slice(1);
}

/** Live amp subtitle including optional cab and mic names when present on `patch.shape`. */
export function formatAmpRig(shape: Patch['shape']): string {
  const ampName = kindOf(AMPS, shape.amp).name;
  const extended = shape as unknown as AmpShapeWithRig;
  const parts: string[] = [ampName];
  for (const field of [extended.cab, extended.mic]) {
    if (
      typeof field === 'string' &&
      field.trim() &&
      field !== 'none' &&
      field !== 'auto' &&
      field !== 'matched'
    ) {
      const label = formatRigToken(field);
      if (label) parts.push(label);
    }
  }
  return parts.join(' · ');
}

/** Live secondary label displayed on each of the 6 stompbox pads. */
export function pedalSubtitle(patch: Patch, pedal: Pedal): string {
  if (isEmptyPlace(patch, pedal)) return 'Empty';
  switch (pedal) {
    case 'leveler':
      return `${Math.round(clamp01(patch.shape.squash) * 100)}%`;
    case 'dirt':
      return kindOf(DIRTS, patch.dirt.kind).name;
    case 'amp':
      return formatAmpRig(patch.shape);
    case 'motion':
      return kindOf(MOTIONS, patch.motion).name;
    case 'echo':
      return `${Math.round(clamp01(patch.macros[MACRO.echo] ?? 0) * 100)}%`;
    case 'space':
      return `${Math.round(clamp01(patch.macros[MACRO.space] ?? 0) * 100)}%`;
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

/** Return the resting `(x, y)` macro values used when releasing the XY pad in Spring mode. */
export function xySpringNeutral(
  usualMacros: readonly number[] | null | undefined,
  pair: Pick<XYPair, 'x' | 'y'>,
): { x: number; y: number } {
  return {
    x: clamp01(usualMacros?.[pair.x] ?? 0.5),
    y: clamp01(usualMacros?.[pair.y] ?? 0.5),
  };
}

/** Format a macro index and unit value as a compact readout, e.g. `"Drive 64"`. */
export function formatMacroReadout(index: number, value: number): string {
  const name = MACRO_NAMES[index] ?? `Macro ${index + 1}`;
  return `${name} ${Math.round(clamp01(value) * 100)}`;
}

/** One of the 6 quick recall pads on the Shortcuts deck. */
export interface RecallSlot {
  readonly slot: number;
  readonly id: string | number;
  readonly title: string;
  readonly detail: string;
  readonly active: boolean;
  readonly kind: RecallKind;
}

/** Number of quick recall pads displayed on the Shortcuts deck. */
export const RECALL_SLOT_COUNT = 6;

/** Build up to 6 quick track or saved/factory sound recall slots for stage switching. */
export function buildRecallSlots(
  tracks: readonly Track[],
  armedId: number | null,
  mySounds: readonly Patch[],
  catalogPatches: readonly Patch[],
  kind: RecallKind,
): RecallSlot[] {
  if (kind === 'tracks') {
    return tracks.slice(0, RECALL_SLOT_COUNT).map((track, i) => ({
      slot: i + 1,
      id: track.id,
      title: track.name,
      detail: track.patch.name,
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
    detail: formatRigToken(patch.category),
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

/** Derive the concise status strip text for either live companion mode or standalone local mode. */
export function connectionSummary(jam: Jam | null): ConnectionSummary {
  if (!jam) {
    return { label: 'Local rig', detail: 'Standalone', live: true, warning: false };
  }
  const host = jam.host ?? 'Host';
  if (jam.state === 'reconnecting') {
    return { label: host, detail: 'Reconnecting', live: false, warning: true };
  }
  if (jam.me?.muted) {
    return { label: host, detail: 'Muted by host', live: false, warning: true };
  }
  const detail = jam.delay !== null ? `${jam.delay} ms` : 'Connected';
  return { label: host, detail, live: jam.state === 'joined', warning: false };
}

/** Trigger subtle tactile haptic feedback when the browser supports Vibration API. */
export function haptic(ms = 12): void {
  try {
    globalThis.navigator?.vibrate?.(ms);
  } catch {
    // Vibration is optional; ignore blocked or unsupported environments.
  }
}
