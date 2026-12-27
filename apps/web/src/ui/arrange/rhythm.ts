import type { Action, Quantize, Region } from '../../core/model';
import { endOf } from './commands';

/** Allowed MIDI quantize divisions in ticks (PPQ = 960), matching rh-session repair bounds. */
export const MIDI_RHYTHM_GRIDS = [
  { value: 0, label: 'As played' },
  { value: 960, label: '1/4' },
  { value: 480, label: '1/8' },
  { value: 320, label: '1/8 triplet' },
  { value: 240, label: '1/16' },
  { value: 160, label: '1/16 triplet' },
] as const;

/** Default strum roll preserved when committing MIDI rhythm fixes so guitar chords stay natural. */
export const DEFAULT_MIDI_ROLL = 30;

/** Minimum and maximum valid non-zero grid sizes in ticks, matching `crates/rh-session/src/repair.rs`. */
const MIN_GRID_TICKS = 30;
const MAX_GRID_TICKS = 3840;

/** Clamp a 0..=1 slider parameter safely, falling back on non-finite values. */
export function clampUnit(value: number, fallback: number): number {
  if (!Number.isFinite(value)) return fallback;
  return Math.max(0, Math.min(1, value));
}

/** Clamp a MIDI grid value in ticks while keeping 0 as "As played". */
export function clampGrid(grid: number): number {
  if (!Number.isFinite(grid) || grid <= 0) return 0;
  return Math.max(MIN_GRID_TICKS, Math.min(MAX_GRID_TICKS, Math.round(grid)));
}

/** Compare two Quantize snapshots to detect whether live preview differs from its starting state. */
export function quantizeEquals(a: Quantize, b: Quantize): boolean {
  return a.grid === b.grid && Math.abs(a.strength - b.strength) < 1e-6 && Math.abs(a.swing - b.swing) < 1e-6;
}

/** Derived UI state for the selected-region MIDI rhythm workflow. */
export interface MidiRhythmState {
  canEdit: boolean;
  canAdjust: boolean;
  canApply: boolean;
  clearingLegacy: boolean;
  isPreviewing: boolean;
  hasChanged: boolean;
  statusText: string;
  applyLabel: string;
  applyAriaLabel: string;
}

/** Compute accessible labels, guards, and button availability for a selected region's MIDI rhythm fix. */
export function midiRhythmState(region: Region | null, initialQuantize: Quantize): MidiRhythmState {
  if (!region) {
    return {
      canEdit: false,
      canAdjust: false,
      canApply: false,
      clearingLegacy: false,
      isPreviewing: false,
      hasChanged: false,
      statusText: 'Select a MIDI region first',
      applyLabel: 'Apply',
      applyAriaLabel: 'Apply MIDI rhythm fix',
    };
  }
  const hasNotes = region.notes.length > 0;
  // Require a positive finite span so midiRhythmState stays aligned with buildMidiRhythmApply.
  const hasSpan = Number.isFinite(region.len) && region.len > 0;
  const muted = region.muted;
  const canEdit = hasNotes && !muted && hasSpan;
  const activeGrid = region.quantize.grid > 0;
  const hasChanged = !quantizeEquals(region.quantize, initialQuantize);
  const clearingLegacy = canEdit && initialQuantize.grid > 0 && !activeGrid;
  const canAdjust = canEdit && activeGrid;
  const canApply = canEdit && (activeGrid || clearingLegacy);

  // State copy stays explicit about MIDI notes (never audio correction) and empty/muted guards.
  let statusText = 'MIDI notes · As played';
  if (!hasNotes) statusText = 'No MIDI notes in this region';
  else if (muted) statusText = 'Unmute region to fix MIDI rhythm';
  else if (clearingLegacy) statusText = 'MIDI notes · Previewing as played';
  else if (activeGrid) statusText = 'MIDI notes · Live preview';

  return {
    canEdit,
    canAdjust,
    canApply,
    clearingLegacy,
    isPreviewing: canEdit && hasChanged,
    hasChanged,
    statusText,
    applyLabel: clearingLegacy ? 'Clear' : 'Apply',
    applyAriaLabel: clearingLegacy ? 'Clear MIDI rhythm setting' : 'Apply MIDI rhythm fix',
  };
}

/** Build a single region-scoped `tidyTrack` action to commit bounded MIDI rhythm fixes. */
export function buildMidiRhythmApply(trackId: number, region: Region | null, quantize: Quantize): Action | null {
  if (!region || region.muted || region.notes.length === 0 || !Number.isFinite(region.len) || region.len <= 0) return null;
  const grid = clampGrid(quantize.grid);
  if (grid === 0) return null;
  const from = region.start;
  const to = endOf(region);
  if (to <= from) return null;
  return {
    type: 'tidyTrack',
    track: trackId,
    from,
    to,
    tidy: {
      quantize: {
        grid,
        strength: clampUnit(quantize.strength, 0.85),
        swing: clampUnit(quantize.swing, 0),
      },
      roll: DEFAULT_MIDI_ROLL,
      behind: 0,
      dropTouches: false,
    },
    copy: false,
  };
}
