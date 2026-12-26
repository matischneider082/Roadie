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
type Workspace = Record<Dock, boolean> & { controls: number[]; midi: number[] };

export function readWorkspace(value: unknown): Workspace {
  const raw = (value && typeof value === 'object' ? value : {}) as Partial<Workspace>;
  function permutation(value: unknown, length: number): number[] {
    const order = Array.from({ length }, (_, i) => i);
    return Array.isArray(value) && value.length === length && order.every((i) => value.includes(i)) ? value : order;
  }
  const result = {
    controls: permutation(raw.controls, MACRO_NAMES.length),
    midi: permutation(raw.midi, COMMANDS.length),
  } as Workspace;
  for (const [key] of docks) result[key] = raw[key] === true;
  return result;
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
