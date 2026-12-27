/** Companion Device Controller UI entry point and pure helper exports. */
export { isControllerMode } from '../../core/jam';
export { ControllerView, type ControllerViewProps } from './ControllerView';
export {
  buildRecallSlots,
  clamp01,
  connectionSummary,
  formatAmpRig,
  formatMacroReadout,
  haptic,
  MAX_BPM,
  MIN_BPM,
  pedalSubtitle,
  RECALL_SLOT_COUNT,
  TapTempo,
  XY_PRESETS,
  xySpringNeutral,
  xyValuesFromPoint,
  type ConnectionSummary,
  type ControllerSurface,
  type RecallKind,
  type RecallSlot,
  type XYMode,
  type XYPair,
} from './logic';
