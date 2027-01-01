import { MACRO_NAMES } from '../../core/music';
import { COMMANDS } from '../guitar/commands';
import { createStore } from '../store';

/** Ordered dock preferences: each entry is [key, label, defaultSide, alternateSide]. */
export const docks = [
  ['transportBottom', 'Transport', 'Top', 'Bottom'],
  ['viewsBottom', 'Views', 'Top', 'Bottom'],
  ['instrumentTop', 'Neck or keys', 'Bottom', 'Top'],
  ['patchBottom', 'Sound name', 'Top', 'Bottom'],
  ['controlsLeft', 'Sliders', 'Right', 'Left'],
  ['panelLeft', 'Roadie and Session', 'Right', 'Left'],
] as const;

/** Stable identifier for each configurable dock position. */
export type Dock = (typeof docks)[number][0];

/** Logical sections grouping dock controls by the workstation region they arrange. */
export const dockGroups = [
  {
    id: 'bars',
    title: 'Bars',
    keys: ['transportBottom', 'viewsBottom'] as const,
  },
  {
    id: 'panels',
    title: 'Play and side panels',
    keys: ['instrumentTop', 'patchBottom', 'controlsLeft', 'panelLeft'] as const,
  },
] as const;

/** Floating geometry inside the browser viewport for an undocked Roadie agent panel. */
export interface AgentRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Placement mode for the browser Roadie agent panel. */
export type AgentMode = 'docked' | 'floating';

/** Persisted workspace arrangement for browser bars, panels, control banks and floating Roadie. */
export type Workspace = Record<Dock, boolean> & {
  controls: number[];
  midi: number[];
  agentMode: AgentMode;
  agentRect: AgentRect | null;
};

/** Validate and default saved workspace layout JSON (backwards-compatible with older saves). */
export function readWorkspace(value: unknown): Workspace {
  const raw = (value && typeof value === 'object' ? value : {}) as Partial<Workspace>;
  /** Ensure a saved slot list is an exact permutation of 0..length-1, otherwise reset it. */
  function permutation(value: unknown, length: number): number[] {
    const order = Array.from({ length }, (_, i) => i);
    return Array.isArray(value) && value.length === length && order.every((i) => value.includes(i)) ? value : order;
  }
  const rect = raw.agentRect;
  const agentRect =
    rect &&
    typeof rect === 'object' &&
    [rect.x, rect.y, rect.width, rect.height].every((n) => typeof n === 'number' && Number.isFinite(n)) &&
    rect.width > 0 &&
    rect.height > 0
      ? { x: Math.round(rect.x), y: Math.round(rect.y), width: Math.round(rect.width), height: Math.round(rect.height) }
      : null;
  const result = {
    controls: permutation(raw.controls, MACRO_NAMES.length),
    midi: permutation(raw.midi, COMMANDS.length),
    agentMode: raw.agentMode === 'floating' ? 'floating' : 'docked',
    agentRect,
  } as Workspace;
  for (const [key] of docks) result[key] = raw[key] === true;
  return result;
}

/** Nobody has changed this order. */
export const isUsualOrder = (order: readonly number[]): boolean => order.every((slot, index) => slot === index);

/** Return true when every dock, the order of the sliders and the panel mode match factory defaults. */
export function isDefaultWorkspace(value: Workspace): boolean {
  if (value.agentMode !== 'docked') return false;
  if (docks.some(([key]) => value[key])) return false;
  return isUsualOrder(value.controls);
}

/** Clamp a floating agent panel strictly inside the browser viewport. */
export function clampAgentRect(rect: AgentRect, viewport: { width: number; height: number }): AgentRect {
  const margin = 8;
  const maxWidth = Math.max(360, Math.min(620, viewport.width - 2 * margin));
  const maxHeight = Math.max(420, Math.min(860, viewport.height - 2 * margin));
  const width = Math.round(Math.max(360, Math.min(maxWidth, rect.width)));
  const height = Math.round(Math.max(420, Math.min(maxHeight, rect.height)));
  const maxX = Math.max(margin, viewport.width - width - margin);
  const maxY = Math.max(margin, viewport.height - height - margin);
  const x = Math.round(Math.max(margin, Math.min(maxX, rect.x)));
  const y = Math.round(Math.max(margin, Math.min(maxY, rect.y)));
  return { x, y, width, height };
}

/** Detect when a dragged floating agent panel is close enough to snap back to the left or right dock. */
export function detectDockSnap(
  rect: AgentRect,
  viewport: { width: number; height: number },
): 'left' | 'right' | null {
  const SNAP_PX = 20;
  if (rect.x <= SNAP_PX) return 'left';
  if (viewport.width - (rect.x + rect.width) <= SNAP_PX) return 'right';
  return null;
}

/** Persist floating or docked placement for the browser Roadie agent panel. */
export function setAgentPlacement(mode: AgentMode, rect: AgentRect | null, panelLeft?: boolean): void {
  const current = workspace.get();
  workspace.set({
    ...current,
    agentMode: mode,
    agentRect: rect,
    ...(panelLeft === undefined ? {} : { panelLeft }),
  });
}

/** Move one dock edge; picking Left or Right for the side panel also redocks a floating Roadie panel. */
export function setDock(key: Dock, alternate: boolean): void {
  const current = workspace.get();
  if (key === 'panelLeft' && current.agentMode === 'floating') {
    workspace.set({ ...current, panelLeft: alternate, agentMode: 'docked', agentRect: null });
    return;
  }
  workspace.set({ ...current, [key]: alternate });
}

/** Storage key for persisted browser workspace preferences. */
const KEY = 'roadie.workspace.v1';

/** Read saved workspace preferences from localStorage, falling back cleanly on failure. */
function load() {
  try {
    return readWorkspace(JSON.parse(localStorage.getItem(KEY) ?? 'null'));
  } catch {
    return readWorkspace(null);
  }
}

/** Reactive workspace layout store synced to device localStorage. */
export const workspace = createStore(load(), (value) => {
  try {
    localStorage.setItem(KEY, JSON.stringify(value));
  } catch {
    // Private browsing can still rearrange this window.
  }
});

/** All of the above as it comes, but the hands-free commands in the order that was given to them where they are taught. */
export function resetLayout(): void {
  workspace.set({ ...readWorkspace(null), midi: workspace.get().midi });
}

export function resetCommands(): void {
  workspace.set({ ...workspace.get(), midi: readWorkspace(null).midi });
}

/** Swap two display slots in either the sound macro bank or the hands-free MIDI bank. */
export function swapControls(a: number, b: number, bank: 'controls' | 'midi' = 'controls') {
  const current = workspace.get();
  const controls = [...current[bank]];
  if (a === b || a < 0 || b < 0 || a >= controls.length || b >= controls.length) return;
  [controls[a], controls[b]] = [controls[b]!, controls[a]!];
  workspace.set({ ...current, [bank]: controls });
}
