import { MACRO_NAMES } from '../../core/music';
import { COMMANDS } from '../guitar/commands';
import { createStore } from '../store';

export const docks = [
  ['transportBottom', 'Transport', 'Top', 'Bottom'],
  ['viewsBottom', 'Views', 'Top', 'Bottom'],
  ['instrumentTop', 'Neck or keys', 'Bottom', 'Top'],
  ['patchBottom', 'Patch display', 'Top', 'Bottom'],
  ['controlsLeft', 'MIDI controls', 'Right', 'Left'],
  ['panelLeft', 'Roadie and Session', 'Right', 'Left'],
] as const;
type Dock = (typeof docks)[number][0];

/** Floating geometry inside the browser viewport for an undocked Roadie agent panel. */
export interface AgentRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Placement mode for the browser Roadie agent panel. */
export type AgentMode = 'docked' | 'floating';

type Workspace = Record<Dock, boolean> & {
  controls: number[];
  midi: number[];
  agentMode: AgentMode;
  agentRect: AgentRect | null;
};

/** Validate and default saved workspace layout JSON (backwards-compatible with older saves). */
export function readWorkspace(value: unknown): Workspace {
  const raw = (value && typeof value === 'object' ? value : {}) as Partial<Workspace>;
  function permutation(value: unknown, length: number): number[] {
    const order = Array.from({ length }, (_, i) => i);
    return Array.isArray(value) && value.length === length && order.every((i) => value.includes(i)) ? value : order;
  }
  const rect = raw.agentRect;
  const agentRect =
    rect &&
    typeof rect === 'object' &&
    [rect.x, rect.y, rect.width, rect.height].every((n) => typeof n === 'number' && Number.isFinite(n))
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

const KEY = 'roadie.workspace.v1';
function load() {
  try {
    return readWorkspace(JSON.parse(localStorage.getItem(KEY) ?? 'null'));
  } catch {
    return readWorkspace(null);
  }
}

export const workspace = createStore(load(), (value) => {
  try {
    localStorage.setItem(KEY, JSON.stringify(value));
  } catch {
    // Private browsing can still rearrange this window.
  }
});

export function swapControls(a: number, b: number, bank: 'controls' | 'midi' = 'controls') {
  const current = workspace.get();
  const controls = [...current[bank]];
  [controls[a], controls[b]] = [controls[b]!, controls[a]!];
  workspace.set({ ...current, [bank]: controls });
}
